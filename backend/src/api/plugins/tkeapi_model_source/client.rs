/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 上游 TKEAPI HTTP 客户端、SSRF/云元数据与自回环拦截、参数规范化及响应解析。

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;
use std::time::Duration;

use axum::http::HeaderMap;
use serde_json::Value;

use super::types::{
    RemoteAccountFetch, RemoteAccountInfo, SourcePriceHistoryQuery, MAX_ACCOUNT_BODY_BYTES,
    MAX_HISTORY_BODY_BYTES, MAX_MODELS_BODY_BYTES, REQUEST_TIMEOUT,
};
use crate::error::{AppError, AppResult};
use crate::time_system::DbTs;

pub(crate) fn parse_optional_db_ts(raw: Option<&str>) -> Option<DbTs> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(crate::time_system::parse_flexible_ts)
        .map(DbTs::from_utc)
}

pub(crate) fn sanitize_min_balance_pause(raw: Option<f64>) -> Option<f64> {
    raw.filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| (v * 10_000.0).round() / 10_000.0)
}

fn canonical_host_port(host: &str, port: Option<u16>, is_https: bool) -> (String, u16) {
    let lower = host
        .trim()
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let canon = if lower == "127.0.0.1" || lower == "::1" {
        "localhost".to_string()
    } else {
        lower
    };
    let eff_port = port.unwrap_or(if is_https { 443 } else { 80 });
    (canon, eff_port)
}

/// 防止管理员将上游地址填成当前站点自身，引发无限回环扣费与转发死锁。
pub(crate) fn reject_self_origin(headers: &HeaderMap, origin: &str) -> AppResult<()> {
    let Ok(parsed) = reqwest::Url::parse(origin) else {
        return Ok(());
    };
    let Some(target_host) = parsed.host_str() else {
        return Ok(());
    };
    let target_https = parsed.scheme().eq_ignore_ascii_case("https");
    let target_key = canonical_host_port(target_host, parsed.port(), target_https);

    let req_https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(|s| s.trim().eq_ignore_ascii_case("https"))
        .unwrap_or(false);

    for header_name in ["x-forwarded-host", "host"] {
        let Some(raw) = headers
            .get(header_name)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let probe = format!("{}://{raw}", if req_https { "https" } else { "http" });
        if let Ok(req_url) = reqwest::Url::parse(&probe) {
            if let Some(rh) = req_url.host_str() {
                let req_key = canonical_host_port(rh, req_url.port(), req_https);
                let both_default_web_port =
                    matches!(req_key.1, 80 | 443) && matches!(target_key.1, 80 | 443);
                if req_key == target_key || (req_key.0 == target_key.0 && both_default_web_port) {
                    return Err(AppError::BadRequest(
                        "上游站点地址不能指向当前站点自身".to_string(),
                    ));
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn normalize_name(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("模型源名称不能为空".to_string()));
    }
    if trimmed.chars().count() > 64 {
        return Err(AppError::BadRequest(
            "模型源名称长度不能超过 64 个字符".to_string(),
        ));
    }
    Ok(trimmed.to_string())
}

pub(crate) fn normalize_remark(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > 300 {
        return Err(AppError::BadRequest("备注长度不能超过 300 个字符".to_string()));
    }
    Ok(trimmed.to_string())
}

/// 规范化上游 TKEAPI 站点基础地址，兼容粘贴 `/v1`、`/api`、`/api/v1`、`/api/open/v1` 等常见后缀
pub(crate) fn normalize_tkeapi_origin(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::BadRequest("请填写上游 TKEAPI 站点地址".to_string()));
    }
    if trimmed.len() > 256 || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::BadRequest("上游站点地址格式无效".to_string()));
    }
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return Err(AppError::BadRequest(
            "上游站点地址必须以 http:// 或 https:// 开头".to_string(),
        ));
    }
    let mut origin = trimmed.to_string();
    loop {
        let lower = origin.to_ascii_lowercase();
        let stripped = ["/api/open/v1", "/api/open", "/api/v1", "/v1", "/api"]
            .iter()
            .find_map(|suffix| {
                if origin.len() > suffix.len() && lower.ends_with(suffix) {
                    Some(
                        origin[..origin.len() - suffix.len()]
                            .trim_end_matches('/')
                            .to_string(),
                    )
                } else {
                    None
                }
            });
        match stripped {
            Some(next) => origin = next,
            None => break,
        }
    }
    let parsed = reqwest::Url::parse(&origin)
        .map_err(|_| AppError::BadRequest("上游站点地址格式无效".to_string()))?;
    if parsed.host_str().is_none() {
        return Err(AppError::BadRequest("上游站点地址缺少有效域名或主机".to_string()));
    }
    if parsed.query().is_some()
        || parsed.fragment().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(AppError::BadRequest(
            "上游站点地址不能包含查询参数、锚点或认证信息".to_string(),
        ));
    }
    Ok(origin)
}

pub(crate) const WRONG_ACCOUNT_KEY_TYPE_MSG: &str = "请使用站点设置用户账户高级接口密钥";
pub(crate) const INVALID_ACCOUNT_KEY_MSG: &str =
    "账户权限密钥无效，请使用站点设置用户账户高级接口密钥";

/// 识别明显属于「API 令牌请求密钥」（而非「站点设置 → 用户账户高级接口密钥」）的格式特征：
/// - TKEAPI 账户高级接口密钥仅存在两种合法格式：历史 `tb_acct_<hex>` 或现行 44~64 位纯字母数字 Base62；
/// - 若填入 `sk-` / `pk-` / `ak-` / `rk-` / `tk-` 前缀、非 `tb_acct_` 却含 `-` / `_` 分隔符（`generate_api_key` 分段形态），
///   或长度为 40~43 位纯字母数字（仅 `generate_api_key` 40..=64 会生成，账户密钥恒 >= 44），可直接本地零请求拦截提示。
pub(crate) fn looks_like_api_request_token(stripped: &str) -> bool {
    if stripped.is_empty() || stripped.starts_with("tb_acct_") {
        return false;
    }
    let lower = stripped.to_ascii_lowercase();
    for pfx in ["sk-", "sk_", "pk-", "pk_", "ak-", "ak_", "rk-", "rk_", "tk-", "tk_"] {
        if lower.starts_with(pfx) {
            return true;
        }
    }
    let all_token_chars = stripped
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !all_token_chars {
        return false;
    }
    if stripped.contains('-') || stripped.contains('_') {
        return true;
    }
    (40..44).contains(&stripped.len())
}

pub(crate) fn normalize_account_api_key(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed)
        .trim();
    if stripped.is_empty() {
        return Err(AppError::BadRequest("请填写账户权限密钥".to_string()));
    }
    if stripped.len() > 256 || stripped.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::BadRequest("账户权限密钥格式无效".to_string()));
    }
    if looks_like_api_request_token(stripped) {
        return Err(AppError::BadRequest(WRONG_ACCOUNT_KEY_TYPE_MSG.to_string()));
    }
    Ok(stripped.to_string())
}

/// 当上游 `/api/open/v1/*` 返回 `401 Unauthorized` 时，精准区分「误填了纯字母数字形态的 API 令牌请求密钥」与「密钥错误」：
/// 1. 若已升级上游直接返回了中文指引，原样透传（0 额外请求）；
/// 2. 对未升级上游轻量探测只读 `GET {origin}/v1/models`：若返回 200 或带 JSON `error` 的 402/403（如仅限创作中心/已过期/IP限制），
///    即可实锤该串为上游 `api_tokens` 请求令牌，给出精确提示「请使用站点设置用户账户高级接口密钥」。
pub(crate) async fn resolve_account_key_unauthorized_message(
    origin: &str,
    api_key: &str,
    body: &[u8],
) -> String {
    let upstream_msg = extract_remote_error_message(reqwest::StatusCode::UNAUTHORIZED, body);
    if upstream_msg.contains(WRONG_ACCOUNT_KEY_TYPE_MSG) {
        return WRONG_ACCOUNT_KEY_TYPE_MSG.to_string();
    }
    if looks_like_api_request_token(api_key) {
        return WRONG_ACCOUNT_KEY_TYPE_MSG.to_string();
    }
    let probe_url = format!("{}/v1/models", origin.trim_end_matches('/'));
    if let Ok(resp) = source_http_client()
        .get(&probe_url)
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {api_key}"))
        .timeout(Duration::from_secs(4))
        .send()
        .await
    {
        let code = resp.status();
        if code.is_success() {
            return WRONG_ACCOUNT_KEY_TYPE_MSG.to_string();
        }
        if matches!(
            code,
            reqwest::StatusCode::PAYMENT_REQUIRED | reqwest::StatusCode::FORBIDDEN
        ) {
            if let Ok(pbody) = read_capped_body(resp, 16 * 1024).await {
                if serde_json::from_slice::<Value>(&pbody)
                    .ok()
                    .is_some_and(|v| v.get("error").is_some())
                {
                    return WRONG_ACCOUNT_KEY_TYPE_MSG.to_string();
                }
            }
        }
    }
    INVALID_ACCOUNT_KEY_MSG.to_string()
}

pub(crate) fn mask_source_key(raw: &str) -> String {
    let chars: Vec<char> = raw.trim().chars().collect();
    if chars.len() <= 8 {
        return "********".to_string();
    }
    if chars.len() <= 16 {
        let prefix: String = chars[..4].iter().collect();
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        return format!("{prefix}****{suffix}");
    }
    let prefix: String = chars[..12].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}****{suffix}")
}

pub(crate) fn extract_remote_error_message(status: reqwest::StatusCode, body: &[u8]) -> String {
    if let Ok(val) = serde_json::from_slice::<Value>(body) {
        if let Some(msg) = val
            .get("error")
            .and_then(|e| {
                e.as_str()
                    .or_else(|| e.get("message").and_then(Value::as_str))
            })
            .or_else(|| val.get("message").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return format!("HTTP {} · {}", status.as_u16(), msg);
        }
    }
    format!("HTTP {}", status.as_u16())
}

pub(crate) async fn read_capped_body(
    mut resp: reqwest::Response,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if let Some(len) = resp.content_length() {
        if len as usize > max_bytes {
            return Err(format!("上游响应体过大（超过 {} KB 上限）", max_bytes / 1024));
        }
    }
    let mut buf = Vec::with_capacity(
        resp.content_length()
            .map(|n| (n as usize).min(max_bytes))
            .unwrap_or(4096),
    );
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("读取上游响应失败: {e}"))?
    {
        if buf.len().saturating_add(chunk.len()) > max_bytes {
            return Err(format!("上游响应体过大（超过 {} KB 上限）", max_bytes / 1024));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

pub(crate) fn parse_remote_account_payload(val: &Value) -> Result<RemoteAccountInfo, String> {
    let obj = val
        .get("data")
        .filter(|v| v.is_object())
        .unwrap_or(val);
    if !obj.is_object() {
        return Err("上游账户响应不是有效 JSON 对象".to_string());
    }
    let str_field = |key: &str| -> String {
        obj.get(key)
            .and_then(|v| {
                v.as_str()
                    .map(str::to_string)
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            })
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let num_field = |key: &str| -> Option<f64> {
        obj.get(key).and_then(|v| {
            v.as_f64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
        })
        .filter(|v| v.is_finite())
    };

    let uid = str_field("uid");
    let raw_id = str_field("id");
    let user_id = {
        let explicit = str_field("user_id");
        if !explicit.is_empty() {
            explicit
        } else if !uid.is_empty() {
            uid.clone()
        } else {
            raw_id.clone()
        }
    };
    let balance = num_field("balance");
    let gift_balance = num_field("gift_balance");
    let credit_limit = num_field("credit_limit");
    let available_funds = num_field("available_funds").or_else(|| {
        balance.map(|b| {
            crate::money::user_available_funds(
                b,
                gift_balance.unwrap_or(0.0),
                credit_limit.unwrap_or(0.0),
            )
        })
    });
    let cash_in_arrears = obj
        .get("cash_in_arrears")
        .and_then(Value::as_bool)
        .map(i64::from)
        .unwrap_or_else(|| {
            match (balance, credit_limit) {
                (Some(b), c) => i64::from(crate::money::is_cash_in_arrears(b, c.unwrap_or(0.0))),
                _ => 0,
            }
        });

    let mut info = RemoteAccountInfo {
        site_name: str_field("site_name"),
        user_id,
        uid: if uid.is_empty() { raw_id } else { uid },
        username: str_field("username"),
        level_name: str_field("level_name"),
        level_discount: num_field("level_discount"),
        balance,
        gift_balance,
        credit_limit,
        available_funds,
        cash_in_arrears,
        used_quota: num_field("used_quota"),
        currency: str_field("currency"),
        currency_symbol: str_field("currency_symbol"),
        currency_unit: str_field("currency_unit"),
    };
    normalize_remote_account_currency(&mut info);
    Ok(info)
}

/// 规范化上游账户货币代码并按全站标准货币目录补齐缺失符号与单位。
fn normalize_remote_account_currency(info: &mut RemoteAccountInfo) {
    let code = info.currency.trim().to_ascii_uppercase();
    info.currency = code;
    if info.currency_symbol.trim().is_empty() && !info.currency.is_empty() {
        info.currency_symbol =
            super::pricing_guard::resolve_currency_symbol("", &info.currency);
    }
    if info.currency_unit.trim().is_empty() && !info.currency.is_empty() {
        if let Some(meta) = crate::services::fx_rates::currency_meta(&info.currency) {
            info.currency_unit = meta.unit.to_string();
        }
    }
}

/// 将新版解耦后的 `GET /api/open/v1/wallet` 钱包响应合并至 `RemoteAccountInfo`（兼容旧版单 `/account` 与新版 `/account`+`/wallet` 分离）
pub(crate) fn merge_remote_wallet_payload(info: &mut RemoteAccountInfo, val: &Value) {
    let obj = val.get("data").filter(|v| v.is_object()).unwrap_or(val);
    if !obj.is_object() {
        return;
    }
    let str_field = |key: &str| -> String {
        obj.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let num_field = |key: &str| -> Option<f64> {
        obj.get(key)
            .and_then(|v| {
                v.as_f64()
                    .or_else(|| v.as_str().and_then(|s| s.trim().parse::<f64>().ok()))
            })
            .filter(|v| v.is_finite())
    };
    if let Some(b) = num_field("balance") {
        let gift = num_field("gift_balance").unwrap_or(0.0);
        let credit = num_field("credit_limit").unwrap_or(0.0);
        info.balance = Some(b);
        info.gift_balance = Some(gift);
        info.credit_limit = Some(credit);
        info.available_funds = Some(
            num_field("available_funds")
                .unwrap_or_else(|| crate::money::user_available_funds(b, gift, credit)),
        );
        info.cash_in_arrears = obj
            .get("cash_in_arrears")
            .and_then(Value::as_bool)
            .map(i64::from)
            .unwrap_or_else(|| i64::from(crate::money::is_cash_in_arrears(b, credit)));
    }
    if let Some(uq) = num_field("used_quota").or_else(|| num_field("total_consumption")) {
        info.used_quota = Some(uq);
    }
    let cur = str_field("currency");
    if !cur.is_empty() {
        info.currency = cur;
    }
    let sym = str_field("currency_symbol");
    if !sym.is_empty() {
        info.currency_symbol = sym;
    }
    let unit = str_field("currency_unit");
    if !unit.is_empty() {
        info.currency_unit = unit;
    }
    normalize_remote_account_currency(info);
}

pub(crate) fn parse_remote_models_payload(val: &Value) -> Result<Vec<Value>, String> {
    if let Some(arr) = val.get("data").and_then(Value::as_array) {
        return Ok(arr.clone());
    }
    if let Some(arr) = val.as_array() {
        return Ok(arr.clone());
    }
    Err("上游模型列表响应缺少 data 数组".to_string())
}

#[inline]
fn is_blocked_metadata_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.octets()[0] == 0
                // 阿里云 (100.100.100.200) 与火山引擎 (100.96.0.96) 云元数据服务
                || v4 == Ipv4Addr::new(100, 100, 100, 200)
                || v4 == Ipv4Addr::new(100, 96, 0, 96)
        }
        IpAddr::V6(v6) => {
            v6.is_unspecified()
                || v6.is_multicast()
                || v6.is_unicast_link_local()
                // AWS IPv6 IMDS (fd00:ec2::254)
                || v6 == Ipv6Addr::new(0xfd00, 0x0ec2, 0, 0, 0, 0, 0, 0x0254)
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| is_blocked_metadata_ip(IpAddr::V4(v4)))
        }
    }
}

pub(crate) fn is_allowed_source_url(url: &reqwest::Url) -> bool {
    if url.scheme() != "http" && url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let clean_host = host.trim_matches(['[', ']']).trim_end_matches('.');
    if clean_host.is_empty() {
        return false;
    }
    if clean_host.eq_ignore_ascii_case("metadata.google.internal")
        || clean_host.eq_ignore_ascii_case("metadata.goog")
        || clean_host.eq_ignore_ascii_case("metadata.azure.com")
        || clean_host.eq_ignore_ascii_case("instance-data")
    {
        return false;
    }
    if let Ok(ip) = clean_host.parse::<IpAddr>() {
        return !is_blocked_metadata_ip(ip);
    }
    true
}

/// 允许公网与内网直连，但建连解析时强制拦截云元数据与无效保留 IP（根治 DNS Rebinding 与跳转绕过）。
struct SafeSourceDnsResolver;

impl reqwest::dns::Resolve for SafeSourceDnsResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let clean_host = host.trim_matches(['[', ']']).trim_end_matches('.');
            if clean_host.eq_ignore_ascii_case("metadata.google.internal")
                || clean_host.eq_ignore_ascii_case("metadata.goog")
                || clean_host.eq_ignore_ascii_case("metadata.azure.com")
                || clean_host.eq_ignore_ascii_case("instance-data")
            {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "blocked metadata hostname",
                )
                .into());
            }
            let resolved: Vec<std::net::SocketAddr> =
                tokio::net::lookup_host((clean_host, 0)).await?.collect();
            if resolved.iter().any(|a| is_blocked_metadata_ip(a.ip())) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "upstream host resolved to blocked metadata IP",
                )
                .into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(resolved.into_iter());
            Ok(addrs)
        })
    }
}

pub(crate) fn source_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        // 禁用跨站自动重定向（彻底杜绝 302 泄漏 X-Account-Api-Key 密钥头与重定向 SSRF）
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .dns_resolver(std::sync::Arc::new(SafeSourceDnsResolver))
            .tcp_nodelay(true)
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

pub(crate) async fn ensure_safe_source_url(origin: &str) -> AppResult<()> {
    let url = reqwest::Url::parse(origin)
        .map_err(|_| AppError::BadRequest("上游站点地址格式无效".to_string()))?;
    if !is_allowed_source_url(&url) {
        return Err(AppError::BadRequest(
            "上游站点地址不允许指向云元数据或无效保留地址".to_string(),
        ));
    }
    let clean_host = url
        .host_str()
        .unwrap_or("")
        .trim_matches(['[', ']'])
        .trim_end_matches('.');
    // 若为域名且 DNS 已解析，拒绝解析指向云元数据 IP 的域名（DNS 解析交由客户端代理时不误拦）
    if clean_host.parse::<IpAddr>().is_err() {
        let port = url.port_or_known_default().unwrap_or(80);
        if let Ok(addrs) = tokio::net::lookup_host((clean_host, port)).await {
            if addrs.into_iter().any(|a| is_blocked_metadata_ip(a.ip())) {
                return Err(AppError::BadRequest(
                    "上游站点域名解析指向了受限的云元数据或保留地址".to_string(),
                ));
            }
        }
    }
    Ok(())
}

/// 规范化上游 TKEAPI 备用站点地址列表（剥离常见路径后缀、去重、剔除与主地址重复项、上限 10 个）
pub(crate) fn normalize_tkeapi_backup_origins(
    primary: &str,
    raw_list: &[String],
) -> AppResult<Vec<String>> {
    crate::relay::domain_pool::normalize_backup_base_urls(primary, raw_list, true)
        .map_err(AppError::BadRequest)
}

/// 统一校验主域名与全部备用域名的防自回环与防云元数据安全约束，返回按配置顺序去重后的完整域名列表。
pub(crate) async fn validate_tkeapi_origins(
    headers: Option<&HeaderMap>,
    primary: &str,
    backups: &[String],
) -> AppResult<Vec<String>> {
    let origins = crate::relay::domain_pool::combine_base_urls(primary, backups);
    for origin in &origins {
        if let Some(h) = headers {
            reject_self_origin(h, origin)?;
        }
        ensure_safe_source_url(origin).await?;
    }
    Ok(origins)
}

/// 面向 TKEAPI 模型源控制面 API 的多域名容灾发送：
/// 统一复用 `domain_pool::send_built`（建连失败可切域，非幂等超时仅降权不重发）。
pub(crate) async fn send_source_request_failover<F>(
    origins: &[String],
    idempotent: bool,
    build_req: F,
) -> Result<(String, reqwest::Response), String>
where
    F: FnMut(&str) -> reqwest::RequestBuilder,
{
    let Some((primary, backups)) = origins.split_first() else {
        return Err("缺少有效的上游站点地址".to_string());
    };
    crate::relay::domain_pool::send_built(
        primary,
        backups,
        crate::relay::domain_pool::SendPolicy::for_method(idempotent),
        build_req,
        crate::relay::domain_pool::plain_send,
    )
    .await.map_err(Into::into)
}

#[inline]
fn with_account_key_headers(
    builder: reqwest::RequestBuilder,
    api_key: &str,
) -> reqwest::RequestBuilder {
    builder
        .header(reqwest::header::AUTHORIZATION, format!("Bearer {api_key}"))
        .header("X-Account-Api-Key", api_key)
        .header(reqwest::header::CACHE_CONTROL, "no-cache")
        .header(reqwest::header::PRAGMA, "no-cache")
}

pub(crate) async fn fetch_remote_account_single(origin: &str, api_key: &str) -> RemoteAccountFetch {
    let url = format!("{origin}/api/open/v1/account");
    let resp = match with_account_key_headers(source_http_client().get(&url), api_key)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => return RemoteAccountFetch::Err(format!("请求上游账户接口失败: {e}")),
    };
    let mut res = parse_remote_account_response(origin, api_key, resp).await;
    if let RemoteAccountFetch::Ok(ref mut info) = res {
        if info.balance.is_none() || info.currency.is_empty() {
            enrich_remote_wallet_from_origin(origin, api_key, info).await;
        }
    }
    res
}

async fn enrich_remote_wallet_from_origin(
    origin: &str,
    api_key: &str,
    info: &mut RemoteAccountInfo,
) {
    let wallet_url = format!("{origin}/api/open/v1/wallet");
    let Ok(resp) = with_account_key_headers(source_http_client().get(&wallet_url), api_key)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
    else {
        return;
    };
    if !resp.status().is_success() {
        return;
    }
    let Ok(body) = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES).await else {
        return;
    };
    if let Ok(val) = serde_json::from_slice::<Value>(&body) {
        merge_remote_wallet_payload(info, &val);
    }
}

async fn parse_remote_account_response(
    origin: &str,
    api_key: &str,
    resp: reqwest::Response,
) -> RemoteAccountFetch {
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND
        || status == reqwest::StatusCode::METHOD_NOT_ALLOWED
    {
        return RemoteAccountFetch::Unsupported;
    }
    let body = match read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES).await {
        Ok(b) => b,
        Err(e) => return RemoteAccountFetch::Err(e),
    };
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return RemoteAccountFetch::Err(
            resolve_account_key_unauthorized_message(origin, api_key, &body).await,
        );
    }
    if !status.is_success() {
        return RemoteAccountFetch::Err(extract_remote_error_message(status, &body));
    }
    match serde_json::from_slice::<Value>(&body)
        .map_err(|e| format!("解析上游账户 JSON 失败: {e}"))
        .and_then(|v| parse_remote_account_payload(&v))
    {
        Ok(info) => RemoteAccountFetch::Ok(info),
        Err(e) => RemoteAccountFetch::Err(e),
    }
}

pub(crate) async fn fetch_remote_account(origins: &[String], api_key: &str) -> RemoteAccountFetch {
    let (chosen_origin, resp) = match send_source_request_failover(origins, true, |origin| {
        let url = format!("{origin}/api/open/v1/account");
        with_account_key_headers(source_http_client().get(&url), api_key)
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    {
        Ok(pair) => pair,
        Err(e) => return RemoteAccountFetch::Err(format!("请求上游账户接口失败: {e}")),
    };
    let mut res = parse_remote_account_response(&chosen_origin, api_key, resp).await;
    if let RemoteAccountFetch::Ok(ref mut info) = res {
        if info.balance.is_none() || info.currency.is_empty() {
            enrich_remote_wallet_from_origin(&chosen_origin, api_key, info).await;
        }
    }
    res
}

pub(crate) async fn fetch_remote_models_single(
    origin: &str,
    api_key: &str,
) -> Result<Vec<Value>, String> {
    let url = format!("{origin}/api/open/v1/models?include_price_history=0&refresh=1");
    let resp = with_account_key_headers(source_http_client().get(&url), api_key)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await
        .map_err(|e| format!("请求上游模型接口失败: {e}"))?;
    parse_remote_models_response(origin, api_key, resp).await
}

async fn parse_remote_models_response(
    origin: &str,
    api_key: &str,
    resp: reqwest::Response,
) -> Result<Vec<Value>, String> {
    let status = resp.status();
    let body = read_capped_body(resp, MAX_MODELS_BODY_BYTES).await?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(resolve_account_key_unauthorized_message(origin, api_key, &body).await);
    }
    if !status.is_success() {
        return Err(extract_remote_error_message(status, &body));
    }
    let val: Value =
        serde_json::from_slice(&body).map_err(|e| format!("解析上游模型 JSON 失败: {e}"))?;
    parse_remote_models_payload(&val)
}

pub(crate) async fn fetch_remote_models(
    origins: &[String],
    api_key: &str,
) -> Result<Vec<Value>, String> {
    let (chosen_origin, resp) = send_source_request_failover(origins, true, |origin| {
        let url = format!("{origin}/api/open/v1/models?include_price_history=0&refresh=1");
        with_account_key_headers(source_http_client().get(&url), api_key)
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| format!("请求上游模型接口失败: {e}"))?;
    parse_remote_models_response(&chosen_origin, api_key, resp).await
}

/// 从上游模型列表响应中精确匹配目标单模型（优先按唯一 `remote_mid` 匹配，缺省 `mid` 时回退按 `remote_model_id` 精确匹配）。
pub(crate) fn pick_matching_remote_model(
    items: Vec<Value>,
    remote_mid: &str,
    remote_model_id: &str,
) -> Option<Value> {
    let mid_needle = remote_mid.trim();
    if !mid_needle.is_empty() {
        return items.into_iter().find(|m| {
            m.get("mid")
                .and_then(Value::as_str)
                .map(str::trim)
                .is_some_and(|mid| mid.eq_ignore_ascii_case(mid_needle))
        });
    }
    let id_needle = remote_model_id.trim();
    if id_needle.is_empty() {
        return None;
    }
    items.into_iter().find(|m| {
        m.get("model_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .is_some_and(|id| id.eq_ignore_ascii_case(id_needle))
    })
}

/// 实时向源站拉取单个模型的最新定价与折扣画像（同时携带 `refresh=1`、`mid`/`model_id` 与兼容旧版源站的 `keyword`）。
pub(crate) async fn fetch_remote_single_model(
    origins: &[String],
    api_key: &str,
    remote_mid: &str,
    remote_model_id: &str,
) -> Result<Option<Value>, String> {
    let mid_trimmed = remote_mid.trim();
    let model_id_trimmed = remote_model_id.trim();
    let build_url = |origin: &str| -> Result<String, String> {
        let mut url = reqwest::Url::parse(&format!("{origin}/api/open/v1/models"))
            .map_err(|_| "上游站点地址格式无效".to_string())?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("include_price_history", "0");
            pairs.append_pair("refresh", "1");
            if !mid_trimmed.is_empty() {
                pairs.append_pair("mid", mid_trimmed);
                pairs.append_pair("keyword", mid_trimmed);
            } else if !model_id_trimmed.is_empty() {
                pairs.append_pair("model_id", model_id_trimmed);
                pairs.append_pair("keyword", model_id_trimmed);
            }
        }
        Ok(url.into())
    };
    if let Some(first) = origins.first() {
        let _ = build_url(first)?;
    }
    let (chosen_origin, resp) = send_source_request_failover(origins, true, |origin| {
        let url_str = build_url(origin).unwrap_or_else(|_| {
            format!("{origin}/api/open/v1/models?include_price_history=0&refresh=1")
        });
        with_account_key_headers(source_http_client().get(&url_str), api_key)
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| format!("请求上游模型接口失败: {e}"))?;
    let items = parse_remote_models_response(&chosen_origin, api_key, resp).await?;
    Ok(pick_matching_remote_model(
        items,
        mid_trimmed,
        model_id_trimmed,
    ))
}

pub(crate) async fn fetch_remote_price_history(
    origins: &[String],
    api_key: &str,
    query: &SourcePriceHistoryQuery,
) -> AppResult<Value> {
    let build_url = |origin: &str| -> Result<String, AppError> {
        let mut url = reqwest::Url::parse(&format!("{origin}/api/open/v1/models/price-history"))
            .map_err(|_| AppError::BadRequest("上游站点地址格式无效".to_string()))?;
        {
            let mut pairs = url.query_pairs_mut();
            if let Some(model_id) = query
                .model_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                pairs.append_pair("model_id", model_id);
            }
            if let Some(change_type) = query
                .change_type
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != "all")
            {
                pairs.append_pair("change_type", change_type);
            }
            let limit = query.limit.unwrap_or(50).clamp(1, 200);
            pairs.append_pair("limit", &limit.to_string());
        }
        Ok(url.into())
    };
    // 预校验至少主地址可构造 URL
    if let Some(first) = origins.first() {
        let _ = build_url(first)?;
    }
    let (_, resp) = send_source_request_failover(origins, true, |origin| {
        let url_str = build_url(origin)
            .unwrap_or_else(|_| format!("{origin}/api/open/v1/models/price-history"));
        with_account_key_headers(source_http_client().get(&url_str), api_key)
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| AppError::BadRequest(format!("拉取上游调价历史失败: {e}")))?;
    let status = resp.status();
    let body = read_capped_body(resp, MAX_HISTORY_BODY_BYTES)
        .await
        .map_err(AppError::BadRequest)?;
    if !status.is_success() {
        return Err(AppError::BadRequest(extract_remote_error_message(
            status, &body,
        )));
    }
    serde_json::from_slice::<Value>(&body)
        .map_err(|e| AppError::BadRequest(format!("解析上游调价历史失败: {e}")))
}
