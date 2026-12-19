/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 同源下载中转接口（`download-file`）HMAC-SHA256 短时效签名与三层本地可信源核验服务。
//!
//! Note: 设计背景、协议契约与权衡见 `.agents/notes/implemented/architecture/2026-12-10-download-file-hmac-signing.md`。

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use dashmap::DashMap;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};
use tokio::sync::RwLock;

use crate::{
    api::plugins::manager::load_plugin_configs_pub,
    auth,
    error::{AppError, AppResult},
    services::object_store::{ObjectStore, StoreKind},
    AppState,
};

type HmacSha256 = Hmac<Sha256>;

/// 默认签名有效期：30 分钟
pub const DEFAULT_SIGN_TTL_SECS: i64 = 1800;
/// 校验端允许的最大未来过期窗口：60 分钟（拒绝异常超长生命周期伪造）
pub const MAX_EXP_WINDOW_SECS: i64 = 3600;
/// Layer 2 进程内下发媒体 URL 热缓存 TTL：24 小时
const ISSUED_CACHE_TTL_SECS: i64 = 24 * 3600;
/// Layer 2 热缓存最大条目上限
const ISSUED_CACHE_MAX_ENTRIES: usize = 200_000;
/// Layer 2 过期条目清理最小间隔（秒）
const ISSUED_CACHE_SWEEP_INTERVAL_SECS: i64 = 60;
/// Layer 1 存储配置与同源主机内存快照 TTL（秒）
const TRUSTED_STORAGE_CACHE_TTL_SECS: i64 = 60;
/// 单次文本提取的最大 URL 数量上限（防极端大响应体 CPU 放大）
const MAX_URLS_PER_TEXT: usize = 128;
/// 单条 URL 允许的最大长度
const MAX_URL_LEN: usize = 8192;

const KEY_DERIVATION_DOMAIN_PREFIX: &[u8] = b"tokensbyte:media-download-hmac:v1:";
const KEY_DERIVATION_CUSTOM_PREFIX: &[u8] = b"tokensbyte:media-download-hmac:v1:custom:";

const PLUGIN_STORAGE_SCOPES: &[&str] = &[
    "playground",
    "playground_2026",
    "file_library",
    "assets",
    "tencent_enhance",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadSignMode {
    Enforce,
    Warn,
    Off,
}

impl DownloadSignMode {
    pub fn from_env() -> Self {
        Self::parse(std::env::var("MEDIA_DOWNLOAD_SIGN_MODE").ok().as_deref())
    }

    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("warn") => Self::Warn,
            Some("off") | Some("disabled") | Some("0") | Some("false") => Self::Off,
            _ => Self::Enforce,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadSignRequest {
    pub url: String,
    #[serde(default)]
    pub source_type: Option<String>,
    #[serde(default)]
    pub source_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadSignResponse {
    pub url: String,
    pub exp: i64,
    pub sig: String,
}

#[derive(Default)]
struct TrustedStorageSnapshot {
    loaded_at: i64,
    stores: Vec<ObjectStore>,
    site_hosts: Vec<String>,
}

pub struct MediaDownloadSigner {
    signing_key: [u8; 32],
    mode: DownloadSignMode,
    /// Layer 2 热缓存：`(user_id, sha256(canonical_url)) -> expire_unix_ts`
    issued_cache: DashMap<(String, [u8; 32]), i64>,
    last_sweep_ts: AtomicI64,
    /// Layer 1 平台受控存储域名与同源主机短时快照（避免热路径反复查库）
    trusted_storage: RwLock<TrustedStorageSnapshot>,
}

impl MediaDownloadSigner {
    #[cfg(test)]
    pub(crate) fn for_tests() -> Self {
        Self::new("test-download-secret", None, DownloadSignMode::Enforce)
    }

    pub fn from_env(jwt_secret: &str) -> Self {
        let custom = std::env::var("MEDIA_DOWNLOAD_SIGN_SECRET").ok();
        let mode = DownloadSignMode::from_env();
        Self::new(jwt_secret, custom.as_deref(), mode)
    }

    pub fn new(jwt_secret: &str, custom_secret: Option<&str>, mode: DownloadSignMode) -> Self {
        let signing_key = derive_signing_key(jwt_secret, custom_secret);
        Self {
            signing_key,
            mode,
            issued_cache: DashMap::new(),
            last_sweep_ts: AtomicI64::new(0),
            trusted_storage: RwLock::new(TrustedStorageSnapshot::default()),
        }
    }

    #[inline]
    pub fn mode(&self) -> DownloadSignMode {
        self.mode
    }

    pub fn clear_cache(&self) {
        self.issued_cache.clear();
        if let Ok(mut guard) = self.trusted_storage.try_write() {
            *guard = TrustedStorageSnapshot::default();
        }
    }

    /// 签发短时效下载签名（默认 30 分钟有效）
    pub fn sign_url(&self, uid: &str, canonical_url: &str) -> DownloadSignResponse {
        let now = chrono::Utc::now().timestamp();
        self.sign_url_with_exp(uid, canonical_url, now + DEFAULT_SIGN_TTL_SECS)
    }

    pub fn sign_url_with_exp(
        &self,
        uid: &str,
        canonical_url: &str,
        exp: i64,
    ) -> DownloadSignResponse {
        let sig = self.compute_sig(uid, exp, canonical_url);
        DownloadSignResponse {
            url: canonical_url.to_string(),
            exp,
            sig,
        }
    }

    /// 常量时间校验 HMAC 签名与有效期窗口
    pub fn verify_signature(
        &self,
        uid: &str,
        canonical_url: &str,
        exp: Option<i64>,
        sig: Option<&str>,
    ) -> Result<(), &'static str> {
        let now = chrono::Utc::now().timestamp();
        self.verify_signature_at(uid, canonical_url, exp, sig, now)
    }

    pub fn verify_signature_at(
        &self,
        uid: &str,
        canonical_url: &str,
        exp: Option<i64>,
        sig: Option<&str>,
        now: i64,
    ) -> Result<(), &'static str> {
        let Some(exp) = exp else {
            return Err("missing_exp");
        };
        if exp < now {
            return Err("expired");
        }
        if exp > now + MAX_EXP_WINDOW_SECS {
            return Err("exp_too_far");
        }
        let Some(sig_raw) = sig.map(str::trim).filter(|s| !s.is_empty()) else {
            return Err("missing_sig");
        };
        let Ok(sig_bytes) = URL_SAFE_NO_PAD.decode(sig_raw.as_bytes()) else {
            return Err("invalid_sig_encoding");
        };
        if sig_bytes.len() != 32 {
            return Err("invalid_sig_len");
        }
        let mut mac =
            HmacSha256::new_from_slice(&self.signing_key).expect("HMAC accepts 32-byte key");
        let payload = format!("{uid}\n{exp}\n{canonical_url}");
        mac.update(payload.as_bytes());
        mac.verify_slice(&sig_bytes).map_err(|_| "sig_mismatch")
    }

    fn compute_sig(&self, uid: &str, exp: i64, canonical_url: &str) -> String {
        let mut mac =
            HmacSha256::new_from_slice(&self.signing_key).expect("HMAC accepts 32-byte key");
        let payload = format!("{uid}\n{exp}\n{canonical_url}");
        mac.update(payload.as_bytes());
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    }

    /// 记录单个已向用户下发的 URL 到 Layer 2 热缓存（先做与验签同源的规范化）
    pub fn record_url(&self, user_id: &str, raw_url: &str) {
        if user_id.is_empty() || raw_url.is_empty() || raw_url.len() > MAX_URL_LEN {
            return;
        }
        if let Ok(canonical) = validate_download_url(raw_url) {
            self.record_canonical_url(user_id, &canonical);
        }
    }

    pub fn record_urls<'a, I>(&self, user_id: &str, urls: I)
    where
        I: IntoIterator<Item = &'a str>,
    {
        if user_id.is_empty() {
            return;
        }
        for u in urls {
            self.record_url(user_id, u);
        }
    }

    /// 从 JSON 响应体或文本中提取所有 `http(s)://` URL 并预热 Layer 2 热缓存
    pub fn record_urls_from_text(&self, user_id: &str, text: &str) {
        if user_id.is_empty() || text.is_empty() {
            return;
        }
        if !text.contains("http://") && !text.contains("https://") && !text.contains("http:\\/\\/") && !text.contains("https:\\/\\/") {
            return;
        }
        let urls = extract_urls_from_text(text);
        for url in urls {
            self.record_canonical_url(user_id, &url);
        }
    }

    fn record_canonical_url(&self, user_id: &str, canonical_url: &str) {
        let now = chrono::Utc::now().timestamp();
        let expire_ts = now + ISSUED_CACHE_TTL_SECS;
        let hash = url_sha256(canonical_url);
        let key = (user_id.to_string(), hash);

        if self.issued_cache.len() >= ISSUED_CACHE_MAX_ENTRIES
            && !self.issued_cache.contains_key(&key)
        {
            self.maybe_sweep_expired(now);
            if self.issued_cache.len() >= ISSUED_CACHE_MAX_ENTRIES {
                // 极端高频场景下跳过新增以保内存上限，冷数据可由 Layer 1 / Layer 3 兜底
                return;
            }
        }
        self.issued_cache.insert(key, expire_ts);
    }

    pub fn is_in_issued_cache(&self, user_id: &str, canonical_url: &str) -> bool {
        if user_id.is_empty() {
            return false;
        }
        let now = chrono::Utc::now().timestamp();
        let key = (user_id.to_string(), url_sha256(canonical_url));
        if let Some(entry) = self.issued_cache.get(&key) {
            if *entry.value() >= now {
                return true;
            }
            drop(entry);
            self.issued_cache.remove(&key);
        }
        false
    }

    fn maybe_sweep_expired(&self, now: i64) {
        let prev = self.last_sweep_ts.load(Ordering::Relaxed);
        if now - prev < ISSUED_CACHE_SWEEP_INTERVAL_SECS {
            return;
        }
        if self
            .last_sweep_ts
            .compare_exchange(prev, now, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
        {
            self.issued_cache.retain(|_, exp| *exp >= now);
        }
    }

    /// 三层本地可信源核验（全程零出站 DNS / HTTP 请求）：
    /// - Layer 1：站内可信对象存储域名（TOS/COS）及站点非回环同源主机（60s 内存快照）
    /// - Layer 2：进程内下发媒体 URL 热缓存（DashMap，24h TTL）
    /// - Layer 3：按 `source_type` + `source_id` 精确主键查库兜底（严禁全表扫描）
    pub async fn verify_url_ownership(
        &self,
        state: &AppState,
        claims: &auth::Claims,
        canonical_url: &str,
        source_type: Option<&str>,
        source_id: Option<&str>,
    ) -> AppResult<bool> {
        // Layer 1：站内可信存储域名与同源主机
        if self.matches_trusted_storage(state, canonical_url).await {
            return Ok(true);
        }

        // Layer 2：进程内下发媒体 URL 热缓存
        if self.is_in_issued_cache(&claims.sub, canonical_url) {
            return Ok(true);
        }

        // Layer 3：冷数据精确主键查库兜底
        let st = source_type.map(str::trim).filter(|s| !s.is_empty());
        let sid = source_id.map(str::trim).filter(|s| !s.is_empty());
        if let (Some(source_type), Some(source_id)) = (st, sid) {
            if verify_layer3_db_ownership(state, claims, canonical_url, source_type, source_id)
                .await?
            {
                self.record_canonical_url(&claims.sub, canonical_url);
                return Ok(true);
            }
        }

        Ok(false)
    }

    async fn matches_trusted_storage(&self, state: &AppState, canonical_url: &str) -> bool {
        let now = chrono::Utc::now().timestamp();
        {
            let guard = self.trusted_storage.read().await;
            if guard.loaded_at > 0 && now - guard.loaded_at < TRUSTED_STORAGE_CACHE_TTL_SECS {
                return snapshot_matches(&guard, canonical_url);
            }
        }

        let refreshed = load_trusted_storage_snapshot(state, now).await;
        let matched = snapshot_matches(&refreshed, canonical_url);
        let mut guard = self.trusted_storage.write().await;
        *guard = refreshed;
        matched
    }
}

/// URL 规范化 SSOT：签发与验签共用，确保传给 `open_safe_download_stream` 的字符串 100% 一致。
/// 禁止重排 Query 参数，避免破坏第三方 OSS / TOS / COS 预签名 URL。
pub fn validate_download_url(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("url 不能为空".into()));
    }
    if trimmed.len() > MAX_URL_LEN {
        return Err(AppError::BadRequest("url 过长".into()));
    }
    let lower_prefix = trimmed.get(..6).unwrap_or(trimmed).to_ascii_lowercase();
    if lower_prefix.starts_with("blob:") || lower_prefix.starts_with("data:") {
        return Err(AppError::BadRequest("不支持 blob/data 地址".into()));
    }
    let decoded = if trimmed.starts_with("http%3A")
        || trimmed.starts_with("https%3A")
        || trimmed.starts_with("http%3a")
        || trimmed.starts_with("https%3a")
    {
        urlencoding::decode(trimmed)
            .unwrap_or(std::borrow::Cow::Borrowed(trimmed))
            .to_string()
    } else {
        trimmed.to_string()
    };
    let parsed =
        reqwest::Url::parse(&decoded).map_err(|_| AppError::BadRequest("url 无效".into()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::BadRequest(format!(
                "不支持的协议: {}（仅 http/https）",
                other
            )));
        }
    }
    if parsed.host_str().is_none() {
        return Err(AppError::BadRequest("url 缺少主机名".into()));
    }
    Ok(decoded)
}

pub fn derive_signing_key(jwt_secret: &str, custom_secret: Option<&str>) -> [u8; 32] {
    let mut hasher = Sha256::new();
    if let Some(custom) = custom_secret.map(str::trim).filter(|s| !s.is_empty()) {
        hasher.update(KEY_DERIVATION_CUSTOM_PREFIX);
        hasher.update(custom.as_bytes());
    } else {
        hasher.update(KEY_DERIVATION_DOMAIN_PREFIX);
        hasher.update(jwt_secret.as_bytes());
    }
    hasher.finalize().into()
}

fn url_sha256(canonical_url: &str) -> [u8; 32] {
    Sha256::digest(canonical_url.as_bytes()).into()
}

fn snapshot_matches(snap: &TrustedStorageSnapshot, canonical_url: &str) -> bool {
    if snap
        .stores
        .iter()
        .any(|store| store.extract_object_key(canonical_url).is_some())
    {
        return true;
    }
    if !snap.site_hosts.is_empty() {
        if let Ok(parsed) = reqwest::Url::parse(canonical_url) {
            if let Some(host) = parsed.host_str() {
                let host_lower = host.to_ascii_lowercase();
                if snap.site_hosts.iter().any(|h| h == &host_lower) {
                    return true;
                }
            }
        }
    }
    false
}

async fn load_trusted_storage_snapshot(state: &AppState, now: i64) -> TrustedStorageSnapshot {
    let mut stores: Vec<ObjectStore> = Vec::new();
    let mut seen_store_keys: HashSet<String> = HashSet::new();
    let mut push_store = |store: ObjectStore| {
        let fp = format!(
            "{}:{}:{}:{}",
            store.provider(),
            store.bucket(),
            store.endpoint(),
            store.path_prefix()
        );
        if seen_store_keys.insert(fp) {
            stores.push(store);
        }
    };

    if let Some(sys) = crate::relay::tos_persist::load_storage_settings(state).await {
        for (_, store) in ObjectStore::all_from_settings(&sys) {
            // 无前缀版本可覆盖所有通过该桶（含各插件子前缀）生成的 URL
            let mut root_store = store.clone();
            root_store.clear_path_prefix();
            push_store(root_store);
            push_store(store);
        }
    }

    for plugin_name in PLUGIN_STORAGE_SCOPES {
        if let Ok(cfg) = load_plugin_configs_pub(state, plugin_name).await {
            for &kind in StoreKind::all() {
                if let Some(store) = ObjectStore::from_plugin_map_for(&cfg, kind) {
                    let mut root_store = store.clone();
                    root_store.clear_path_prefix();
                    push_store(root_store);
                    push_store(store);
                }
            }
        }
    }

    let mut site_hosts: Vec<String> = Vec::new();
    if let Ok(parsed) = reqwest::Url::parse(state.config.base_url.trim()) {
        if let Some(host) = parsed.host_str() {
            let lower = host.to_ascii_lowercase();
            // 排除 localhost / 纯 IP，避免误签回环地址或裸 IP
            if !lower.is_empty()
                && lower != "localhost"
                && !lower.ends_with(".localhost")
                && lower.parse::<std::net::IpAddr>().is_err()
            {
                site_hosts.push(lower);
            }
        }
    }

    TrustedStorageSnapshot {
        loaded_at: now,
        stores,
        site_hosts,
    }
}

/// 从 JSON 或纯文本中提取所有合法规范化后的 `http(s)://` URL 列表（去重，限上限）。
pub fn extract_urls_from_text(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
        collect_urls_from_json(&val, &mut out, &mut seen);
        return out;
    }

    scan_plain_text_urls(text, &mut out, &mut seen);
    out
}

fn collect_urls_from_json(
    val: &serde_json::Value,
    out: &mut Vec<String>,
    seen: &mut HashSet<String>,
) {
    if out.len() >= MAX_URLS_PER_TEXT {
        return;
    }
    match val {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
                && !trimmed.contains(char::is_whitespace)
            {
                push_validated_url(trimmed, out, seen);
            } else if trimmed.contains("http://") || trimmed.contains("https://") {
                scan_plain_text_urls(trimmed, out, seen);
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                if out.len() >= MAX_URLS_PER_TEXT {
                    break;
                }
                collect_urls_from_json(item, out, seen);
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                if out.len() >= MAX_URLS_PER_TEXT {
                    break;
                }
                collect_urls_from_json(v, out, seen);
            }
        }
        _ => {}
    }
}

fn scan_plain_text_urls(text: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    let mut rest = text;
    while out.len() < MAX_URLS_PER_TEXT {
        let next_pos = match (rest.find("https://"), rest.find("http://")) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(pos) = next_pos else {
            break;
        };
        let tail = &rest[pos..];
        let end = tail
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}' | '\\' | '`')
            })
            .unwrap_or(tail.len());
        let candidate = tail[..end].trim_end_matches([',', ';', '.']);
        push_validated_url(candidate, out, seen);
        let advance = end.max(1);
        rest = &tail[advance..];
    }
}

fn push_validated_url(candidate: &str, out: &mut Vec<String>, seen: &mut HashSet<String>) {
    if out.len() >= MAX_URLS_PER_TEXT || candidate.len() > MAX_URL_LEN {
        return;
    }
    if let Ok(canonical) = validate_download_url(candidate) {
        if seen.insert(canonical.clone()) {
            out.push(canonical);
        }
    }
}

fn fields_contain_canonical_url(fields: &[Option<&str>], canonical_url: &str) -> bool {
    for field in fields.iter().flatten() {
        let trimmed = field.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(direct) = validate_download_url(trimmed) {
            if direct == canonical_url {
                return true;
            }
        }
        if extract_urls_from_text(trimmed)
            .iter()
            .any(|u| u == canonical_url)
        {
            return true;
        }
    }
    false
}

/// Layer 3：冷数据精确主键/唯一索引查库兜底（严禁全表 LIKE 扫描）
async fn verify_layer3_db_ownership(
    state: &AppState,
    claims: &auth::Claims,
    canonical_url: &str,
    source_type: &str,
    source_id: &str,
) -> AppResult<bool> {
    let is_unscoped_admin = claims.role == "admin" && claims.team_view_scope().is_none();

    match source_type {
        "log" => verify_log_ownership(state, claims, is_unscoped_admin, canonical_url, source_id).await,
        "pg_asset" => {
            let Ok(id) = source_id.parse::<i64>() else {
                return Ok(false);
            };
            let row: Option<(String, String, String, String)> = sqlx::query_as(&state.db.format_query(
                "SELECT user_id, COALESCE(file_url, ''), COALESCE(thumbnail_url, ''), COALESCE(canvas_node_data, '') \
                 FROM playground_assets WHERE id = ? AND is_deleted = 0",
            ))
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?;
            let Some((owner_id, file_url, thumb_url, node_data)) = row else {
                return Ok(false);
            };
            if !is_unscoped_admin && owner_id != claims.sub {
                return Ok(false);
            }
            Ok(fields_contain_canonical_url(
                &[
                    Some(file_url.as_str()),
                    Some(thumb_url.as_str()),
                    Some(node_data.as_str()),
                ],
                canonical_url,
            ))
        }
        #[cfg(feature = "commercial_plugins")]
        "pg26_asset" => {
            let Ok(id) = source_id.parse::<i64>() else {
                return Ok(false);
            };
            let scope =
                crate::api::plugins::playground_2026::common::content_scope_for_claims(state, claims)
                    .await?;
            let row: Option<(String, i64, String, String)> = sqlx::query_as(&state.db.format_query(
                "SELECT user_id, COALESCE(team_id, 0)::bigint, COALESCE(preview_url, ''), COALESCE(param_values, '') \
                 FROM playground_2026_assets WHERE id = ? AND is_deleted = 0",
            ))
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?;
            if let Some((row_uid, row_tid, preview_url, param_values)) = row {
                if (is_unscoped_admin || scope.can_manage_row(&claims.sub, &row_uid, row_tid))
                    && fields_contain_canonical_url(
                        &[Some(preview_url.as_str()), Some(param_values.as_str())],
                        canonical_url,
                    )
                {
                    return Ok(true);
                }
            }
            let proj_row: Option<(String, i64, String, String)> = sqlx::query_as(&state.db.format_query(
                "SELECT user_id, COALESCE(team_id, 0)::bigint, COALESCE(file_url, ''), COALESCE(thumbnail_url, '') \
                 FROM playground_2026_project_assets WHERE id = ? AND is_deleted = 0",
            ))
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?;
            let Some((row_uid, row_tid, file_url, thumb_url)) = proj_row else {
                return Ok(false);
            };
            if !is_unscoped_admin && !scope.can_manage_row(&claims.sub, &row_uid, row_tid) {
                return Ok(false);
            }
            Ok(fields_contain_canonical_url(
                &[Some(file_url.as_str()), Some(thumb_url.as_str())],
                canonical_url,
            ))
        }
        #[cfg(feature = "commercial_plugins")]
        "pg26_workflow" => {
            let Ok(id) = source_id.parse::<i64>() else {
                return Ok(false);
            };
            let scope =
                crate::api::plugins::playground_2026::common::content_scope_for_claims(state, claims)
                    .await?;
            let row: Option<(String, i64, String, String)> = sqlx::query_as(&state.db.format_query(
                "SELECT user_id, COALESCE(team_id, 0)::bigint, COALESCE(cover_url, ''), COALESCE(canvas_data, '') \
                 FROM playground_2026_workflows WHERE id = ? AND is_deleted = 0",
            ))
            .bind(id)
            .fetch_optional(&state.db.pool)
            .await?;
            let Some((row_uid, row_tid, cover_url, canvas_data)) = row else {
                return Ok(false);
            };
            if !is_unscoped_admin && !scope.can_manage_row(&claims.sub, &row_uid, row_tid) {
                return Ok(false);
            }
            Ok(fields_contain_canonical_url(
                &[Some(cover_url.as_str()), Some(canvas_data.as_str())],
                canonical_url,
            ))
        }
        #[cfg(feature = "commercial_plugins")]
        "pg26_conv" => {
            let scope =
                crate::api::plugins::playground_2026::common::content_scope_for_claims(state, claims)
                    .await?;
            let conv: Option<(String, i64)> = sqlx::query_as(&state.db.format_query(
                "SELECT user_id, COALESCE(team_id, 0)::bigint \
                 FROM playground_2026_conversations WHERE id = ?",
            ))
            .bind(source_id)
            .fetch_optional(&state.db.pool)
            .await?;
            let Some((row_uid, row_tid)) = conv else {
                return Ok(false);
            };
            if !is_unscoped_admin && !scope.can_manage_row(&claims.sub, &row_uid, row_tid) {
                return Ok(false);
            }
            let msgs: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(&state.db.format_query(
                "SELECT content, parts::text, extra::text \
                 FROM playground_2026_conversation_messages WHERE conversation_id = ?",
            ))
            .bind(source_id)
            .fetch_all(&state.db.pool)
            .await?;
            for (content, parts, extra) in &msgs {
                if fields_contain_canonical_url(
                    &[Some(content.as_str()), parts.as_deref(), extra.as_deref()],
                    canonical_url,
                ) {
                    return Ok(true);
                }
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

async fn verify_log_ownership(
    state: &AppState,
    claims: &auth::Claims,
    is_unscoped_admin: bool,
    canonical_url: &str,
    source_id: &str,
) -> AppResult<bool> {
    type LogRow = (String, i64, Option<String>, Option<String>, Option<String>);

    let fetch_from_table = |table: &str| {
        let sql_by_id = state.db.format_query(&format!(
            "SELECT user_id, COALESCE(team_id, 0)::bigint, response_content, post_response, request_content \
             FROM {table} WHERE id = ?"
        ));
        let sql_by_log_id = state.db.format_query(&format!(
            "SELECT user_id, COALESCE(team_id, 0)::bigint, response_content, post_response, request_content \
             FROM {table} WHERE log_id = ?"
        ));
        async move {
            if let Ok(num_id) = source_id.parse::<i64>() {
                sqlx::query_as::<_, LogRow>(&sql_by_id)
                    .bind(num_id)
                    .fetch_optional(&state.db.pool)
                    .await
            } else {
                sqlx::query_as::<_, LogRow>(&sql_by_log_id)
                    .bind(source_id)
                    .fetch_optional(&state.db.pool)
                    .await
            }
        }
    };

    let row = match fetch_from_table("logs").await? {
        Some(r) => Some(r),
        None => fetch_from_table("logs_archive").await.ok().flatten(),
    };

    let Some((row_uid, row_tid, resp, post_resp, req)) = row else {
        return Ok(false);
    };

    if !is_unscoped_admin {
        if let Some((view_team_id, _)) = claims.team_view_scope() {
            if row_uid != claims.sub || row_tid != view_team_id {
                return Ok(false);
            }
        } else if row_uid != claims.sub {
            let team_ok = if row_tid > 0 {
                let view = crate::api::user_teams::log_view(state, &claims.sub).await?;
                view.see_all && view.team_id == row_tid
            } else {
                false
            };
            if !team_ok && !crate::api::logs::is_referral_subordinate(&state.db, &claims.sub, &row_uid).await? {
                return Ok(false);
            }
        }
    }

    Ok(fields_contain_canonical_url(
        &[resp.as_deref(), post_resp.as_deref(), req.as_deref()],
        canonical_url,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_and_verify_happy_path_and_tamper_checks() {
        let signer = MediaDownloadSigner::new("test-jwt-secret-1234567890", None, DownloadSignMode::Enforce);
        let now = 1_800_000_000i64;
        let url = validate_download_url("https://cdn.example.com/a/b.png?sig=1&foo=2").unwrap();
        let signed = signer.sign_url_with_exp("user-1", &url, now + 1800);

        // 合法验签通过
        assert!(signer
            .verify_signature_at("user-1", &url, Some(signed.exp), Some(&signed.sig), now)
            .is_ok());

        // 篡改 URL 任意字符或追加参数 → 拒绝
        let tampered_char = "https://cdn.example.com/a/c.png?sig=1&foo=2";
        assert_eq!(
            signer.verify_signature_at("user-1", tampered_char, Some(signed.exp), Some(&signed.sig), now),
            Err("sig_mismatch")
        );
        let tampered_query = "https://cdn.example.com/a/b.png?sig=1&foo=2&x=1";
        assert_eq!(
            signer.verify_signature_at("user-1", tampered_query, Some(signed.exp), Some(&signed.sig), now),
            Err("sig_mismatch")
        );

        // 跨用户复用 → 拒绝
        assert_eq!(
            signer.verify_signature_at("user-2", &url, Some(signed.exp), Some(&signed.sig), now),
            Err("sig_mismatch")
        );

        // 缺失 exp / sig → 拒绝
        assert_eq!(
            signer.verify_signature_at("user-1", &url, None, Some(&signed.sig), now),
            Err("missing_exp")
        );
        assert_eq!(
            signer.verify_signature_at("user-1", &url, Some(signed.exp), None, now),
            Err("missing_sig")
        );

        // 过期 → 拒绝
        assert_eq!(
            signer.verify_signature_at("user-1", &url, Some(now - 1), Some(&signed.sig), now),
            Err("expired")
        );

        // 超长有效期伪造 (> now + 3600) → 拒绝
        let long_exp = now + 7200;
        let forged_long = signer.sign_url_with_exp("user-1", &url, long_exp);
        assert_eq!(
            signer.verify_signature_at("user-1", &url, Some(forged_long.exp), Some(&forged_long.sig), now),
            Err("exp_too_far")
        );
    }

    #[test]
    fn url_encoding_canonicalization_consistency() {
        let signer = MediaDownloadSigner::new("test-jwt-secret-1234567890", None, DownloadSignMode::Enforce);
        let now = 1_800_000_000i64;
        let plain = "https://cdn.example.com/path/img.png?a=1&b=2";
        let encoded = "https%3A%2F%2Fcdn.example.com%2Fpath%2Fimg.png%3Fa%3D1%26b%3D2";

        let c1 = validate_download_url(plain).unwrap();
        let c2 = validate_download_url(encoded).unwrap();
        assert_eq!(c1, c2);

        let signed = signer.sign_url_with_exp("user-1", &c1, now + 600);
        assert!(signer
            .verify_signature_at("user-1", &c2, Some(signed.exp), Some(&signed.sig), now)
            .is_ok());
    }

    #[test]
    fn key_derivation_domain_isolation_and_custom_override() {
        let k_default = derive_signing_key("jwt-secret-aaa", None);
        let k_custom = derive_signing_key("jwt-secret-aaa", Some("custom-download-secret"));
        assert_ne!(k_default, k_custom);
        assert_ne!(k_default.as_slice(), b"jwt-secret-aaa");

        // 空白 custom 回退 jwt_secret 派生
        let k_blank = derive_signing_key("jwt-secret-aaa", Some("   "));
        assert_eq!(k_default, k_blank);
    }

    #[test]
    fn issued_cache_and_json_url_extraction_blocks_unissued_probes() {
        let signer = MediaDownloadSigner::new("test-jwt-secret-1234567890", None, DownloadSignMode::Enforce);
        let body = r#"{"data":[{"url":"https:\/\/upstream.cdn.example\/out\/1.png?k=1\u0026sig=abc"}]}"#;
        signer.record_urls_from_text("u-1", body);

        let expected = "https://upstream.cdn.example/out/1.png?k=1&sig=abc";
        assert!(signer.is_in_issued_cache("u-1", expected));
        // 其他用户不命中
        assert!(!signer.is_in_issued_cache("u-2", expected));
        // 未下发的任意公网探针 URL 绝不命中
        assert!(!signer.is_in_issued_cache("u-1", "http://203.0.113.10/oob-probe"));
        assert!(!signer.is_in_issued_cache("u-1", "https://httpbin.org/get"));
        // 前缀欺骗不命中
        assert!(!fields_contain_canonical_url(
            &[Some(body)],
            "https://upstream.cdn.example/out/1.png?k=1"
        ));
        assert!(fields_contain_canonical_url(&[Some(body)], expected));
    }

    #[test]
    fn mode_parsing_defaults_to_enforce() {
        assert_eq!(DownloadSignMode::parse(None), DownloadSignMode::Enforce);
        assert_eq!(DownloadSignMode::parse(Some("")), DownloadSignMode::Enforce);
        assert_eq!(DownloadSignMode::parse(Some("enforce")), DownloadSignMode::Enforce);
        assert_eq!(DownloadSignMode::parse(Some("WARN")), DownloadSignMode::Warn);
        assert_eq!(DownloadSignMode::parse(Some("off")), DownloadSignMode::Off);
    }
}
