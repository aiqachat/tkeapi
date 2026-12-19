/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Google Gemini 官方多模态生图与聊天适配器。
//! 遵循 Google 原生 API 规范：https://ai.google.dev/api/generate-content?hl=zh-cn
//! 遵循“优先官方 generationConfig，否则从 OpenAI 标准参数转换”原则。

use super::super::media;
use crate::relay::usage_extractor;

/// Google Gemini 官方根级覆盖键（仅用于 OpenAI 转换分支提取混入的官方参数）
const GEMINI_PASSTHROUGH_KEYS: &[&str] = &[
    "generationConfig",
    "generation_config",
    "systemInstruction",
    "system_instruction",
    "tools",
    "toolConfig",
    "tool_config",
    "safetySettings",
    "safety_settings",
    "cachedContent",
    "cached_content",
    "labels",
    "serviceTier",
    "service_tier",
];

/// 原生 `contents` 请求整包透传时需剥离的内部路由键与混入的 OpenAI 兼容键（防 Google 400 Unknown name）
const GEMINI_NATIVE_STRIP_KEYS: &[&str] = &[
    // 内部路由与搜索开关
    "model",
    "stream",
    "stream_options",
    "web_search",
    "google_search",
    "google_image_search",
    // 已合并进 generationConfig 或仅用于兼容入口的 OpenAI 键
    "prompt",
    "messages",
    "images",
    "image",
    "image_urls",
    "image_url",
    "ratio",
    "aspect_ratio",
    "aspectRatio",
    "size",
    "resolution",
    "n",
    "seed",
    "temperature",
    "top_p",
    "max_tokens",
    "max_completion_tokens",
    "stop",
    "response_format",
];

/// 初始化 Gemini 请求体：已带 `contents` 视为原生请求，按黑名单过滤后透传（防裁剪 `serviceTier` 等新字段，且跳过被剥离大字段克隆）；
/// 否则按白名单提取混入的官方字段，交由调用方从 OpenAI 参数组装。
fn init_gemini_result(body: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    if body.get("contents").is_some() {
        return body
            .as_object()
            .map(|obj| {
                obj.iter()
                    .filter(|(k, _)| !GEMINI_NATIVE_STRIP_KEYS.contains(&k.as_str()))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();
    }
    GEMINI_PASSTHROUGH_KEYS
        .iter()
        .filter_map(|&k| body.get(k).map(|v| (k.to_string(), v.clone())))
        .collect()
}

/// 零拷贝移出已有 generationConfig / generation_config，并返回是否原为 snake_case
#[inline]
fn take_gen_config(
    result: &mut serde_json::Map<String, serde_json::Value>,
) -> (bool, serde_json::Map<String, serde_json::Value>) {
    let is_snake = result.contains_key("generation_config");
    let cfg = match result
        .remove("generationConfig")
        .or_else(|| result.remove("generation_config"))
    {
        Some(serde_json::Value::Object(m)) => m,
        _ => serde_json::Map::new(),
    };
    (is_snake, cfg)
}

#[inline]
fn gen_config_key(is_snake: bool) -> &'static str {
    if is_snake {
        "generation_config"
    } else {
        "generationConfig"
    }
}

/// 官方 tools 缺失时的联网搜索开关映射
fn resolve_tools(body: &serde_json::Value, result: &mut serde_json::Map<String, serde_json::Value>) {
    if !result.contains_key("tools")
        && (body.get("web_search").and_then(|v| v.as_bool()).unwrap_or(false)
            || body.get("google_search").and_then(|v| v.as_bool()).unwrap_or(false)
            || body.get("google_image_search").and_then(|v| v.as_bool()).unwrap_or(false))
    {
        result.insert("tools".to_string(), serde_json::json!([{"google_search": {}}]));
    }
}

/// 构建 Google Gemini 原生生图请求体 (target_type == "gemini_image")
pub(crate) async fn build_gemini_image_body(
    body: &serde_json::Value,
    http_client: Option<&reqwest::Client>,
) -> serde_json::Value {
    let mut result = init_gemini_result(body);

    // 2. generationConfig 处理：确保包含出图模态；官方配置优先，缺失时从 OpenAI 参数规范补充
    let (is_snake_gen_cfg, mut gen_config) = take_gen_config(&mut result);

    if !gen_config.contains_key("responseModalities") && !gen_config.contains_key("response_modalities") {
        gen_config.insert(
            "responseModalities".to_string(),
            serde_json::json!(["IMAGE"]),
        );
    }
    if !gen_config.contains_key("candidateCount") && !gen_config.contains_key("candidate_count") {
        if let Some(n) = body.get("n").and_then(|v| v.as_i64()) {
            if n > 1 {
                gen_config.insert("candidateCount".to_string(), serde_json::json!(n));
            }
        }
    }
    if !gen_config.contains_key("seed") {
        if let Some(s) = body.get("seed") {
            gen_config.insert("seed".to_string(), s.clone());
        }
    }
    if !gen_config.contains_key("temperature") {
        if let Some(t) = body.get("temperature") {
            gen_config.insert("temperature".to_string(), t.clone());
        }
    }

    // 图片配置：用户已传 imageConfig / image_config 则原样透传；未传时从 ratio/size 规范生成 imageConfig
    if !gen_config.contains_key("imageConfig") && !gen_config.contains_key("image_config") {
        let mut img_cfg = serde_json::Map::new();
        let aspect_ratio = body
            .get("ratio")
            .or_else(|| body.get("aspect_ratio"))
            .or_else(|| body.get("aspectRatio"))
            .and_then(|v| v.as_str())
            .or_else(|| body.get("size").and_then(|v| v.as_str()).and_then(media::size_to_ratio));
        if let Some(ar) = aspect_ratio {
            img_cfg.insert("aspectRatio".to_string(), serde_json::json!(ar));
        }
        if let Some(res) = usage_extractor::extract_resolution(body) {
            img_cfg.insert(
                "imageSize".to_string(),
                serde_json::json!(res.to_ascii_uppercase()),
            );
        }
        if !img_cfg.is_empty() {
            gen_config.insert(
                "imageConfig".to_string(),
                serde_json::Value::Object(img_cfg),
            );
        }
    }
    result.insert(
        gen_config_key(is_snake_gen_cfg).to_string(),
        serde_json::Value::Object(gen_config),
    );

    // 3. contents 组装：官方 contents 优先，缺省从 OpenAI prompt 与参考图构建
    if !result.contains_key("contents") {
        let all_urls = media::collect_urls(body, &["image", "image_urls", "image_url", "images"]);
        let resolved = media::resolve_image_urls(http_client, &all_urls).await;
        let mut parts: Vec<serde_json::Value> = Vec::new();

        if let Some(prompt) = body
            .get("prompt")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            parts.push(serde_json::json!({ "text": prompt }));
        }
        for v in resolved.into_iter().flatten() {
            parts.push(serde_json::json!({ "inline_data": v }));
        }

        result.insert(
            "contents".to_string(),
            serde_json::json!([{ "parts": parts, "role": "user" }]),
        );
    }

    // 4. 搜索工具兜底
    resolve_tools(body, &mut result);

    serde_json::Value::Object(result)
}

/// 构建 Google Gemini 原生聊天对话请求体 (target_type == "gemini")
pub(crate) fn build_gemini_chat_body(body: &serde_json::Value) -> serde_json::Value {
    let mut result = init_gemini_result(body);

    if !result.contains_key("contents") {
        // OpenAI messages 组装并分离 systemInstruction
        let mut contents = Vec::new();
        if let Some(messages) = body.get("messages").and_then(|m| m.as_array()) {
            for msg in messages {
                let role = msg["role"].as_str().unwrap_or("user");
                let text = match &msg["content"] {
                    serde_json::Value::String(s) => s.clone(),
                    v if !v.is_null() => v.to_string(),
                    _ => continue,
                };
                if role == "system" {
                    if !result.contains_key("systemInstruction")
                        && !result.contains_key("system_instruction")
                    {
                        result.insert(
                            "systemInstruction".to_string(),
                            serde_json::json!({ "parts": [{"text": text}] }),
                        );
                    }
                } else {
                    let gemini_role = if role == "assistant" { "model" } else { "user" };
                    contents.push(serde_json::json!({
                        "role": gemini_role,
                        "parts": [{"text": text}]
                    }));
                }
            }
        }
        result.insert("contents".to_string(), serde_json::json!(contents));
    }

    // 表驱动合并顶层 OpenAI 采样参数进 generationConfig（按原 camel/snake 风格，已有原生键不覆盖）
    let (is_snake, mut gen_config) = take_gen_config(&mut result);
    for (camel, snake, src) in [
        ("temperature", "temperature", body.get("temperature")),
        ("topP", "top_p", body.get("top_p")),
        (
            "maxOutputTokens",
            "max_output_tokens",
            body.get("max_tokens").or_else(|| body.get("max_completion_tokens")),
        ),
        ("seed", "seed", body.get("seed")),
        ("stopSequences", "stop_sequences", body.get("stop")),
    ] {
        let Some(v) = src.filter(|v| !v.is_null()) else {
            continue;
        };
        if gen_config.contains_key(camel) || gen_config.contains_key(snake) {
            continue;
        }
        let val = if camel == "stopSequences" {
            v.as_str().map_or_else(|| v.clone(), |s| serde_json::json!([s]))
        } else {
            v.clone()
        };
        gen_config.insert(if is_snake { snake } else { camel }.to_string(), val);
    }
    if !gen_config.is_empty() {
        result.insert(
            gen_config_key(is_snake).to_string(),
            serde_json::Value::Object(gen_config),
        );
    }

    // 搜索工具兜底（严禁透传 OpenAI 专属 stream_options，避免 Google 原生端点报 400 Unknown name）
    resolve_tools(body, &mut result);
    serde_json::Value::Object(result)
}

/// Google Gemini Interactions API (`/v1beta/interactions` & `/v1/interactions`) 官方根级透传参数列表
const INTERACTIONS_PASSTHROUGH_KEYS: &[&str] = &[
    "input",
    "system_instruction",
    "tools",
    "response_format",
    "response_mime_type",
    "stream",
    "store",
    "background",
    "generation_config",
    "agent",
    "agent_config",
    "previous_interaction_id",
    "service_tier",
    "webhook_config",
];

/// 构建 Google Gemini Interactions API 请求体（直达 `/v1beta/interactions` 或 `/v1/interactions`）
pub(crate) async fn build_gemini_interactions_body(
    model: &str,
    body: &serde_json::Value,
    category: &str,
    http_client: Option<&reqwest::Client>,
) -> serde_json::Value {
    let mut result = serde_json::Map::new();

    // 1. 官方 Interactions 根级参数直接透传
    for &key in INTERACTIONS_PASSTHROUGH_KEYS {
        if let Some(val) = body.get(key) {
            result.insert(key.to_string(), val.clone());
        }
    }

    // 2. model 与 agent 互斥（CreateInteraction 规范：指定 model 或 agent 其一）
    let target_key = if result.contains_key("agent") { "agent" } else { "model" };
    result.insert(target_key.to_string(), serde_json::json!(model));

    // 3. input 组装：官方 input 优先，缺失时从 prompt/image 或 messages 转换为 Interactions 格式
    if !result.contains_key("input") {
        if category == "图片" || body.get("prompt").is_some() {
            let urls = media::collect_urls(body, &["image", "image_urls", "image_url", "images"]);
            let resolved = media::resolve_image_urls(http_client, &urls).await;
            let prompt = body.get("prompt").and_then(|v| v.as_str()).filter(|s| !s.is_empty());
            let mut items: Vec<serde_json::Value> = resolved
                .into_iter()
                .flatten()
                .map(|mut v| {
                    v["type"] = serde_json::json!("image");
                    v
                })
                .collect();

            if items.is_empty() {
                if let Some(p) = prompt {
                    result.insert("input".to_string(), serde_json::json!(p));
                }
            } else {
                if let Some(p) = prompt {
                    items.insert(0, serde_json::json!({ "type": "text", "text": p }));
                }
                result.insert("input".to_string(), serde_json::Value::Array(items));
            }
        } else if let Some(messages) = body.get("messages").and_then(|m| m.as_array()) {
            let mut turns = Vec::new();
            for msg in messages {
                let role = msg["role"].as_str().unwrap_or("user");
                let text = match &msg["content"] {
                    serde_json::Value::String(s) => s.clone(),
                    v if !v.is_null() => v.to_string(),
                    _ => continue,
                };
                if role == "system" {
                    result
                        .entry("system_instruction".to_string())
                        .or_insert_with(|| serde_json::json!(text));
                } else {
                    let turn_role = if role == "assistant" { "model" } else { "user" };
                    turns.push(serde_json::json!({ "role": turn_role, "content": text }));
                }
            }
            let input_val = if turns.len() == 1 && turns[0]["role"] == "user" {
                turns[0]["content"].take()
            } else {
                serde_json::Value::Array(turns)
            };
            result.insert("input".to_string(), input_val);
        }
    }

    // 4. 图片 response_format 补齐（统一使用 Interactions 规范格式）
    if category == "图片" && !result.contains_key("response_format") {
        let mut rf = serde_json::Map::new();
        if let Some(ar) = body.get("ratio").and_then(|v| v.as_str()).or_else(|| {
            body.get("size")
                .and_then(|v| v.as_str())
                .and_then(media::size_to_ratio)
        }) {
            rf.insert("aspect_ratio".to_string(), serde_json::json!(ar));
        }
        if let Some(res) = usage_extractor::extract_resolution(body) {
            rf.insert(
                "image_size".to_string(),
                serde_json::json!(res.to_ascii_uppercase()),
            );
        }
        if !rf.is_empty() {
            rf.insert("type".to_string(), serde_json::json!("image"));
            result.insert("response_format".to_string(), serde_json::Value::Object(rf));
        }
    }

    // 5. 搜索工具兜底（Interactions 规范为 [{"type": "google_search"}]）
    if !result.contains_key("tools")
        && ["web_search", "google_search"]
            .iter()
            .any(|k| body.get(*k).and_then(|v| v.as_bool()).unwrap_or(false))
    {
        result.insert(
            "tools".to_string(),
            serde_json::json!([{"type": "google_search"}]),
        );
    }

    serde_json::Value::Object(result)
}

