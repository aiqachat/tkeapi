/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use std::borrow::Cow;

// ── SSE 流式转换 ──────────────────────────────────────────────

/// Anthropic `stop_reason` 映射为 OpenAI `finish_reason`（同步 `chat.rs` 与流式 `sse.rs` 共用）
pub fn anthropic_finish_reason(stop_reason: Option<&str>) -> &'static str {
    match stop_reason {
        Some("max_tokens") => "length",
        Some("tool_use") => "tool_calls",
        _ => "stop",
    }
}

/// 根据 target_type 转换 SSE 数据行为 OpenAI 格式
pub fn transform_sse_line(target_type: &str, line: &str, model: &str) -> Option<String> {
    let stream_id = uuid::Uuid::new_v4().to_string();
    let created = chrono::Utc::now().timestamp();
    transform_sse_line_with_meta(target_type, line, model, &stream_id, created).map(Cow::into_owned)
}

/// 根据 target_type 转换 SSE 数据行为 OpenAI 格式（单流复用同一 stream_id 与 created 时间戳；OpenAI 兼容零拷贝）
pub fn transform_sse_line_with_meta<'a>(
    target_type: &str,
    line: &'a str,
    model: &str,
    stream_id: &str,
    created: i64,
) -> Option<Cow<'a, str>> {
    let data = line
        .strip_prefix("data: ")
        .or_else(|| line.strip_prefix("data:"))?
        .trim_start();
    if data.is_empty() || data == "[DONE]" {
        return None;
    }

    let (text, reasoning, finish_reason) = match target_type {
        "anthropic" => {
            let v: serde_json::Value = serde_json::from_str(data).ok()?;
            match v.get("type")?.as_str()? {
                "content_block_delta" => match (
                    v.pointer("/delta/text").and_then(|x| x.as_str()),
                    v.pointer("/delta/thinking").and_then(|x| x.as_str()),
                ) {
                    (Some(t), _) => (Some(t.to_string()), None, None),
                    (_, Some(th)) => (None, Some(th.to_string()), None),
                    _ => return None,
                },
                "message_delta" => (
                    None,
                    None,
                    Some(anthropic_finish_reason(Some(
                        v.pointer("/delta/stop_reason")?.as_str()?,
                    ))),
                ),
                _ => return None,
            }
        }
        "gemini" | "gemini_image" => extract_gemini_sse_chunk(data)?,
        _ => return Some(Cow::Borrowed(data)), // OpenAI 兼容零拷贝透传
    };

    let mut delta = serde_json::Map::new();
    if text.is_some() || reasoning.is_some() {
        delta.insert("role".into(), "assistant".into());
    }
    if let Some(t) = text {
        delta.insert("content".into(), t.into());
    }
    if let Some(r) = reasoning {
        delta.insert("reasoning_content".into(), r.into());
    }
    serde_json::to_string(&serde_json::json!({
        "id": stream_id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish_reason}]
    }))
    .ok()
    .map(Cow::Owned)
}

fn gemini_finish_reason(raw: &str) -> Option<&'static str> {
    const FILTER: &[&str] = &[
        "SAFETY",
        "RECITATION",
        "BLOCKLIST",
        "PROHIBITED_CONTENT",
        "SPII",
        "IMAGE_SAFETY",
    ];
    if raw.is_empty() || raw.eq_ignore_ascii_case("FINISH_REASON_UNSPECIFIED") {
        None
    } else if raw.eq_ignore_ascii_case("MAX_TOKENS") {
        Some("length")
    } else if FILTER.iter().any(|k| raw.eq_ignore_ascii_case(k)) {
        Some("content_filter")
    } else {
        Some("stop")
    }
}

fn extract_gemini_sse_chunk(
    data: &str,
) -> Option<(Option<String>, Option<String>, Option<&'static str>)> {
    use std::fmt::Write;
    let v: serde_json::Value = serde_json::from_str(data).ok()?;
    let (mut content, mut reasoning) = (String::new(), String::new());

    // 文字/思考/图片内容 chunk；usage 不逐帧下发（中间帧 usageMetadata 缺 candidatesTokenCount 会下发 0），
    // 由 stream.rs 在流结束前按全流合并结果统一补发 1 条
    if let Some(parts) = v.pointer("/candidates/0/content/parts").and_then(|p| p.as_array()) {
        for part in parts {
            if let Some(text) = part.get("text").and_then(|t| t.as_str()).filter(|s| !s.is_empty()) {
                if part.get("thought").and_then(|b| b.as_bool()).unwrap_or(false) {
                    reasoning.push_str(text);
                } else {
                    content.push_str(text);
                }
            } else if let Some(inline) = part.get("inlineData").or_else(|| part.get("inline_data")) {
                if let Some(b64) = inline.get("data").and_then(|d| d.as_str()).filter(|s| !s.is_empty()) {
                    let mime = inline
                        .get("mimeType")
                        .or_else(|| inline.get("mime_type"))
                        .and_then(|m| m.as_str())
                        .unwrap_or("image/png");
                    let _ = write!(content, "\n\n![image](data:{mime};base64,{b64})\n\n");
                }
            }
        }
    }

    let finish =
        crate::relay::response_formatter::extract_finish_reason(&v).and_then(gemini_finish_reason);
    if content.is_empty() && reasoning.is_empty() && finish.is_none() {
        return None;
    }
    Some((
        (!content.is_empty()).then_some(content),
        (!reasoning.is_empty()).then_some(reasoning),
        finish,
    ))
}
