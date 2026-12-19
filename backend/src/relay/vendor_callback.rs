/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 厂商 callback 代理：上游体含根级 `callback_url` 时改写为系统地址。
//! 本入口只查 logs、不写库；非级联则原文转发客户端；级联交由后台轮询结案后再通知。

use crate::error::AppResult;
use crate::AppState;
use axum::{
    body::Bytes,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use serde_json::{json, Value};
use std::sync::{Arc, RwLock};

const CB_KEY: &str = "callback_url";

static LAST_BROWSER_ORIGIN: RwLock<Option<String>> = RwLock::new(None);

/// 从上游或客户端请求 JSON 提取 `callback_url`（兼容根级与 options.callback_url）
pub fn extract_client_callback_url(v: &Value) -> Option<String> {
    v.get(CB_KEY)
        .or_else(|| v.pointer("/options/callback_url"))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 将上游 body 的 `callback_url` 改写为系统地址（兼容根级与 options.callback_url）
pub fn rewrite_upstream_callback(body: &mut Value, system_url: &str) {
    if body
        .get(CB_KEY)
        .and_then(|x| x.as_str())
        .is_some_and(|s| !s.trim().is_empty())
    {
        body[CB_KEY] = json!(system_url);
    }
    if body
        .get("callbackUrl")
        .and_then(|x| x.as_str())
        .is_some_and(|s| !s.trim().is_empty())
    {
        body["callbackUrl"] = json!(system_url);
    }
    if let Some(opt_cb) = body.pointer_mut("/options/callback_url") {
        if opt_cb.as_str().is_some_and(|s| !s.trim().is_empty()) {
            *opt_cb = json!(system_url);
        }
    }
}

fn host_of(s: &str) -> &str {
    s.split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(s)
        .split(['/', ':'])
        .next()
        .unwrap_or("")
        .trim()
}

fn extract_header_origin(headers: &axum::http::HeaderMap) -> Option<String> {
    let hdr = |k| {
        headers
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "null")
    };
    // Origin 也必须按 URL 解析：`https://本站:9001@evil.com` 的真实 host 是 evil.com，按字符串截取会误判为本站并污染缓存。
    let u = reqwest::Url::parse(hdr("origin").or_else(|| hdr("referer"))?).ok()?;
    Some(u.origin().ascii_serialization()).filter(|s| s != "null")
}

pub(crate) fn is_internal_proxy_host(raw: &str) -> bool {
    let h = host_of(raw);
    if h.is_empty()
        || h.eq_ignore_ascii_case("localhost")
        || h.eq_ignore_ascii_case("backend")
        || h.eq_ignore_ascii_case("tb_backend")
        || h.ends_with(".internal")
    {
        return true;
    }
    if let Ok(ip) = h.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            std::net::IpAddr::V6(v6) => v6.is_loopback() || (v6.octets()[0] & 0xfe) == 0xfc,
        };
    }
    false
}

fn select_raw_host(headers: &axum::http::HeaderMap) -> Option<&str> {
    let hdr = |k| {
        headers
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    match (hdr("x-forwarded-host"), hdr("host")) {
        (Some(a), Some(b)) if !a.contains(':') && b.contains(':') => Some(b),
        (Some(a), Some(b))
            if !is_internal_proxy_host(b) && !host_of(a).eq_ignore_ascii_case(host_of(b)) =>
        {
            Some(b)
        }
        (a, b) => a.or(b),
    }
}

/// 记录控制台浏览器请求带显式端口的 Origin（如 IP:端口），供反代剥离端口时的 API 请求兜底还原
pub fn note_browser_origin(headers: &axum::http::HeaderMap) {
    let Some(origin) = extract_header_origin(headers) else { return };
    if headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|p| p.trim().eq_ignore_ascii_case("https"))
        && origin.starts_with("http://")
    {
        return;
    }
    if headers
        .get("x-forwarded-port")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .is_some_and(|p| p == "80" || p == "443")
    {
        return;
    }
    if let Some(raw_host) = select_raw_host(headers) {
        if !host_of(raw_host).eq_ignore_ascii_case(host_of(&origin)) {
            return;
        }
        if raw_host.contains(':') {
            let origin_hp = origin.split_once("://").map(|(_, hp)| hp).unwrap_or("");
            if !raw_host.eq_ignore_ascii_case(origin_hp) {
                return;
            }
        }
    }
    if origin.split_once("://").is_some_and(|(_, hp)| hp.contains(':'))
        && !LAST_BROWSER_ORIGIN
            .read()
            .ok()
            .is_some_and(|g| g.as_deref() == Some(origin.as_str()))
    {
        if let Ok(mut w) = LAST_BROWSER_ORIGIN.write() {
            *w = Some(origin);
        }
    }
}

/// 从请求头推断服务根地址（与支付回调逻辑相同）。
/// 优先级：`PUBLIC_API_URL` 环境变量 → 同源 `Origin`/`Referer` 头 → `X-Forwarded-Host` / `Host` 头（含端口补齐）
pub fn infer_base_url(headers: &axum::http::HeaderMap) -> String {
    infer_base_url_with_fallback(headers, "http://localhost:3000")
}

pub fn infer_base_url_with_fallback(headers: &axum::http::HeaderMap, fallback: &str) -> String {
    let hdr = |k| {
        headers
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let raw_host = select_raw_host(headers);
    std::env::var("PUBLIC_API_URL")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let rh = raw_host?;
            let origin = extract_header_origin(headers)?;
            if !host_of(rh).eq_ignore_ascii_case(host_of(&origin)) {
                return None;
            }
            if rh.contains(':') {
                let origin_hp = origin.split_once("://").map(|(_, hp)| hp).unwrap_or("");
                if !rh.eq_ignore_ascii_case(origin_hp) {
                    return None;
                }
            }
            if hdr("x-forwarded-proto").is_some_and(|p| p.eq_ignore_ascii_case("https"))
                && origin.starts_with("http://")
            {
                return None;
            }
            if hdr("x-forwarded-port").is_some_and(|p| p == "80" || p == "443")
                && origin.split_once("://").is_some_and(|(_, hp)| hp.contains(':'))
            {
                return None;
            }
            Some(origin)
        })
        .or_else(|| {
            let raw_host = raw_host?;
            let mut host = raw_host.to_string();
            if !raw_host.contains(':') {
                if let Some(p) = hdr("x-forwarded-port").filter(|&p| p != "80" && p != "443") {
                    host = format!("{raw_host}:{p}");
                } else if let Some(saved) = LAST_BROWSER_ORIGIN.read().ok().and_then(|g| g.clone())
                {
                    if let Some((_, hp)) = saved.split_once("://").filter(|(_, hp)| {
                        hp.strip_prefix(raw_host)
                            .is_some_and(|rest| rest.starts_with(':'))
                    }) {
                        if hdr("x-forwarded-proto").is_none() {
                            return Some(saved);
                        }
                        host = hp.to_string();
                    }
                }
            }
            let is_ip_or_local = host.contains("localhost")
                || host_of(&host).parse::<std::net::IpAddr>().is_ok();
            let scheme =
                hdr("x-forwarded-proto").unwrap_or(if is_ip_or_local && !host.ends_with(":443") {
                    "http"
                } else {
                    "https"
                });
            Some(format!("{scheme}://{host}"))
        })
        .unwrap_or_else(|| fallback.to_string())
        .trim_end_matches('/')
        .to_string()
}

fn sign_vendor_callback_id(db_log_id: i64, secret: &str) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    type HmacSha256 = Hmac<Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(secret.as_bytes()).expect("HMAC key length is always valid");
    mac.update(format!("vendor_cb:{db_log_id}").as_bytes());
    let full = hex::encode(mac.finalize().into_bytes());
    full[..16].to_string()
}

fn verify_vendor_callback_sig(db_log_id: i64, secret: &str, provided_sig: &str) -> bool {
    if secret.is_empty() || provided_sig.len() != 16 {
        return false;
    }
    let expected = sign_vendor_callback_id(db_log_id, secret);
    expected.as_bytes().len() == provided_sig.as_bytes().len()
        && expected
            .as_bytes()
            .iter()
            .zip(provided_sig.as_bytes().iter())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// 构造系统回调地址并附带 HMAC 防伪签名（优先使用非空 `base_url`，否则按请求头/环境变量推断）
pub fn system_callback_url(
    db_log_id: i64,
    headers: Option<&axum::http::HeaderMap>,
    base_url: Option<&str>,
    secret: &str,
) -> String {
    let base = base_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_end_matches('/').to_string())
        .unwrap_or_else(|| match headers {
            Some(h) => infer_base_url(h),
            None => infer_base_url(&axum::http::HeaderMap::new()),
        });
    format!(
        "{base}/api/v1/relay/vendor-callback/{db_log_id}?sig={}",
        sign_vendor_callback_id(db_log_id, secret)
    )
}

pub fn stash_cb_in_plugin_tag(tag: &mut Value, client_url: &str, headers: &axum::http::HeaderMap) {
    tag["cb"] = json!(client_url);
    tag["cb_base"] = json!(infer_base_url(headers));
}

pub fn cb_from_plugin_tag(plugin_tag: &str) -> Option<String> {
    let v: Value = serde_json::from_str(plugin_tag).ok()?;
    v.get("cb")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

async fn post_official(client_url: &str, official: &str) {
    if !crate::services::http_client::is_safe_outbound_url_fast(client_url) {
        tracing::warn!(
            "[VendorCallback] 非法或内网 callback_url，已阻断: {}",
            client_url
        );
        return;
    }
    match crate::services::http_client::safe_outbound_client()
        .post(client_url)
        .header("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(10))
        .body(crate::relay::forward::normalize_origin_video_url(
            official.to_string(),
        ))
        .send()
        .await
    {
        Ok(resp) => {
            let safe_url = client_url.split(['?', '#']).next().unwrap_or(client_url);
            crate::relay_debug!(
                "[VendorCallback] 已转发 url={} status={}",
                safe_url,
                resp.status()
            );
        }
        Err(e) => {
            let safe_url = client_url.split(['?', '#']).next().unwrap_or(client_url);
            tracing::warn!("[VendorCallback] 转发失败 url={} err={}", safe_url, e);
        }
    }
}

/// 直接向已知客户端 callback URL 转发
pub async fn notify_client(client_url: &str, official: &str) {
    post_official(client_url, official).await;
}

/// 有客户端 callback 时转发；`plugin_tag` 由调用方传入
pub async fn forward_official_to_client(plugin_tag: &str, official: &str) {
    let Some(url) = cb_from_plugin_tag(plugin_tag) else {
        return;
    };
    post_official(&url, official).await;
}

fn build_client_callback_payload(
    src: &str,
    status_code: i64,
    model: &str,
    task_id: &str,
    endpoint: &str,
    action_type: &str,
    upstream_model: Option<&str>,
) -> String {
    let clean_ep = endpoint.split(['|', '?']).next().unwrap_or("");
    let q_path = super::forward::to_official_query_path(clean_ep, task_id);
    let cat = super::task::media_protocol_category(action_type, clean_ep);
    let mut out = super::response_formatter::apply_format(
        &q_path,
        cat,
        src,
        true,
        (!task_id.is_empty()).then_some(task_id),
    );
    super::response_formatter::json_remove_fields(&mut out, &["billing"]);
    if status_code != 200 {
        out = super::task::ensure_client_async_failed(
            &q_path,
            cat,
            task_id,
            &out,
            src,
            u16::try_from(status_code).ok(),
        );
        out = super::proxy::replace_upstream_model_in_error(&out, model, upstream_model);
    } else if !task_id.is_empty() {
        super::response_formatter::force_json_task_id(&mut out, task_id);
    }
    if !model.is_empty() {
        if let Ok(m) = serde_json::to_string(model) {
            super::response_formatter::json_root_set(&mut out, "model", &m);
        }
    }
    out
}

/// 厂商 callback：只读 logs；级联不转发；非级联按已结算落库体与脱敏规则转客户端
pub async fn vendor_callback(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
    body: Bytes,
) -> AppResult<impl IntoResponse> {
    if id <= 0 {
        return Ok((StatusCode::BAD_REQUEST, "无效 id").into_response());
    }
    let provided_sig = params.get("sig").map(String::as_str).unwrap_or("");
    if !verify_vendor_callback_sig(id, &state.config.jwt_secret, provided_sig) {
        return Ok((StatusCode::FORBIDDEN, "回调签名校验失败").into_response());
    }

    let log_meta: Option<(String, i64, i64)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT COALESCE(plugin_tag,''), COALESCE(status_code, 0), COALESCE(is_completed, 0) FROM logs WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();

    let Some((plugin_tag, status_code, is_completed)) = log_meta else {
        return Ok((StatusCode::NOT_FOUND, "日志不存在").into_response());
    };

    if status_code == 499 {
        crate::relay_debug!("[VendorCallback] 任务已取消(499)，阻断回调推送 id={}", id);
        return Ok((StatusCode::OK, "ok").into_response());
    }

    // 级联：S1 上游回调只 ack，用户通知由后台轮询 S2 结案后处理
    if super::cascade::cascade_plugin_tag_present(&plugin_tag) {
        crate::relay_debug!("[VendorCallback] 级联跳过 id={}", id);
        return Ok((StatusCode::OK, "ok").into_response());
    }

    if let Some(url) = cb_from_plugin_tag(&plugin_tag) {
        let raw_cb = String::from_utf8_lossy(&body).to_string();
        let state2 = state.clone();
        tokio::spawn(async move {
            // 先完成本地扣费结算再向客户端回调推送成片结果，杜绝未结算即泄露成片链接或被抢先取消退费
            if is_completed == 0 {
                let _ = super::task::sync_single_task(&state2, id, false).await;
            }
            type SettledCbRow = (
                i64,
                i64,
                String,
                String,
                String,
                String,
                Option<String>,
                Option<String>,
            );
            let upstream_model_sql = crate::api::logs::SQL_UPSTREAM_MODEL_EXPR;
            let settled: Option<SettledCbRow> = sqlx::query_as(
                &state2.db.format_query(&format!(
                    "SELECT COALESCE(l.is_completed, 0), COALESCE(l.status_code, 0), \
                     COALESCE(l.model, ''), COALESCE(l.task_id, ''), \
                     COALESCE(l.endpoint, ''), COALESCE(l.action_type, ''), \
                     NULLIF(BTRIM(l.response_content), ''), \
                     CASE WHEN COALESCE(l.status_code, 0) <> 200 THEN {upstream_model_sql} ELSE NULL END \
                     FROM logs l WHERE l.id = ?"
                )),
            )
            .bind(id)
            .fetch_optional(&state2.db.pool)
            .await
            .ok()
            .flatten();
            let Some((1, st, model, task_id, ep, cat, stored_resp, upstream_model)) =
                settled.filter(|r| r.0 == 1 && r.1 != 499)
            else {
                crate::relay_debug!("[VendorCallback] 任务尚未完成结算或已取消，跳过回调转发 id={}", id);
                return;
            };
            let official = build_client_callback_payload(
                stored_resp.as_deref().unwrap_or(&raw_cb),
                st,
                &model,
                &task_id,
                &ep,
                &cat,
                upstream_model.as_deref(),
            );
            post_official(&url, &official).await;
        });
    }

    Ok((StatusCode::OK, "ok").into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{HeaderMap, HeaderValue};

    #[test]
    fn test_infer_base_url_preserves_ip_port_and_domain() {
        // 1. Host 含 IP:端口
        let mut h1 = HeaderMap::new();
        h1.insert("host", HeaderValue::from_static("203.0.113.94:9000"));
        h1.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        assert_eq!(infer_base_url(&h1), "http://203.0.113.94:9000");

        // 2. X-Forwarded-Host 被剥离端口，但 Host 带有端口时优先保留端口
        let mut h2 = HeaderMap::new();
        h2.insert(
            "x-forwarded-host",
            HeaderValue::from_static("203.0.113.94"),
        );
        h2.insert("host", HeaderValue::from_static("203.0.113.94:9000"));
        h2.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        assert_eq!(infer_base_url(&h2), "http://203.0.113.94:9000");

        // 3. Host 与 X-Forwarded-Host 都被反代剥离端口，但 X-Forwarded-Port 存在
        let mut h3 = HeaderMap::new();
        h3.insert("host", HeaderValue::from_static("203.0.113.94"));
        h3.insert("x-forwarded-port", HeaderValue::from_static("9000"));
        h3.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        assert_eq!(infer_base_url(&h3), "http://203.0.113.94:9000");

        // 4. 浏览器访问控制台记录了 Origin/Referer 后，API 请求即使被反代剥掉端口也能自动补齐
        let mut browser_headers = HeaderMap::new();
        browser_headers.insert(
            "referer",
            HeaderValue::from_static("http://203.0.113.94:9000/tokens"),
        );
        note_browser_origin(&browser_headers);

        let mut api_headers = HeaderMap::new();
        api_headers.insert("host", HeaderValue::from_static("203.0.113.94"));
        api_headers.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        assert_eq!(infer_base_url(&api_headers), "http://203.0.113.94:9000");

        // 5. 常规域名访问不受影响（即使未带 x-forwarded-proto 也默认 https）
        let mut domain_headers = HeaderMap::new();
        domain_headers.insert("host", HeaderValue::from_static("api.example.com"));
        assert_eq!(infer_base_url(&domain_headers), "https://api.example.com");

        // 6. OAuth 回调场景：Edge 浏览器跨域跳转携带第三方 Referer（如 accounts.google.com），绝不能篡改本站 Base URL
        let mut oauth_headers = HeaderMap::new();
        oauth_headers.insert("host", HeaderValue::from_static("app.example.com"));
        oauth_headers.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        oauth_headers.insert(
            "referer",
            HeaderValue::from_static("https://accounts.google.com/"),
        );
        assert_eq!(infer_base_url(&oauth_headers), "https://app.example.com");

        // 7. OAuth 回调场景（IP:端口）：跨域跳转携带第三方 Referer，保持本站 IP 和端口
        let mut ip_oauth_headers = HeaderMap::new();
        ip_oauth_headers.insert("host", HeaderValue::from_static("203.0.113.94:9000"));
        ip_oauth_headers.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        ip_oauth_headers.insert(
            "referer",
            HeaderValue::from_static("https://accounts.google.com/"),
        );
        assert_eq!(infer_base_url(&ip_oauth_headers), "http://203.0.113.94:9000");

        // 8. OAuth 回调场景（IP 反代剥离端口）：前序有控制台访问记录，回调虽带第三方 Referer，依然能精确还原端口
        let mut ip_stripped_oauth = HeaderMap::new();
        ip_stripped_oauth.insert("host", HeaderValue::from_static("203.0.113.94"));
        ip_stripped_oauth.insert("x-forwarded-proto", HeaderValue::from_static("http"));
        ip_stripped_oauth.insert(
            "referer",
            HeaderValue::from_static("https://accounts.google.com/"),
        );
        assert_eq!(infer_base_url(&ip_stripped_oauth), "http://203.0.113.94:9000");

        // 9. 异常请求（完全无 Host / X-Forwarded-Host）携带第三方 Referer：绝不盲信外域，回退至 fallback
        let mut no_host_headers = HeaderMap::new();
        no_host_headers.insert(
            "referer",
            HeaderValue::from_static("https://accounts.google.com/"),
        );
        assert_eq!(
            infer_base_url_with_fallback(&no_host_headers, "https://app.example.com"),
            "https://app.example.com"
        );
    }

    #[test]
    fn test_userinfo_origin_cannot_poison_base_url() {
        let mut attack = HeaderMap::new();
        attack.insert("host", HeaderValue::from_static("www.example.com"));
        attack.insert(
            "origin",
            HeaderValue::from_static("https://www.example.com:9001@evil.com"),
        );
        assert_eq!(infer_base_url(&attack), "https://www.example.com");
        note_browser_origin(&attack);

        // OAuth 回调带第三方 Referer，走 Host 兜底分支，不能读到被污染的缓存
        let mut callback = HeaderMap::new();
        callback.insert("host", HeaderValue::from_static("www.example.com"));
        callback.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        callback.insert(
            "referer",
            HeaderValue::from_static("https://accounts.google.com/"),
        );
        assert_eq!(infer_base_url(&callback), "https://www.example.com");
    }

    #[test]
    fn test_spoofed_forwarded_host_and_downgrade_blocked() {
        // 1. 外层反代设置了公网 Host，攻击者伪造 X-Forwarded-Host: evil.com 不可覆盖真实 Host
        let mut spoof_xfh = HeaderMap::new();
        spoof_xfh.insert("host", HeaderValue::from_static("www.example.com"));
        spoof_xfh.insert("x-forwarded-host", HeaderValue::from_static("evil.com"));
        spoof_xfh.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert_eq!(infer_base_url(&spoof_xfh), "https://www.example.com");

        // 2. X-Forwarded-Proto 为 https 时，伪造 http:// 同源 Origin 不可降级为 http
        let mut downgrade = HeaderMap::new();
        downgrade.insert("host", HeaderValue::from_static("www.example.com"));
        downgrade.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        downgrade.insert("origin", HeaderValue::from_static("http://www.example.com"));
        assert_eq!(infer_base_url(&downgrade), "https://www.example.com");

        // 3. Host 带有明确端口或 X-Forwarded-Port=443 时，伪造非标端口 Origin 不可篡改或污染缓存
        let mut fake_port = HeaderMap::new();
        fake_port.insert("host", HeaderValue::from_static("www.example.com"));
        fake_port.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        fake_port.insert("x-forwarded-port", HeaderValue::from_static("443"));
        fake_port.insert(
            "origin",
            HeaderValue::from_static("https://www.example.com:65535"),
        );
        assert_eq!(infer_base_url(&fake_port), "https://www.example.com");
        note_browser_origin(&fake_port);
        let mut follow_up = HeaderMap::new();
        follow_up.insert("host", HeaderValue::from_static("www.example.com"));
        follow_up.insert("x-forwarded-proto", HeaderValue::from_static("https"));
        assert_eq!(infer_base_url(&follow_up), "https://www.example.com");
    }

    #[test]
    fn test_extract_and_rewrite_options_callback_url() {
        let req = json!({
            "prompt": "flying bird",
            "options": {
                "callback_url": "https://client.example.com/webhook"
            }
        });
        assert_eq!(
            extract_client_callback_url(&req),
            Some("https://client.example.com/webhook".to_string())
        );

        let mut upstream = req.clone();
        rewrite_upstream_callback(&mut upstream, "https://api.example.com/v1/callback/123");
        assert_eq!(
            upstream["options"]["callback_url"],
            "https://api.example.com/v1/callback/123"
        );
    }

    #[test]
    fn test_build_client_callback_payload_sanitizes_upstream_leaks() {
        let parse = |s: String| -> Value { serde_json::from_str(&s).unwrap() };
        let volc_ep = "/api/v3/contents/generations/tasks";

        // 1. 成功态：已转存落库体与无落库降级体均对齐本站 task_id / 请求模型并剥离 billing 底价
        let raw_ok = r#"{"id":"up-raw-1","model":"doubao-seedance-2-0-fast","status":"succeeded","content":{"video_url":"https://upstream.invalid/raw.mp4"},"billing":{"cost":0.35}}"#;
        let stored_ok = r#"{"id":"cgt-client-1","model":"doubao-seedance-2-0-fast","status":"succeeded","content":{"video_url":"https://cdn.mysite.com/v.mp4"}}"#;
        let v_stored = parse(build_client_callback_payload(
            stored_ok,
            200,
            "artsdance-2-0",
            "cgt-client-1",
            volc_ep,
            "视频",
            None,
        ));
        assert_eq!(v_stored["id"], "cgt-client-1");
        assert_eq!(v_stored["model"], "artsdance-2-0");
        assert_eq!(
            v_stored["content"]["video_url"],
            "https://cdn.mysite.com/v.mp4"
        );
        assert!(v_stored.get("billing").is_none());

        let v_fallback = parse(build_client_callback_payload(
            raw_ok,
            200,
            "artsdance-2-0",
            "cgt-client-1",
            volc_ep,
            "视频",
            None,
        ));
        assert_eq!(
            (v_fallback["id"].as_str(), v_fallback["model"].as_str()),
            (Some("cgt-client-1"), Some("artsdance-2-0"))
        );
        assert!(v_fallback.get("billing").is_none());

        // 2. 失败态：裸域名 + 映射模型名 + 上游欠费底价全脱敏
        let raw_domain_err = r#"{"id":"up-2","status":"failed","error":{"code":"403","message":"Not Allowed For relay.example.com on doubao-seedance-2-0-fast"}}"#;
        let v_domain = parse(build_client_callback_payload(
            raw_domain_err,
            403,
            "artsdance-2-0",
            "cgt-client-2",
            "/v1/video/generations",
            "视频",
            Some("doubao-seedance-2-0-fast"),
        ));
        assert_eq!(v_domain["id"], "cgt-client-2");
        assert_eq!(
            v_domain["error"]["message"],
            "Not Allowed For *** on artsdance-2-0"
        );

        let raw_arrears = r#"{"id":"up-3","status":"failed","error":{"code":"402","message":"账户余额不足，视频生成按秒预扣冻结：1元/秒"}}"#;
        let v_arrears = parse(build_client_callback_payload(
            raw_arrears,
            402,
            "artsdance-2-0",
            "cgt-client-3",
            "/v1/video/generations",
            "视频",
            None,
        ));
        assert_eq!(
            (
                v_arrears["id"].as_str(),
                v_arrears["error"]["code"].as_str(),
                v_arrears["error"]["message"].as_str(),
            ),
            (Some("cgt-client-3"), Some("502"), Some("生成失败"))
        );
    }
}
