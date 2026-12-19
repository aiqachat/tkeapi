/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 上游 URL 构建、多厂商鉴权注入、POST 响应业务错误初检与密钥脱敏。

use super::vendors::{
    build_jimeng_headers, build_tencent_mps_headers, build_tencent_vod_headers, parse_jimeng_key,
    parse_tencent_mps_key, parse_tencent_vod_key,
};
use super::ResolvedForward;
use crate::relay::url_utils::join_url;

// ── URL 构建 ──────────────────────────────────────────────────

#[inline]
fn contains_ascii_ci(haystack: &str, needle: &[u8]) -> bool {
    haystack
        .as_bytes()
        .windows(needle.len())
        .any(|w| w.eq_ignore_ascii_case(needle))
}

/// 判定 `base_url` 是否为阿里百炼 DashScope 域名（兼容标准 `dashscope*` 与专属业务空间 `*.maas.aliyuncs.com`）
#[inline]
pub fn is_dashscope_base_url(base_url: &str) -> bool {
    contains_ascii_ci(base_url, b"dashscope") || contains_ascii_ci(base_url, b".maas.aliyuncs.com")
}

/// 阿里百炼原生 `/api/v1/*` 路径：若渠道 `base_url` 配了 `/compatible-mode/v1` 等兼容后缀，自动剥离以防 404
pub fn normalize_dashscope_base_url<'a>(base_url: &'a str, path: &str) -> &'a str {
    let trimmed_base = base_url.trim_end_matches('/');
    if path.starts_with("/api/v1/") && is_dashscope_base_url(trimmed_base) {
        trimmed_base
            .strip_suffix("/compatible-mode/v1")
            .or_else(|| trimmed_base.strip_suffix("/compatible-mode"))
            .or_else(|| trimmed_base.strip_suffix("/compatible-api/v1"))
            .unwrap_or(trimmed_base)
    } else {
        base_url
    }
}

/// 构建上游完整 URL，支持 ${model} 变量替换。
/// 可灵模型会根据已转换的请求体动态调整路径。
pub fn build_upstream_url(
    base_url: &str,
    resolved: &ResolvedForward,
    model: &str,
    api_key: &str,
) -> String {
    // 即梦AI：端点固定拼接 域名+Action+Version
    if resolved.target_type.starts_with("jimeng_") {
        return format!(
            "{}/?Action=CVSync2AsyncSubmitTask&Version=2022-08-31",
            base_url.trim_end_matches('/')
        );
    }

    let path = resolved.upstream_path.replace("${model}", model);

    // 阿里百炼原生 /api/v1/* 路径：若渠道 base_url 配了 /compatible-mode/v1 后缀，自动剥离以防 404
    let effective_base = normalize_dashscope_base_url(base_url, &path);

    if resolved.auth_type == "query_key" {
        // Gemini 风格: URL 中带 key 参数
        let url = join_url(effective_base, &path);
        let sep = if url.contains('?') { '&' } else { '?' };
        format!("{}{}key={}", url, sep, api_key)
    } else {
        join_url(effective_base, &path)
    }
}

/// Gemini Models 流式路由：
/// - 返回是否命中 Gemini Models 流式（命中时 `chat.rs` 不向 body 注入 `stream: true`）；
/// - 仅在非 Google 原生路径（如 `/v1/chat/completions`、`/v1/images/generations` 转换到 `gemini` / `gemini_image`）或客户端 URL query 显式携带 `alt=sse` 时，才改写为 `:streamGenerateContent?alt=sse`。
pub fn apply_gemini_stream_path(
    resolved: &mut ResolvedForward,
    raw_path: &str,
    raw_query: Option<&str>,
    is_stream: bool,
) -> bool {
    let hit = is_stream
        && (matches!(resolved.target_type.as_str(), "gemini" | "gemini_image")
            || (resolved.target_type == "tkeapi" && super::is_google_native_path(raw_path)))
        && !super::is_google_interactions_path(&resolved.upstream_path);
    let want_sse = !super::is_google_native_path(raw_path)
        || raw_query.is_some_and(|q| q.contains("alt=sse"));
    if hit && want_sse {
        resolved.upstream_path = resolved
            .upstream_path
            .replace(":generateContent", ":streamGenerateContent");
        if !resolved.upstream_path.contains("alt=sse") {
            resolved
                .upstream_path
                .push_str(if resolved.upstream_path.contains('?') {
                    "&alt=sse"
                } else {
                    "?alt=sse"
                });
        }
    }
    hit
}

#[inline]
fn kling_video_sub_route(upstream_body: &serde_json::Value) -> &'static str {
    if upstream_body
        .get("draft_id")
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.trim().is_empty())
    {
        return "draft-to-video";
    }
    match upstream_body.get("contents").and_then(|v| v.as_array()) {
        Some(arr)
            if arr.iter().any(|item| {
                matches!(
                    item.get("type").and_then(|v| v.as_str()).unwrap_or(""),
                    "refer_image" | "feature_video" | "base_video" | "element" | "voice"
                )
            }) =>
        {
            "omni-video"
        }
        Some(arr) if !arr.is_empty() => "image-to-video",
        _ => "text-to-video",
    }
}

/// 可灵动态路径解析：仅兼容入口调用。原生路径由转发规则决定，不进这里。
/// - `kling`（图片）：有 `subject_image_list` 时自动改写为多图生图端点 `/v1/images/multi-image2image`
/// - `kling_video` / `token103_video`：含 `draft_id` → draft-to-video；空 contents → text-to-video；参考图/参考视频/主体/音色 → omni-video；其余 → image-to-video
pub fn resolve_kling_dynamic_path(
    resolved: &mut ResolvedForward,
    upstream_body: &serde_json::Value,
) {
    let tt = resolved.target_type.as_str();
    if !matches!(tt, "kling" | "kling_video" | "token103_video") {
        return;
    }
    let path = resolved.upstream_path.as_str();

    // Omni 端点由转发规则直接指定，不做动态调整
    if path.contains("omni-video") || path.contains("omni-image") {
        return;
    }

    if tt == "token103_video" && path.starts_with("/v1/wand/kling/") {
        resolved.upstream_path = format!("/v1/wand/kling/{}", kling_video_sub_route(upstream_body));
        return;
    }

    // 兼容入口：文/图规则默认落在 text-to-video 或 image-to-video，再按 contents 三路分流
    if tt == "kling_video"
        && (path.contains("/text-to-video/") || path.contains("/image-to-video/"))
    {
        let suffix = path.rsplit('/').next().unwrap_or("");
        if suffix.is_empty() {
            return;
        }
        resolved.upstream_path = format!("/{}/{}", kling_video_sub_route(upstream_body), suffix);
        return;
    }

    // 旧协议图片动态路由
    if path.contains("images")
        && upstream_body
            .get("subject_image_list")
            .and_then(|v| v.as_array())
            .is_some_and(|a| !a.is_empty())
    {
        resolved.upstream_path = "/v1/images/multi-image2image".to_string();
    }
}

// ── 鉴权 Header 构建 ──────────────────────────────────────────

/// 根据 auth_type 构建请求 Headers
pub fn build_auth_headers(
    resolved: &ResolvedForward,
    api_key: &str,
    is_post: bool,
) -> Vec<(String, String)> {
    let mut headers = match resolved.auth_type.as_str() {
        "x-api-key" => vec![
            ("x-api-key".to_string(), api_key.to_string()),
            ("anthropic-version".to_string(), "2023-06-01".to_string()),
        ],
        "query_key" => vec![], // key 已在 URL 中
        // Google 原生 API Key Header 鉴权: x-goog-api-key
        "x-goog-api-key" => vec![("x-goog-api-key".to_string(), api_key.trim().to_string())],
        // 火山方舟语音合成 TTS V3：X-Api-Key 鉴权 + X-Api-Resource-Id 指定模型版本
        "volcengine_tts" => vec![("X-Api-Key".to_string(), api_key.to_string())],
        // Authorization: Key <api_key>（fal 等队列厂商通用）
        "key" => vec![(
            "Authorization".to_string(),
            format!("Key {}", api_key.trim()),
        )],
        // Authorization: Token <api_key>（Vidu 等厂商规范）
        "token" => vec![(
            "Authorization".to_string(),
            format!("Token {}", api_key.trim()),
        )],
        // Cookie 鉴权（含 '=' 原样发送；仅填邀请码时默认拼 eo_invite=<api_key>）
        "cookie" => {
            let key = api_key.trim();
            vec![("Cookie".to_string(), if key.contains('=') { key.to_string() } else { format!("eo_invite={key}") })]
        }
        _ => vec![("Authorization".to_string(), format!("Bearer {}", api_key))],
    };
    // DashScope 异步视频任务需要 X-DashScope-Async: enable，且只能在 POST 提交阶段加入，GET 轮询阶段加入会报错
    if matches!(
        resolved.target_type.as_str(),
        "dashscope" | "token103_dashscope"
    ) && is_post
    {
        headers.push(("X-DashScope-Async".to_string(), "enable".to_string()));
        if resolved.asset_moderation {
            headers.push((
                "X-DashScope-DataInspection".to_string(),
                r#"{"input":"disable","output":"disable"}"#.to_string(),
            ));
        }
    }
    headers
}

/// 统一为上游 POST 请求应用鉴权头并设置请求体。
/// 封装所有厂商的认证差异（Bearer/JWT/TC3-HMAC-SHA256/火山引擎 V4 等），
/// 调用方只需传入 builder，无需关心具体协议实现。
///
/// 签名类厂商（腾讯云/即梦）：内部用 .body() 发送已签名 body，确保签名一致。
/// 其他厂商：内部用 .json() 序列化 body。
pub fn apply_request_auth(
    mut builder: reqwest::RequestBuilder,
    resolved: &ResolvedForward,
    api_key: &str,
    upstream_body: &mut serde_json::Value,
    base_url: &str,
) -> reqwest::RequestBuilder {
    match resolved.target_type.as_str() {
        "tencent_vod_image" | "tencent_vod_video" => {
            let action = if resolved.target_type == "tencent_vod_image" {
                "CreateAigcImageTask"
            } else {
                "CreateAigcVideoTask"
            };
            let (ak, sk, sub_app_id) = parse_tencent_vod_key(api_key);
            upstream_body["SubAppId"] = serde_json::json!(sub_app_id);
            let signed_body = serde_json::to_string(upstream_body).unwrap_or_default();
            for (k, v) in build_tencent_vod_headers(ak, sk, action, &signed_body, base_url) {
                builder = builder.header(k, v);
            }
            builder.body(signed_body)
        }
        "tencent_mps_image" | "tencent_mps_create_image" => {
            let (ak, sk) = parse_tencent_mps_key(api_key);
            let signed_body = serde_json::to_string(upstream_body).unwrap_or_default();
            for (k, v) in build_tencent_mps_headers(ak, sk, "ProcessImage", &signed_body, base_url)
            {
                builder = builder.header(k, v);
            }
            builder.body(signed_body)
        }
        "jimeng_image" | "jimeng_video" => {
            let (ak, sk) = parse_jimeng_key(api_key);
            let signed_body = serde_json::to_string(upstream_body).unwrap_or_default();
            for (k, v) in
                build_jimeng_headers(ak, sk, "CVSync2AsyncSubmitTask", &signed_body, base_url)
            {
                builder = builder.header(k, v);
            }
            builder.body(signed_body)
        }
        _ => {
            let auth_headers = build_auth_headers(resolved, api_key, true);
            for (k, v) in &auth_headers {
                builder = builder.header(k, v);
            }
            builder.json(upstream_body)
        }
    }
}

/// 预处理鉴权相关的请求体改写（如腾讯云 VOD 注入 `SubAppId`）并序列化为零拷贝 `Bytes`，
/// 供多域名容灾重试复用并在发送前立即释放大体积 `serde_json::Value` 内存。
pub fn prepare_request_auth_bytes(
    resolved: &ResolvedForward,
    api_key: &str,
    upstream_body: &mut serde_json::Value,
) -> axum::body::Bytes {
    if matches!(
        resolved.target_type.as_str(),
        "tencent_vod_image" | "tencent_vod_video"
    ) {
        let (_, _, sub_app_id) = parse_tencent_vod_key(api_key);
        upstream_body["SubAppId"] = serde_json::json!(sub_app_id);
    }
    axum::body::Bytes::from(serde_json::to_vec(upstream_body).unwrap_or_default())
}

/// 基于预序列化 `Bytes` 为指定 `base_url` 注入多厂商鉴权头并绑定请求体（支持多域名切域重签）。
pub fn apply_request_auth_bytes(
    mut builder: reqwest::RequestBuilder,
    resolved: &ResolvedForward,
    api_key: &str,
    body_bytes: axum::body::Bytes,
    base_url: &str,
) -> reqwest::RequestBuilder {
    match resolved.target_type.as_str() {
        "tencent_vod_image" | "tencent_vod_video" => {
            let action = if resolved.target_type == "tencent_vod_image" {
                "CreateAigcImageTask"
            } else {
                "CreateAigcVideoTask"
            };
            let (ak, sk, _) = parse_tencent_vod_key(api_key);
            let signed_body = std::str::from_utf8(&body_bytes).unwrap_or_default();
            for (k, v) in build_tencent_vod_headers(ak, sk, action, signed_body, base_url) {
                builder = builder.header(k, v);
            }
            builder.body(body_bytes)
        }
        "tencent_mps_image" | "tencent_mps_create_image" => {
            let (ak, sk) = parse_tencent_mps_key(api_key);
            let signed_body = std::str::from_utf8(&body_bytes).unwrap_or_default();
            for (k, v) in build_tencent_mps_headers(ak, sk, "ProcessImage", signed_body, base_url)
            {
                builder = builder.header(k, v);
            }
            builder.body(body_bytes)
        }
        "jimeng_image" | "jimeng_video" => {
            let (ak, sk) = parse_jimeng_key(api_key);
            let signed_body = std::str::from_utf8(&body_bytes).unwrap_or_default();
            for (k, v) in
                build_jimeng_headers(ak, sk, "CVSync2AsyncSubmitTask", signed_body, base_url)
            {
                builder = builder.header(k, v);
            }
            builder.body(body_bytes)
        }
        _ => {
            let auth_headers = build_auth_headers(resolved, api_key, true);
            for (k, v) in &auth_headers {
                builder = builder.header(k, v);
            }
            builder.body(body_bytes)
        }
    }
}

/// 为音频协议补充厂商专属请求头（与 `apply_request_auth_bytes` 配合，将音频头注入统一收口在 forward 层）。
pub fn apply_audio_request_headers(
    mut builder: reqwest::RequestBuilder,
    target_type: &str,
    model: &str,
    raw_path: &str,
) -> reqwest::RequestBuilder {
    match target_type {
        // volcengine_tts 额外注入：模型版本标识、请求 ID（文档必填）、用量返回 header
        "volcengine_tts" => {
            builder = builder
                .header("X-Api-Resource-Id", model)
                .header("X-Api-Request-Id", ulid::Ulid::new().to_string())
                .header("X-Control-Require-Usage-Tokens-Return", "*");
        }
        // 上游 TKEAPI 原生火山 TTS 路由优先从 X-Api-Resource-Id 提取映射后的模型 ID
        "tkeapi" if super::is_volc_tts_native_path(raw_path) => {
            builder = builder.header("X-Api-Resource-Id", model);
        }
        "volcengine_audio_gen" => {
            builder = builder.header("X-Api-Request-Id", ulid::Ulid::new().to_string());
        }
        // 火山 TTS 3.0（voice.cn-beijing.volces.com）：X-Api-Key 已由 auth_type 注入，仅补充可选追踪头 X-Request-Id
        "volcengine_tts_v3" => {
            builder = builder.header("X-Request-Id", ulid::Ulid::new().to_string());
        }
        _ => {}
    }
    builder
}

/// 目标类型是否为 OpenAI / GPT / TKEAPI 直通协议（支持向上游转发 multipart 图像编辑）
#[inline]
pub fn supports_multipart_edits(target_type: &str) -> bool {
    matches!(target_type, "openai" | "gpt" | "tkeapi")
}

/// 统一检测上游 POST 响应的 body 级错误（HTTP 200 但业务失败）。
/// 腾讯云/即梦等厂商 HTTP 状态码始终返回 200，错误信息在 body 中。
/// 返回 Some((错误响应JSON字符串, 转换后的response_content_str)) 表示有错误，None 表示正常。
///
/// 此函数在预扣费之前调用，避免"先扣费再退款"的冗余流程。
pub fn check_upstream_post_error(
    response_body: &str,
    category: &str,
    is_openai_compat: bool,
) -> (String, Option<String>) {
    let v: serde_json::Value = serde_json::from_str(response_body).unwrap_or_default();
    if crate::relay::response_formatter::is_upstream_error_response(&v) {
        if is_openai_compat {
            // OpenAI 兼容请求：通过 format_openai 把错误转换为标准 OpenAI 格式 JSON 返回
            let formatted = crate::relay::response_formatter::format_openai(
                category,
                response_body,
                false,
                None,
            );
            (formatted.clone(), Some(formatted))
        } else {
            // 官方原生请求：报错格式原样返回不能转为 OpenAI，但仍需提供 Some(response_body) 触发拦截退费
            (response_body.to_string(), Some(response_body.to_string()))
        }
    } else {
        (response_body.to_string(), None)
    }
}

// ── 通用密钥脱敏 ──────────────────────────────────────────────

/// 对字符串中的 API 密钥进行脱敏处理
pub fn mask_key_in_string(text: &str, api_key: &str) -> String {
    if api_key.is_empty() || !text.contains(api_key) {
        return text.to_string();
    }
    let masked = {
        let cc = api_key.chars().count();
        if cc > 8 {
            let p: String = api_key.chars().take(4).collect();
            let s: String = api_key.chars().skip(cc - 4).collect();
            format!("{}******{}", p, s)
        } else {
            "******".to_string()
        }
    };
    text.replace(api_key, &masked)
}
