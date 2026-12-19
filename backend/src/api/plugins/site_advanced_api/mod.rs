/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 站点高级API接口插件 (`site_advanced_api`)：
//! - 管理后台 -> 站点插件 -> 用户增强插件 (`category = 'user'`)，支持开关与开放用户等级；
//! - 用户端 -> 设置弹窗左侧菜单「通知」下方 -> 「高级接口」；
//! - 站点安全开启两步验证 (`login_settings.enable_totp = true`) 时，强制要求用户先绑定并启用 2FA (`totp_enabled == 1`)；
//! - 用户可创建多把「账户权限密钥」（SHA-256 哈希落库，仅创建时展示一次明文）；
//! - 外部开发者凭账户权限密钥调用 `/api/open/v1/...`，可获取首尾带星号脱敏的 API 密钥列表（不可反查原始密钥），并完成创建、额度/有效期配置、启停状态、用量重置、销毁等全套密钥管理操作。

use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{ApiToken, CreateTokenRequest, UpdateTokenRequest};
use crate::time_system::DbTs;
use crate::AppState;
use axum::{
    extract::{ConnectInfo, DefaultBodyLimit, Extension, Path, Query, Request, State},
    http::{header, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, patch, post, put},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::sync::Arc;

pub const PLUGIN_NAME: &str = "site_advanced_api";
const ACCOUNT_KEY_ALPHABET: &[u8; 62] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const ACCOUNT_KEY_MIN_LEN: usize = 44;
const ACCOUNT_KEY_MAX_LEN: usize = 64;
pub(crate) const DEFAULT_MAX_ACCOUNT_KEYS_PER_USER: i64 = 3;
pub(crate) const MIN_ACCOUNT_KEYS_PER_USER: i64 = 1;
pub(crate) const MAX_ACCOUNT_KEYS_CONFIG_LIMIT: i64 = 100;
const DEFAULT_MAX_ACCOUNT_KEYS_CONFIG_KEY: &str = "default_max_account_keys";
const LEVEL_MAX_ACCOUNT_KEYS_CONFIG_PREFIX: &str = "max_account_keys_";
const CONCURRENCY_LIMIT_CONFIG_KEY: &str = "concurrency_limit";
const MAX_CONCURRENCY_TIERS: usize = 32;
const SITE_ADVANCED_API_BODY_LIMIT_BYTES: usize = 128 * 1024;
const OPEN_API_IP_RPM: u32 = 120;
const OPEN_API_USER_RPM: u32 = 120;
const OPEN_API_MODELS_USER_RPM: u32 = 60;
const OPEN_API_TOKENS_LIST_LIMIT: i64 = 1000;
const ACCOUNT_KEY_TOUCH_COOLDOWN_SECS: u64 = 60;
const ACCOUNT_KEY_TOUCH_MAX_ENTRIES: usize = 8_192;
const SECURITY_CONFIG_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(300);
const OPEN_API_GATE_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);
const OPEN_MODELS_CATALOG_CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(10);
const OPEN_API_INFLIGHT_TTL: std::time::Duration = std::time::Duration::from_secs(120);

static SECURITY_CONFIG_CACHE: std::sync::LazyLock<
    std::sync::RwLock<Option<(std::time::Instant, Arc<SiteAdvancedApiSecurityConfig>)>>,
> = std::sync::LazyLock::new(|| std::sync::RwLock::new(None));

static OPEN_API_GATE_CACHE: std::sync::LazyLock<
    std::sync::RwLock<Option<(std::time::Instant, OpenApiGateSnapshot)>>,
> = std::sync::LazyLock::new(|| std::sync::RwLock::new(None));

static OPEN_MODELS_CATALOG_CACHE: std::sync::LazyLock<
    std::sync::RwLock<Option<(std::time::Instant, Arc<OpenModelsCatalogSnapshot>)>>,
> = std::sync::LazyLock::new(|| std::sync::RwLock::new(None));

/// 模型/计费规则变更后立即失效公开模型目录短缓存，避免下游同步在 10 秒窗口内读到旧基础定价
pub(crate) fn invalidate_open_models_catalog_cache() {
    if let Ok(mut guard) = OPEN_MODELS_CATALOG_CACHE.write() {
        *guard = None;
    }
}

static ACCOUNT_KEY_TOUCH_COOLDOWN: std::sync::LazyLock<
    dashmap::DashMap<i64, std::time::Instant>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

static OPEN_API_INFLIGHT_MAP: std::sync::LazyLock<
    dashmap::DashMap<String, Vec<(u64, std::time::Instant)>>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

static NEXT_OPEN_API_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[derive(Debug, Clone)]
struct OpenApiGateSnapshot {
    plugin_enabled: bool,
    allowed_levels: String,
    site_totp_enabled: bool,
    mp_enabled: bool,
}

struct OpenModelsCatalogSnapshot {
    models: Vec<OpenModelRow>,
    billing_rules: std::collections::HashMap<i64, crate::models::BillingRule>,
    forward_rules: std::collections::HashMap<i64, (String, String)>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SiteAdvancedApiSecurityConfig {
    /// 账户余额阶梯并发限制（与「基础设置 → 模型调用 → 低余额限制未完成任务」共享同一阶梯结构与匹配语义）
    #[serde(default)]
    pub concurrency_limit: crate::models::InflightCategoryLimit,
}

impl SiteAdvancedApiSecurityConfig {
    pub fn prepared(mut self) -> Self {
        self.concurrency_limit = self.concurrency_limit.prepared();
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct UserAccountApiKey {
    pub id: i64,
    pub user_id: String,
    pub name: String,
    #[allow(dead_code)]
    #[serde(skip_serializing)]
    pub key_hash: String,
    pub key_prefix: String,
    pub key_masked: String,
    pub allowed_ips: String,
    pub is_active: i64,
    pub expires_at: Option<DbTs>,
    pub last_used_at: Option<DbTs>,
    pub last_used_ip: String,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

#[derive(Debug, Clone)]
pub struct AccountApiContext {
    pub user_id: String,
    #[allow(dead_code)]
    pub key_id: i64,
}

#[derive(Debug, Serialize)]
pub struct AdvancedApiStatusResponse {
    pub plugin_enabled: bool,
    pub level_allowed: bool,
    pub site_totp_enabled: bool,
    pub user_totp_enabled: i64,
    pub two_fa_satisfied: bool,
    pub max_keys: i64,
    pub keys: Vec<UserAccountApiKey>,
}

#[derive(Debug, Deserialize)]
pub struct CreateAccountKeyRequest {
    pub name: Option<String>,
    pub allowed_ips: Option<String>,
    pub expires_at: Option<String>,
    pub expire_days: Option<i64>,
    #[serde(default)]
    pub totp_code: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateAccountKeyRequest {
    pub name: Option<String>,
    pub allowed_ips: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub expires_at: Option<Option<String>>,
    pub expire_days: Option<i64>,
    pub is_active: Option<i64>,
    #[serde(default)]
    pub totp_code: Option<String>,
}

const fn default_include_playground_2026() -> i64 {
    1
}

#[derive(Debug, Deserialize)]
pub struct OpenListTokensQuery {
    /// 默认 1（与控制台密钥管理页数据同步，包含系统专用密钥）；传 0 时排除 only_playground_2026 = 1 密钥
    #[serde(default = "default_include_playground_2026")]
    pub include_playground_2026: i64,
    pub keyword: Option<String>,
    pub kid: Option<String>,
    pub is_active: Option<i64>,
    /// 可选按密钥类型筛选：`standard` | `model_source` | `system`
    pub token_type: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OpenCreateTokenRequest {
    pub name: Option<String>,
    /// 密钥类型：`standard`（默认，常规 API 密钥）| `model_source`（TKEAPI 模型源插件专用密钥）
    #[serde(default)]
    pub token_type: Option<String>,
    pub quota_limit: Option<f64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    pub usage_limit: Option<i64>,
    pub rps_limit: Option<i64>,
    pub rpm_limit: Option<i64>,
    pub allowed_models: Option<Vec<String>>,
    pub allowed_ips: Option<String>,
    pub expires_at: Option<String>,
    pub expire_days: Option<i64>,
    pub high_availability: Option<i64>,
    pub is_active: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct OpenUpdateTokenRequest {
    pub name: Option<String>,
    /// 缺省=保持不变；传 `null` 或 `< 0`（如 `-1`）= 取消限制；传 `>= 0` = 更新上限
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub quota_limit: Option<Option<f64>>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub daily_quota_limit: Option<Option<f64>>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub weekly_quota_limit: Option<Option<f64>>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub monthly_quota_limit: Option<Option<f64>>,
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub usage_limit: Option<Option<i64>>,
    /// 缺省=保持不变；传 `null` 或 `<= 0` = 取消速率限制
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub rps_limit: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub rpm_limit: Option<Option<i64>>,
    pub allowed_models: Option<Vec<String>>,
    pub allowed_ips: Option<String>,
    #[serde(default, deserialize_with = "deserialize_optional_nullable")]
    pub expires_at: Option<Option<String>>,
    pub expire_days: Option<i64>,
    pub high_availability: Option<i64>,
    pub is_active: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct OpenTokenStatusRequest {
    pub is_active: Option<i64>,
    pub enabled: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub struct OpenResetUsageRequest {
    pub target: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct OpenResetTokenKeyRequest {
    pub kid: Option<String>,
}

fn deserialize_optional_nullable<'de, T, D>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[inline]
fn resolve_nullable_quota_update(val: Option<Option<f64>>) -> Option<f64> {
    val.map(|inner| inner.unwrap_or(-1.0))
}

#[inline]
fn resolve_nullable_usage_update(val: Option<Option<i64>>) -> Option<i64> {
    val.map(|inner| inner.unwrap_or(-1))
}

#[inline]
fn resolve_nullable_rate_update(val: Option<Option<i64>>) -> Option<i64> {
    val.map(|inner| inner.unwrap_or(0))
}

fn sha256_hex(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    hex::encode(hasher.finalize())
}

fn mask_account_key(raw: &str) -> (String, String) {
    let chars: Vec<char> = raw.chars().collect();
    if chars.len() <= 16 {
        return (raw.to_string(), "********".to_string());
    }
    let prefix_len = if raw.starts_with("tb_acct_") { 12 } else { 8 };
    let prefix: String = chars[..prefix_len].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    let masked = format!("{prefix}****{suffix}");
    (prefix, masked)
}

/// 生成无固定特征前缀、且长度随机的高熵账户权限密钥（44~64 位 Base62，约 262~381 bit 熵），
/// 避免固定前缀或固定长度特征被网络流量/正则扫描截获；历史 `tb_acct_` 密钥仍按 SHA-256 哈希鉴权 100% 兼容。
fn generate_account_api_key() -> String {
    use rand::Rng;
    let mut rng = rand::thread_rng();
    let len = rng.gen_range(ACCOUNT_KEY_MIN_LEN..=ACCOUNT_KEY_MAX_LEN);
    (0..len)
        .map(|_| ACCOUNT_KEY_ALPHABET[rng.gen_range(0..ACCOUNT_KEY_ALPHABET.len())] as char)
        .collect()
}

fn normalize_account_key_name(raw: Option<&str>) -> AppResult<String> {
    let trimmed = raw.unwrap_or("").trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("密钥名称不能为空".to_string()));
    }
    if trimmed.chars().count() > 48 {
        return Err(AppError::BadRequest(
            "密钥名称长度不能超过 48 个字符".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_allowed_ips(raw: &str) -> AppResult<String> {
    crate::api::tokens::validate_and_normalize_allowed_ips(raw)
}

fn is_ip_allowed_for_account_key(allowed_ips: &str, client_ip: &str) -> bool {
    crate::api::tokens::is_client_ip_allowed(allowed_ips, client_ip)
}

pub(crate) async fn load_site_time_format_ctx(
    db: &crate::db::Database,
) -> (chrono_tz::Tz, bool) {
    let tz = crate::api::date_helper::resolve_site_operation_timezone(db).await;
    let show_tz = crate::relay::relay_settings::get_cached_show_timezone(db).await;
    (tz, show_tz)
}

fn format_utc_offset_label(offset_secs: i32) -> String {
    if offset_secs == 0 {
        return "UTC+0".to_string();
    }
    let sign = if offset_secs > 0 { '+' } else { '-' };
    let abs = offset_secs.unsigned_abs();
    let hours = abs / 3600;
    let rem = abs % 3600;
    let mins = rem / 60;
    let secs = rem % 60;
    if rem == 0 {
        format!("UTC{sign}{hours}")
    } else if secs == 0 {
        format!("UTC{sign}{hours}:{mins:02}")
    } else {
        format!("UTC{sign}{hours}:{mins:02}:{secs:02}")
    }
}

fn format_utc_in_site_tz(
    dt: chrono::DateTime<chrono::Utc>,
    tz: chrono_tz::Tz,
    show_tz: bool,
) -> String {
    use chrono::Offset;
    let local = dt.with_timezone(&tz);
    let body = local.format("%Y-%m-%d %H:%M:%S");
    if show_tz {
        let label = format_utc_offset_label(local.offset().fix().local_minus_utc());
        format!("{body} ({label})")
    } else {
        body.to_string()
    }
}

pub(crate) fn format_raw_ts_for_site(raw: &str, tz: chrono_tz::Tz, show_tz: bool) -> String {
    match crate::time_system::parse_flexible_ts(raw) {
        Some(dt) => format_utc_in_site_tz(dt, tz, show_tz),
        None => raw.to_string(),
    }
}

pub(crate) fn format_token_times_for_site(token: &mut ApiToken, tz: chrono_tz::Tz, show_tz: bool) {
    token.created_at = DbTs::new(format_raw_ts_for_site(token.created_at.as_str(), tz, show_tz));
    token.updated_at = DbTs::new(format_raw_ts_for_site(token.updated_at.as_str(), tz, show_tz));
    if let Some(ref exp) = token.expires_at {
        token.expires_at = Some(DbTs::new(format_raw_ts_for_site(
            exp.as_str(),
            tz,
            show_tz,
        )));
    }
    if let Some(ref used) = token.last_used_at {
        token.last_used_at = Some(DbTs::new(format_raw_ts_for_site(
            used.as_str(),
            tz,
            show_tz,
        )));
    }
}

fn format_price_history_item_for_site(
    item: &mut serde_json::Value,
    tz: chrono_tz::Tz,
    show_tz: bool,
) {
    if let Some(obj) = item.as_object_mut() {
        // 开放接口不暴露数据库自增主键 id 与 models.id（统一以 mid 标识模型）
        obj.remove("id");
        obj.remove("model_id");
    }
    if let Some(created_raw) = item.get("created_at").and_then(serde_json::Value::as_str) {
        let formatted = format_raw_ts_for_site(created_raw, tz, show_tz);
        item["created_at"] = serde_json::Value::String(formatted);
    }
}

fn parse_paren_utc_offset(suffix: &str) -> Option<chrono::FixedOffset> {
    let inner = suffix.trim().strip_prefix('(')?.strip_suffix(')')?.trim();
    let rest = inner
        .strip_prefix("UTC")
        .or_else(|| inner.strip_prefix("utc"))
        .or_else(|| inner.strip_prefix("GMT"))
        .or_else(|| inner.strip_prefix("gmt"))?
        .trim();
    if rest.is_empty() || rest == "+0" || rest == "-0" || rest == "+00:00" || rest == "+00" {
        return chrono::FixedOffset::east_opt(0);
    }
    let (sign, digits) = if let Some(d) = rest.strip_prefix('+') {
        (1_i32, d)
    } else if let Some(d) = rest.strip_prefix('-') {
        (-1_i32, d)
    } else {
        return None;
    };
    let mut parts = digits.split(':');
    let hours: i32 = parts.next()?.parse().ok()?;
    let mins: i32 = match parts.next() {
        Some(m) => m.parse().ok()?,
        None => 0,
    };
    let secs: i32 = match parts.next() {
        Some(s) => s.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() || hours > 23 || mins > 59 || secs > 59 {
        return None;
    }
    chrono::FixedOffset::east_opt(sign * (hours * 3600 + mins * 60 + secs))
}

fn parse_site_expires_at_input(
    raw: Option<&str>,
    site_tz: chrono_tz::Tz,
) -> Result<Option<DbTs>, String> {
    use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};

    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if trimmed.eq_ignore_ascii_case("permanent") || trimmed.eq_ignore_ascii_case("never") {
        return Ok(None);
    }

    if trimmed.ends_with(')') {
        if let Some(open_idx) = trimmed.rfind('(') {
            if let Some(fixed_offset) = parse_paren_utc_offset(&trimmed[open_idx..]) {
                let body = trimmed[..open_idx].trim();
                let ndt_opt = [
                    "%Y-%m-%d %H:%M:%S%.f",
                    "%Y-%m-%d %H:%M:%S",
                    "%Y-%m-%d %H:%M",
                    "%Y-%m-%dT%H:%M:%S%.f",
                    "%Y-%m-%dT%H:%M:%S",
                    "%Y-%m-%dT%H:%M",
                ]
                .iter()
                .find_map(|fmt| NaiveDateTime::parse_from_str(body, fmt).ok())
                .or_else(|| {
                    NaiveDate::parse_from_str(body, "%Y-%m-%d")
                        .ok()
                        .and_then(|d| d.and_hms_opt(23, 59, 59))
                });
                if let Some(ndt) = ndt_opt {
                    if let Some(dt) = fixed_offset.from_local_datetime(&ndt).single() {
                        return Ok(Some(DbTs::from_utc(dt.with_timezone(&Utc))));
                    }
                }
            }
        }
    }

    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(Some(DbTs::from_utc(dt.with_timezone(&Utc))));
    }
    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f%:z",
        "%Y-%m-%d %H:%M:%S%:z",
        "%Y-%m-%d %H:%M:%S%.f%z",
        "%Y-%m-%d %H:%M:%S%z",
        "%Y-%m-%dT%H:%M:%S%.f%z",
        "%Y-%m-%dT%H:%M:%S%z",
    ] {
        if let Ok(dt) = DateTime::parse_from_str(trimmed, fmt) {
            return Ok(Some(DbTs::from_utc(dt.with_timezone(&Utc))));
        }
    }

    if trimmed.len() == 10 {
        if let Ok(day) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
            if let Some(ndt) = day.and_hms_opt(23, 59, 59) {
                let utc_dt = site_tz
                    .from_local_datetime(&ndt)
                    .latest()
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or_else(|| ndt.and_utc());
                return Ok(Some(DbTs::from_utc(utc_dt)));
            }
        }
    }

    for fmt in [
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
    ] {
        if let Ok(ndt) = NaiveDateTime::parse_from_str(trimmed, fmt) {
            let utc_dt = site_tz
                .from_local_datetime(&ndt)
                .latest()
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(|| ndt.and_utc());
            return Ok(Some(DbTs::from_utc(utc_dt)));
        }
    }

    Err("无效的令牌失效时间".to_string())
}

fn resolve_expires_at_input(
    expires_at: Option<&str>,
    expire_days: Option<i64>,
    site_tz: chrono_tz::Tz,
) -> AppResult<Option<DbTs>> {
    if expire_days.is_some() && expires_at.is_some_and(|s| !s.trim().is_empty()) {
        return Err(AppError::BadRequest(
            "expires_at 与 expire_days 不可同时传入".to_string(),
        ));
    }
    if let Some(days) = expire_days {
        if days <= 0 || days > 36500 {
            return Err(AppError::BadRequest(
                "有效期天数必须在 1 至 36500 天之间".to_string(),
            ));
        }
        let dt = chrono::Utc::now() + chrono::Duration::days(days);
        return Ok(Some(DbTs::from_utc(dt)));
    }
    parse_site_expires_at_input(expires_at, site_tz).map_err(AppError::BadRequest)
}

fn resolve_token_expires_string_for_core(
    expires_at: Option<Option<String>>,
    expire_days: Option<i64>,
    site_tz: chrono_tz::Tz,
) -> AppResult<Option<Option<String>>> {
    if expire_days.is_some() {
        let raw = expires_at.as_ref().and_then(|v| v.as_deref());
        let ts = resolve_expires_at_input(raw, expire_days, site_tz)?;
        return Ok(Some(ts.map(DbTs::into_string)));
    }
    match expires_at {
        None => Ok(None),
        Some(inner) => {
            let ts = resolve_expires_at_input(inner.as_deref(), None, site_tz)?;
            Ok(Some(ts.map(DbTs::into_string)))
        }
    }
}

fn is_user_level_permitted(
    allowed_levels: &str,
    role: &str,
    user_group: &str,
    level_id: Option<i64>,
) -> bool {
    if role == "admin" {
        return true;
    }
    let raw = allowed_levels.trim();
    if raw.eq_ignore_ascii_case("all") {
        return true;
    }
    if raw.is_empty() || raw.eq_ignore_ascii_case("none") || raw.eq_ignore_ascii_case("admin") {
        return false;
    }
    let level_str = level_id.map(|id| id.to_string()).unwrap_or_default();
    raw.split(',').any(|item| {
        let item = item.trim();
        !item.is_empty()
            && ((!user_group.is_empty() && item == user_group)
                || (!level_str.is_empty() && item == level_str))
    })
}

pub(crate) fn clamp_account_key_limit(val: i64) -> i64 {
    val.clamp(MIN_ACCOUNT_KEYS_PER_USER, MAX_ACCOUNT_KEYS_CONFIG_LIMIT)
}

/// 解析当前用户生效的账户权限密钥数量上限：
/// 优先匹配 `max_account_keys_{level_id}`，其次匹配历史键 `max_account_keys_{user_group}`，
/// 均未单独配置时回落至 `default_max_account_keys`（缺省为 3）。
pub(crate) fn resolve_account_key_limit(
    configs: &std::collections::HashMap<String, String>,
    user_group: &str,
    level_id: Option<i64>,
) -> i64 {
    let parse_positive = |key: &str| -> Option<i64> {
        configs
            .get(key)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|v| *v >= MIN_ACCOUNT_KEYS_PER_USER)
            .map(clamp_account_key_limit)
    };

    let default_limit =
        parse_positive(DEFAULT_MAX_ACCOUNT_KEYS_CONFIG_KEY).unwrap_or(DEFAULT_MAX_ACCOUNT_KEYS_PER_USER);

    if let Some(id) = level_id {
        if let Some(limit) = parse_positive(&format!("{LEVEL_MAX_ACCOUNT_KEYS_CONFIG_PREFIX}{id}"))
        {
            return limit;
        }
    }
    if !user_group.is_empty() {
        if let Some(limit) =
            parse_positive(&format!("{LEVEL_MAX_ACCOUNT_KEYS_CONFIG_PREFIX}{user_group}"))
        {
            return limit;
        }
    }
    default_limit
}

pub(crate) fn invalidate_gate_cache() {
    if let Ok(mut guard) = OPEN_API_GATE_CACHE.write() {
        *guard = None;
    }
}

struct UserAccessState {
    plugin_enabled: bool,
    level_allowed: bool,
    site_totp_enabled: bool,
    user_totp_enabled: i64,
    two_fa_satisfied: bool,
    user_group: String,
    level_id: Option<i64>,
    available_funds: f64,
    cash_in_arrears: bool,
}

async fn load_open_api_gate_snapshot(
    state: &AppState,
    use_cache: bool,
) -> AppResult<OpenApiGateSnapshot> {
    if use_cache {
        if let Ok(guard) = OPEN_API_GATE_CACHE.read() {
            if let Some((at, ref snap)) = *guard {
                if at.elapsed() < OPEN_API_GATE_CACHE_TTL {
                    return Ok(snap.clone());
                }
            }
        }
    }

    let rows: Vec<(String, i64, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT name, is_enabled, COALESCE(allowed_levels, 'all') FROM plugins WHERE name IN (?, 'model_marketplace')",
    ))
    .bind(PLUGIN_NAME)
    .fetch_all(&state.db.pool)
    .await?;

    let mut plugin_enabled = false;
    let mut allowed_levels = "none".to_string();
    let mut mp_enabled = false;
    for (name, enabled, levels) in rows {
        if name == PLUGIN_NAME {
            plugin_enabled = enabled == 1;
            allowed_levels = levels;
        } else if name == "model_marketplace" {
            mp_enabled = enabled == 1;
        }
    }

    let login_settings: crate::models::LoginSettings = crate::api::settings::get_setting(
        state,
        "login_settings",
        crate::api::settings::default_login_settings(),
    )
    .await
    .unwrap_or_else(|_| crate::api::settings::default_login_settings());

    let snap = OpenApiGateSnapshot {
        plugin_enabled,
        allowed_levels,
        site_totp_enabled: login_settings.enable_totp,
        mp_enabled,
    };
    if let Ok(mut guard) = OPEN_API_GATE_CACHE.write() {
        *guard = Some((std::time::Instant::now(), snap.clone()));
    }
    Ok(snap)
}

async fn load_security_config(state: &AppState) -> Arc<SiteAdvancedApiSecurityConfig> {
    if let Ok(guard) = SECURITY_CONFIG_CACHE.read() {
        if let Some((at, ref cfg)) = *guard {
            if at.elapsed() < SECURITY_CONFIG_CACHE_TTL {
                return Arc::clone(cfg);
            }
        }
    }

    let concurrency_limit = super::load_plugin_configs_pub(state, PLUGIN_NAME)
        .await
        .ok()
        .and_then(|map| map.get(CONCURRENCY_LIMIT_CONFIG_KEY).cloned())
        .and_then(|raw| serde_json::from_str::<crate::models::InflightCategoryLimit>(&raw).ok())
        .unwrap_or_default();

    let cfg = Arc::new(
        SiteAdvancedApiSecurityConfig { concurrency_limit }.prepared(),
    );
    if let Ok(mut guard) = SECURITY_CONFIG_CACHE.write() {
        *guard = Some((std::time::Instant::now(), Arc::clone(&cfg)));
    }
    cfg
}

fn put_security_config_cache(cfg: Arc<SiteAdvancedApiSecurityConfig>) {
    if let Ok(mut guard) = SECURITY_CONFIG_CACHE.write() {
        *guard = Some((std::time::Instant::now(), cfg));
    }
}

/// 计算高级接口最终生效的并发路数上限：
/// - 现金穿仓欠费账户（`cash_in_arrears = balance + credit_limit < 0`）：无论赠送金或开关状态，强制收敛至最多 1 路串行；
/// - 开关关闭时：正常账户不限流，仅对 `available < 0.0` 或现金穿仓账户收敛至最多 1 路串行；
/// - 开关开启时：与「模型调用 → 低余额限制未完成任务」完全一致，`available <= 0.0` 最多 1 路串行，其余按阶梯匹配（`0 = 不限制`）。
fn resolve_open_api_max_inflight(
    limit: &crate::models::InflightCategoryLimit,
    available: f64,
    cash_in_arrears: bool,
) -> Option<i64> {
    if cash_in_arrears {
        return Some(1);
    }
    if !limit.enabled {
        return (available < 0.0).then_some(1);
    }
    crate::relay::relay_settings::resolve_effective_max_inflight(
        limit.max_inflight(available),
        available,
        crate::models::InflightCat::Other,
    )
}

/// 原子抢占账户密钥 `last_used_at`/`last_used_ip` 刷新冷却槽位（单密钥每 60 秒最多触发 1 次写库），
/// 阻断多 IP 轮换或高并发突发导致的 PostgreSQL 行锁争抢与连接池写放大
fn try_claim_account_key_touch_in_map(
    map: &dashmap::DashMap<i64, std::time::Instant>,
    key_id: i64,
    now: std::time::Instant,
    cooldown: std::time::Duration,
) -> bool {
    if map.len() > ACCOUNT_KEY_TOUCH_MAX_ENTRIES {
        map.retain(|_, last| now.duration_since(*last) < cooldown);
    }
    match map.entry(key_id) {
        dashmap::mapref::entry::Entry::Occupied(mut occ) => {
            if now.duration_since(*occ.get()) < cooldown {
                return false;
            }
            occ.insert(now);
            true
        }
        dashmap::mapref::entry::Entry::Vacant(vac) => {
            vac.insert(now);
            true
        }
    }
}

struct OpenApiInflightGuard<'a> {
    map: &'a dashmap::DashMap<String, Vec<(u64, std::time::Instant)>>,
    user_id: String,
    seq: u64,
}

impl Drop for OpenApiInflightGuard<'_> {
    fn drop(&mut self) {
        if let dashmap::mapref::entry::Entry::Occupied(mut occ) =
            self.map.entry(self.user_id.clone())
        {
            let now = std::time::Instant::now();
            occ.get_mut().retain(|(id, t)| {
                *id != self.seq && now.duration_since(*t) < OPEN_API_INFLIGHT_TTL
            });
            if occ.get().is_empty() {
                occ.remove();
            }
        }
    }
}

fn try_acquire_inflight_in_map<'a>(
    map: &'a dashmap::DashMap<String, Vec<(u64, std::time::Instant)>>,
    user_id: &str,
    max_inflight: i64,
) -> Option<OpenApiInflightGuard<'a>> {
    if max_inflight <= 0 {
        return None;
    }
    let now = std::time::Instant::now();
    let seq = NEXT_OPEN_API_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut entry = map.entry(user_id.to_string()).or_default();
    entry.retain(|(_, t)| now.duration_since(*t) < OPEN_API_INFLIGHT_TTL);
    if (entry.len() as i64) >= max_inflight {
        if entry.is_empty() {
            drop(entry);
            map.remove_if(user_id, |_, v| v.is_empty());
        }
        return None;
    }
    entry.push((seq, now));
    drop(entry);
    Some(OpenApiInflightGuard {
        map,
        user_id: user_id.to_string(),
        seq,
    })
}

async fn check_user_plugin_and_2fa(
    state: &Arc<AppState>,
    user_id: &str,
    require_plugin_enabled: bool,
    require_2fa_bound: bool,
    use_gate_cache: bool,
) -> AppResult<UserAccessState> {
    if !crate::api::plugins::manager::is_plugin_compiled(PLUGIN_NAME) {
        return Err(AppError::Forbidden(
            "站点高级API接口插件未编译启用".to_string(),
        ));
    }

    let gate = load_open_api_gate_snapshot(state, use_gate_cache).await?;

    if require_plugin_enabled && !gate.plugin_enabled {
        return Err(AppError::Forbidden(
            "站点高级API接口插件未启用".to_string(),
        ));
    }

    let user_row: Option<(String, String, Option<i64>, i64, i64, f64, f64, f64)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT u.role, COALESCE(u.user_group, ''), ul.id, COALESCE(u.is_active, 1), COALESCE(u.totp_enabled, 0), \
                    COALESCE(u.balance, 0.0), COALESCE(u.gift_balance, 0.0), COALESCE(u.credit_limit, 0.0) \
             FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
             WHERE u.id = ?",
        ),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((
        role,
        user_group,
        level_id,
        user_active,
        user_totp_enabled,
        balance,
        gift_balance,
        credit_limit,
    )) = user_row
    else {
        return Err(AppError::Unauthorized);
    };

    if user_active == 0 {
        return Err(AppError::Forbidden("Account disabled".to_string()));
    }

    let level_allowed = is_user_level_permitted(&gate.allowed_levels, &role, &user_group, level_id);
    if require_plugin_enabled && !level_allowed {
        return Err(AppError::Forbidden(
            "当前用户等级未开放站点高级API接口权限".to_string(),
        ));
    }

    let site_totp_enabled = gate.site_totp_enabled;
    let two_fa_satisfied = !site_totp_enabled || user_totp_enabled == 1;

    if require_2fa_bound && !two_fa_satisfied {
        let msg = if user_totp_enabled == 2 {
            "REQUIRE_TOTP_BIND:站点安全已开启两步验证（2FA），您当前已暂停 2FA，请先在「账户与安全」恢复启用后再操作"
        } else {
            "REQUIRE_TOTP_BIND:站点安全已开启两步验证（2FA），请先在「账户与安全」中绑定 2FA 后再操作"
        };
        return Err(AppError::Forbidden(msg.to_string()));
    }

    Ok(UserAccessState {
        plugin_enabled: gate.plugin_enabled,
        level_allowed,
        site_totp_enabled,
        user_totp_enabled,
        two_fa_satisfied,
        user_group,
        level_id,
        available_funds: crate::money::user_available_funds(balance, gift_balance, credit_limit),
        cash_in_arrears: crate::money::is_cash_in_arrears(balance, credit_limit),
    })
}

fn extract_account_api_key_from_request(request: &Request) -> Option<String> {
    if let Some(val) = request
        .headers()
        .get("x-account-api-key")
        .or_else(|| request.headers().get("x-api-key"))
        .and_then(|v| v.to_str().ok())
    {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let auth_header = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())?;
    let key = auth_header
        .strip_prefix("Bearer ")
        .or_else(|| auth_header.strip_prefix("bearer "))
        .or_else(|| auth_header.strip_prefix("Token "))
        .map(str::trim)
        .filter(|k| !k.is_empty())?;
    Some(key.to_string())
}

fn extract_client_ip_from_request(request: &Request) -> String {
    let fallback = SocketAddr::from(([127, 0, 0, 1], 0));
    let addr = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0)
        .unwrap_or(fallback);
    crate::api::auth::extract_client_ip(request.headers(), &addr)
}

// ════════════════════════════════════════════════════════════════════════════
// 控制台用户端接口 (/api/v1/plugins/site-advanced-api/...) — JWT 鉴权
// ════════════════════════════════════════════════════════════════════════════

pub fn user_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/keys", get(list_account_keys).post(create_account_key))
        .route(
            "/keys/{id}",
            put(update_account_key).delete(delete_account_key),
        )
        .layer(DefaultBodyLimit::max(SITE_ADVANCED_API_BODY_LIMIT_BYTES))
}

pub fn admin_router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/admin/security-config",
            get(get_admin_security_config).put(save_admin_security_config),
        )
        .layer(DefaultBodyLimit::max(SITE_ADVANCED_API_BODY_LIMIT_BYTES))
}

async fn get_admin_security_config(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<SiteAdvancedApiSecurityConfig>> {
    super::manager::require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let cfg = load_security_config(&state).await;
    Ok(Json((*cfg).clone()))
}

async fn save_admin_security_config(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<SiteAdvancedApiSecurityConfig>,
) -> AppResult<Json<SiteAdvancedApiSecurityConfig>> {
    super::manager::require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    if payload.concurrency_limit.tiers.len() > MAX_CONCURRENCY_TIERS {
        return Err(AppError::BadRequest(format!(
            "余额并发阶梯最多支持 {MAX_CONCURRENCY_TIERS} 档"
        )));
    }
    let prepared = payload.prepared();
    let raw_json = serde_json::to_string(&prepared.concurrency_limit)
        .map_err(|e| AppError::Internal(format!("序列化高级接口安全配置失败: {e}")))?;
    super::upsert_config(&state, PLUGIN_NAME, CONCURRENCY_LIMIT_CONFIG_KEY, &raw_json)
        .await
        .map_err(AppError::Database)?;
    put_security_config_cache(Arc::new(prepared.clone()));
    Ok(Json(prepared))
}

pub async fn list_account_keys(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<AdvancedApiStatusResponse>> {
    let access = check_user_plugin_and_2fa(&state, &claims.sub, false, false, false).await?;
    let configs = super::load_plugin_configs_pub(&state, PLUGIN_NAME)
        .await
        .unwrap_or_default();
    let max_keys = resolve_account_key_limit(&configs, &access.user_group, access.level_id);

    let keys: Vec<UserAccountApiKey> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM user_account_api_keys WHERE user_id = ? ORDER BY created_at DESC",
    ))
    .bind(&claims.sub)
    .fetch_all(&state.db.pool)
    .await?;

    Ok(Json(AdvancedApiStatusResponse {
        plugin_enabled: access.plugin_enabled,
        level_allowed: access.level_allowed,
        site_totp_enabled: access.site_totp_enabled,
        user_totp_enabled: access.user_totp_enabled,
        two_fa_satisfied: access.two_fa_satisfied,
        max_keys,
        keys,
    }))
}

pub async fn create_account_key(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Json(req): Json<CreateAccountKeyRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let access = check_user_plugin_and_2fa(&state, &claims.sub, true, true, false).await?;
    crate::api::auth::check_totp_action_guard(
        &state,
        &claims.sub,
        "manage_tokens",
        req.totp_code.as_deref(),
    )
    .await?;

    let name = normalize_account_key_name(req.name.as_deref())?;
    let site_tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;
    let expires_at = resolve_expires_at_input(req.expires_at.as_deref(), req.expire_days, site_tz)?;
    let allowed_ips = validate_allowed_ips(req.allowed_ips.as_deref().unwrap_or(""))?;
    let configs = super::load_plugin_configs_pub(&state, PLUGIN_NAME)
        .await
        .unwrap_or_default();
    let max_keys = resolve_account_key_limit(&configs, &access.user_group, access.level_id);
    let plain_key = generate_account_api_key();
    let key_hash = sha256_hex(&plain_key);
    let (key_prefix, key_masked) = mask_account_key(&plain_key);

    // 按用户维度加事务级咨询锁，根除并发创建绕过当前用户等级数量上限的 TOCTOU 竞态
    let mut tx = state.db.pool.begin().await?;
    sqlx::query(&state.db.format_query(
        "SELECT pg_advisory_xact_lock(hashtext('site_advanced_api_create_key'), hashtext(?))",
    ))
    .bind(&claims.sub)
    .execute(&mut *tx)
    .await?;

    let current_count: i64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COUNT(*) FROM user_account_api_keys WHERE user_id = ?"),
    )
    .bind(&claims.sub)
    .fetch_one(&mut *tx)
    .await?;
    if current_count >= max_keys {
        return Err(AppError::BadRequest(format!(
            "最多可创建 {max_keys} 把高级接口账户密钥"
        )));
    }

    let key: UserAccountApiKey = sqlx::query_as(&state.db.format_query(
        r#"INSERT INTO user_account_api_keys (user_id, name, key_hash, key_prefix, key_masked, allowed_ips, is_active, expires_at)
           VALUES (?, ?, ?, ?, ?, ?, 1, ?)
           RETURNING *"#,
    ))
    .bind(&claims.sub)
    .bind(&name)
    .bind(&key_hash)
    .bind(&key_prefix)
    .bind(&key_masked)
    .bind(&allowed_ips)
    .bind(&expires_at)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(Json(serde_json::json!({
        "key": key,
        "plain_key": plain_key,
    })))
}

pub async fn update_account_key(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateAccountKeyRequest>,
) -> AppResult<Json<UserAccountApiKey>> {
    let is_pure_disable = req.is_active == Some(0)
        && req.name.is_none()
        && req.allowed_ips.is_none()
        && req.expires_at.is_none()
        && req.expire_days.is_none();
    let want_enable = req.is_active.is_some_and(|v| v != 0);
    check_user_plugin_and_2fa(
        &state,
        &claims.sub,
        true,
        want_enable || !is_pure_disable,
        false,
    )
    .await?;
    if !is_pure_disable {
        crate::api::auth::check_totp_action_guard(
            &state,
            &claims.sub,
            "manage_tokens",
            req.totp_code.as_deref(),
        )
        .await?;
    }

    let mut existing: UserAccountApiKey = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM user_account_api_keys WHERE id = ? AND user_id = ?",
    ))
    .bind(id)
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("账户高级接口密钥不存在".to_string()))?;

    if let Some(name) = req.name {
        existing.name = normalize_account_key_name(Some(&name))?;
    }
    if let Some(ips) = req.allowed_ips {
        existing.allowed_ips = validate_allowed_ips(&ips)?;
    }
    if let Some(active) = req.is_active {
        existing.is_active = if active != 0 { 1 } else { 0 };
    }
    if req.expire_days.is_some() {
        let site_tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;
        existing.expires_at = resolve_expires_at_input(None, req.expire_days, site_tz)?;
    } else if let Some(exp_opt) = req.expires_at {
        let site_tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;
        existing.expires_at = resolve_expires_at_input(exp_opt.as_deref(), None, site_tz)?;
    }

    let updated: UserAccountApiKey = sqlx::query_as(&state.db.format_query(
        r#"UPDATE user_account_api_keys
           SET name = ?, allowed_ips = ?, is_active = ?, expires_at = ?, updated_at = CURRENT_TIMESTAMP
           WHERE id = ? AND user_id = ?
           RETURNING *"#,
    ))
    .bind(&existing.name)
    .bind(&existing.allowed_ips)
    .bind(existing.is_active)
    .bind(&existing.expires_at)
    .bind(id)
    .bind(&claims.sub)
    .fetch_one(&state.db.pool)
    .await?;

    Ok(Json(updated))
}

pub async fn delete_account_key(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<serde_json::Value>> {
    // 即使站点刚停用插件或用户刚解绑 2FA，仍允许销毁既有密钥以降低泄漏风险
    let res = sqlx::query(&state.db.format_query(
        "DELETE FROM user_account_api_keys WHERE id = ? AND user_id = ?",
    ))
    .bind(id)
    .bind(&claims.sub)
    .execute(&state.db.pool)
    .await?;

    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("账户高级接口密钥不存在".to_string()));
    }
    ACCOUNT_KEY_TOUCH_COOLDOWN.remove(&id);

    Ok(Json(serde_json::json!({ "success": true })))
}

// ════════════════════════════════════════════════════════════════════════════
// 开放高级 API 鉴权中间件与全套密钥管理路由 (/api/open/v1/...)
// ════════════════════════════════════════════════════════════════════════════

pub async fn account_api_key_middleware(
    State(state): State<Arc<AppState>>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(raw_key) = extract_account_api_key_from_request(&request) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({
                "error": { "message": "Missing account API key (Authorization: Bearer <key> or X-Account-Api-Key)", "code": "unauthorized" }
            })),
        )
            .into_response();
    };

    let client_ip = extract_client_ip_from_request(&request);
    if !state
        .rate_limiter
        .check_heavy_query(&format!("open_acct_api:{client_ip}"), OPEN_API_IP_RPM)
    {
        return AppError::TooManyRequests(
            "Too many open API requests from this IP, please retry later".to_string(),
        )
        .into_response();
    }
    let auth_lock_key = format!("open_acct_auth:{client_ip}");
    if let Err(msg) = state.rate_limiter.check_login_lock(&auth_lock_key) {
        return AppError::TooManyRequests(msg).into_response();
    }

    let key_hash = sha256_hex(&raw_key);
    let key_row: Option<UserAccountApiKey> = match sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM user_account_api_keys WHERE key_hash = ?"),
    )
    .bind(&key_hash)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(r) => r,
        Err(e) => return AppError::Database(e).into_response(),
    };

    let Some(key) = key_row else {
        let _ = state
            .rate_limiter
            .record_login_failure(&auth_lock_key, "Invalid account API key");
        // 若调用方误将「API 令牌请求密钥」（api_tokens）填入了高级接口鉴权头，精准返回友好指引（含已停用/过期令牌）
        let is_api_token = if auth::token_crypto::is_hashed_token_key(&raw_key) {
            false
        } else {
            let hashed = auth::token_crypto::hash_api_token_key(&raw_key);
            sqlx::query_scalar::<_, bool>(&state.db.format_query(
                "SELECT EXISTS(SELECT 1 FROM api_tokens WHERE token_key = ? OR token_key = ?)",
            ))
            .bind(&hashed)
            .bind(&raw_key)
            .fetch_one(&state.db.pool)
            .await
            .unwrap_or(false)
        };
        let msg = if is_api_token {
            "请使用站点设置用户账户高级接口密钥"
        } else {
            "Invalid account API key"
        };
        return AppError::AuthFailed(msg.to_string()).into_response();
    };
    state.rate_limiter.clear_login_failures(&auth_lock_key);

    if key.is_active != 1 {
        return AppError::Forbidden("Account API key is disabled".to_string()).into_response();
    }

    if let Some(ref exp) = key.expires_at {
        if let Some(exp_dt) = exp.to_utc() {
            if exp_dt < chrono::Utc::now() {
                return AppError::Forbidden("Account API key has expired".to_string())
                    .into_response();
            }
        }
    }

    if !is_ip_allowed_for_account_key(&key.allowed_ips, &client_ip) {
        return AppError::Forbidden("Client IP not in account API key whitelist".to_string())
            .into_response();
    }

    // 跨 IP 按账户维度限流，防止同一账号配合多 IP / 代理池绕过单 IP 频控拖垮数据库
    if !state
        .rate_limiter
        .check_heavy_query(&format!("open_acct_user:{}", key.user_id), OPEN_API_USER_RPM)
    {
        return AppError::TooManyRequests(
            "Too many open API requests for this account, please retry later".to_string(),
        )
        .into_response();
    }

    let access = match check_user_plugin_and_2fa(&state, &key.user_id, true, true, true).await {
        Ok(a) => a,
        Err(err) => return err.into_response(),
    };

    let sec_cfg = load_security_config(&state).await;
    let _inflight_guard = match resolve_open_api_max_inflight(
        &sec_cfg.concurrency_limit,
        access.available_funds,
        access.cash_in_arrears,
    ) {
        Some(max_inflight) => {
            let Some(guard) =
                try_acquire_inflight_in_map(&OPEN_API_INFLIGHT_MAP, &key.user_id, max_inflight)
            else {
                return AppError::TooManyRequests(format!(
                    "当前账户可用余额受高级接口并发安全限制（上限 {max_inflight} 路并发），请等待在途请求完成或充值提升并发额度"
                ))
                .into_response();
            };
            Some(guard)
        }
        None => None,
    };

    if try_claim_account_key_touch_in_map(
        &ACCOUNT_KEY_TOUCH_COOLDOWN,
        key.id,
        std::time::Instant::now(),
        std::time::Duration::from_secs(ACCOUNT_KEY_TOUCH_COOLDOWN_SECS),
    ) {
        let state_bg = Arc::clone(&state);
        let key_id = key.id;
        let ip_bg = client_ip.clone();
        tokio::spawn(async move {
            let _ = sqlx::query(&state_bg.db.format_query(
                "UPDATE user_account_api_keys SET last_used_at = CURRENT_TIMESTAMP, last_used_ip = ? WHERE id = ?",
            ))
            .bind(&ip_bg)
            .bind(key_id)
            .execute(&state_bg.db.pool)
            .await;
        });
    }

    request.extensions_mut().insert(AccountApiContext {
        user_id: key.user_id,
        key_id: key.id,
    });
    let mut resp = next.run(request).await;
    resp.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store, no-cache, must-revalidate"),
    );
    resp
}

pub fn open_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/account", get(open_get_account))
        .route("/wallet", get(open_get_wallet))
        .route("/wallet/recharges", get(open_list_recharges))
        .route("/logs", get(open_list_logs))
        .route("/task_logs", get(open_list_task_logs))
        .route("/tokens", get(open_list_tokens).post(open_create_token))
        .route("/tokens/reset", post(open_reset_token_key))
        .route("/tokens/verify", post(open_verify_token))
        .route(
            "/tokens/{kid}",
            get(open_get_token)
                .put(open_update_token)
                .patch(open_update_token)
                .delete(open_delete_token),
        )
        .route(
            "/tokens/{kid}/status",
            patch(open_update_token_status).post(open_update_token_status),
        )
        .route("/tokens/{kid}/reset-usage", post(open_reset_token_usage))
        .route("/models", get(open_list_models))
        .route("/models/price-history", get(open_model_price_history))
        .route(
            "/models/{mid}/price-history",
            get(open_model_price_history_by_mid),
        )
        .layer(DefaultBodyLimit::max(SITE_ADVANCED_API_BODY_LIMIT_BYTES))
}

#[allow(clippy::too_many_arguments)]
fn build_open_account_payload(
    id: &str,
    uid: &str,
    username: &str,
    nickname: Option<&str>,
    user_group: &str,
    level_name: Option<&str>,
    level_discount: f64,
    is_active: i64,
    totp_enabled: i64,
    timezone: Option<&str>,
    language: Option<&str>,
    created_at: &str,
    site_name: &str,
) -> serde_json::Value {
    let round4 = |v: f64| {
        if v.is_finite() {
            (v * 10000.0).round() / 10000.0
        } else {
            1.0
        }
    };
    let display_uid = if uid.trim().is_empty() { id } else { uid };
    serde_json::json!({
        "uid": display_uid,
        "username": username,
        "nickname": nickname.unwrap_or(""),
        "user_group": user_group,
        "level_name": level_name.unwrap_or(""),
        "level_discount": round4(level_discount),
        "is_active": is_active,
        "totp_enabled": totp_enabled,
        "timezone": timezone.unwrap_or(""),
        "language": language.unwrap_or(""),
        "created_at": created_at,
        "site_name": site_name,
    })
}

/// GET /api/open/v1/account — 获取当前用户身份、等级与账号安全基础信息（只读，严格剥离钱包与账单字段）
async fn open_get_account(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
) -> AppResult<Json<serde_json::Value>> {
    #[allow(clippy::type_complexity)]
    let row: Option<(
        String,
        String,
        String,
        Option<String>,
        String,
        Option<String>,
        f64,
        i64,
        i64,
        i64,
        Option<String>,
        Option<String>,
        DbTs,
    )> = sqlx::query_as(&state.db.format_query(
        "SELECT u.id, COALESCE(u.uid, ''), COALESCE(u.username, ''), u.nickname, \
                COALESCE(u.user_group, ''), ul.name, COALESCE(ul.discount, 1.0), \
                COALESCE(ul.discount_type, 3::BIGINT), \
                COALESCE(u.is_active, 1)::bigint, COALESCE(u.totp_enabled, 0)::bigint, \
                u.timezone, u.language, u.created_at \
         FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         WHERE u.id = ?",
    ))
    .bind(&ctx.user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((
        id,
        uid,
        username,
        nickname,
        user_group,
        level_name,
        raw_level_discount,
        discount_type,
        is_active,
        totp_enabled,
        timezone,
        language,
        created_at,
    )) = row
    else {
        return Err(AppError::Unauthorized);
    };
    let level_discount = if (crate::relay::proxy::normalize_discount_mask(discount_type)
        & crate::relay::proxy::DISC_LEVEL)
        != 0
    {
        raw_level_discount
    } else {
        1.0
    };

    let ((site_tz, show_tz), site_settings) = tokio::join!(
        load_site_time_format_ctx(&state.db),
        async {
            crate::api::settings::get_setting(
                &state,
                "site_settings",
                crate::api::settings::default_site_settings(),
            )
            .await
            .unwrap_or_else(|_| crate::api::settings::default_site_settings())
        }
    );
    let formatted_created = format_raw_ts_for_site(created_at.as_str(), site_tz, show_tz);

    Ok(Json(build_open_account_payload(
        &id,
        &uid,
        &username,
        nickname.as_deref(),
        &user_group,
        level_name.as_deref(),
        level_discount,
        is_active,
        totp_enabled,
        timezone.as_deref(),
        language.as_deref(),
        &formatted_created,
        &site_settings.name,
    )))
}

#[derive(Debug, Default, Deserialize)]
pub struct OpenListRechargesQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub wallet_type: Option<String>,
    pub recharge_type: Option<String>,
}

/// GET /api/open/v1/wallet — 获取个人钱包与推广佣金统计明细（只读，资金三元组 SSOT）
async fn open_get_wallet(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
) -> AppResult<Json<serde_json::Value>> {
    let ws = crate::api::user::query_wallet_stats_for_user(&state, &ctx.user_id).await?;
    let available_funds =
        crate::money::user_available_funds(ws.balance, ws.gift_balance, ws.credit_limit);
    let cash_in_arrears = crate::money::is_cash_in_arrears(ws.balance, ws.credit_limit);
    let currency = crate::api::settings::get_currency_settings(&state).await;

    Ok(Json(serde_json::json!({
        "balance": ws.balance,
        "gift_balance": ws.gift_balance,
        "credit_limit": ws.credit_limit,
        "available_funds": available_funds,
        "cash_in_arrears": cash_in_arrears,
        "total_consumption": ws.total_consumption,
        "used_quota": ws.used_quota,
        "gift_used_quota": ws.gift_used_quota,
        "commission_balance": ws.commission_balance,
        "total_referred": ws.total_referred,
        "marketing_enabled": ws.marketing_enabled,
        "commission_ratio": ws.commission_ratio,
        "commission_basis": ws.commission_basis,
        "discounted_models": ws.discounted_models,
        "currency": currency.default_currency,
        "currency_symbol": currency.currency_symbol,
        "currency_unit": currency.currency_unit,
    })))
}

/// GET /api/open/v1/wallet/recharges — 分页查询个人钱包充值与账变记录（只读，剥离自增主键 `id`）
async fn open_list_recharges(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Query(query): Query<OpenListRechargesQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let rate_key = format!("open_acct_recharges:{}", ctx.user_id);
    if !state.rate_limiter.check_heavy_query(&rate_key, 60) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }
    let (page, per_page, offset) =
        crate::api::logs::resolve_log_pagination(query.page, query.per_page)?;
    let mut where_sql = " WHERE rr.user_id = ?".to_string();
    let mut binds: Vec<String> = vec![ctx.user_id.clone()];

    if let Some(wt) = query
        .wallet_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        where_sql.push_str(" AND COALESCE(rr.wallet_type, 'system') = ?");
        binds.push(wt.to_string());
    }
    if let Some(rt) = query
        .recharge_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        where_sql.push_str(" AND rr.recharge_type = ?");
        binds.push(rt.to_string());
    }

    let count_sql = state
        .db
        .format_query(&format!("SELECT COUNT(*)::bigint FROM recharge_records rr{where_sql}"));
    let data_sql = state.db.format_query(&format!(
        "SELECT rr.id, rr.amount, rr.recharge_type, rr.remark, rr.wallet_type, rr.order_no, \
                o.arts_channel, COALESCE(o.fee_amount, 0.0) AS fee_amount, rr.created_at \
         FROM recharge_records rr \
         LEFT JOIN orders o ON rr.order_no IS NOT NULL AND rr.order_no <> '' \
            AND o.out_trade_no = rr.order_no AND o.payment_method = rr.recharge_type \
            AND o.user_id = rr.user_id\
         {where_sql} \
         ORDER BY rr.created_at DESC, rr.id DESC \
         LIMIT {per_page} OFFSET {offset}"
    ));

    let fetch_total = async {
        let mut cq = sqlx::query_scalar::<_, i64>(&count_sql);
        for b in &binds {
            cq = cq.bind(b);
        }
        cq.fetch_one(&state.db.pool).await
    };
    let fetch_rows = async {
        let mut dq = sqlx::query_as::<_, crate::models::RechargeRecord>(&data_sql);
        for b in &binds {
            dq = dq.bind(b);
        }
        dq.fetch_all(&state.db.pool).await
    };

    let (total_res, rows_res) = tokio::join!(fetch_total, fetch_rows);
    let total = total_res?;
    let rows = rows_res?;
    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;

    let mut data = Vec::with_capacity(rows.len());
    for mut rec in rows {
        rec.created_at = DbTs::new(format_raw_ts_for_site(rec.created_at.as_str(), site_tz, show_tz));
        let mut val = serde_json::to_value(&rec)
            .map_err(|e| AppError::Internal(format!("序列化充值记录失败: {e}")))?;
        if let Some(obj) = val.as_object_mut() {
            obj.remove("id");
        }
        data.push(val);
    }

    Ok(Json(serde_json::json!({
        "data": data,
        "total": total,
        "page": page,
        "per_page": per_page,
    })))
}

/// GET /api/open/v1/logs — 分页查询当前个人账户全部或指定 `kid` 令牌的大模型调用日志（只读）
async fn open_list_logs(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Query(query): Query<crate::api::logs::ApiScopedLogQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let rate_key = format!("open_acct_logs:{}", ctx.user_id);
    if !state.rate_limiter.check_heavy_query(&rate_key, 30) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }
    let resp = crate::api::logs::query_scoped_api_logs(
        &state,
        crate::api::logs::ScopedApiLogOwner::PersonalAccount {
            user_id: &ctx.user_id,
        },
        &query,
    )
    .await?;
    Ok(Json(resp))
}

/// GET /api/open/v1/task_logs — 分页查询当前个人账户全部或指定 `kid` 令牌的异步任务记录（只读）
async fn open_list_task_logs(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Query(query): Query<crate::api::task_logs::ApiScopedTaskLogQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let rate_key = format!("open_acct_tasks:{}", ctx.user_id);
    if !state.rate_limiter.check_heavy_query(&rate_key, 60) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }
    let resp = crate::api::task_logs::query_scoped_api_task_logs(
        &state,
        crate::api::logs::ScopedApiLogOwner::PersonalAccount {
            user_id: &ctx.user_id,
        },
        &query,
    )
    .await?;
    Ok(Json(resp))
}

/// 规范化开放接口令牌唯一标识 `kid`（仅支持 `kid`，不再接受数据库自增数字 `id`）
#[inline]
fn normalize_open_token_kid(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

#[inline]
fn resolve_open_token_type(token: &ApiToken) -> &'static str {
    if token.is_model_source() {
        crate::api::tokens::TOKEN_TYPE_MODEL_SOURCE
    } else if crate::api::tokens::is_locked_system_token(&token.name, token.only_playground_2026) {
        "system"
    } else {
        crate::api::tokens::TOKEN_TYPE_STANDARD
    }
}

/// 开放高级接口序列化令牌响应：剥离内部主键 `id`、`user_id` 及托管路由内部字段（统一以 `kid` 作为唯一标识，并显式输出 `token_type`）
fn serialize_open_token(token: &ApiToken) -> AppResult<serde_json::Value> {
    let mut val = serde_json::to_value(token)
        .map_err(|e| AppError::Internal(format!("序列化开放接口令牌响应失败: {e}")))?;
    if let Some(obj) = val.as_object_mut() {
        obj.remove("id");
        obj.remove("user_id");
        obj.remove("hosting_route_mode");
        obj.remove("hosting_route_id");
        obj.insert(
            "token_type".to_string(),
            serde_json::Value::String(resolve_open_token_type(token).to_string()),
        );
    }
    Ok(val)
}

async fn load_owned_personal_token(
    state: &AppState,
    user_id: &str,
    kid: &str,
) -> AppResult<ApiToken> {
    let Some(kid_key) = normalize_open_token_kid(kid) else {
        return Err(AppError::NotFound("Token not found".to_string()));
    };

    let token: Option<ApiToken> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM api_tokens \
         WHERE user_id = ? AND COALESCE(team_id, 0) = 0 AND kid = ? \
         ORDER BY id DESC \
         LIMIT 1",
    ))
    .bind(user_id)
    .bind(kid_key)
    .fetch_optional(&state.db.pool)
    .await?;

    token.ok_or_else(|| AppError::NotFound("Token not found".to_string()))
}

/// 获取用户创建的密钥列表（与控制台密钥管理页数据同步；所有 `token_key` 强制首尾带星号脱敏，绝不返回原始密钥；统一以 `kid` 标识，不返回自增 `id`）
async fn open_list_tokens(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Query(query): Query<OpenListTokensQuery>,
) -> AppResult<Json<serde_json::Value>> {
    let sql = if query.include_playground_2026 == 1 {
        "SELECT * FROM api_tokens WHERE user_id = ? AND COALESCE(team_id, 0) = 0 ORDER BY created_at DESC LIMIT ?"
    } else {
        "SELECT * FROM api_tokens WHERE user_id = ? AND COALESCE(team_id, 0) = 0 AND COALESCE(only_playground_2026, 0) = 0 ORDER BY created_at DESC LIMIT ?"
    };
    let mut tokens: Vec<ApiToken> = sqlx::query_as(&state.db.format_query(sql))
        .bind(&ctx.user_id)
        .bind(OPEN_API_TOKENS_LIST_LIMIT)
        .fetch_all(&state.db.pool)
        .await?;

    crate::api::tokens::enrich_token_period_usage(&state, &mut tokens, &ctx.user_id).await;

    if let Some(status_filter) = query.is_active {
        tokens.retain(|t| t.is_active == status_filter);
    }
    if let Some(ref kid_filter) = query.kid {
        let needle = kid_filter.trim();
        if !needle.is_empty() {
            tokens.retain(|t| {
                t.kid
                    .as_deref()
                    .is_some_and(|k| k.eq_ignore_ascii_case(needle))
            });
        }
    }
    if let Some(ref tt_filter) = query.token_type {
        let needle = tt_filter.trim();
        if !needle.is_empty() {
            tokens.retain(|t| resolve_open_token_type(t).eq_ignore_ascii_case(needle));
        }
    }
    if let Some(ref kw) = query.keyword {
        let needle = kw.trim().to_lowercase();
        if !needle.is_empty() {
            tokens.retain(|t| {
                t.name.to_lowercase().contains(&needle)
                    || t.kid
                        .as_deref()
                        .is_some_and(|k| k.to_lowercase().contains(&needle))
            });
        }
    }

    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;
    let mut data = Vec::with_capacity(tokens.len());
    for token in &mut tokens {
        token.token_key = auth::token_crypto::resolve_open_api_masked_token_key(token);
        format_token_times_for_site(token, site_tz, show_tz);
        data.push(serialize_open_token(token)?);
    }

    let total = data.len() as i64;
    Ok(Json(serde_json::json!({
        "data": data,
        "total": total,
    })))
}

/// 按令牌唯一标识 `kid` 获取单个密钥详情（`token_key` 强制脱敏，不可获取原始密钥）
async fn open_get_token(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Path(kid): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let mut token = load_owned_personal_token(&state, &ctx.user_id, &kid).await?;
    crate::api::tokens::enrich_token_period_usage(
        &state,
        std::slice::from_mut(&mut token),
        &ctx.user_id,
    )
    .await;
    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;
    token.token_key = auth::token_crypto::resolve_open_api_masked_token_key(&token);
    format_token_times_for_site(&mut token, site_tz, show_tz);
    Ok(Json(serialize_open_token(&token)?))
}

/// 创建新的个人 API 密钥（支持完整额度、次数、限频、有效期、模型范围、IP/CIDR 白名单与初始启停配置；
/// 新生成的完整 `token_key` 明文仅在本次创建成功响应中返回一次，后续列表/详情/修改接口均返回首尾脱敏串）
async fn ensure_open_token_write_allowed(
    state: &AppState,
    user_id: &str,
    denied_msg: &str,
) -> AppResult<()> {
    let site = crate::api::settings::load_site_settings(state).await?;
    if !site.is_maintenance_mode() {
        return Ok(());
    }
    let role: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT role FROM users WHERE id = ?"),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    if role.as_deref() != Some("admin") {
        return Err(AppError::Forbidden(denied_msg.to_string()));
    }
    Ok(())
}

async fn open_create_token(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Json(req): Json<OpenCreateTokenRequest>,
) -> AppResult<axum::response::Response> {
    ensure_open_token_write_allowed(
        &state,
        &ctx.user_id,
        "站点当前处于关站维护模式，暂不支持创建新的令牌",
    )
    .await?;
    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;
    let resolved_expires =
        resolve_expires_at_input(req.expires_at.as_deref(), req.expire_days, site_tz)?
            .map(DbTs::into_string);
    let validated_ips = req
        .allowed_ips
        .as_deref()
        .map(validate_allowed_ips)
        .transpose()?;

    let token_type = crate::api::tokens::normalize_create_token_type(req.token_type.as_deref())?;
    let is_model_source = token_type == crate::api::tokens::TOKEN_TYPE_MODEL_SOURCE;

    let create_req = CreateTokenRequest {
        name: req.name,
        quota_limit: req.quota_limit,
        allowed_models: req.allowed_models,
        allowed_ips: validated_ips,
        rps_limit: req.rps_limit,
        rpm_limit: req.rpm_limit,
        expires_at: resolved_expires,
        is_active: req.is_active,
        only_playground: Some(0),
        only_playground_2026: Some(i64::from(is_model_source)),
        token_type: Some(token_type.to_string()),
        high_availability: req.high_availability,
        daily_quota_limit: req.daily_quota_limit,
        weekly_quota_limit: req.weekly_quota_limit,
        monthly_quota_limit: req.monthly_quota_limit,
        quota_billing_mode: req.quota_billing_mode,
        usage_limit: req.usage_limit,
        totp_code: None,
        hosting_route_mode: None,
        hosting_route_id: None,
    };

    let mut token =
        crate::api::tokens::create_token_for_user(&state, &ctx.user_id, create_req, 0, false)
            .await?;
    format_token_times_for_site(&mut token, site_tz, show_tz);

    Ok(crate::api::tokens::no_store_json_response(
        serialize_open_token(&token)?,
    ))
}

/// 按令牌唯一标识 `kid` 修改已有密钥配置（增量更新名称、总额度/日周月周期额度、使用次数上限、有效期、限频、模型/IP 限制、高可用与启停状态；额度/次数传 `null` 或 `-1` 取消限制；响应中的 `token_key` 保持脱敏）
async fn open_update_token(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Path(kid): Path<String>,
    Json(req): Json<OpenUpdateTokenRequest>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_open_token_write_allowed(
        &state,
        &ctx.user_id,
        "站点当前处于关站维护模式，仅支持启停已有令牌，暂不支持编辑令牌配置",
    )
    .await?;
    let token = load_owned_personal_token(&state, &ctx.user_id, &kid).await?;
    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;

    let update_req = if crate::api::tokens::is_locked_system_token(
        &token.name,
        token.only_playground_2026,
    ) {
        UpdateTokenRequest {
            is_active: req.is_active,
            ..UpdateTokenRequest::default()
        }
    } else {
        let resolved_expires =
            resolve_token_expires_string_for_core(req.expires_at, req.expire_days, site_tz)?;
        let validated_ips = req
            .allowed_ips
            .as_deref()
            .map(validate_allowed_ips)
            .transpose()?;
        UpdateTokenRequest {
            name: req.name,
            quota_limit: resolve_nullable_quota_update(req.quota_limit),
            allowed_models: req.allowed_models,
            allowed_ips: validated_ips,
            rps_limit: resolve_nullable_rate_update(req.rps_limit),
            rpm_limit: resolve_nullable_rate_update(req.rpm_limit),
            expires_at: resolved_expires,
            is_active: req.is_active,
            only_playground: None,
            only_playground_2026: None,
            high_availability: req.high_availability,
            daily_quota_limit: resolve_nullable_quota_update(req.daily_quota_limit),
            weekly_quota_limit: resolve_nullable_quota_update(req.weekly_quota_limit),
            monthly_quota_limit: resolve_nullable_quota_update(req.monthly_quota_limit),
            quota_billing_mode: req.quota_billing_mode,
            usage_limit: resolve_nullable_usage_update(req.usage_limit),
            totp_code: None,
            hosting_route_mode: None,
            hosting_route_id: None,
        }
    };

    let mut updated =
        crate::api::tokens::apply_token_update(&state, token, update_req, &ctx.user_id).await?;
    updated.token_key = auth::token_crypto::resolve_open_api_masked_token_key(&updated);
    format_token_times_for_site(&mut updated, site_tz, show_tz);
    Ok(Json(serialize_open_token(&updated)?))
}

/// 按令牌唯一标识 `kid` 快捷管理密钥启用/禁用状态（支持 `is_active: 0|1` 或 `enabled: bool`）
async fn open_update_token_status(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Path(kid): Path<String>,
    Json(req): Json<OpenTokenStatusRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let active_val = match (req.is_active, req.enabled) {
        (Some(v), _) => if v != 0 { 1 } else { 0 },
        (None, Some(b)) => if b { 1 } else { 0 },
        (None, None) => {
            return Err(AppError::BadRequest(
                "请提供 is_active (0/1) 或 enabled (true/false)".to_string(),
            ))
        }
    };

    let token = load_owned_personal_token(&state, &ctx.user_id, &kid).await?;
    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;
    let mut updated = crate::api::tokens::apply_token_update(
        &state,
        token,
        UpdateTokenRequest {
            is_active: Some(active_val),
            ..UpdateTokenRequest::default()
        },
        &ctx.user_id,
    )
    .await?;
    updated.token_key = auth::token_crypto::resolve_open_api_masked_token_key(&updated);
    format_token_times_for_site(&mut updated, site_tz, show_tz);
    Ok(Json(serialize_open_token(&updated)?))
}

/// 按令牌唯一标识 `kid` 清空已有密钥的已用额度/次数（支持 `total | daily | weekly | monthly | usage_count | all`）
async fn open_reset_token_usage(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Path(kid): Path<String>,
    Query(query): Query<OpenResetUsageRequest>,
    body: Option<Json<OpenResetUsageRequest>>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_open_token_write_allowed(
        &state,
        &ctx.user_id,
        "站点当前处于关站维护模式，暂不支持修改或重置令牌用量",
    )
    .await?;
    let token = load_owned_personal_token(&state, &ctx.user_id, &kid).await?;
    let target = body
        .and_then(|Json(b)| b.target)
        .or(query.target)
        .unwrap_or_else(|| "all".to_string());

    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;
    let mut updated =
        crate::api::tokens::reset_token_usage_record(&state, &token, &ctx.user_id, &target)
            .await?;
    updated.token_key = auth::token_crypto::resolve_open_api_masked_token_key(&updated);
    format_token_times_for_site(&mut updated, site_tz, show_tz);
    Ok(Json(serialize_open_token(&updated)?))
}

/// 原地重置/轮换指定 `kid` 密钥的 `token_key`（支持常规密钥与 `model_source` 专用密钥，系统内置单把密钥除外）：
/// - 保留原 `kid`、名称、类型、额度/限频/白名单配置、启停状态及历史调用日志关联，立即失效旧密钥缓存；
/// - 新生成的完整明文 `token_key` 仅在本次响应中返回一次，响应头强制 `Cache-Control: no-store`。
async fn open_reset_token_key(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Query(query): Query<OpenResetTokenKeyRequest>,
    body: Option<Json<OpenResetTokenKeyRequest>>,
) -> AppResult<axum::response::Response> {
    ensure_open_token_write_allowed(
        &state,
        &ctx.user_id,
        "站点当前处于关站维护模式，暂不支持重置令牌密钥",
    )
    .await?;
    if !state
        .rate_limiter
        .check_heavy_query(&format!("open_acct_tok_reset:{}", ctx.user_id), 15)
    {
        return Err(AppError::TooManyRequests(
            "Too many token reset requests, please retry later".to_string(),
        ));
    }

    let raw_kid = body
        .and_then(|Json(b)| b.kid)
        .or(query.kid)
        .unwrap_or_default();
    let Some(kid) = normalize_open_token_kid(&raw_kid) else {
        return Err(AppError::BadRequest("请提供要重置的令牌 kid".to_string()));
    };

    let token = load_owned_personal_token(&state, &ctx.user_id, kid).await?;
    let (site_tz, show_tz) = load_site_time_format_ctx(&state.db).await;
    let mut rotated =
        crate::api::tokens::rotate_token_key_record(&state, &token, &ctx.user_id).await?;
    format_token_times_for_site(&mut rotated, site_tz, show_tz);
    Ok(crate::api::tokens::no_store_json_response(
        serialize_open_token(&rotated)?,
    ))
}

/// 按令牌唯一标识 `kid` 删除并销毁密钥（系统锁定专用密钥除外，与网站操作一致）
async fn open_delete_token(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Path(kid): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let token = load_owned_personal_token(&state, &ctx.user_id, &kid).await?;
    let deleted_kid = token.kid.clone();
    crate::api::tokens::delete_token_record(
        &state,
        token.id,
        &token.token_key,
        &token.name,
        token.only_playground_2026,
    )
    .await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "kid": deleted_kid,
        "message": "Token deleted successfully"
    })))
}

#[derive(Debug, Deserialize)]
struct OpenVerifyTokenRequest {
    api_key: String,
}

/// 校验传入的大模型调用 API 密钥（`sk-...`）是否归属当前账户权限密钥（`tb_acct_...`）同一账号，
/// 并返回该密钥的可用性、到期时间与模型白名单（绝不泄露其他账号的任何令牌信息）。
async fn open_verify_token(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Json(req): Json<OpenVerifyTokenRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if !state
        .rate_limiter
        .check_heavy_query(&format!("open_acct_verify:{}", ctx.user_id), 60)
    {
        return Err(AppError::TooManyRequests(
            "Too many token verify requests, please retry later".to_string(),
        ));
    }

    let raw = req.api_key.trim();
    let plain = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .unwrap_or(raw)
        .trim();
    if plain.is_empty() || plain.len() > 256 {
        return Err(AppError::BadRequest(
            "请提供有效的大模型调用 API 密钥（sk-...）".to_string(),
        ));
    }

    // 显式拒绝 sha256:<64hex> 格式（阻断脱库 Pass-the-Hash），且强制按当前账号 user_id 过滤，
    // 未命中或归属他人统一返回未找到，绝不泄露其他账号是否存在该 sk-... 密钥
    let token: Option<ApiToken> = if auth::token_crypto::is_hashed_token_key(plain) {
        None
    } else {
        let hashed = auth::token_crypto::hash_api_token_key(plain);
        sqlx::query_as(&state.db.format_query(
            "SELECT * FROM api_tokens WHERE user_id = ? AND (token_key = ? OR token_key = ?) LIMIT 1",
        ))
        .bind(&ctx.user_id)
        .bind(&hashed)
        .bind(plain)
        .fetch_optional(&state.db.pool)
        .await?
    };

    let Some(token) = token else {
        return Ok(Json(serde_json::json!({
            "exists": false,
            "same_account": false,
            "usable": false,
            "reason": "未在当前账号下找到该大模型调用 API 密钥",
            "token": serde_json::Value::Null,
        })));
    };

    let user_tz =
        crate::api::date_helper::resolve_user_timedisplay_name(&state.db, &ctx.user_id).await;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&user_tz);
    let daily_used = token.effective_daily_used(&now_day);
    let weekly_used = token.effective_weekly_used(&now_week);
    let monthly_used = token.effective_monthly_used(&now_month);

    let mut usable = true;
    let mut reason = String::new();
    let is_ms_dedicated = token.is_model_source();
    if (token.only_playground_2026 == 1 || token.only_playground == 1) && !is_ms_dedicated {
        usable = false;
        reason = "该密钥为站点内置专用密钥，不可用于外部模型转发".to_string();
    } else if token.team_id > 0 {
        usable = false;
        reason = "该密钥为团队成员密钥，请绑定当前个人账号名下的调用密钥".to_string();
    } else if token.is_active != 1 {
        usable = false;
        reason = "调用密钥当前处于停用状态".to_string();
    } else if token
        .expires_at
        .as_ref()
        .and_then(|t| t.to_utc())
        .is_some_and(|exp| exp < chrono::Utc::now())
    {
        usable = false;
        reason = "调用密钥已过期".to_string();
    } else if token.quota_limit >= 0.0 && token.quota_used >= token.quota_limit - 1e-9 {
        usable = false;
        reason = "调用密钥总额度已耗尽".to_string();
    } else if token.daily_quota_limit >= 0.0 && daily_used >= token.daily_quota_limit - 1e-9 {
        usable = false;
        reason = "调用密钥日额度已耗尽".to_string();
    } else if token.weekly_quota_limit >= 0.0 && weekly_used >= token.weekly_quota_limit - 1e-9 {
        usable = false;
        reason = "调用密钥周额度已耗尽".to_string();
    } else if token.monthly_quota_limit >= 0.0 && monthly_used >= token.monthly_quota_limit - 1e-9 {
        usable = false;
        reason = "调用密钥月额度已耗尽".to_string();
    } else if token.usage_limit >= 0 && token.usage_used >= token.usage_limit {
        usable = false;
        reason = "调用密钥调用次数已达上限".to_string();
    }

    let allowed_models: Vec<String> =
        serde_json::from_str(&token.allowed_models).unwrap_or_default();
    let key_masked = auth::token_crypto::resolve_open_api_masked_token_key(&token);

    Ok(Json(serde_json::json!({
        "exists": true,
        "same_account": true,
        "usable": usable,
        "reason": reason,
        "token": {
            "kid": token.kid,
            "name": token.name,
            "token_type": resolve_open_token_type(&token),
            "is_active": token.is_active,
            "expires_at": token.expires_at.as_ref().map(|t| t.as_str().to_string()),
            "quota_limit": token.quota_limit,
            "quota_used": token.quota_used,
            "daily_quota_limit": token.daily_quota_limit,
            "daily_quota_used": daily_used,
            "weekly_quota_limit": token.weekly_quota_limit,
            "weekly_quota_used": weekly_used,
            "monthly_quota_limit": token.monthly_quota_limit,
            "monthly_quota_used": monthly_used,
            "usage_limit": token.usage_limit,
            "usage_used": token.usage_used,
            "allowed_models": allowed_models,
            "allowed_ips": token.allowed_ips,
            "rpm_limit": token.rpm_limit,
            "rps_limit": token.rps_limit,
            "key_masked": key_masked,
        }
    })))
}

#[derive(Debug, Default, Deserialize)]
pub struct OpenListModelsQuery {
    pub mid: Option<String>,
    pub mids: Option<String>,
    pub model_id: Option<String>,
    pub keyword: Option<String>,
    pub category: Option<String>,
    #[serde(default)]
    pub include_price_history: i64,
    pub history_limit: Option<i64>,
    #[serde(default)]
    pub refresh: i64,
}

#[derive(Debug, Default, Deserialize)]
pub struct OpenModelPriceHistoryQuery {
    pub mid: Option<String>,
    pub mids: Option<String>,
    pub model_id: Option<String>,
    pub change_type: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Clone, sqlx::FromRow)]
struct OpenModelRow {
    id: i64,
    mid: String,
    model_id: String,
    original_id: String,
    name: String,
    category: String,
    category_en: String,
    provider_name: String,
    api_provider_name: String,
    billing_rule_id: Option<i64>,
    forward_rule_ids: String,
    pre_deduction: f64,
    logo: String,
    description: String,
    feature_attributes: String,
    site_discount: f64,
    site_discount_enabled: i64,
    global_discount: f64,
    global_discount_enabled: i64,
    cache_read_site_discount: f64,
    cache_read_site_discount_enabled: i64,
    cache_read_global_discount: f64,
    cache_read_global_discount_enabled: i64,
    discount_schedule: String,
    #[sqlx(default)]
    sort_order: i64,
}

struct UserAccessibleModelsContext {
    user_level_discount: f64,
    discount_type: i64,
    user_model_discounts:
        std::collections::HashMap<String, crate::models::UserModelDiscountEntry>,
    catalog: Arc<OpenModelsCatalogSnapshot>,
    visible_indices: Vec<usize>,
}

async fn load_open_models_catalog_cached(
    state: &AppState,
    force_refresh: bool,
) -> AppResult<Arc<OpenModelsCatalogSnapshot>> {
    if !force_refresh {
        if let Ok(guard) = OPEN_MODELS_CATALOG_CACHE.read() {
            if let Some((at, ref snap)) = *guard {
                if at.elapsed() < OPEN_MODELS_CATALOG_CACHE_TTL {
                    return Ok(Arc::clone(snap));
                }
            }
        }
    }

    let volc_filter = crate::api::models::volc_preset_hide_sql(state, "m.mid", true).await;
    let models_sql = format!(
        "SELECT m.id, m.mid, m.model_id, COALESCE(m.original_id, '') AS original_id, m.name, \
                COALESCE(mt.name, '') AS category, COALESCE(mt.name_en, '') AS category_en, \
                COALESCE(mp.name, '') AS provider_name, \
                COALESCE(map.name, '') AS api_provider_name, \
                m.billing_rule_id, COALESCE(m.forward_rule_ids, '[]') AS forward_rule_ids, \
                COALESCE(m.pre_deduction, 1.0) AS pre_deduction, \
                COALESCE(m.logo, '') AS logo, COALESCE(m.description, '') AS description, \
                COALESCE(m.feature_attributes, '') AS feature_attributes, \
                COALESCE(m.site_discount, 1.0) AS site_discount, \
                COALESCE(m.site_discount_enabled, 0) AS site_discount_enabled, \
                COALESCE(m.global_discount, 1.0) AS global_discount, \
                COALESCE(m.global_discount_enabled, 0) AS global_discount_enabled, \
                COALESCE(m.cache_read_site_discount, 1.0) AS cache_read_site_discount, \
                COALESCE(m.cache_read_site_discount_enabled, 0)::bigint AS cache_read_site_discount_enabled, \
                COALESCE(m.cache_read_global_discount, 1.0) AS cache_read_global_discount, \
                COALESCE(m.cache_read_global_discount_enabled, 0)::bigint AS cache_read_global_discount_enabled, \
                COALESCE(m.discount_schedule, '') AS discount_schedule, \
                COALESCE(m.sort_order, 0) AS sort_order \
         FROM models m \
         LEFT JOIN model_types mt ON m.type_id = mt.id \
         LEFT JOIN model_providers mp ON m.provider_id = mp.id \
         LEFT JOIN model_api_providers map ON m.api_provider_id = map.id \
         WHERE m.is_active = 1 AND m.is_listed = 1{volc_filter} \
         ORDER BY m.sort_order DESC, m.id ASC"
    );
    let models: Vec<OpenModelRow> = sqlx::query_as(&state.db.format_query(&models_sql))
        .fetch_all(&state.db.pool)
        .await?;

    let billing_rule_ids: Vec<i64> = models
        .iter()
        .filter_map(|m| m.billing_rule_id)
        .collect::<std::collections::HashSet<i64>>()
        .into_iter()
        .collect();

    let mut billing_rules = std::collections::HashMap::with_capacity(billing_rule_ids.len());
    if !billing_rule_ids.is_empty() {
        let rules: Vec<crate::models::BillingRule> = sqlx::query_as(
            "SELECT * FROM billing_rules WHERE id = ANY($1) AND is_active = 1",
        )
        .bind(&billing_rule_ids)
        .fetch_all(&state.db.pool)
        .await?;
        for r in rules {
            billing_rules.insert(r.id, r);
        }
    }

    let fr_rows: Vec<(i64, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, COALESCE(eid, ''), COALESCE(name, '') FROM forward_rules WHERE is_active = 1",
    ))
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    let mut forward_rules = std::collections::HashMap::with_capacity(fr_rows.len());
    for (id, eid, name) in fr_rows {
        forward_rules.insert(id, (eid, name));
    }

    let snap = Arc::new(OpenModelsCatalogSnapshot {
        models,
        billing_rules,
        forward_rules,
    });
    if let Ok(mut guard) = OPEN_MODELS_CATALOG_CACHE.write() {
        *guard = Some((std::time::Instant::now(), Arc::clone(&snap)));
    }
    Ok(snap)
}

async fn load_accessible_models_for_user(
    state: &AppState,
    user_id: &str,
    force_refresh: bool,
) -> AppResult<UserAccessibleModelsContext> {
    if !state.rate_limiter.check_heavy_query(
        &format!("open_acct_models:{user_id}"),
        OPEN_API_MODELS_USER_RPM,
    ) {
        return Err(AppError::TooManyRequests(
            "Too many model query requests for this account, please retry later".to_string(),
        ));
    }

    let (user_group, level_id, user_level_discount, discount_type, raw_model_discounts): (
        String,
        i64,
        f64,
        i64,
        Option<String>,
    ) = sqlx::query_as(&state.db.format_query(
        "SELECT u.user_group, COALESCE(ul.id, 0::BIGINT), COALESCE(ul.discount, 1.0::float8), \
                COALESCE(ul.discount_type, 3::BIGINT), u.model_discounts \
         FROM users u \
         LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         WHERE u.id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?
    .unwrap_or_else(|| ("default".to_string(), 0, 1.0, 15, None));

    let user_model_discounts =
        crate::api::plugins::parse_user_model_discounts_map(raw_model_discounts.as_deref());

    let all_active_channels = crate::relay::router::get_cached_active_channels(&state.db).await?;
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(&tz_name);
    let ug_str = format!("\"{user_group}\"");
    let level_id_str = level_id.to_string();
    let level_str = format!("\"{level_id_str}\"");

    // 同步校验渠道黑名单 exclude_user_groups（与 /v1/models 及中继路由同源，防止被排除用户越权看到受限模型与价格历史）
    let usable_channels: Vec<&crate::models::Channel> = all_active_channels
        .iter()
        .filter(|c| {
            if !c.has_available_quota(&now_day, &now_week, &now_month)
                || !c.matches_user_group(&ug_str, &level_str)
            {
                return false;
            }
            let excludes = c.get_exclude_user_groups();
            !excludes.contains(&user_group) && !excludes.contains(&level_id_str)
        })
        .collect();

    if usable_channels.is_empty() {
        return Ok(UserAccessibleModelsContext {
            user_level_discount,
            discount_type,
            user_model_discounts,
            catalog: Arc::new(OpenModelsCatalogSnapshot {
                models: Vec::new(),
                billing_rules: std::collections::HashMap::new(),
                forward_rules: std::collections::HashMap::new(),
            }),
            visible_indices: Vec::new(),
        });
    }

    let has_wildcard_channel = usable_channels.iter().any(|c| c.models.trim().contains("\"*\""));
    let (supported_mids, supported_model_ids) = if has_wildcard_channel {
        (
            std::collections::HashSet::new(),
            std::collections::HashSet::new(),
        )
    } else {
        let mut mids = std::collections::HashSet::new();
        let mut model_ids = std::collections::HashSet::new();
        for c in &usable_channels {
            for m in c.get_models() {
                mids.insert(m.clone());
                model_ids.insert(m);
            }
            for key in c.get_model_mapping().keys() {
                model_ids.insert(key.clone());
            }
        }
        (mids, model_ids)
    };

    let viewer = crate::api::plugins::marketplace_viewer_for_user_id(state, user_id).await;
    let is_mp_enabled = load_open_api_gate_snapshot(state, !force_refresh)
        .await
        .map(|g| g.mp_enabled)
        .unwrap_or(false);

    let configs = if is_mp_enabled {
        crate::api::plugins::load_plugin_configs_pub(state, "model_marketplace")
            .await
            .unwrap_or_default()
    } else {
        std::collections::HashMap::new()
    };
    let is_blacklist = configs
        .get("mp_display_mode")
        .map(String::as_str)
        .unwrap_or("blacklist")
        == "blacklist";
    let admin_open_all = crate::api::plugins::mp_admin_open_all(&configs);
    let open_all_level_ids = crate::api::plugins::mp_open_all_level_ids(&configs);
    let global_priority_mode = crate::api::plugins::mp_priority_mode(&configs);

    let catalog = load_open_models_catalog_cached(state, force_refresh).await?;

    let mut seen_mids: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut seen_ids: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let mut visible_indices = Vec::new();
    for (idx, row) in catalog.models.iter().enumerate() {
        let channel_supported = has_wildcard_channel
            || supported_mids.contains(&row.mid)
            || supported_model_ids.contains(&row.model_id);
        if !channel_supported {
            continue;
        }

        if is_mp_enabled {
            let config_key = format!("mp_model_id_{}", row.id);
            let model_conf: serde_json::Value = configs
                .get(&config_key)
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .unwrap_or_else(|| serde_json::json!({}));
            let level_ids = crate::api::plugins::parse_mp_level_ids(&model_conf);
            let level_mode = crate::api::plugins::parse_mp_level_mode(&model_conf);
            let is_enabled = crate::api::plugins::mp_enabled(&model_conf, is_blacklist);
            let model_priority = crate::api::plugins::parse_mp_model_priority_mode(&model_conf)
                .unwrap_or(global_priority_mode);
            if !crate::api::plugins::mp_visible_to_with_priority(
                is_enabled,
                &level_ids,
                level_mode,
                viewer,
                admin_open_all,
                open_all_level_ids.as_deref(),
                model_priority,
            ) {
                continue;
            }
        }

        let mid_trimmed = row.mid.trim();
        let inserted = if !mid_trimmed.is_empty() {
            seen_mids.insert(mid_trimmed)
        } else {
            seen_ids.insert(row.id)
        };
        if !inserted {
            continue;
        }
        visible_indices.push(idx);
    }
    drop(seen_mids);
    drop(seen_ids);

    Ok(UserAccessibleModelsContext {
        user_level_discount,
        discount_type,
        user_model_discounts,
        catalog,
        visible_indices,
    })
}

#[inline]
fn resolve_account_effective_discount_rate(
    mask: i64,
    user_level_discount: f64,
    user_model_discount: Option<f64>,
    global_enabled: i64,
    global_discount: f64,
    site_discount_enabled: i64,
    site_floor: f64,
) -> f64 {
    if mask == crate::relay::proxy::DISC_SITE_FLOOR {
        if site_discount_enabled == 1 && site_floor.is_finite() && site_floor >= 0.0 {
            return site_floor;
        }
        if global_enabled == 1 && global_discount.is_finite() && global_discount >= 0.0 {
            return global_discount;
        }
        return 1.0;
    }
    let mut min_eff = f64::MAX;
    if (mask & crate::relay::proxy::DISC_LEVEL) != 0
        && user_level_discount.is_finite()
        && user_level_discount > 0.0
    {
        min_eff = min_eff.min(user_level_discount);
    }
    if (mask & crate::relay::proxy::DISC_USER_MODEL) != 0 {
        if let Some(umd) = user_model_discount.filter(|v| v.is_finite() && *v >= 0.0) {
            min_eff = min_eff.min(umd);
        }
    }
    if (mask & crate::relay::proxy::DISC_GLOBAL) != 0
        && global_enabled == 1
        && global_discount.is_finite()
        && global_discount >= 0.0
    {
        min_eff = min_eff.min(global_discount);
    }
    if min_eff == f64::MAX {
        min_eff = 1.0;
    }
    if site_discount_enabled == 1
        && site_floor.is_finite()
        && site_floor > 0.0
        && min_eff < site_floor - 1e-6
    {
        min_eff = site_floor;
    }
    min_eff
}

#[allow(clippy::too_many_arguments)]
fn compute_open_model_discount_summary(
    site_discount: f64,
    global_discount: f64,
    site_discount_enabled: i64,
    global_discount_enabled: i64,
    discount_schedule: &str,
    user_level_discount: f64,
    discount_type: i64,
    user_model_discounts: &std::collections::HashMap<String, crate::models::UserModelDiscountEntry>,
    mid: &str,
    model_id: &str,
    is_seedance2: bool,
    current_dt: chrono::NaiveDateTime,
    current_weekday: chrono::Weekday,
    site_tz_name: &str,
) -> (serde_json::Value, f64, f64) {
    let (pub_global_en, pub_global, pub_base_global, eff_site, schedule_on, res_map_opt) =
        crate::api::plugins::resolve_public_model_discounts(
            site_discount,
            global_discount,
            site_discount_enabled,
            global_discount_enabled,
            discount_schedule,
            current_dt,
            current_weekday,
        );
    let sanitized_schedule = crate::api::plugins::sanitize_public_discount_schedule(
        discount_schedule,
        global_discount_enabled,
        site_discount_enabled,
        global_discount,
        site_discount,
        current_dt,
    );

    let round4 = |v: f64| (v * 10000.0).round() / 10000.0;
    let mask = crate::relay::proxy::normalize_discount_mask(discount_type);
    let allow_level_disc = (mask & crate::relay::proxy::DISC_LEVEL) != 0;
    let allow_user_model_disc = (mask & crate::relay::proxy::DISC_USER_MODEL) != 0;
    let eff_user_level_discount = if allow_level_disc {
        user_level_discount
    } else {
        1.0
    };

    let user_res_floors = if is_seedance2 {
        crate::models::active_limited_resolution_site_floors(
            site_discount_enabled,
            site_discount,
            global_discount_enabled,
            discount_schedule,
            current_dt,
        )
    } else {
        None
    };
    let user_model_resolved = allow_user_model_disc
        .then(|| {
            crate::api::plugins::resolve_user_model_discount_for_model(
                user_model_discounts,
                mid,
                model_id,
                is_seedance2,
                site_discount_enabled,
                eff_site,
                user_res_floors.as_ref(),
                current_dt,
            )
        })
        .flatten();
    let user_model_discount = user_model_resolved.as_ref().map(|r| r.discount);
    let user_model_discount_limited = user_model_resolved.as_ref().is_some_and(|r| r.limited);
    let user_model_resolution_discounts = user_model_resolved
        .as_ref()
        .and_then(|r| r.resolution_discounts.clone());
    let user_model_discount_end_at = user_model_resolved.and_then(|r| r.end_at);

    // 常规非优惠时段下当前用户专属单模型折扣（按常规 site_discount 钳制）
    let regular_user_model_discount = allow_user_model_disc
        .then(|| {
            crate::api::plugins::resolve_user_model_discount_for_model(
                user_model_discounts,
                mid,
                model_id,
                is_seedance2,
                site_discount_enabled,
                site_discount,
                None,
                current_dt,
            )
            .map(|r| r.discount)
        })
        .flatten();

    // 1. 当前时刻本账号实际拿货倍率
    let min_eff = resolve_account_effective_discount_rate(
        mask,
        user_level_discount,
        user_model_discount,
        pub_global_en,
        pub_global,
        site_discount_enabled,
        eff_site,
    );

    // 2. 常规非分时段/非限时优惠时，本账号实际拿货倍率
    let regular_eff = resolve_account_effective_discount_rate(
        mask,
        user_level_discount,
        regular_user_model_discount,
        pub_global_en,
        pub_base_global,
        site_discount_enabled,
        site_discount,
    );

    // 3. 按当前账号真实拿货口径计算完整分时段/限时计划（`effective_discount_schedule`）及全周期峰值成本（`peak_effective_discount`）
    let mut peak_eff = min_eff.max(regular_eff);
    let mut effective_discount_schedule = String::new();
    let parsed_raw_sched = (!discount_schedule.trim().is_empty())
        .then(|| serde_json::from_str::<serde_json::Value>(discount_schedule).ok())
        .flatten();
    let active_limited_end = crate::models::active_limited_discount_end_at(
        global_discount_enabled,
        discount_schedule,
        current_dt,
        is_seedance2,
    );

    if let Some(lim_end) = active_limited_end {
        let mut lim_obj = serde_json::json!({
            "enabled": true,
        });
        if !lim_end.is_empty() {
            lim_obj["end_at"] = serde_json::json!(lim_end);
        }
        if is_seedance2 {
            let mut res_eff_map = serde_json::Map::new();
            let mut all_keys: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            if let Some(ref rm) = res_map_opt {
                all_keys.extend(rm.keys().cloned());
            }
            if let Some(ref um) = user_model_resolution_discounts {
                all_keys.extend(um.keys().cloned());
            }
            if mask == crate::relay::proxy::DISC_SITE_FLOOR {
                if let Some(ref fm) = user_res_floors {
                    all_keys.extend(fm.keys().cloned());
                }
            }
            for k in all_keys {
                let tier_global = res_map_opt
                    .as_ref()
                    .and_then(|m| m.get(&k).copied())
                    .unwrap_or(pub_base_global);
                let tier_user = user_model_resolution_discounts
                    .as_ref()
                    .and_then(|m| m.get(&k).copied())
                    .or(regular_user_model_discount);
                let tier_floor = user_res_floors
                    .as_ref()
                    .and_then(|fm| fm.get(&k).copied())
                    .unwrap_or(eff_site);
                let tier_eff = resolve_account_effective_discount_rate(
                    mask,
                    user_level_discount,
                    tier_user,
                    pub_global_en,
                    tier_global,
                    site_discount_enabled,
                    tier_floor,
                );
                peak_eff = peak_eff.max(tier_eff);
                res_eff_map.insert(k, serde_json::json!(round4(tier_eff)));
            }
            if !res_eff_map.is_empty() {
                lim_obj["resolution_discounts"] = serde_json::Value::Object(res_eff_map);
                effective_discount_schedule = serde_json::json!({
                    "enabled": false,
                    "timezone": site_tz_name,
                    "limited": lim_obj,
                })
                .to_string();
            }
        } else {
            lim_obj["discount"] = serde_json::json!(round4(min_eff));
            effective_discount_schedule = serde_json::json!({
                "enabled": false,
                "timezone": site_tz_name,
                "limited": lim_obj,
            })
            .to_string();
        }
    } else if global_discount_enabled == 1
        && !crate::models::discount_slots_expired_at(discount_schedule, current_dt)
    {
        if let Some(raw_val) = parsed_raw_sched.as_ref() {
            if raw_val.get("enabled").and_then(serde_json::Value::as_bool) == Some(true) {
                if let Some(slots) = raw_val
                    .get("slots")
                    .and_then(serde_json::Value::as_array)
                    .filter(|s| !s.is_empty())
                {
                    let mut eff_slots: Vec<serde_json::Value> = Vec::with_capacity(slots.len());
                    let mut has_diff_slot = false;
                    for s in slots {
                        let slot_g = s
                            .get("global_discount")
                            .and_then(serde_json::Value::as_f64)
                            .filter(|x| x.is_finite() && *x >= 0.0)
                            .unwrap_or(global_discount);
                        let slot_s = s
                            .get("site_discount")
                            .and_then(serde_json::Value::as_f64)
                            .filter(|x| x.is_finite() && *x >= 0.0)
                            .unwrap_or(site_discount);
                        let slot_user = allow_user_model_disc
                            .then(|| {
                                crate::api::plugins::resolve_user_model_discount_for_model(
                                    user_model_discounts,
                                    mid,
                                    model_id,
                                    is_seedance2,
                                    site_discount_enabled,
                                    slot_s,
                                    None,
                                    current_dt,
                                )
                                .map(|r| r.discount)
                            })
                            .flatten();
                        let slot_eff = resolve_account_effective_discount_rate(
                            mask,
                            user_level_discount,
                            slot_user,
                            1,
                            slot_g,
                            site_discount_enabled,
                            slot_s,
                        );
                        peak_eff = peak_eff.max(slot_eff);
                        if (slot_eff - regular_eff).abs() > 1e-6 {
                            has_diff_slot = true;
                        }
                        eff_slots.push(serde_json::json!({
                            "all_day": s.get("all_day").and_then(serde_json::Value::as_bool).unwrap_or(false),
                            "start": s.get("start").and_then(serde_json::Value::as_str).unwrap_or(""),
                            "end": s.get("end").and_then(serde_json::Value::as_str).unwrap_or(""),
                            "days": s.get("days").cloned().unwrap_or_else(|| serde_json::json!([])),
                            "global_discount": round4(slot_eff),
                        }));
                    }
                    if has_diff_slot && !eff_slots.is_empty() {
                        let mut sched_obj = serde_json::json!({
                            "enabled": true,
                            "timezone": site_tz_name,
                            "slots": eff_slots,
                        });
                        if let Some(end_at) = raw_val
                            .get("end_at")
                            .and_then(serde_json::Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            sched_obj["end_at"] = serde_json::json!(end_at);
                        }
                        effective_discount_schedule = sched_obj.to_string();
                    }
                }
            }
        }
    } else if is_seedance2 {
        // 即使上游未开全站限时，但对当前用户单独配置了分辨率专属折扣时，按有限期/长期限时表暴露给下游同步
        if let Some(ref um) = user_model_resolution_discounts {
            if !um.is_empty() {
                let mut res_eff_map = serde_json::Map::new();
                for (k, &v) in um {
                    let tier_eff = resolve_account_effective_discount_rate(
                        mask,
                        user_level_discount,
                        Some(v),
                        pub_global_en,
                        pub_base_global,
                        site_discount_enabled,
                        site_discount,
                    );
                    peak_eff = peak_eff.max(tier_eff);
                    res_eff_map.insert(k.clone(), serde_json::json!(round4(tier_eff)));
                }
                let mut lim_obj = serde_json::json!({
                    "enabled": true,
                    "resolution_discounts": res_eff_map,
                });
                if let Some(ref end_at) = user_model_discount_end_at {
                    if !end_at.trim().is_empty() {
                        lim_obj["end_at"] = serde_json::json!(end_at.trim());
                    }
                }
                effective_discount_schedule = serde_json::json!({
                    "enabled": false,
                    "timezone": site_tz_name,
                    "limited": lim_obj,
                })
                .to_string();
            }
        }
    }

    (
        serde_json::json!({
            "global_discount_enabled": pub_global_en,
            "global_discount": round4(pub_global),
            "base_global_discount": if global_discount_enabled == 1 && schedule_on {
                serde_json::json!(round4(pub_base_global))
            } else {
                serde_json::Value::Null
            },
            "discount_schedule": sanitized_schedule,
            "effective_discount_schedule": effective_discount_schedule,
            "resolution_discounts": res_map_opt,
            "user_level_discount": round4(eff_user_level_discount),
            "user_model_discount": user_model_discount,
            "user_model_discount_limited": user_model_discount_limited,
            "user_model_resolution_discounts": user_model_resolution_discounts,
            "user_model_discount_end_at": user_model_discount_end_at,
            "effective_discount": round4(min_eff),
            "regular_effective_discount": round4(regular_eff),
            "peak_effective_discount": round4(peak_eff),
            "site_timezone": site_tz_name,
        }),
        pub_global,
        eff_site,
    )
}

/// 兼容中英文模型分类筛选（匹配站点中文分类名、model_types.name_en 及常见英文别名）
fn matches_open_model_category(category: &str, category_en: &str, filter_lower: &str) -> bool {
    if filter_lower.is_empty() {
        return true;
    }
    let cat_lower = category.trim().to_lowercase();
    let en_lower = category_en.trim().to_lowercase();
    if cat_lower == filter_lower || (!en_lower.is_empty() && en_lower == filter_lower) {
        return true;
    }
    match filter_lower {
        "chat" => cat_lower == "聊天",
        "image" => cat_lower == "图片",
        "video" => cat_lower == "视频",
        "audio" => cat_lower == "音频",
        "embedding" | "embeddings" => cat_lower == "向量",
        "rerank" => cat_lower == "排序",
        _ => false,
    }
}

/// 获取当前用户可见且具备可用渠道支撑的已上架模型列表（包含计费定价、站点折扣、当前用户个人模型折扣及可选价格变动历史）
async fn open_list_models(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Query(query): Query<OpenListModelsQuery>,
) -> AppResult<Json<serde_json::Value>> {
    use chrono::Datelike;

    let access_ctx =
        load_accessible_models_for_user(&state, &ctx.user_id, query.refresh == 1).await?;
    if access_ctx.visible_indices.is_empty() {
        return Ok(Json(serde_json::json!({
            "data": [],
            "total": 0_i64
        })));
    }

    let requested_mids: Vec<&str> = query
        .mids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(200)
        .collect();
    let target_mid = query.mid.as_deref().map(str::trim).unwrap_or("");
    let target_model_id = query.model_id.as_deref().map(str::trim).unwrap_or("");
    let kw = query
        .keyword
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_lowercase();
    let cat_filter = query
        .category
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_lowercase();

    let filtered_models: Vec<&OpenModelRow> = access_ctx
        .visible_indices
        .iter()
        .map(|&idx| &access_ctx.catalog.models[idx])
        .filter(|m| {
            if !requested_mids.is_empty()
                && !requested_mids.iter().any(|k| matches_open_model_mid(m, k))
            {
                return false;
            }
            if !target_mid.is_empty() && !matches_open_model_mid(m, target_mid) {
                return false;
            }
            if !target_model_id.is_empty() && !m.model_id.eq_ignore_ascii_case(target_model_id) {
                return false;
            }
            if !kw.is_empty()
                && !m.model_id.to_lowercase().contains(&kw)
                && !m.mid.to_lowercase().contains(&kw)
                && !m.name.to_lowercase().contains(&kw)
                && !m.original_id.to_lowercase().contains(&kw)
            {
                return false;
            }
            if !matches_open_model_category(&m.category, &m.category_en, &cat_filter) {
                return false;
            }
            true
        })
        .collect();

    let billing_map = &access_ctx.catalog.billing_rules;
    let (tz, show_tz) = load_site_time_format_ctx(&state.db).await;

    let mut history_by_model_id: std::collections::HashMap<i64, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
    if query.include_price_history == 1 && !filtered_models.is_empty() {
        let per_model_limit = query.history_limit.unwrap_or(10).clamp(1, 50) as usize;
        let model_ids: Vec<i64> = filtered_models.iter().map(|m| m.id).collect();
        let total_limit = ((model_ids.len() * per_model_limit) as i64).clamp(1, 200);
        let history_items = crate::api::plugins::query_price_history_for_model_ids(
            &state.db.pool,
            &model_ids,
            None,
            total_limit,
        )
        .await?;
        for mut item in history_items {
            let Some(mid_id) = item.get("model_id").and_then(serde_json::Value::as_i64) else {
                continue;
            };
            let bucket = history_by_model_id.entry(mid_id).or_default();
            if bucket.len() < per_model_limit {
                format_price_history_item_for_site(&mut item, tz, show_tz);
                bucket.push(item);
            }
        }
    }

    let local_now = chrono::Utc::now().with_timezone(&tz);
    let current_dt = local_now.naive_local();
    let current_weekday = local_now.weekday();

    let mut models: Vec<serde_json::Value> = Vec::with_capacity(filtered_models.len());
    for row in filtered_models {
        let billing_json = row
            .billing_rule_id
            .and_then(|bid| billing_map.get(&bid))
            .map(|b| {
                serde_json::json!({
                    "pid": b.pid,
                    "name": b.name,
                    "billing_type": b.billing_type,
                    "billing_rule": b.billing_rule,
                    "prompt_rate": b.prompt_rate,
                    "completion_rate": b.completion_rate,
                    "cached_rate": b.cached_rate,
                    "claude_cache_creation_rate": b.claude_cache_creation_rate,
                    "claude_cache_read_rate": b.claude_cache_read_rate,
                    "fixed_rate": b.fixed_rate,
                    "duration_rate": b.duration_rate,
                    "pricing_tiers": b.pricing_tiers,
                    "extended_config": crate::api::plugins::sanitize_public_extended_config(&b.extended_config),
                })
            })
            .unwrap_or(serde_json::Value::Null);

        let forward_rules_json: Vec<serde_json::Value> =
            serde_json::from_str::<Vec<i64>>(&row.forward_rule_ids)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|fid| access_ctx.catalog.forward_rules.get(&fid))
                .filter(|(eid, name)| !eid.trim().is_empty() || !name.trim().is_empty())
                .map(|(eid, name)| {
                    serde_json::json!({
                        "eid": eid,
                        "name": name,
                    })
                })
                .collect();

        let is_seedance2 = billing_json
            .get("billing_rule")
            .and_then(serde_json::Value::as_str)
            == Some("seedance2.0");
        let (mut discounts_json, pub_global_now, eff_site_now) =
            compute_open_model_discount_summary(
                row.site_discount,
                row.global_discount,
                row.site_discount_enabled,
                row.global_discount_enabled,
                &row.discount_schedule,
                access_ctx.user_level_discount,
                access_ctx.discount_type,
                &access_ctx.user_model_discounts,
                &row.mid,
                &row.model_id,
                is_seedance2,
                current_dt,
                current_weekday,
                tz.name(),
            );
        let pub_cache_read_global =
            crate::api::plugins::resolve_public_cache_read_global_discount(
                eff_site_now,
                pub_global_now,
                row.cache_read_site_discount,
                row.cache_read_site_discount_enabled,
                row.cache_read_global_discount,
                row.cache_read_global_discount_enabled,
                row.site_discount_enabled,
                row.global_discount_enabled,
            );
        let cache_read_floor = if row.cache_read_site_discount_enabled == 1 {
            crate::models::normalize_positive_discount(row.cache_read_site_discount)
        } else {
            eff_site_now
        };
        let disc_mask = crate::relay::proxy::normalize_discount_mask(access_ctx.discount_type);
        let (cache_read_umd, explicit_cr_umd, cr_end_at) =
            if (disc_mask & crate::relay::proxy::DISC_USER_MODEL) != 0 {
                crate::api::plugins::resolve_user_model_cache_read_discount_for_model(
                    &access_ctx.user_model_discounts,
                    &row.mid,
                    &row.model_id,
                    row.site_discount_enabled,
                    cache_read_floor,
                    current_dt,
                )
            } else {
                (None, None, None)
            };
        if let Some(explicit_cr_umd) = explicit_cr_umd {
            discounts_json["user_model_cache_read_discount"] =
                serde_json::json!((explicit_cr_umd * 10000.0).round() / 10000.0);
            if discounts_json
                .get("user_model_discount_end_at")
                .is_none_or(serde_json::Value::is_null)
            {
                if let Some(end_at) = cr_end_at {
                    discounts_json["user_model_discount_end_at"] = serde_json::json!(end_at);
                }
            }
        }
        let cache_read_eff = resolve_account_effective_discount_rate(
            disc_mask,
            access_ctx.user_level_discount,
            cache_read_umd,
            row.global_discount_enabled,
            pub_cache_read_global,
            row.site_discount_enabled,
            cache_read_floor,
        );
        discounts_json["cache_read_global_discount"] =
            serde_json::json!((pub_cache_read_global * 10000.0).round() / 10000.0);
        discounts_json["cache_read_effective_discount"] =
            serde_json::json!((cache_read_eff * 10000.0).round() / 10000.0);

        let mut item = serde_json::json!({
            "mid": row.mid,
            "model_id": row.model_id,
            "original_id": row.original_id,
            "display_name": row.name,
            "category": row.category,
            "provider": row.provider_name,
            "api_provider": row.api_provider_name,
            "pre_deduction": row.pre_deduction,
            "logo": row.logo,
            "description": row.description,
            "feature_attributes": row.feature_attributes,
            "sort_order": row.sort_order,
            "forward_rules": forward_rules_json,
            "billing_invalid": billing_json.is_null(),
            "billing": billing_json,
            "discounts": discounts_json,
        });
        if query.include_price_history == 1 {
            item["price_history"] = serde_json::json!(
                history_by_model_id.remove(&row.id).unwrap_or_default()
            );
        }
        models.push(item);
    }

    let total = models.len() as i64;
    Ok(Json(serde_json::json!({
        "data": models,
        "total": total
    })))
}

#[inline]
fn matches_open_model_mid(m: &OpenModelRow, mid: &str) -> bool {
    !mid.is_empty() && m.mid.eq_ignore_ascii_case(mid)
}

#[inline]
fn matches_open_model_key(m: &OpenModelRow, key: &str) -> bool {
    m.mid.eq_ignore_ascii_case(key)
        || m.model_id.eq_ignore_ascii_case(key)
        || (!m.original_id.is_empty() && m.original_id.eq_ignore_ascii_case(key))
        || m.name.eq_ignore_ascii_case(key)
}

async fn resolve_and_query_open_price_history(
    state: &AppState,
    user_id: &str,
    mid_filter: Option<&str>,
    mids_filter: Option<&str>,
    model_id_filter: Option<&str>,
    change_type: Option<&str>,
    limit: Option<i64>,
) -> AppResult<Json<serde_json::Value>> {
    let access_ctx = load_accessible_models_for_user(state, user_id, false).await?;
    let requested_mids: Vec<&str> = mids_filter
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(200)
        .collect();
    let target_mid = mid_filter.map(str::trim).unwrap_or("");
    let target_model_key = model_id_filter.map(str::trim).unwrap_or("");

    let allowed_ids: Vec<i64> = access_ctx
        .visible_indices
        .iter()
        .map(|&idx| &access_ctx.catalog.models[idx])
        .filter(|m| {
            if !requested_mids.is_empty() {
                requested_mids.iter().any(|k| matches_open_model_mid(m, k))
            } else if !target_mid.is_empty() {
                matches_open_model_mid(m, target_mid)
            } else if !target_model_key.is_empty() {
                matches_open_model_key(m, target_model_key)
            } else {
                true
            }
        })
        .map(|m| m.id)
        .collect();

    if allowed_ids.is_empty() {
        return Ok(Json(serde_json::json!({
            "items": [],
            "total": 0_i64
        })));
    }

    let clamped_limit = limit.unwrap_or(50).clamp(1, 200);
    let (tz, show_tz) = load_site_time_format_ctx(&state.db).await;
    let mut items = crate::api::plugins::query_price_history_for_model_ids(
        &state.db.pool,
        &allowed_ids,
        change_type,
        clamped_limit,
    )
    .await?;
    for item in &mut items {
        format_price_history_item_for_site(item, tz, show_tz);
    }
    let total = items.len() as i64;
    Ok(Json(serde_json::json!({
        "items": items,
        "total": total
    })))
}

/// 获取可见模型的价格/折扣变动历史（支持按 `mid`、`mids`、`model_id`、`change_type`、`limit` 筛选）
async fn open_model_price_history(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Query(query): Query<OpenModelPriceHistoryQuery>,
) -> AppResult<Json<serde_json::Value>> {
    resolve_and_query_open_price_history(
        &state,
        &ctx.user_id,
        query.mid.as_deref(),
        query.mids.as_deref(),
        query.model_id.as_deref(),
        query.change_type.as_deref(),
        query.limit,
    )
    .await
}

/// 按模型唯一标识 `mid` 获取单个模型的价格/折扣变动历史
async fn open_model_price_history_by_mid(
    State(state): State<Arc<AppState>>,
    Extension(ctx): Extension<AccountApiContext>,
    Path(mid): Path<String>,
    Query(query): Query<OpenModelPriceHistoryQuery>,
) -> AppResult<Json<serde_json::Value>> {
    resolve_and_query_open_price_history(
        &state,
        &ctx.user_id,
        Some(&mid),
        None,
        None,
        query.change_type.as_deref(),
        query.limit,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_key_generation_and_masking_hides_middle() {
        let key1 = generate_account_api_key();
        let key2 = generate_account_api_key();
        assert!((ACCOUNT_KEY_MIN_LEN..=ACCOUNT_KEY_MAX_LEN).contains(&key1.len()));
        assert!((ACCOUNT_KEY_MIN_LEN..=ACCOUNT_KEY_MAX_LEN).contains(&key2.len()));
        assert!(key1.chars().all(|c| c.is_ascii_alphanumeric()));
        assert!(!key1.starts_with("tb_acct_"));
        assert_ne!(key1, key2);
        assert_ne!(&key1[..8], &key2[..8]);

        let distinct_lens: std::collections::HashSet<usize> = (0..32)
            .map(|_| generate_account_api_key().len())
            .collect();
        assert!(distinct_lens.len() > 1);

        let (prefix, masked) = mask_account_key(&key1);
        assert_eq!(prefix, &key1[..8]);
        assert!(masked.starts_with(&key1[..8]));
        assert!(masked.ends_with(&key1[key1.len() - 4..]));
        assert!(masked.contains("****"));
        assert_ne!(masked, key1);

        let legacy = "tb_acct_0123456789abcdef0123456789abcdef0123456789abcdef";
        let (legacy_prefix, legacy_masked) = mask_account_key(legacy);
        assert_eq!(legacy_prefix, "tb_acct_0123");
        assert_eq!(legacy_masked, "tb_acct_0123****cdef");
    }

    #[test]
    fn token_key_masking_always_hides_raw_secret() {
        let sk = format!("{}{}", "sk-", "1234567890abcdefghijklmnopqrstuvwxyzABCD");
        let masked = crate::api::tokens::mask_token_key(&sk);
        assert!(masked.starts_with("sk-1234"));
        assert!(masked.ends_with("ABCD"));
        assert!(masked.contains("****"));
        assert!(!masked.contains("890abcdefgh"));
    }

    #[test]
    fn sha256_hash_is_deterministic_and_irreversible() {
        let raw = "tb_acct_0123456789abcdef0123456789abcdef0123456789abcdef";
        let h1 = sha256_hex(raw);
        let h2 = sha256_hex(raw);
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);
        assert_ne!(h1, raw);
    }

    #[test]
    fn ip_whitelist_checks_correctly() {
        assert!(is_ip_allowed_for_account_key("", "203.0.113.5"));
        assert!(is_ip_allowed_for_account_key("1.1.1.1, 203.0.113.5", "203.0.113.5"));
        assert!(is_ip_allowed_for_account_key("10.0.0.0/8, 192.168.1.0/24", "10.9.8.7"));
        assert!(!is_ip_allowed_for_account_key("1.1.1.1, 8.8.8.8", "203.0.113.5"));
        assert!(is_ip_allowed_for_account_key("*", "203.0.113.5"));
    }

    #[test]
    fn user_level_permission_matches_all_none_or_group_or_id() {
        assert!(is_user_level_permitted("all", "user", "default", Some(1)));
        assert!(!is_user_level_permitted("", "user", "default", Some(1)));
        assert!(!is_user_level_permitted("admin", "user", "default", Some(1)));
        assert!(is_user_level_permitted("admin", "admin", "default", Some(1)));
        assert!(!is_user_level_permitted("none", "user", "default", Some(1)));
        assert!(is_user_level_permitted("none", "admin", "default", Some(1)));
        assert!(is_user_level_permitted("vip,3", "user", "vip", Some(2)));
        assert!(is_user_level_permitted("vip,3", "user", "normal", Some(3)));
        assert!(!is_user_level_permitted("vip,3", "user", "normal", Some(2)));
    }

    #[test]
    fn expire_days_validation_bounds_checked() {
        let shanghai = chrono_tz::Asia::Shanghai;
        assert!(resolve_expires_at_input(None, Some(0), shanghai).is_err());
        assert!(resolve_expires_at_input(None, Some(-5), shanghai).is_err());
        assert!(resolve_expires_at_input(None, Some(40000), shanghai).is_err());
        assert!(resolve_expires_at_input(Some("2027-01-01T00:00:00Z"), Some(30), shanghai).is_err());
        assert!(resolve_token_expires_string_for_core(
            Some(Some("2027-01-01T00:00:00Z".to_string())),
            Some(30),
            shanghai,
        )
        .is_err());
        assert!(resolve_expires_at_input(None, Some(30), shanghai)
            .unwrap()
            .is_some());
        assert!(resolve_expires_at_input(Some("permanent"), None, shanghai)
            .unwrap()
            .is_none());
    }

    #[test]
    fn site_timezone_formatting_and_expires_roundtrip_match_site_rules() {
        let shanghai = chrono_tz::Asia::Shanghai;
        let utc_tz = chrono_tz::UTC;
        let kolkata = chrono_tz::Asia::Kolkata;

        let formatted_with_suffix =
            format_raw_ts_for_site("2026-11-14T17:08:26.123Z", shanghai, true);
        assert_eq!(formatted_with_suffix, "2026-11-15 01:08:26 (UTC+8)");

        let formatted_without_suffix =
            format_raw_ts_for_site("2026-11-14T17:08:26.123Z", shanghai, false);
        assert_eq!(formatted_without_suffix, "2026-11-15 01:08:26");

        assert_eq!(
            format_raw_ts_for_site("2026-11-14T17:08:26Z", utc_tz, true),
            "2026-11-14 17:08:26 (UTC+0)"
        );
        assert_eq!(
            format_raw_ts_for_site("2026-11-14T12:00:00Z", kolkata, true),
            "2026-11-14 17:30:00 (UTC+5:30)"
        );

        // 纯日期按站点运营时区当天 23:59:59 解释，输出回显不再偏移 8 小时
        let from_date = resolve_expires_at_input(Some("2026-12-31"), None, shanghai)
            .unwrap()
            .unwrap();
        assert_eq!(from_date.as_str(), "2026-12-31T15:59:59.000Z");
        assert_eq!(
            format_raw_ts_for_site(from_date.as_str(), shanghai, true),
            "2026-12-31 23:59:59 (UTC+8)"
        );

        // 带 (UTC+8) 后缀或无后缀墙钟均可无损回写
        let roundtrip_with_suffix =
            resolve_expires_at_input(Some("2026-12-31 23:59:59 (UTC+8)"), None, shanghai)
                .unwrap()
                .unwrap();
        assert_eq!(roundtrip_with_suffix.as_str(), "2026-12-31T15:59:59.000Z");

        let roundtrip_wall = resolve_expires_at_input(Some("2026-12-31 23:59:59"), None, shanghai)
            .unwrap()
            .unwrap();
        assert_eq!(roundtrip_wall.as_str(), "2026-12-31T15:59:59.000Z");
    }

    #[test]
    fn open_model_discount_summary_respects_user_discount_and_site_floor() {
        let dt = chrono::NaiveDate::from_ymd_opt(2026, 11, 14)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let user_discs = crate::api::plugins::parse_user_model_discounts_map(Some(
            r#"{"m_alpha": 0.4, "gpt-4o": 0.55}"#,
        ));

        // 1. 用户的单模型折扣低于全站限价底价 (0.4 < 0.6)，强制保底 0.6 且标记 limited
        let (clamped, ..) = compute_open_model_discount_summary(
            0.6,
            0.8,
            1,
            1,
            "",
            0.9,
            crate::relay::proxy::DISC_V2_FLAG
                | crate::relay::proxy::DISC_LEVEL
                | crate::relay::proxy::DISC_USER_MODEL
                | crate::relay::proxy::DISC_GLOBAL,
            &user_discs,
            "m_alpha",
            "alpha-pro",
            false,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(clamped["global_discount"], 0.8);
        assert_eq!(clamped["user_model_discount"], 0.6);
        assert_eq!(clamped["user_model_discount_limited"], true);
        assert_eq!(clamped["effective_discount"], 0.6);
        assert_eq!(clamped["regular_effective_discount"], 0.6);
        assert_eq!(clamped["peak_effective_discount"], 0.6);

        // 2. 无底价违规时完整显示用户单独折扣 0.55，优于全站 0.8 与等级 0.9
        let (direct, ..) = compute_open_model_discount_summary(
            0.4,
            0.8,
            1,
            1,
            "",
            0.9,
            crate::relay::proxy::DISC_V2_FLAG
                | crate::relay::proxy::DISC_LEVEL
                | crate::relay::proxy::DISC_USER_MODEL
                | crate::relay::proxy::DISC_GLOBAL,
            &user_discs,
            "m_other",
            "gpt-4o",
            false,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(direct["user_model_discount"], 0.55);
        assert_eq!(direct["user_model_discount_limited"], false);
        assert_eq!(direct["effective_discount"], 0.55);

        // 3. 未给当前用户配置单独折扣时返回 null
        let (none, ..) = compute_open_model_discount_summary(
            0.4,
            0.8,
            1,
            1,
            "",
            0.9,
            crate::relay::proxy::DISC_V2_FLAG
                | crate::relay::proxy::DISC_LEVEL
                | crate::relay::proxy::DISC_USER_MODEL
                | crate::relay::proxy::DISC_GLOBAL,
            &user_discs,
            "m_plain",
            "claude-sonnet",
            false,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert!(none["user_model_discount"].is_null());
        assert_eq!(none["effective_discount"], 0.8);

        // 4. 上游分时段优惠：夜间 00:00~08:00 为 0.5x，白天常规 1.0x，账户等级 0.8x
        //    夜间生效拿货 0.5x，但常规拿货与峰值成本恒为 0.8x，且下发按本账号口径算好的 effective_discount_schedule
        let night_dt = chrono::NaiveDate::from_ymd_opt(2026, 11, 14)
            .unwrap()
            .and_hms_opt(2, 0, 0)
            .unwrap();
        let sched = r#"{"enabled":true,"end_at":"2026-12-31 23:59:59","slots":[{"start":"00:00","end":"08:00","days":[1,2,3,4,5,6,7],"global_discount":0.5,"site_discount":0.45}]}"#;
        let (slotted, ..) = compute_open_model_discount_summary(
            0.7,
            1.0,
            1,
            1,
            sched,
            0.8,
            crate::relay::proxy::DISC_V2_FLAG
                | crate::relay::proxy::DISC_LEVEL
                | crate::relay::proxy::DISC_USER_MODEL
                | crate::relay::proxy::DISC_GLOBAL,
            &user_discs,
            "m_slot",
            "deepseek-r1",
            false,
            night_dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(slotted["effective_discount"], 0.5);
        assert_eq!(slotted["regular_effective_discount"], 0.8);
        assert_eq!(slotted["peak_effective_discount"], 0.8);
        assert_eq!(slotted["site_timezone"], "Asia/Shanghai");
        let eff_sched: serde_json::Value =
            serde_json::from_str(slotted["effective_discount_schedule"].as_str().unwrap()).unwrap();
        assert_eq!(eff_sched["enabled"], true);
        assert_eq!(eff_sched["end_at"], "2026-12-31 23:59:59");
        assert_eq!(eff_sched["slots"][0]["global_discount"], 0.5);

        // 5. 上游 Seedance 2.0 限时分辨率折扣：按每个分辨率档位下发账户实际拿货倍率
        let limited_sched = r#"{"enabled":false,"limited":{"enabled":true,"end_at":"2026-12-01 00:00:00","resolution_discounts":{"480p":0.5,"720p":0.7},"resolution_site_discounts":{"480p":0.45,"720p":0.65}}}"#;
        let (lim, ..) = compute_open_model_discount_summary(
            0.8,
            1.0,
            1,
            1,
            limited_sched,
            0.9,
            crate::relay::proxy::DISC_V2_FLAG
                | crate::relay::proxy::DISC_LEVEL
                | crate::relay::proxy::DISC_USER_MODEL
                | crate::relay::proxy::DISC_GLOBAL,
            &user_discs,
            "m_sd2",
            "seedance-2.0",
            true,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(lim["regular_effective_discount"], 0.9);
        assert_eq!(lim["peak_effective_discount"], 0.9);
        let lim_sched: serde_json::Value =
            serde_json::from_str(lim["effective_discount_schedule"].as_str().unwrap()).unwrap();
        assert_eq!(lim_sched["limited"]["enabled"], true);
        assert_eq!(lim_sched["limited"]["end_at"], "2026-12-01 00:00:00");
        assert_eq!(lim_sched["limited"]["resolution_discounts"]["480p"], 0.5);
        assert_eq!(lim_sched["limited"]["resolution_discounts"]["720p"], 0.7);

        // 6. 等级掩码未勾选等级/专属/全站折扣时，与 Relay 结算同源回退 1.0x 原价，绝不虚报未生效折扣
        let (no_disc_mask, ..) = compute_open_model_discount_summary(
            0.4,
            0.5,
            1,
            1,
            "",
            0.7,
            crate::relay::proxy::DISC_V2_FLAG,
            &user_discs,
            "m_other",
            "gpt-4o",
            false,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(no_disc_mask["user_level_discount"], 1.0);
        assert!(no_disc_mask["user_model_discount"].is_null());
        assert_eq!(no_disc_mask["effective_discount"], 1.0);
        assert_eq!(no_disc_mask["regular_effective_discount"], 1.0);
        assert_eq!(no_disc_mask["peak_effective_discount"], 1.0);

        // 7. 单选「模型站点折扣限价」（DISC_SITE_FLOOR）：
        //    开启 API 折扣限价按限价（含 Seedance 2 分辨率活动限价与缓存读取独立限价）；未开限价按全站折扣或 1.0 原价
        let site_floor_dt = crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_SITE_FLOOR;
        let (sf_sd2, ..) = compute_open_model_discount_summary(
            0.8,
            1.0,
            1,
            1,
            limited_sched,
            0.3,
            site_floor_dt,
            &user_discs,
            "m_alpha",
            "seedance-2.0",
            true,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(sf_sd2["user_level_discount"], 1.0);
        assert!(sf_sd2["user_model_discount"].is_null());
        assert_eq!(sf_sd2["regular_effective_discount"], 0.8);
        assert_eq!(sf_sd2["peak_effective_discount"], 0.8);
        let sf_sched: serde_json::Value =
            serde_json::from_str(sf_sd2["effective_discount_schedule"].as_str().unwrap()).unwrap();
        assert_eq!(sf_sched["limited"]["resolution_discounts"]["480p"], 0.45);
        assert_eq!(sf_sched["limited"]["resolution_discounts"]["720p"], 0.65);

        // 未开启 API 折扣限价：开启全站折扣走全站折扣，未开启走 1.0 原价
        let (sf_no_floor_global, ..) = compute_open_model_discount_summary(
            0.5,
            0.85,
            0,
            1,
            "",
            0.3,
            site_floor_dt,
            &user_discs,
            "m_alpha",
            "gpt-4o",
            false,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(sf_no_floor_global["effective_discount"], 0.85);
        let (sf_no_floor_plain, ..) = compute_open_model_discount_summary(
            0.5,
            0.85,
            0,
            0,
            "",
            0.3,
            site_floor_dt,
            &user_discs,
            "m_alpha",
            "gpt-4o",
            false,
            dt,
            chrono::Weekday::Sat,
            "Asia/Shanghai",
        );
        assert_eq!(sf_no_floor_plain["effective_discount"], 1.0);
        // 缓存读取独立限价同步生效
        assert_eq!(
            resolve_account_effective_discount_rate(
                crate::relay::proxy::DISC_SITE_FLOOR,
                0.3,
                Some(0.2),
                1,
                0.85,
                1,
                0.92,
            ),
            0.92
        );
    }

    #[test]
    fn open_api_balance_concurrency_tiers_and_raii_guard_enforce_limits() {
        use crate::models::{InflightCategoryLimit, InflightTier};

        // 1. 开关关闭时：正常与零余额不限制，总可用资金 < 0 或现金穿仓（即使赠金为正）强制 1 路串行
        let disabled = InflightCategoryLimit {
            enabled: false,
            tiers: vec![InflightTier {
                max_available: Some(20.0),
                max_inflight: 1,
            }],
        }
        .prepared();
        assert_eq!(resolve_open_api_max_inflight(&disabled, 100.0, false), None);
        assert_eq!(resolve_open_api_max_inflight(&disabled, 0.0, false), None);
        assert_eq!(
            resolve_open_api_max_inflight(&disabled, -5.0, false),
            Some(1)
        );
        assert_eq!(
            resolve_open_api_max_inflight(&disabled, 100.0, true),
            Some(1)
        );

        // 2. 开关开启时：无序输入自动按阈值升序 + 其余留空置底；<=0 或现金穿仓收敛 1 路，不同余额给不同并发数，0=不限制
        let enabled = InflightCategoryLimit {
            enabled: true,
            tiers: vec![
                InflightTier {
                    max_available: None,
                    max_inflight: 10,
                },
                InflightTier {
                    max_available: Some(50.0),
                    max_inflight: 3,
                },
                InflightTier {
                    max_available: Some(20.0),
                    max_inflight: 2,
                },
            ],
        }
        .prepared();
        assert_eq!(
            resolve_open_api_max_inflight(&enabled, -10.0, false),
            Some(1)
        );
        assert_eq!(resolve_open_api_max_inflight(&enabled, 0.0, false), Some(1));
        assert_eq!(
            resolve_open_api_max_inflight(&enabled, 10.0, false),
            Some(2)
        );
        assert_eq!(
            resolve_open_api_max_inflight(&enabled, 35.0, false),
            Some(3)
        );
        assert_eq!(
            resolve_open_api_max_inflight(&enabled, 200.0, false),
            Some(10)
        );
        assert_eq!(
            resolve_open_api_max_inflight(&enabled, 200.0, true),
            Some(1)
        );

        let unlimited_high = InflightCategoryLimit {
            enabled: true,
            tiers: vec![
                InflightTier {
                    max_available: Some(20.0),
                    max_inflight: 1,
                },
                InflightTier {
                    max_available: None,
                    max_inflight: 0,
                },
            ],
        }
        .prepared();
        assert_eq!(
            resolve_open_api_max_inflight(&unlimited_high, 50.0, false),
            None
        );
        assert_eq!(
            resolve_open_api_max_inflight(&unlimited_high, 50.0, true),
            Some(1)
        );

        // 3. RAII 槽位守卫：达到并发上限精准拦截，Drop 释放后自动恢复并回收空键
        let map: dashmap::DashMap<String, Vec<(u64, std::time::Instant)>> =
            dashmap::DashMap::new();
        let g1 = try_acquire_inflight_in_map(&map, "u_test", 2);
        let g2 = try_acquire_inflight_in_map(&map, "u_test", 2);
        assert!(g1.is_some() && g2.is_some());
        assert!(try_acquire_inflight_in_map(&map, "u_test", 2).is_none());
        // 不同账户并发池互不影响
        let g_other = try_acquire_inflight_in_map(&map, "u_other", 1);
        assert!(g_other.is_some());

        drop(g1);
        let g3 = try_acquire_inflight_in_map(&map, "u_test", 2);
        assert!(g3.is_some());
        drop(g2);
        drop(g3);
        drop(g_other);
        assert!(map.is_empty());
    }

    #[test]
    fn account_key_touch_cooldown_throttles_bursts_and_multi_ip() {
        let map: dashmap::DashMap<i64, std::time::Instant> = dashmap::DashMap::new();
        let cooldown = std::time::Duration::from_secs(60);
        let t0 = std::time::Instant::now();
        assert!(try_claim_account_key_touch_in_map(&map, 42, t0, cooldown));
        assert!(!try_claim_account_key_touch_in_map(
            &map,
            42,
            t0 + std::time::Duration::from_secs(10),
            cooldown
        ));
        assert!(try_claim_account_key_touch_in_map(
            &map,
            42,
            t0 + std::time::Duration::from_secs(61),
            cooldown
        ));
        assert!(try_claim_account_key_touch_in_map(&map, 43, t0, cooldown));
    }

    #[test]
    fn open_account_payload_strictly_separates_user_info_from_wallet() {
        let normal = build_open_account_payload(
            "u_uuid_1",
            "10086",
            "alice",
            Some("Alice"),
            "vip",
            Some("VIP 1"),
            0.85,
            1,
            1,
            Some("Asia/Shanghai"),
            Some("zh"),
            "2026-11-01 10:00:00 (UTC+8)",
            "DemoSite",
        );
        assert_eq!(normal["uid"], "10086");
        assert!(normal.get("id").is_none());
        assert!(normal.get("user_id").is_none());
        assert!(normal.get("balance").is_none());
        assert!(normal.get("available_funds").is_none());
        assert!(normal.get("currency").is_none());
        assert_eq!(normal["level_discount"], 0.85);
        assert_eq!(normal["totp_enabled"], 1);

        let fallback_uid = build_open_account_payload(
            "u_uuid_2",
            "",
            "bob",
            None,
            "default",
            None,
            1.0,
            1,
            0,
            None,
            None,
            "2026-11-01 10:00:00 (UTC+8)",
            "DemoSite",
        );
        assert_eq!(fallback_uid["uid"], "u_uuid_2");
        assert!(fallback_uid.get("id").is_none());
        assert!(fallback_uid.get("user_id").is_none());
        assert!(fallback_uid.get("balance").is_none());
    }

    #[test]
    fn account_key_limit_defaults_to_three_and_respects_level_overrides() {
        let mut configs = std::collections::HashMap::new();
        // 1. 未配置任何项时，默认上限恒为 3
        assert_eq!(resolve_account_key_limit(&configs, "default", Some(1)), 3);
        assert_eq!(resolve_account_key_limit(&configs, "", None), 3);

        // 2. 配置全局默认上限后，未单独覆盖的等级回落到全局默认
        configs.insert("default_max_account_keys".to_string(), "5".to_string());
        assert_eq!(resolve_account_key_limit(&configs, "default", Some(1)), 5);

        // 3. 按 level_id 与 group_key 覆盖，且 level_id 优先级高于 group_key
        configs.insert("max_account_keys_vip".to_string(), "8".to_string());
        assert_eq!(resolve_account_key_limit(&configs, "vip", Some(2)), 8);
        configs.insert("max_account_keys_2".to_string(), "12".to_string());
        assert_eq!(resolve_account_key_limit(&configs, "vip", Some(2)), 12);

        // 4. 非法值（<=0/非数字）自动忽略回落，超大值收敛至配置上限 100
        configs.insert("max_account_keys_3".to_string(), "0".to_string());
        configs.insert("max_account_keys_4".to_string(), "9999".to_string());
        assert_eq!(resolve_account_key_limit(&configs, "std", Some(3)), 5);
        assert_eq!(resolve_account_key_limit(&configs, "ent", Some(4)), 100);
    }

    #[test]
    fn open_token_identifier_and_list_query_sync_console_defaults() {
        // 默认 include_playground_2026 = 1，与控制台密钥列表保持一致；显式传 0 时才过滤
        let default_q: OpenListTokensQuery = serde_json::from_str("{}").unwrap();
        assert_eq!(default_q.include_playground_2026, 1);
        assert!(default_q.kid.is_none());
        let filtered_q: OpenListTokensQuery =
            serde_json::from_str(r#"{"include_playground_2026": 0, "kid": "086421"}"#).unwrap();
        assert_eq!(filtered_q.include_playground_2026, 0);
        assert_eq!(filtered_q.kid.as_deref(), Some("086421"));

        // 路径标识仅接受 kid（原样去空白，不再解析数字自增 id）
        assert_eq!(normalize_open_token_kid("  "), None);
        assert_eq!(normalize_open_token_kid(" 086421 "), Some("086421"));
        assert_eq!(normalize_open_token_kid("usr82f1a9c0"), Some("usr82f1a9c0"));

        // 开放令牌响应严格剥离数据库自增 id，保留唯一标识 kid
        let sample = ApiToken {
            id: 42,
            user_id: "u_1".to_string(),
            team_id: 0,
            token_key: "sk-9xA2****kP8Q".to_string(),
            token_key_enc: String::new(),
            token_key_masked: String::new(),
            kid: Some("086421".to_string()),
            name: "prod".to_string(),
            quota_limit: -1.0,
            quota_used: 0.0,
            allowed_models: "[]".to_string(),
            allowed_ips: String::new(),
            rps_limit: 0,
            rpm_limit: 0,
            expires_at: None,
            is_active: 1,
            created_at: DbTs::new("2026-11-15 00:00:00 (UTC+8)"),
            updated_at: DbTs::new("2026-11-15 00:00:00 (UTC+8)"),
            last_used_at: None,
            only_playground: 0,
            only_playground_2026: 0,
            token_type: "standard".to_string(),
            high_availability: 1,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            usage_limit: -1,
            usage_used: 0,
            last_reset_day: None,
            last_reset_week: None,
            last_reset_month: None,
            quota_billing_mode: 0,
            current_daily_quota_used: Some(0.0),
            current_weekly_quota_used: Some(0.0),
            current_monthly_quota_used: Some(0.0),
            unavailable_reason: None,
            hosting_route_mode: 0,
            hosting_route_id: None,
        };
        let open_json = serialize_open_token(&sample).unwrap();
        assert!(open_json.get("id").is_none());
        assert!(open_json.get("user_id").is_none());
        assert!(open_json.get("hosting_route_mode").is_none());
        assert!(open_json.get("hosting_route_id").is_none());
        assert_eq!(open_json["kid"], "086421");
        assert_eq!(open_json["name"], "prod");
        assert_eq!(open_json["token_type"], "standard");

        let mut ms_sample = sample.clone();
        ms_sample.only_playground_2026 = 1;
        ms_sample.token_type = "model_source".to_string();
        ms_sample.name = "TKEAPI模型源-spg01".to_string();
        let ms_json = serialize_open_token(&ms_sample).unwrap();
        assert_eq!(ms_json["token_type"], "model_source");
        assert_eq!(
            crate::api::tokens::normalize_create_token_type(None).unwrap(),
            "standard"
        );
        assert_eq!(
            crate::api::tokens::normalize_create_token_type(Some("model_source")).unwrap(),
            "model_source"
        );
        assert!(crate::api::tokens::normalize_create_token_type(Some("invalid_type")).is_err());
    }

    #[test]
    fn open_update_token_nullable_limits_support_omit_clear_and_set() {
        // 1. 未传字段 -> None（保持原配置不变）
        let omitted: OpenUpdateTokenRequest = serde_json::from_str(r#"{"name": "k1"}"#).unwrap();
        assert_eq!(resolve_nullable_quota_update(omitted.quota_limit), None);
        assert_eq!(
            resolve_nullable_quota_update(omitted.daily_quota_limit),
            None
        );
        assert_eq!(resolve_nullable_usage_update(omitted.usage_limit), None);
        assert_eq!(resolve_nullable_rate_update(omitted.rps_limit), None);

        // 2. 显式传 null -> 取消对应额度/次数/速率限制（-1.0 / -1 / 0）
        let cleared: OpenUpdateTokenRequest = serde_json::from_str(
            r#"{"quota_limit": null, "daily_quota_limit": null, "weekly_quota_limit": null, "monthly_quota_limit": null, "usage_limit": null, "rps_limit": null, "rpm_limit": null}"#,
        )
        .unwrap();
        assert_eq!(
            resolve_nullable_quota_update(cleared.quota_limit),
            Some(-1.0)
        );
        assert_eq!(
            resolve_nullable_quota_update(cleared.daily_quota_limit),
            Some(-1.0)
        );
        assert_eq!(
            resolve_nullable_quota_update(cleared.weekly_quota_limit),
            Some(-1.0)
        );
        assert_eq!(
            resolve_nullable_quota_update(cleared.monthly_quota_limit),
            Some(-1.0)
        );
        assert_eq!(resolve_nullable_usage_update(cleared.usage_limit), Some(-1));
        assert_eq!(resolve_nullable_rate_update(cleared.rps_limit), Some(0));
        assert_eq!(resolve_nullable_rate_update(cleared.rpm_limit), Some(0));

        // 3. 传具体数值 -> 按原值下传由 core 归一化更新
        let updated: OpenUpdateTokenRequest = serde_json::from_str(
            r#"{"quota_limit": 500.5, "daily_quota_limit": 50, "usage_limit": 1000, "rpm_limit": 120}"#,
        )
        .unwrap();
        assert_eq!(
            resolve_nullable_quota_update(updated.quota_limit),
            Some(500.5)
        );
        assert_eq!(
            resolve_nullable_quota_update(updated.daily_quota_limit),
            Some(50.0)
        );
        assert_eq!(
            resolve_nullable_usage_update(updated.usage_limit),
            Some(1000)
        );
        assert_eq!(resolve_nullable_rate_update(updated.rpm_limit), Some(120));
    }

    #[test]
    fn open_model_helpers_omit_auto_increment_id_and_match_mid_or_model_id() {
        let mut hist = serde_json::json!({
            "id": 108,
            "model_id": 12,
            "mid": "308750",
            "model_key": "gpt-4o",
            "created_at": "2026-11-14T17:08:26Z"
        });
        format_price_history_item_for_site(&mut hist, chrono_tz::Asia::Shanghai, true);
        assert!(hist.get("id").is_none());
        assert!(hist.get("model_id").is_none());
        assert_eq!(hist["mid"], "308750");
        assert_eq!(hist["model_key"], "gpt-4o");
        assert_eq!(hist["created_at"], "2026-11-15 01:08:26 (UTC+8)");

        let q: OpenModelPriceHistoryQuery =
            serde_json::from_str(r#"{"mid": "308750", "mids": "308750,308751", "ids": "12"}"#)
                .unwrap();
        assert_eq!(q.mid.as_deref(), Some("308750"));
        assert_eq!(q.mids.as_deref(), Some("308750,308751"));
        assert!(q.model_id.is_none());

        let row = OpenModelRow {
            id: 12,
            mid: "308750".to_string(),
            model_id: "gpt-4o".to_string(),
            original_id: "gpt-4o-2024-11-20".to_string(),
            name: "GPT-4o".to_string(),
            category: "聊天".to_string(),
            category_en: "Chat".to_string(),
            provider_name: "OpenAI".to_string(),
            api_provider_name: String::new(),
            billing_rule_id: None,
            forward_rule_ids: "[]".to_string(),
            pre_deduction: 1.0,
            logo: String::new(),
            description: String::new(),
            feature_attributes: String::new(),
            site_discount: 1.0,
            site_discount_enabled: 0,
            global_discount: 1.0,
            global_discount_enabled: 0,
            cache_read_site_discount: 1.0,
            cache_read_site_discount_enabled: 0,
            cache_read_global_discount: 1.0,
            cache_read_global_discount_enabled: 0,
            discount_schedule: String::new(),
            sort_order: 0,
        };
        assert!(matches_open_model_mid(&row, "308750"));
        assert!(!matches_open_model_mid(&row, "gpt-4o"));
        assert!(!matches_open_model_mid(&row, "12"));
        assert!(matches_open_model_key(&row, "308750"));
        assert!(matches_open_model_key(&row, "GPT-4O"));
        assert!(matches_open_model_key(&row, "gpt-4o-2024-11-20"));
        assert!(!matches_open_model_key(&row, "12"));
        assert!(matches_open_model_category(&row.category, &row.category_en, "chat"));
        assert!(matches_open_model_category(&row.category, &row.category_en, "聊天"));
        assert!(!matches_open_model_category(&row.category, &row.category_en, "video"));
        assert!(matches_open_model_category("音频", "", "audio"));
        assert!(matches_open_model_category("向量", "", "embedding"));
    }
}
