/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#![allow(dead_code)]
use anyhow::{anyhow, Result};
use hmac::{Hmac, Mac};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex as StdMutex};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};

type HmacSha256 = Hmac<Sha256>;

/// DeleteAsset 全局串行间隔（批量删 / 清空 / 定时清理 / 上游中继共用）。
pub const DELETE_ASSET_GAP_MS: u64 = 1000;

static DELETE_ASSET_PACE: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

struct AdaptiveAssetThrottle {
    semaphore: Arc<Semaphore>,
    throttled_until_ms: AtomicU64,
}

static ASSET_ADAPTIVE_THROTTLES: LazyLock<StdMutex<HashMap<String, Arc<AdaptiveAssetThrottle>>>> =
    LazyLock::new(|| StdMutex::new(HashMap::new()));

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// 全局锁内串行执行一次 DeleteAsset，完成后间隔 1s（限流退避已由底层统一接管）。
pub async fn run_delete_asset_paced<F, Fut>(op: F)
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    let _pace = DELETE_ASSET_PACE.lock().await;
    op().await;
    tokio::time::sleep(std::time::Duration::from_millis(DELETE_ASSET_GAP_MS)).await;
}

/// HMAC-SHA256 签名（公共工具函数，供火山引擎所有服务复用）
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC can take key of any size");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

/// SHA256 十六进制哈希（公共工具函数）
pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// 火山引擎 HMAC-SHA256 签名（Signature V4）— 统一公共函数
/// 供 VolcClient、volcengine_billing、即梦 CV 等所有火山引擎服务复用
/// 返回 (authorization_header, x_date, payload_sha256_hex)
pub fn volcengine_sign(
    access_key: &str,
    secret_key: &str,
    method: &str,
    host: &str,
    path: &str,
    query: &str,
    service: &str,
    region: &str,
    payload: &[u8],
) -> (String, String, String) {
    let now = chrono::Utc::now();
    let x_date = now.format("%Y%m%dT%H%M%SZ").to_string();
    let date_short = now.format("%Y%m%d").to_string();

    let hashed_payload = sha256_hex(payload);

    // 1. Canonical Request
    let canonical_headers = format!(
        "content-type:application/json\nhost:{}\nx-content-sha256:{}\nx-date:{}\n",
        host, hashed_payload, x_date
    );
    let signed_headers = "content-type;host;x-content-sha256;x-date";

    let canonical_request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        method, path, query, canonical_headers, signed_headers, hashed_payload
    );
    let hashed_canonical_request = sha256_hex(canonical_request.as_bytes());

    // 2. String to Sign
    let credential_scope = format!("{}/{}/{}/request", date_short, region, service);
    let string_to_sign = format!(
        "HMAC-SHA256\n{}\n{}\n{}",
        x_date, credential_scope, hashed_canonical_request
    );

    // 3. Signing Key — 使用原始 SecretKey（不加前缀），与火山引擎官方 SDK 一致
    let k_date = hmac_sha256(secret_key.as_bytes(), date_short.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, b"request");

    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    // 4. Authorization Header
    let authorization = format!(
        "HMAC-SHA256 Credential={}/{}, SignedHeaders={}, Signature={}",
        access_key, credential_scope, signed_headers, signature
    );

    (authorization, x_date, hashed_payload)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VolcConfig {
    pub access_key: String,
    pub secret_key: String,
    pub app_id: String,
    pub project_name: String,
    pub group_id: Option<String>,
    pub region: String, // cn-beijing (国内版) 或 ap-southeast-1 (国际版)
}

impl VolcConfig {
    pub fn from_map(map: &HashMap<String, String>) -> Option<Self> {
        let ak = map.get("volc_access_key")?.trim();
        let sk = map.get("volc_secret_key")?.trim();
        let app_id = map
            .get("volc_app_id")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let project_name = map
            .get("volc_project_name")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "default".to_string());
        let project_name = if project_name.is_empty() {
            "default".to_string()
        } else {
            project_name
        };

        let group_id = map
            .get("volc_group_id")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let region = map
            .get("volc_region")
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|| "cn-beijing".to_string());
        let region = if region.is_empty() {
            "cn-beijing".to_string()
        } else {
            region
        };

        if ak.is_empty() || sk.is_empty() {
            return None;
        }

        Some(Self {
            access_key: ak.to_string(),
            secret_key: sk.to_string(),
            app_id,
            project_name,
            group_id,
            region,
        })
    }
}

#[derive(Clone)]
pub struct VolcClient {
    config: VolcConfig,
    client: Client,
    logger: Option<(crate::db::Database, String, String, String)>, // (db, user_id, source, plugin_name)
}

impl VolcClient {
    pub fn new(config: VolcConfig) -> Self {
        Self {
            config,
            client: Client::new(),
            logger: None,
        }
    }

    pub fn with_logger(mut self, db: crate::db::Database, user_id: String) -> Self {
        self.logger = Some((db, user_id, "page".to_string(), "asset_manager".to_string()));
        self
    }

    /// 设置日志来源标识：api_proxy / page / relay_convert
    pub fn with_source(mut self, source: &str) -> Self {
        if let Some(ref mut l) = self.logger {
            l.2 = source.to_string();
        }
        self
    }

    /// 设置插件命名空间：决定 API 日志写入哪个插件（asset_manager / asset_manager_intl）
    pub fn with_plugin_name(mut self, plugin_name: &str) -> Self {
        if let Some(ref mut l) = self.logger {
            l.3 = plugin_name.to_string();
        }
        self
    }

    /// 判断上游 HTTP 2xx 响应体是否包含业务错误（/ResponseMetadata/Error、顶层非空 error 或 preparation.status == failed）
    pub fn is_response_business_failed(payload: &str) -> bool {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(payload) else {
            return false;
        };
        val.pointer("/ResponseMetadata/Error")
            .is_some_and(|v| !v.is_null())
            || val.get("error").is_some_and(|v| !v.is_null())
            || val
                .pointer("/preparation/status")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("failed"))
    }

    pub async fn call_api<T: Serialize, R: for<'de> Deserialize<'de>>(
        &self,
        service: &str,
        region: &str,
        action: &str,
        version: &str,
        body: T,
    ) -> Result<R> {
        // 根据 region 区分国内版与国际版（BytePlus）的 API 域名
        // 国内版: open.volcengineapi.com / {service}.volcengineapi.com
        // 国际版: open.byteplusapi.com / {service}.byteplusapi.com
        let is_international = region.starts_with("ap-");
        let base_domain = if is_international {
            "byteplusapi.com"
        } else {
            "volcengineapi.com"
        };

        let host = if service == "ark" {
            // ark 素材资产管理 API 统一使用 open.{domain}
            format!("open.{}", base_domain)
        } else {
            format!("{}.{}", service, base_domain)
        };
        let url = format!("https://{}/?Action={}&Version={}", host, action, version);
        let path = "/";
        let query = format!("Action={}&Version={}", action, version);
        let payload = serde_json::to_vec(&body)?;

        let throttle_scope = self
            .logger
            .as_ref()
            .map(|l| l.3.as_str())
            .unwrap_or(&self.config.access_key);
        let mut attempt = 0;
        let (status, text) = loop {
            let _permit = Self::acquire_rate_limit_permit_if_active(throttle_scope, action).await;
            let (auth, x_date, payload_hash) = volcengine_sign(
                &self.config.access_key,
                &self.config.secret_key,
                "POST",
                &host,
                path,
                &query,
                service,
                region,
                &payload,
            );

            let res = self
                .client
                .post(&url)
                .header("Content-Type", "application/json")
                .header("X-Date", &x_date)
                .header("X-Content-Sha256", &payload_hash)
                .header("Authorization", auth)
                .body(payload.clone())
                .send()
                .await?;

            let status = res.status();
            let text = res.text().await?;
            drop(_permit);
            if !status.is_success()
                && service == "ark"
                && attempt < Self::MAX_RATE_LIMIT_RETRIES
                && Self::is_api_rate_limited(status.as_u16(), &text)
            {
                Self::activate_rate_limit_throttle(throttle_scope, action);
                attempt += 1;
                Self::sleep_rate_limit_jitter(action, attempt).await;
                continue;
            }
            break (status, text);
        };
        let status_code = status.as_u16();

        // 异步记录日志：不阻塞主流程，直接丢进数据库
        if let Some((db, user_id, source, plugin_name)) = &self.logger {
            let req_payload = String::from_utf8_lossy(&payload).into_owned();
            let res_payload = text.clone();
            let db_clone = db.clone();
            let uid_clone = user_id.clone();
            let action_clone = action.to_string();
            let source_clone = source.clone();
            let plugin_name_clone = plugin_name.clone();

            // 若 HTTP 成功但单条业务状态表明失败（如单素材 Status=Failed 或含 ResponseMetadata.Error），日志状态码修正为 422
            let log_status: i64 =
                if status.is_success() && Self::is_response_business_failed(&res_payload) {
                    422
                } else {
                    status_code as i64
                };

            tokio::spawn(async move {
                let _ = sqlx::query(&db_clone.format_query(
                    "INSERT INTO plugin_api_logs (user_id, plugin_name, api_endpoint, request_payload, response_payload, status_code, source) 
                     VALUES (?, ?, ?, ?, ?, ?, ?)"
                ))
                .bind(&uid_clone)
                .bind(&plugin_name_clone)
                .bind(&action_clone)
                .bind(&req_payload)
                .bind(&res_payload)
                .bind(log_status)
                .bind(&source_clone)
                .execute(&db_clone.pool)
                .await;
            });
        }

        if !status.is_success() {
            return Err(anyhow!("Volcengine API error: {} - {}", status, text));
        }

        // 火山引擎 API 响应有两种结构：
        // 1. visual 等服务：Response struct 自己定义了 ResponseMetadata + Result → 直接反序列化
        // 2. ark 素材 API：Response struct 只定义了 Result 内部字段 → 需要提取 Result 再反序列化
        let raw: serde_json::Value = serde_json::from_str(&text).map_err(|e| {
            anyhow!(
                "Failed to parse Volcengine response JSON: {} - Raw: {}",
                e,
                text
            )
        })?;

        // 若返回体中带有 Result 字段，优先尝试从 Result 内部提取并反序列化（防止目标 struct 包含 default 字段误把最外层信封反序列化为空默认值）
        if let Some(result_val) = raw.get("Result") {
            if let Ok(parsed) = serde_json::from_value::<R>(result_val.clone()) {
                return Ok(parsed);
            }
        }

        // 兜底尝试直接反序列化整个响应（兼容自带 ResponseMetadata 包装的视觉服务结构体）
        if let Ok(parsed) = serde_json::from_value::<R>(raw.clone()) {
            return Ok(parsed);
        }

        // 若上述均未命中且有 Result，抛出 Result 解析错误以便详细排查
        if let Some(result_val) = raw.get("Result") {
            return serde_json::from_value(result_val.clone())
                .map_err(|e| anyhow!("Failed to parse Volcengine Result: {} - Raw: {}", e, text));
        }

        Err(anyhow!(
            "Volcengine response missing 'Result' field - Raw: {}",
            text
        ))
    }
}

// --- Specific API Request/Response Structs ---

#[derive(Serialize)]
pub struct CreateVisualValidateSessionRequest {
    #[serde(rename = "AppId")]
    pub app_id: String,
    #[serde(rename = "CallbackUrl")]
    pub callback_url: String,
    #[serde(rename = "TokenValidTime")]
    pub token_valid_time: i32,
}

#[derive(Deserialize, Debug)]
pub struct CreateVisualValidateSessionResponse {
    #[serde(rename = "ResponseMetadata")]
    pub metadata: ResponseMetadata,
    #[serde(rename = "Result")]
    pub result: Option<SessionResult>,
}

#[derive(Deserialize, Debug)]
pub struct ResponseMetadata {
    #[serde(rename = "RequestId")]
    pub request_id: String,
    #[serde(rename = "Action")]
    pub action: String,
    #[serde(rename = "Version")]
    pub version: String,
    #[serde(rename = "Service")]
    pub service: String,
    #[serde(rename = "Region")]
    pub region: String,
    #[serde(rename = "Error")]
    pub error: Option<ResponseError>,
}

#[derive(Deserialize, Debug)]
pub struct ResponseError {
    #[serde(rename = "Code")]
    pub code: String,
    #[serde(rename = "Message")]
    pub message: String,
}

#[derive(Deserialize, Debug)]
pub struct SessionResult {
    #[serde(rename = "BytedToken")]
    pub byted_token: String,
    #[serde(rename = "H5Link")]
    pub h5_link: String,
}

#[derive(Serialize)]
pub struct GetVisualValidateResultRequest {
    #[serde(rename = "AppId")]
    pub app_id: String,
    #[serde(rename = "BytedToken")]
    pub byted_token: String,
}

#[derive(Deserialize, Debug)]
pub struct GetVisualValidateResultResponse {
    #[serde(rename = "ResponseMetadata")]
    pub metadata: ResponseMetadata,
    #[serde(rename = "Result")]
    pub result: Option<ValidationResult>,
}

#[derive(Deserialize, Debug)]
pub struct ValidationResult {
    #[serde(rename = "Status")]
    pub status: i32, // 0-Success, 1-Failed
    #[serde(rename = "AssetGroupId")]
    pub asset_group_id: Option<String>,
}

// --- 方舟 Ark 素材资产 API (ServiceName=ark, Version=2024-01-01) ---

/// CreateAssetGroup 创建素材资产组合
#[derive(Serialize)]
pub struct CreateAssetGroupRequest {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Description")]
    pub description: String,
    #[serde(rename = "GroupType", skip_serializing_if = "Option::is_none")]
    pub group_type: Option<String>, // 默认 AIGC
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>, // 默认 default
}

#[derive(Deserialize, Debug)]
pub struct CreateAssetGroupResponse {
    #[serde(rename = "Id")]
    pub id: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AssetModerationConfig {
    #[serde(rename = "Strategy")]
    pub strategy: String,
}

/// 方舟 Create/Update Asset(Group) 的 Name 上限（文档：64 个字符）
const ARK_NAME_MAX_CHARS: usize = 64;

/// 组合名等：按字符截断到上限。
pub fn clamp_ark_name(name: &str) -> String {
    clamp_name(name, false)
}

/// 素材名：截断到上限，尽量保留扩展名（便于 ListAssets 模糊搜索）。
pub fn clamp_create_asset_name(name: &str) -> String {
    clamp_name(name, true)
}

fn clamp_name(name: &str, keep_ext: bool) -> String {
    if name.chars().count() <= ARK_NAME_MAX_CHARS {
        return name.to_string();
    }
    if keep_ext {
        if let Some(i) = name.rfind('.') {
            let ext = &name[i..];
            let ext_len = ext.chars().count();
            if i > 0 && ext_len <= 16 && !name[i + 1..].contains('/') {
                let mut out: String = name[..i]
                    .chars()
                    .take(ARK_NAME_MAX_CHARS - ext_len)
                    .collect();
                out.push_str(ext);
                return out;
            }
        }
    }
    name.chars().take(ARK_NAME_MAX_CHARS).collect()
}

/// CreateAsset 创建素材资产（上传到方舟素材库）
#[derive(Serialize, Clone)]
pub struct CreateAssetRequest {
    #[serde(rename = "GroupId")]
    pub group_id: String,
    #[serde(rename = "URL")]
    pub url: String, // 公网可访问的图片 URL
    #[serde(rename = "AssetType")]
    pub asset_type: String, // "Image" / "Video" / "Audio"
    #[serde(rename = "Name", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(rename = "Moderation", skip_serializing_if = "Option::is_none")]
    pub moderation: Option<AssetModerationConfig>,
}

#[derive(Deserialize, Debug)]
pub struct CreateAssetResponse {
    #[serde(rename = "Id")]
    pub id: String, // asset-20260318071009-*****
}

/// GetAsset 查询素材资产信息
#[derive(Serialize)]
pub struct GetAssetRequest {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct GetAssetResponse {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "Status")]
    pub status: String, // "Active" / "Processing" / "Failed"
    #[serde(rename = "FailCode", default)]
    pub fail_code: Option<String>,
    #[serde(rename = "FailReason", default)]
    pub fail_reason: Option<String>,
    #[serde(rename = "Error", default)]
    pub error: Option<GetAssetResponseError>,
    #[serde(rename = "GroupId")]
    pub group_id: Option<String>,
    #[serde(rename = "AssetType")]
    pub asset_type: Option<String>,
    #[serde(rename = "URL")]
    pub url: Option<String>,
    #[serde(rename = "CreateTime")]
    pub create_time: Option<String>,
    #[serde(rename = "ProjectName")]
    pub project_name: Option<String>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct GetAssetResponseError {
    #[serde(rename = "Code")]
    pub code: String,
    #[serde(rename = "Message")]
    pub message: String,
}

/// DeleteAsset 删除素材资产
#[derive(Serialize)]
pub struct DeleteAssetRequest {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct DeleteAssetResponse {}

/// 规范化方舟素材 ID：先 trim，再大小写不敏感去掉 `asset://` / `Asset://` 前缀；空串表示无效。
pub fn normalize_ark_asset_id(id: &str) -> &str {
    let id = id.trim();
    if id.len() >= 8 && id[..8].eq_ignore_ascii_case("asset://") {
        id[8..].trim()
    } else {
        id
    }
}

impl VolcClient {
    /// 触发素材接口限流时的最大重试次数（配合随次数平滑拉宽的随机退避休眠）
    pub const MAX_RATE_LIMIT_RETRIES: usize = 20;
    /// 触发创建素材限流后开启的默认并发上限（正常态无并发限制，仅在限流保护窗口内对创建素材生效）
    pub const DEFAULT_RATE_LIMITED_CONCURRENCY: usize = 50;
    /// 触发限流后的并发管控持续窗口（10 秒）；窗口内若无新限流则自动恢复无限制直通
    pub const RATE_LIMIT_THROTTLE_WINDOW_MS: u64 = 10_000;

    /// 判断是否为创建素材 ID 的接口操作（仅对创建素材启用限流并发排队，避免阻塞 GetAsset 状态轮询与管理端预览/列表）
    pub fn is_create_asset_action(action: &str) -> bool {
        action == "CreateAsset"
            || action == "CreateAigcMaterial"
            || (action.starts_with("POST ") && action.ends_with("/assets"))
    }

    /// 若为创建素材操作且指定作用域当前处于限流保护窗口内，则获取并发信号量许可；正常态或非创建操作直接返回 `None` 零等待放行。
    pub async fn acquire_rate_limit_permit_if_active(
        scope_key: &str,
        action: &str,
    ) -> Option<OwnedSemaphorePermit> {
        if !Self::is_create_asset_action(action) {
            return None;
        }
        let sem = ASSET_ADAPTIVE_THROTTLES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(scope_key)
            .filter(|t| now_unix_ms() < t.throttled_until_ms.load(Ordering::Relaxed))
            .map(|t| Arc::clone(&t.semaphore))?;
        sem.acquire_owned().await.ok()
    }

    /// 检测到创建素材接口限流时，激活或顺延该作用域的 10 秒并发管控窗口（默认上限 50 并发）。
    pub fn activate_rate_limit_throttle(scope_key: &str, action: &str) {
        if !Self::is_create_asset_action(action) {
            return;
        }
        let now = now_unix_ms();
        let until = now + Self::RATE_LIMIT_THROTTLE_WINDOW_MS;
        let prev = {
            let mut map = ASSET_ADAPTIVE_THROTTLES
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            let entry = map.entry(scope_key.to_string()).or_insert_with(|| {
                Arc::new(AdaptiveAssetThrottle {
                    semaphore: Arc::new(Semaphore::new(Self::DEFAULT_RATE_LIMITED_CONCURRENCY)),
                    throttled_until_ms: AtomicU64::new(0),
                })
            });
            entry.throttled_until_ms.swap(until, Ordering::Relaxed)
        };
        if prev <= now {
            crate::relay_debug!(
                "[{action}] 检测到上游素材限流，已开启自适应并发保护 (scope={scope_key}, 并发上限={}, 持续={}s)",
                Self::DEFAULT_RATE_LIMITED_CONCURRENCY,
                Self::RATE_LIMIT_THROTTLE_WINDOW_MS / 1000
            );
        }
    }

    /// 触发素材接口限流时随重试次数平滑拉宽随机休眠区间（2.3–5.6s 渐进拉宽至 5.8–14.0s），避免惊群并兼容官方高低并发
    pub async fn sleep_rate_limit_jitter(tag: &str, attempt: usize) {
        use rand::Rng;
        let step = (attempt as u64).min(15);
        let min_ms = 2000 + step * 250;
        let max_ms = 5000 + step * 600;
        let sleep_ms: u64 = rand::thread_rng().gen_range(min_ms..=max_ms);
        crate::relay_debug!(
            "[{tag}] 触发素材接口限流，随机休眠 {:.1}s 后进行第 {attempt}/{} 次重试...",
            sleep_ms as f64 / 1000.0,
            Self::MAX_RATE_LIMIT_RETRIES
        );
        tokio::time::sleep(std::time::Duration::from_millis(sleep_ms)).await;
    }

    /// 判断素材接口响应是否为限流（HTTP 429 或响应体含流控/超限错误码）。
    pub fn is_api_rate_limited(status: u16, body: &str) -> bool {
        if status == 429 {
            return true;
        }
        let m = body.to_ascii_lowercase();
        m.contains("too many requests")
            || m.contains("flow control")
            || m.contains("flowcontrol")
            || m.contains("rate limit")
            || m.contains("ratelimit")
            || m.contains("request limit")
            || m.contains("limitexceeded")
            || m.contains("resource_busy")
    }

    /// 判断方舟/开放平台错误是否为素材已不存在 (NotFound / 404)。
    pub fn is_not_found(err: &str) -> bool {
        let m = err.to_ascii_lowercase();
        m.contains("notfound") || m.contains("not_found") || m.contains("404 not found")
    }

    /// 调用方舟 DeleteAsset：返回 `true` 表示成功（含 404 幂等已清除），`false` 表示失败。
    pub async fn delete_asset_logged(&self, asset_id: &str, log_tag: &str) -> bool {
        let id = normalize_ark_asset_id(asset_id);
        if id.is_empty() {
            return false;
        }
        let req = DeleteAssetRequest {
            id: id.to_string(),
            project_name: match self.config.project_name.as_str() {
                "" | "default" => None,
                other => Some(other.to_string()),
            },
        };
        match self
            .call_api::<_, DeleteAssetResponse>(
                "ark",
                &self.config.region,
                "DeleteAsset",
                "2024-01-01",
                req,
            )
            .await
        {
            Ok(_) => {
                tracing::info!("[{}] DeleteAsset 成功: {}", log_tag, id);
                true
            }
            Err(e) => {
                let msg = e.to_string();
                if Self::is_not_found(&msg) {
                    tracing::info!(
                        "[{}] DeleteAsset 云端已无此素材(已达成清理): {}",
                        log_tag,
                        id
                    );
                    true
                } else {
                    tracing::warn!(
                        "[{}] DeleteAsset 失败(不影响本地删除): {} - {}",
                        log_tag,
                        id,
                        msg
                    );
                    false
                }
            }
        }
    }

    /// 分页查询方舟云端素材资产列表
    pub async fn list_assets(&self, req: ListAssetsRequest) -> Result<ListAssetsResponse, String> {
        self.call_api::<_, ListAssetsResponse>(
            "ark",
            &self.config.region,
            "ListAssets",
            "2024-01-01",
            req,
        )
        .await
        .map_err(|e| e.to_string())
    }

    /// 分页查询方舟素材资产组列表
    pub async fn list_asset_groups(
        &self,
        req: ListAssetGroupsRequest,
    ) -> Result<ListAssetGroupsResponse, String> {
        self.call_api::<_, ListAssetGroupsResponse>(
            "ark",
            &self.config.region,
            "ListAssetGroups",
            "2024-01-01",
            req,
        )
        .await
        .map_err(|e| e.to_string())
    }
}

/// ListAssets 筛选过滤
#[derive(Serialize, Debug, Clone)]
pub struct ListAssetsFilter {
    /// 资产组类别（火山 OpenAPI 必填，默认 "AIGC"）
    #[serde(rename = "GroupType")]
    pub group_type: String,
    #[serde(rename = "Statuses", skip_serializing_if = "Option::is_none")]
    pub statuses: Option<Vec<String>>,
    #[serde(rename = "AssetTypes", skip_serializing_if = "Option::is_none")]
    pub asset_types: Option<Vec<String>>,
    #[serde(rename = "GroupIds", skip_serializing_if = "Option::is_none")]
    pub group_ids: Option<Vec<String>>,
    #[serde(rename = "Name", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Default for ListAssetsFilter {
    fn default() -> Self {
        Self {
            group_type: "AIGC".to_string(),
            statuses: None,
            asset_types: None,
            group_ids: None,
            name: None,
        }
    }
}

/// ListAssets 分页查询素材列表
#[derive(Serialize, Debug, Clone)]
pub struct ListAssetsRequest {
    #[serde(rename = "PageNumber")]
    pub page_number: i32,
    #[serde(rename = "PageSize")]
    pub page_size: i32,
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(rename = "Filter")]
    pub filter: ListAssetsFilter,
}

#[derive(Deserialize, Debug, Clone, Serialize)]
pub struct ArkAssetItem {
    #[serde(alias = "Id", alias = "assetId", rename = "id")]
    pub id: String,
    #[serde(alias = "Name", alias = "assetName", rename = "name", default)]
    pub name: Option<String>,
    #[serde(alias = "AssetType", alias = "assetType", rename = "asset_type", default)]
    pub asset_type: Option<String>,
    #[serde(alias = "Status", rename = "status", default)]
    pub status: Option<String>,
    #[serde(alias = "URL", alias = "assetUrl", rename = "url", default)]
    pub url: Option<String>,
    #[serde(alias = "GroupId", alias = "groupId", rename = "group_id", default)]
    pub group_id: Option<String>,
    #[serde(alias = "CreateTime", alias = "createTime", alias = "createdTime", rename = "create_time", default)]
    pub create_time: Option<String>,
    #[serde(alias = "UpdateTime", alias = "updateTime", alias = "updatedTime", rename = "update_time", default)]
    pub update_time: Option<String>,
    #[serde(alias = "FailReason", alias = "failReason", rename = "fail_reason", default)]
    pub fail_reason: Option<String>,
}

/// 上游分页列表原始反序列化结构：将 `TotalCount`/`Total`、`Items`/`data` 拆为独立字段，
/// 避免上游同时返回多组别名触发 `serde` 的 `duplicate field`，并兼容省略 `Items` 或 `"Items": null`。
#[derive(Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
struct RawArkPage<T> {
    #[serde(rename = "Items", alias = "items", default)]
    items: Option<Vec<T>>,
    #[serde(default)]
    data: Option<Vec<T>>,
    #[serde(rename = "TotalCount", alias = "total_count", default)]
    total_count: Option<i64>,
    #[serde(rename = "Total", alias = "total", default)]
    total: Option<i64>,
    #[serde(rename = "PageNumber", alias = "page_number", alias = "page", default)]
    page_number: Option<i32>,
    #[serde(rename = "PageSize", alias = "page_size", alias = "pageSize", default)]
    page_size: Option<i32>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(from = "RawArkPage<T>", bound(deserialize = "T: Deserialize<'de>"))]
pub struct ArkPageResponse<T> {
    pub items: Vec<T>,
    pub total_count: i64,
    pub page_number: Option<i32>,
    pub page_size: Option<i32>,
}

impl<T> Default for ArkPageResponse<T> {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total_count: 0,
            page_number: None,
            page_size: None,
        }
    }
}

impl<T> From<RawArkPage<T>> for ArkPageResponse<T> {
    fn from(raw: RawArkPage<T>) -> Self {
        Self {
            items: raw.items.or(raw.data).unwrap_or_default(),
            total_count: raw.total_count.or(raw.total).unwrap_or(0),
            page_number: raw.page_number,
            page_size: raw.page_size,
        }
    }
}

pub type ListAssetsResponse = ArkPageResponse<ArkAssetItem>;
pub type ListAssetGroupsResponse = ArkPageResponse<ArkAssetGroupItem>;

/// ListAssetGroups 过滤
#[derive(Serialize, Debug, Clone, Default)]
pub struct ListAssetGroupsFilter {
    #[serde(rename = "GroupType", skip_serializing_if = "Option::is_none")]
    pub group_type: Option<String>,
    #[serde(rename = "Name", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// ListAssetGroups 分页查询素材组列表
#[derive(Serialize, Debug, Clone)]
pub struct ListAssetGroupsRequest {
    #[serde(rename = "PageNumber")]
    pub page_number: i32,
    #[serde(rename = "PageSize")]
    pub page_size: i32,
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(rename = "Filter", skip_serializing_if = "Option::is_none")]
    pub filter: Option<ListAssetGroupsFilter>,
}

#[derive(Deserialize, Debug, Clone, Serialize)]
pub struct ArkAssetGroupItem {
    #[serde(rename = "Id", alias = "id", alias = "groupId")]
    pub id: String,
    #[serde(rename = "Name", alias = "name", alias = "groupName", default)]
    pub name: Option<String>,
    #[serde(rename = "Description", alias = "description", default)]
    pub description: Option<String>,
    #[serde(
        rename = "GroupType",
        alias = "groupType",
        alias = "group_type",
        default
    )]
    pub group_type: Option<String>,
    #[serde(
        rename = "CreateTime",
        alias = "createTime",
        alias = "create_time",
        default
    )]
    pub create_time: Option<String>,
    #[serde(
        rename = "UpdateTime",
        alias = "updateTime",
        alias = "update_time",
        default
    )]
    pub update_time: Option<String>,
}

/// UpdateAssetGroup 更新素材资产组合
#[derive(Serialize)]
pub struct UpdateAssetGroupRequest {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "Name", skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "Description", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct UpdateAssetGroupResponse {
    #[serde(rename = "Id")]
    pub id: String,
}

/// DeleteAssetGroup 删除素材资产组合
#[derive(Serialize)]
pub struct DeleteAssetGroupRequest {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "ProjectName", skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
}

#[derive(Deserialize, Debug)]
pub struct DeleteAssetGroupResponse {}

/// GetModerationResult 审核拦截原因查询（ServiceName=ark, Version=2024-01-01）
#[derive(Serialize)]
pub struct GetModerationResultRequest {
    #[serde(rename = "Id")]
    pub id: String,
    #[serde(rename = "Type")]
    pub id_type: String, // asset_id / task_id / request_id
}

#[derive(Serialize, Deserialize, Debug)]
pub struct ModerationBlockReason {
    // 文档示例为 snake_case；Ark 实际响应常见 PascalCase，双兼容
    #[serde(default, alias = "Label")]
    pub label: Option<String>,
    #[serde(default, alias = "SubLabel")]
    pub sub_label: Option<String>,
    #[serde(default, alias = "Detail")]
    pub detail: Option<String>,
}

/// 注意：block_reasons 不可加 `default`。
/// `VolcClient::call_api` 会先尝试整包反序列化；若字段可缺省，会误把
/// `{ResponseMetadata, Result:{...}}` 解析成空列表，永远读不到 Result。
#[derive(Deserialize, Debug)]
pub struct GetModerationResultResponse {
    #[serde(alias = "BlockReasons", rename = "block_reasons")]
    pub block_reasons: Vec<ModerationBlockReason>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_maas_camelcase_asset_item() {
        let raw = serde_json::json!({
            "Items": [
                {
                    "assetId": "asset-20261027000016-2lvgz",
                    "groupId": "group-20260907113241-j7m6j",
                    "assetName": "f7519cbf6dd0b10ab2fc4a653c1165b5.jpg",
                    "assetType": "Image",
                    "assetUrl": "https://ark-media-asset.tos-cn-beijing.volces.com/test.jpg",
                    "status": "ACTIVE",
                    "createdTime": "2026-10-27 00:00:19"
                }
            ],
            "Total": 1
        });

        let resp: ListAssetsResponse = serde_json::from_value(raw).expect("反序列化失败");
        assert_eq!(resp.items.len(), 1);
        let item = &resp.items[0];
        assert_eq!(item.id, "asset-20261027000016-2lvgz");
        assert_eq!(item.name.as_deref(), Some("f7519cbf6dd0b10ab2fc4a653c1165b5.jpg"));
        assert_eq!(item.group_id.as_deref(), Some("group-20260907113241-j7m6j"));
        assert_eq!(
            item.url.as_deref(),
            Some("https://ark-media-asset.tos-cn-beijing.volces.com/test.jpg")
        );
        assert_eq!(item.status.as_deref(), Some("ACTIVE"));
        assert_eq!(item.create_time.as_deref(), Some("2026-10-27 00:00:19"));

        // 同时含 Total 与 TotalCount 的空列表、Items 为 null 或省略 Items 键，均须正常解析为空列表
        for empty_case in [
            serde_json::json!({"Items": [], "PageNumber": 1, "PageSize": 20, "Total": 0, "TotalCount": 0}),
            serde_json::json!({"Items": null, "Total": 0, "TotalCount": 0}),
            serde_json::json!({"Total": 0, "TotalCount": 0}),
        ] {
            let empty_assets: ListAssetsResponse =
                serde_json::from_value(empty_case.clone()).expect("空素材列表应正常解析");
            assert!(empty_assets.items.is_empty());
            assert_eq!(empty_assets.total_count, 0);

            let empty_groups: ListAssetGroupsResponse =
                serde_json::from_value(empty_case).expect("空素材组列表应正常解析");
            assert!(empty_groups.items.is_empty());
            assert_eq!(empty_groups.total_count, 0);
        }
    }

    #[test]
    fn test_is_api_rate_limited_and_limit_exceeded() {
        assert_eq!(VolcClient::MAX_RATE_LIMIT_RETRIES, 20);
        // 1. HTTP 429 直接命中（无需任何特定正文）
        assert!(VolcClient::is_api_rate_limited(429, ""));
        // 2. 火山方舟官方真实限流响应报文（AccountFlowLimitExceeded / RequestLimitExceeded / LimitExceeded.*）
        let volc_flow_err = r#"{"ResponseMetadata":{"RequestId":"20261029103000010225145147051A2B3C","Action":"CreateAsset","Version":"2024-01-01","Service":"ark","Region":"cn-beijing","Error":{"Code":"AccountFlowLimitExceeded","Message":"The request was rejected because the account flow limit was exceeded."}}}"#;
        assert!(VolcClient::is_api_rate_limited(400, volc_flow_err));

        let volc_conc_err = r#"{"ResponseMetadata":{"RequestId":"20261029103001010225145147051A2B3D","Action":"CreateAsset","Version":"2024-01-01","Service":"ark","Region":"cn-beijing","Error":{"Code":"LimitExceeded.ConcurrentProcessingAssets","Message":"The number of concurrent processing assets exceeds the limit."}}}"#;
        assert!(VolcClient::is_api_rate_limited(400, volc_conc_err));

        // 3. 腾讯云 VOD 真实限流响应报文（HTTP 200 内嵌 RequestLimitExceeded）
        let tencent_rl_err = r#"{"Response":{"Error":{"Code":"RequestLimitExceeded","Message":"The number of requests exceeds the frequency limit."},"RequestId":"9a8b7c6d-1234-5678-90ab-cdef12345678"}}"#;
        assert!(VolcClient::is_api_rate_limited(200, tencent_rl_err));

        let seedance_rest_busy = r#"{"error":{"code":"resource_busy","message":"同一 Key 的媒体操作正在进行，稍后重试"}}"#;
        assert!(VolcClient::is_api_rate_limited(409, seedance_rest_busy));

        // 4. 非限流真实业务错误（404 NotFound / 400 InvalidParameter）绝不误触发重试
        let volc_not_found = r#"{"ResponseMetadata":{"RequestId":"20261029103002","Action":"DeleteAsset","Version":"2024-01-01","Service":"ark","Region":"cn-beijing","Error":{"Code":"NotFound.Asset","Message":"The specified asset does not exist."}}}"#;
        assert!(!VolcClient::is_api_rate_limited(404, volc_not_found));
        assert!(VolcClient::is_not_found(volc_not_found));

        let volc_invalid_param = r#"{"ResponseMetadata":{"RequestId":"20261029103003","Action":"CreateAsset","Version":"2024-01-01","Service":"ark","Region":"cn-beijing","Error":{"Code":"InvalidParameter.GroupId","Message":"The specified GroupId is invalid."}}}"#;
        assert!(!VolcClient::is_api_rate_limited(400, volc_invalid_param));
    }

    #[tokio::test]
    async fn test_adaptive_rate_limit_concurrency_gate() {
        let scope = "test_uar_adaptive_scope";
        assert_eq!(VolcClient::DEFAULT_RATE_LIMITED_CONCURRENCY, 50);
        assert_eq!(VolcClient::RATE_LIMIT_THROTTLE_WINDOW_MS, 10_000);
        assert!(VolcClient::is_create_asset_action("CreateAsset"));
        assert!(VolcClient::is_create_asset_action("CreateAigcMaterial"));
        assert!(VolcClient::is_create_asset_action(
            "POST /tenant/portrait-libraries/lib-1/assets"
        ));
        assert!(!VolcClient::is_create_asset_action("GetAsset"));
        assert!(!VolcClient::is_create_asset_action("ListAssets"));

        // 1. 正常态：未触发限流时返回 None（不占用信号量、无并发限制）
        assert!(
            VolcClient::acquire_rate_limit_permit_if_active(scope, "CreateAsset")
                .await
                .is_none()
        );

        // 2. 触发限流后：自动激活 50 并发限制窗口，且非创建接口（GetAsset/ListAssets）始终返回 None 不受阻塞
        VolcClient::activate_rate_limit_throttle(scope, "CreateAsset");
        assert!(
            VolcClient::acquire_rate_limit_permit_if_active(scope, "GetAsset")
                .await
                .is_none()
        );
        let mut permits = Vec::with_capacity(VolcClient::DEFAULT_RATE_LIMITED_CONCURRENCY);
        for _ in 0..VolcClient::DEFAULT_RATE_LIMITED_CONCURRENCY {
            let p = VolcClient::acquire_rate_limit_permit_if_active(scope, "CreateAsset").await;
            assert!(p.is_some());
            permits.push(p.unwrap());
        }

        // 第 51 个 CreateAsset 请求在 50 个槽位占满时应排队等待；此时 GetAsset 仍零等待放行；释放 1 个槽位后第 51 个请求立即获准通过
        let blocked = tokio::time::timeout(
            std::time::Duration::from_millis(20),
            VolcClient::acquire_rate_limit_permit_if_active(scope, "CreateAsset"),
        )
        .await;
        assert!(blocked.is_err());
        assert!(
            VolcClient::acquire_rate_limit_permit_if_active(scope, "GetAsset")
                .await
                .is_none()
        );

        permits.pop();
        let acquired_after_release = tokio::time::timeout(
            std::time::Duration::from_millis(50),
            VolcClient::acquire_rate_limit_permit_if_active(scope, "CreateAsset"),
        )
        .await
        .expect("releasing one permit should allow the 51st request through");
        assert!(acquired_after_release.is_some());
    }

    #[tokio::test]
    async fn test_real_http_rate_limit_retry_and_delete_paced() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        // 1. 启动真实本地 TCP HTTP Server，模拟火山/上游前 1 次 429 限流、第 2 次 200 成功返回真实 CreateAsset JSON
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_srv = hits.clone();

        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let n = hits_srv.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    use tokio::io::{AsyncReadExt, AsyncWriteExt};
                    let mut req_bytes = Vec::new();
                    let mut buf = [0u8; 1024];
                    while let Ok(n_read) = stream.read(&mut buf).await {
                        if n_read == 0 {
                            break;
                        }
                        req_bytes.extend_from_slice(&buf[..n_read]);
                        if let Some(pos) = req_bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                            let headers = String::from_utf8_lossy(&req_bytes[..pos]);
                            let mut content_length = 0usize;
                            for line in headers.lines() {
                                if let Some((k, v)) = line.split_once(':') {
                                    if k.trim().eq_ignore_ascii_case("content-length") {
                                        content_length = v.trim().parse().unwrap_or(0);
                                    }
                                }
                            }
                            let body_len = req_bytes.len() - (pos + 4);
                            if body_len >= content_length {
                                break;
                            }
                        }
                    }
                    let (status_line, body) = if n == 0 {
                        (
                            "HTTP/1.1 429 Too Many Requests",
                            r#"{"ResponseMetadata":{"RequestId":"req-rl-1","Action":"CreateAsset","Version":"2024-01-01","Service":"ark","Region":"cn-beijing","Error":{"Code":"AccountFlowLimitExceeded","Message":"The request was rejected because the account flow limit was exceeded."}}}"#,
                        )
                    } else {
                        (
                            "HTTP/1.1 200 OK",
                            r#"{"ResponseMetadata":{"RequestId":"req-ok-2","Action":"CreateAsset","Version":"2024-01-01","Service":"ark","Region":"cn-beijing"},"Result":{"Id":"asset-20261029105000-realok"}}"#,
                        )
                    };
                    let resp = format!(
                        "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });

        // 模拟底层限流重试循环访问真实本地 HTTP Server（明确 no_proxy 避免命中系统代理）
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let url = format!("http://{addr}/?Action=CreateAsset&Version=2024-01-01");
        let mut attempt = 0;
        let (status, text) = loop {
            let res = http
                .post(&url)
                .json(&serde_json::json!({"GroupId":"group-1","URL":"https://example.com/a.jpg","AssetType":"Image"}))
                .send()
                .await
                .unwrap();
            let status = res.status().as_u16();
            let text = res.text().await.unwrap();
            if status != 200
                && attempt < VolcClient::MAX_RATE_LIMIT_RETRIES
                && VolcClient::is_api_rate_limited(status, &text)
            {
                attempt += 1;
                VolcClient::sleep_rate_limit_jitter("CreateAsset", attempt).await;
                continue;
            }
            break (status, text);
        };
        assert_eq!(status, 200);
        assert_eq!(attempt, 1);
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        let raw: serde_json::Value = serde_json::from_str(&text).unwrap();
        let parsed: CreateAssetResponse =
            serde_json::from_value(raw.get("Result").unwrap().clone()).unwrap();
        assert_eq!(parsed.id, "asset-20261029105000-realok");

        // 2. 验证 run_delete_asset_paced 真实 1s 串行节流
        let start = std::time::Instant::now();
        let mut count = 0;
        run_delete_asset_paced(|| async {
            count += 1;
        })
        .await;
        assert_eq!(count, 1);
        assert!(start.elapsed().as_millis() >= 950);
    }
}
