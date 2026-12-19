/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay Header 透传：上游响应头过滤；客户端请求头黑名单过滤后注入上游。
//! 网关会重建 body，故不可原样转发 content-length / content-encoding。
//! 鉴权头由调用方在本模块之后写入，保证渠道 key 覆盖客户端 sk。

use axum::http::header::{self, HeaderName, HeaderValue};
use axum::http::HeaderMap;
use axum::response::Response;
use std::future::Future;
use std::sync::{Arc, Mutex};

/// CDN 边缘基础设施头及本站内部头前缀（请求防级联 502/跨站隔离失效，响应防源站 IP/内部头泄露）。
#[inline]
fn is_infra_or_internal_header(name: &str) -> bool {
    if let Some(x) = name.strip_prefix("x-") {
        return x.starts_with("bd-")
            || x.starts_with("bdssl-")
            || x.starts_with("dsa-")
            || x.starts_with("dcdn-")
            || x.starts_with("ali-")
            || x.starts_with("amz-cf-")
            || x.starts_with("tkeapi-");
    }
    name.starts_with("bd-")
        || name.starts_with("cf-")
        || name.starts_with("eo-")
        || name.starts_with("ali-")
}

/// 是否应将上游响应头转发给客户端。
#[inline]
fn should_forward_response_header(name: &HeaderName) -> bool {
    let n = name.as_str();
    if is_infra_or_internal_header(n) {
        return false;
    }
    !matches!(
        n,
        "connection"
            | "keep-alive"
            | "proxy-connection"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "te"
            | "trailers"
            | "transfer-encoding"
            | "upgrade"
            | "content-length"
            | "content-encoding"
            | "content-type"
            | "set-cookie"
            | "server"
            | "via"
            // 上游追踪与请求 ID 头：严禁透传给下游，避免暴露上游真实请求 ID
            | "request-id"
            | "x-request-id"
            | "x-tt-logid"
            | "x-bce-request-id"
            | "x-tc-request-id"
            | "x-acs-request-id"
            | "x-amzn-requestid"
            | "x-oneapi-request-id"
            | "x-new-api-version"
    )
}

/// 读取上游响应头字符串值。
#[inline]
pub fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

/// 上游 Content-Type 是否为 SSE。
#[inline]
pub fn is_sse(headers: &HeaderMap) -> bool {
    header_str(headers, "content-type").is_some_and(|s| s.contains("text/event-stream"))
}

/// 上游 Content-Type 是否为可流式消费（SSE / NDJSON）。
#[inline]
pub fn is_stream_content_type(headers: &HeaderMap) -> bool {
    header_str(headers, "content-type")
        .is_some_and(|s| s.contains("text/event-stream") || s.contains("application/x-ndjson"))
}

/// 将上游可转发头挂到 Response builder。
fn apply_upstream_response_headers(
    mut builder: axum::http::response::Builder,
    upstream: &HeaderMap,
) -> axum::http::response::Builder {
    for (name, value) in upstream
        .iter()
        .filter(|(n, _)| should_forward_response_header(n))
    {
        builder = builder.header(name, value);
    }
    builder
}

/// 将上游可转发头写入已构建 Response 的 HeaderMap（错误路径等）。
pub fn merge_upstream_response_headers(dest: &mut HeaderMap, upstream: &HeaderMap) {
    for (name, value) in upstream
        .iter()
        .filter(|(n, _)| should_forward_response_header(n))
    {
        dest.append(name.clone(), value.clone());
    }
}

/// 透传上游诊断头并设置指定 Content-Type。
pub fn with_content_type(
    upstream: &HeaderMap,
    content_type: impl AsRef<str>,
    body: impl Into<axum::body::Body>,
) -> Response {
    apply_upstream_response_headers(Response::builder(), upstream)
        .header(header::CONTENT_TYPE, content_type.as_ref())
        .body(body.into())
        .unwrap()
}

/// 成功 JSON 响应：透传上游诊断头 + `application/json`。
#[inline]
pub fn json_with_upstream_headers(
    upstream: &HeaderMap,
    body: impl Into<axum::body::Body>,
) -> Response {
    with_content_type(upstream, "application/json", body)
}

/// SSE 响应：透传上游诊断头 + 网关流式固定头（insert 覆盖，避免与上游 Cache-Control 重复）。
pub fn sse_with_upstream_headers(
    upstream: &HeaderMap,
    body: impl Into<axum::body::Body>,
) -> Response {
    let mut resp = with_content_type(upstream, "text/event-stream", body);
    let h = resp.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    h.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
    // 告知客户自建的 nginx 等下游反代不要缓冲流式响应
    h.insert(
        HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    resp
}

/// 向响应头统一注入平台公认标准的 x-request-id（值为本请求的 log_id）。
/// 遵循 OpenAI、OneAPI / NewAPI 等主流 AI 生态公认规范，杜绝冗余多字段与泄露上游真实凭据。
pub fn inject_request_id(headers: &mut HeaderMap, log_id: &str) {
    let trimmed = log_id.trim();
    if trimmed.is_empty() {
        return;
    }
    let Ok(v) = HeaderValue::try_from(trimmed) else {
        return;
    };

    headers.insert(HeaderName::from_static("x-request-id"), v);
}

/// 确保 Response 具备平台统一追踪请求头（x-request-id）。
#[inline]
pub fn with_request_id(mut resp: Response, log_id: &str) -> Response {
    inject_request_id(resp.headers_mut(), log_id);
    resp
}

tokio::task_local! {
    static REQUEST_LOG_ID: Arc<Mutex<Option<String>>>;
}

/// 在请求级作用域内执行中继：若最终响应无 `x-request-id` 且已落库 `logs.log_id`，自动补写（未落库则绝不发假 ID）。
pub async fn with_request_log_id_scope(fut: impl Future<Output = Response>) -> Response {
    let slot = Arc::new(Mutex::new(None));
    let mut resp = REQUEST_LOG_ID.scope(Arc::clone(&slot), fut).await;
    if !resp.headers().contains_key("x-request-id") {
        if let Some(id) = slot.lock().ok().and_then(|mut g| g.take()) {
            inject_request_id(resp.headers_mut(), &id);
        }
    }
    resp
}

/// 登记本请求已写入 `logs` 表的 `log_id`（仅 3 处日志 INSERT 成功后调用；无作用域时静默空转）。
#[inline]
pub fn note_request_log_id(log_id: &str) {
    let _ = REQUEST_LOG_ID.try_with(|slot| {
        if let Ok(mut g) = slot.lock() {
            *g = Some(log_id.to_string());
        }
    });
}

/// 将当前请求的 `log_id` 槽位透传至 `tokio::spawn` 子任务（供 `video_generations` 等先 spawn 再落库入口复用）。
pub fn propagate_request_log_id<F: Future>(fut: F) -> impl Future<Output = F::Output> {
    let slot = REQUEST_LOG_ID.try_with(Arc::clone).ok();
    async move {
        match slot {
            Some(s) => REQUEST_LOG_ID.scope(s, fut).await,
            None => fut.await,
        }
    }
}

/// 从上游响应头中提取各厂商的请求唯一追踪 ID（如 x-tt-logid / x-request-id 等）。
/// 优先认厂商专属强特异性追踪头（避免被网关层通用 x-request-id 遮蔽真实凭据），
/// 再由行业标准及通用 request-id 兜底（OpenAI、Claude、DeepSeek、Moonshot 等）。
/// 必须是非空、合理长度（1..=256）且全为合法可见 ASCII 字符。
pub fn extract_upstream_request_id(headers: &HeaderMap) -> Option<String> {
    const CANDIDATES: &[&str] = &[
        // 1. 厂商强特异性专属头（优先提取，避免被网关通用头遮蔽）
        "x-tt-logid", // 字节跳动 / 火山引擎（即梦、豆包、方舟 Ark）官方排查唯一凭证
        "x-bce-request-id", // 百度智能云 / 文心千帆
        "x-tc-request-id", // 腾讯云 / 腾讯混元
        "x-acs-request-id", // 阿里云 / 通义千问 / 百炼
        "x-amzn-requestid", // AWS Bedrock / Amazon API
        "x-oneapi-request-id", // OneAPI / NewAPI 上游网关排查 ID（HeaderMap 自动小写归一化，兼容 X-Oneapi-Request-Id 等大小写）
        // 2. 行业标准与通用兜底头（OpenAI、Claude、DeepSeek、Moonshot 及各类标准模型服务）
        "x-request-id",
        "request-id",
    ];
    for key in CANDIDATES {
        if let Some(val) = headers.get(*key).and_then(|v| v.to_str().ok()) {
            // 支持多层网关逗号拼接 Header（如 "req-111, req-222"），提取首个核心 ID
            let raw_id = val.split(',').next().unwrap_or(val);
            let trimmed = raw_id.trim();
            if !trimmed.is_empty()
                && trimmed.len() <= 256
                && trimmed.bytes().all(|b| (32..=126).contains(&b))
            {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// 生成本请求的系统平台统一日志 ID（`log_` / `tsk_` + ULID）。
/// 纯系统自主生成，不受客户端传入的外部追踪 ID 污染，保证全平台日志主键格式一致。
pub fn resolve_request_log_id(category: Option<&str>) -> String {
    let prefix = if category.is_some_and(|c| !c.is_empty() && c != "聊天") {
        "tsk_"
    } else {
        "log_"
    };
    format!("{}{}", prefix, ulid::Ulid::new().to_string().to_lowercase())
}

/// 优先从请求头 `x-log-id` 提取非空 ID，否则按类别生成默认 log_id。
#[inline]
pub fn resolve_request_log_id_with_headers(headers: &HeaderMap, category: Option<&str>) -> String {
    header_str(headers, "x-log-id")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| resolve_request_log_id(category))
}

/// 客户端 → 上游：黑名单拦截鉴权/hop-by-hop/body/IP/CDN 与内部头，其余扩展头（`anthropic-beta`、`originator`、`x-codex-*` 等）原样透传。
#[inline]
fn should_block_client_request_header(name: &str) -> bool {
    if is_infra_or_internal_header(name)
        || name.starts_with("x-forwarded-")
        || name.starts_with("sec-fetch-")
        || name.starts_with("sec-ch-")
    {
        return true;
    }
    matches!(
        name,
        // 鉴权 / Anthropic 版本 / 回源密钥（禁止把平台 sk 或回源密钥打到上游）
        "authorization"
            | "proxy-authorization"
            | "x-api-key"
            | "x-goog-api-key"
            | "anthropic-version"
            | "x-origin-auth"
            // hop-by-hop / 连接 / 代理与 CDN 环路头
            | "host"
            | "connection"
            | "keep-alive"
            | "proxy-connection"
            | "te"
            | "trailers"
            | "transfer-encoding"
            | "upgrade"
            | "forwarded"
            | "via"
            | "cdn-loop"
            // body 由网关 json() 重建
            | "content-length"
            | "content-encoding"
            | "content-type"
            // 压缩协商交给 reqwest
            | "accept-encoding"
            // Cookie 不应进上游
            | "cookie"
            | "cookie2"
            // 浏览器 Accept: application/json 会带偏 SSE；UA 与站点来源头亦勿透传（防泄露本站域名与触发上游来源风控）
            | "accept"
            | "user-agent"
            | "origin"
            | "referer"
            | "http-referer"
            // 客户端真实 IP（非 x-forwarded-* / cf-* 前缀的常见变体）
            | "x-real-ip"
            | "x-client-ip"
            | "true-client-ip"
            | "fastly-client-ip"
            | "x-cluster-client-ip"
            | "x-original-forwarded-for"
            // request-id 由 apply_client_request_headers 统一在末尾写入对齐的 log_id，避免重复头
            | "x-request-id"
            | "request-id"
            | "x-log-id"
    )
}

/// 将黑名单外的客户端请求头注入上游 RequestBuilder，同时将当前请求的 log_id 注入为 x-request-id 请求头。
/// 遵循行业标准，调用方须在其后写入渠道鉴权与 Content-Type，保证覆盖。
pub fn apply_client_request_headers(
    mut builder: reqwest::RequestBuilder,
    headers: &HeaderMap,
    log_id: &str,
) -> reqwest::RequestBuilder {
    for (name, value) in headers.iter() {
        if !should_block_client_request_header(name.as_str()) {
            builder = builder.header(name, value);
        }
    }
    let trimmed = log_id.trim();
    if !trimmed.is_empty() {
        builder = builder.header("x-request-id", trimmed);
    }
    builder
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::AppError;
    use axum::response::IntoResponse;

    #[tokio::test]
    async fn request_log_id_scope_covers_logged_spawn_unlogged_and_preset() {
        // 1. 失败且已落库：屏蔽上游厂商头，补写本系统 x-request-id，下游可直接提取
        let resp = with_request_log_id_scope(async {
            note_request_log_id("log_01failcase");
            let mut up = HeaderMap::new();
            up.insert("x-tt-logid", HeaderValue::from_static("vendor-secret-1"));
            up.insert("x-request-id", HeaderValue::from_static("vendor-req-2"));
            up.insert(
                HeaderName::from_bytes(b"X-Oneapi-Request-Id").unwrap(),
                HeaderValue::from_static("oneapi-req-3"),
            );
            up.insert("x-new-api-version", HeaderValue::from_static("v0.0.0"));
            AppError::UpstreamHttpError(502, "upstream err".into(), Some(up)).into_response()
        })
        .await;
        assert!(resp.headers().get("x-tt-logid").is_none());
        assert!(resp.headers().get("x-oneapi-request-id").is_none());
        assert!(resp.headers().get("x-new-api-version").is_none());
        assert_eq!(extract_upstream_request_id(resp.headers()).as_deref(), Some("log_01failcase"));

        // 1.1 提取优先级与大小写兼容：云厂商专属头 > x-oneapi-request-id > 通用 x-request-id
        let mut h_oneapi = HeaderMap::new();
        h_oneapi.insert(
            HeaderName::from_bytes(b"X-Oneapi-Request-Id").unwrap(),
            HeaderValue::from_static("fixture-oneapi-req-0001"),
        );
        h_oneapi.insert("x-request-id", HeaderValue::from_static("generic-req-1"));
        assert_eq!(
            extract_upstream_request_id(&h_oneapi).as_deref(),
            Some("fixture-oneapi-req-0001")
        );
        h_oneapi.insert("x-tt-logid", HeaderValue::from_static("tt-log-9"));
        assert_eq!(extract_upstream_request_id(&h_oneapi).as_deref(), Some("tt-log-9"));

        // 2. 跨 tokio::spawn（如 video_generations）：子任务落库同样自动回填
        let spawned = with_request_log_id_scope(async {
            let (tx, rx) = tokio::sync::oneshot::channel();
            tokio::spawn(propagate_request_log_id(async move {
                note_request_log_id("tsk_01spawnfail");
                let _ = tx.send(AppError::PaymentRequired("余额不足".into()).into_response());
            }));
            rx.await.unwrap()
        })
        .await;
        assert_eq!(header_str(spawned.headers(), "x-request-id"), Some("tsk_01spawnfail"));

        // 3. 未落库不发假头；已有头不覆盖
        let unlogged = with_request_log_id_scope(async {
            AppError::BadRequest("missing model".into()).into_response()
        })
        .await;
        assert!(unlogged.headers().get("x-request-id").is_none());

        let preset = with_request_log_id_scope(async {
            note_request_log_id("log_01later");
            with_request_id(Response::new(axum::body::Body::empty()), "log_01explicit")
        })
        .await;
        assert_eq!(header_str(preset.headers(), "x-request-id"), Some("log_01explicit"));
    }

    #[test]
    fn client_request_headers_blocks_origin_referer_and_browser_hints() {
        let mut client_hdrs = HeaderMap::new();
        for (k, v) in [
            ("origin", "https://relay.example.com"),
            ("referer", "https://relay.example.com/playground"),
            ("http-referer", "https://relay.example.com"),
            ("sec-fetch-site", "same-origin"),
            ("sec-ch-ua", "\"Chromium\";v=\"130\""),
            ("anthropic-beta", "prompt-caching-2024-07-31"),
            ("originator", "codex_cli_rs"),
        ] {
            client_hdrs.insert(k, HeaderValue::from_static(v));
        }

        let builder = reqwest::Client::new().post("https://api.example.com/v1/chat/completions");
        let req = apply_client_request_headers(builder, &client_hdrs, "log_01hdrtest")
            .build()
            .unwrap();
        let out = req.headers();

        for blocked in [
            "origin",
            "referer",
            "http-referer",
            "sec-fetch-site",
            "sec-ch-ua",
        ] {
            assert!(out.get(blocked).is_none(), "{blocked} should be blocked");
        }
        assert_eq!(
            header_str(out, "anthropic-beta"),
            Some("prompt-caching-2024-07-31")
        );
        assert_eq!(header_str(out, "originator"), Some("codex_cli_rs"));
        assert_eq!(header_str(out, "x-request-id"), Some("log_01hdrtest"));
    }

    #[test]
    fn cdn_infra_and_internal_headers_are_blocked_both_ways() {
        let req_blocked = [
            "bd-layer",
            "x-bd-layer-auth",
            "x-bdssl-ja3",
            "x-dsa-trace-id",
            "x-dcdn-real-ip",
            "cf-connecting-ip",
            "cf-ray",
            "eo-connecting-ip",
            "ali-swift-global-savetime",
            "x-ali-cdn-trace",
            "x-amz-cf-id",
            "via",
            "cdn-loop",
            "x-origin-auth",
            "x-tkeapi-model-source",
        ];
        let req_allowed = [
            ("anthropic-beta", "prompt-caching-2024-07-31"),
            ("originator", "codex_cli_rs"),
            ("x-codex-turn-state", "turn-1"),
            ("x-dashscope-async", "enable"),
        ];
        let mut client_hdrs = HeaderMap::new();
        for k in req_blocked {
            client_hdrs.insert(k, HeaderValue::from_static("1"));
        }
        for (k, v) in req_allowed {
            client_hdrs.insert(k, HeaderValue::from_static(v));
        }

        let builder = reqwest::Client::new().post("https://api.example.com/v1/chat/completions");
        let out = apply_client_request_headers(builder, &client_hdrs, "log_01cdn")
            .build()
            .unwrap();
        for k in req_blocked {
            assert!(out.headers().get(k).is_none(), "{k} should be blocked");
        }
        for (k, v) in req_allowed {
            assert_eq!(header_str(out.headers(), k), Some(v));
        }

        let resp_blocked = [
            "x-bd-ups-info",
            "x-dsa-origin-status",
            "server",
            "via",
            "cf-ray",
            "x-tkeapi-audio-usage",
        ];
        let mut up = HeaderMap::new();
        for k in resp_blocked {
            up.insert(k, HeaderValue::from_static("1"));
        }
        up.insert(
            "x-ratelimit-remaining-requests",
            HeaderValue::from_static("99"),
        );
        let resp = json_with_upstream_headers(&up, "{}");
        for k in resp_blocked {
            assert!(
                resp.headers().get(k).is_none(),
                "resp {k} should be blocked"
            );
        }
        assert_eq!(
            header_str(resp.headers(), "x-ratelimit-remaining-requests"),
            Some("99")
        );
    }
}
