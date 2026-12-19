/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::{ApiToken, BillingRule, Channel, Model};
use crate::AppState;
use std::sync::Arc;

use axum::body::Bytes;
use axum::response::IntoResponse;
use futures::StreamExt;
use reqwest::Response as ReqwestResponse;
use tokio::sync::mpsc;

use super::upstream_headers;

/// 高效检测流式响应中是否包含上游业务错误帧（仅嗅探头尾关键行，高并发下长流 0 遍历开销）
pub fn detect_stream_error(raw_response_text: &str) -> Option<(u16, String)> {
    let s = raw_response_text.trim();
    if s.is_empty()
        || (!s.contains("\"error\"") && !s.contains("\"ErrorCode\"") && !s.contains("\"algo_msg\""))
    {
        return None;
    }

    // 1. 纯 JSON 报错响应（非 SSE）
    if s.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(s) {
            if crate::relay::response_formatter::is_upstream_error_response(&v) {
                return Some((
                    crate::relay::proxy::infer_error_status_code(&v),
                    crate::relay::proxy::extract_error_message(s),
                ));
            }
        }
    }

    // 2. 错误绝大多数只在首包或尾部；仅嗅探前 5 行与后 5 行，跳过中间成百上千行正常文本
    for line in s.lines().take(5).chain(s.lines().rev().take(5)) {
        let line = line.trim();
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data == "[DONE]" || !data.contains("\"error\"") {
            continue;
        }
        let Some(start) = data.find('{') else {
            continue;
        };
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&data[start..]) {
            if crate::relay::response_formatter::is_upstream_error_response(&v) {
                let status = crate::relay::proxy::infer_error_status_code(&v);
                let msg = crate::relay::response_formatter::extract_error_message_from_value(&v)
                    .unwrap_or_else(|| crate::relay::proxy::extract_error_message(data));
                return Some((status, msg));
            }
        }
    }

    None
}

/// 显式上游错误直接关单。传输失败仅在没有产出时全退，已有产出仍按实收结算。
fn take_stream_failure(
    upstream_error: Option<(u16, String)>,
    stream_fail: &mut Option<(u16, String)>,
    has_output: bool,
) -> Option<(u16, String)> {
    upstream_error.or_else(|| if has_output { None } else { stream_fail.take() })
}

fn merchant_stream_frame_error(line: &str) -> Option<(u16, String)> {
    let line = line.trim();
    let data = line.strip_prefix("data:").map(str::trim).unwrap_or(line);
    // Match the shared JSON classifier's candidate fields before parsing.
    if !["\"error\"", "\"Error\"", "\"ErrorCode\"", "\"ErrMsg\"", "\"code\"", "\"success\"", "\"status_code\"", "\"detail\""]
        .iter().any(|key| data.contains(key))
    {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(data).ok()?;
    if !crate::relay::response_formatter::is_upstream_error_response(&value) { return None; }
    Some((
        crate::relay::proxy::infer_error_status_code(&value),
        crate::relay::proxy::extract_error_message(data),
    ))
}

/// 流结束后统一结算：resolve_model → calculate_relay_cost → record_and_bill_inner
async fn settle_after_stream(
    state: &Arc<AppState>,
    token: &ApiToken,
    channel: &Channel,
    model: &str,
    db_model: Option<&Model>,
    db_rule: &mut Option<BillingRule>,
    ctx: &crate::relay::proxy::UserContext,
    mut usage: crate::relay::usage_extractor::UsageTokens,
    mut features: crate::relay::usage_extractor::ExtractedFeatures,
    smart_router_ep: Option<&str>,
    start_time: std::time::Instant,
    entry_endpoint: &str,
    upstream_path: &str,
    pre_deducted: f64,
    pre_deduct_gift: f64,
    request_content: String,
    response_content: String,
    upstream_req_content: Option<String>,
    category: &str,
    pending_log_id: Option<i64>,
    stream_fail: Option<(u16, String)>,
    detail_note: Option<&str>,
    upstream_request_id: Option<String>,
    fatal_err: Option<(u16, String)>,
) {
    let latency_ms = start_time.elapsed().as_millis() as u32;
    let ep = format!("{}|{}", entry_endpoint, upstream_path);
    let (status_code, error_msg, cost, detail) = if let Some((code, err)) = fatal_err {
        #[cfg(feature = "commercial_plugins")]
        crate::api::plugins::error_mapping::record_relay_error(&err, code, model);
        // 零产出断流或上游业务报错：全额退还预扣款，用量清零不扣费
        usage = Default::default();
        features.real_cached = None; // 失败退款不展示真实读缓
        let detail_text = format!("流传输失败已退款 | {}", err);
        (code, Some(err), 0.0, detail_text)
    } else {
        let (resolved_model, mapping_source) =
            crate::relay::router::resolve_model_with_features(channel, model, db_model, &features);
        let (c, mut d) = crate::relay::calculate_relay_cost(
            state,
            db_model,
            db_rule.as_mut(),
            channel,
            ctx,
            &usage,
            &mut features,
            mapping_source.as_deref(),
            model,
            &resolved_model,
            pending_log_id,
        )
        .await;
        if let Some(ep) = smart_router_ep {
            d.push_str(" | 智能路由: ");
            d.push_str(ep);
        }
        if let Some((_, ref err)) = stream_fail {
            d.push_str(" | ");
            d.push_str(err);
            d.push_str("(已按实收结算)");
        }
        if let Some(note) = detail_note {
            d.push_str(" | ");
            d.push_str(note);
        }
        (200, None, c, d)
    };

    let bill = crate::relay::proxy::BillRecord {
        ctx: crate::relay::ha::HaBillCtx::new(state, token, model, &ep)
            .category(category)
            .db(db_model),
        channel,
        log_id: pending_log_id,
        usage,
        cost,
        pre_deducted,
        pre_deduct_gift,
        latency_ms,
        is_stream: 1,
        status_code,
        error_msg: error_msg.as_deref(),
        request: Some(request_content),
        response: Some(response_content),
        upstream_req: upstream_req_content,
        detail: Some(detail),
        features: Some(features),
        time_multiplier: db_rule.as_ref().map(|r| r.applied_multiplier),
        db_rule: db_rule.as_ref(),
        plugin_tag: None,
        upstream_request_id,
    };
    let committed = if status_code == 200 {
        crate::relay::proxy::record_recoverable_bill(bill, ctx.merchant_id).await
    } else {
        crate::relay::proxy::record_stream_failure(bill, ctx.merchant_id).await
    };
    if !committed {
        tracing::warn!("[StreamSettlement] {}流记账未提交 log_id={:?}", category, pending_log_id);
        if ctx.merchant_id != 0 {
            super::mark_merchant_submission_uncertain(state, pending_log_id, ctx.merchant_id, super::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
            if let Some(id) = pending_log_id {
                state.in_flight_logs.remove(&id);
            }
        }
    }
}

/// SSE 原样透传：Anthropic Messages、Google Gemini 或 Responses（`/v1/responses`、`/api/v3/responses` 等）
fn sse_body_passthrough(entry: &str) -> bool {
    crate::relay::forward::is_anthropic_messages_path(entry)
        || crate::relay::forward::is_google_native_path(entry)
        || entry.ends_with("/responses")
}

/// 当客户端中途断开或上游未下发最终 usage 帧时，根据已接收的 SSE 增量文本估算 completion tokens
fn estimate_stream_completion_tokens(raw_response_text: &str) -> (i32, bool) {
    let mut total_bytes = 0usize;
    let mut overflow = false;
    fn add_bytes(total: &mut usize, add: usize, overflow: &mut bool) {
        match total.checked_add(add) {
            Some(next) => *total = next,
            None => { *overflow = true; *total = total.wrapping_add(add); }
        }
    }
    for line in raw_response_text.lines() {
        let line = line.trim();
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(data) else {
            continue;
        };
        // 1. OpenAI Chat Completions: choices[].delta.content / reasoning_content
        if let Some(choices) = v.get("choices").and_then(|c| c.as_array()) {
            for choice in choices {
                if let Some(delta) = choice.get("delta") {
                    for key in ["content", "reasoning_content"] {
                        if let Some(s) = delta.get(key).and_then(|x| x.as_str()) {
                            add_bytes(&mut total_bytes, s.len(), &mut overflow);
                        }
                    }
                }
            }
        }
        // 2. Anthropic Messages / Responses API: delta.text / delta.thinking / delta.partial_json 或字符串 delta
        if let Some(delta) = v.get("delta") {
            if let Some(s) = delta.as_str() {
                add_bytes(&mut total_bytes, s.len(), &mut overflow);
            } else if delta.is_object() {
                for key in ["text", "thinking", "partial_json"] {
                    if let Some(s) = delta.get(key).and_then(|x| x.as_str()) {
                        add_bytes(&mut total_bytes, s.len(), &mut overflow);
                    }
                }
            }
        }
        // 3. Google Gemini: candidates[].content.parts[].text
        if let Some(candidates) = v.get("candidates").and_then(|c| c.as_array()) {
            for cand in candidates {
                if let Some(parts) = cand
                    .get("content")
                    .and_then(|c| c.get("parts"))
                    .and_then(|p| p.as_array())
                {
                    for part in parts {
                        if let Some(s) = part.get("text").and_then(|x| x.as_str()) {
                            add_bytes(&mut total_bytes, s.len(), &mut overflow);
                        }
                    }
                }
            }
        }
    }
    if total_bytes == 0 {
        // Gemini 原生 JSON 数组流（非 SSE）中断且无 usage：逐行解析不可用，按 "text" 字段字节数估算
        static RE_TEXT: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let re = RE_TEXT.get_or_init(|| {
            regex::Regex::new(r#""text"\s*:\s*"((?:[^"\\]|\\.)*)""#).unwrap()
        });
        match re.captures_iter(raw_response_text).try_fold(0usize, |total, capture| total.checked_add(capture[1].len())) {
            Some(total) => total_bytes = total,
            None => {
                overflow = true;
                total_bytes = re.captures_iter(raw_response_text).fold(0usize, |total, capture| total.wrapping_add(capture[1].len()));
            }
        }
    }
    if total_bytes > 0 {
        let tokens = (total_bytes as f64 / 4.0).ceil();
        overflow |= !tokens.is_finite() || tokens > f64::from(i32::MAX);
        (tokens as i32, overflow)
    } else {
        (0, overflow)
    }
}

fn add_completion_payload(add: &mut dyn FnMut(usize), value: &serde_json::Value) {
    let bytes = value.as_str().map(|text| text.len()).unwrap_or_else(|| value.to_string().len());
    add(bytes);
}

fn add_completion_message(message: &serde_json::Value, add: &mut dyn FnMut(usize)) {
    match message.get("content") {
        Some(content) if content.is_string() => add_completion_payload(add, content),
        Some(content) => {
            if let Some(items) = content.as_array() {
                for item in items {
                    if item.is_string() { add_completion_payload(add, item); }
                    if let Some(text) = item.get("text").and_then(|part| part.as_str()) { add(text.len()); }
                    else if let Some(text) = item.get("content").and_then(|part| part.as_str()) { add(text.len()); }
                    if let Some(thinking) = item.get("thinking").and_then(|part| part.as_str()) { add(thinking.len()); }
                    if item.get("type").and_then(|part| part.as_str()) == Some("thinking") {
                        if let Some(signature) = item.get("signature").and_then(|part| part.as_str()) { add(signature.len()); }
                    }
                    if item.get("type").and_then(|part| part.as_str()) == Some("redacted_thinking") {
                        if let Some(data) = item.get("data").and_then(|part| part.as_str()) { add(data.len()); }
                    }
                    if item.get("type").and_then(|part| part.as_str()).is_some_and(|kind| kind.eq_ignore_ascii_case("refusal")) {
                        if let Some(text) = item.get("refusal").and_then(|part| part.as_str()) { add(text.len()); }
                    }
                    if item.get("type").and_then(|part| part.as_str()).is_some_and(|kind| matches!(kind, "tool_use" | "server_tool_use" | "mcp_tool_use")) {
                        if let Some(name) = item.get("name").and_then(|part| part.as_str()) { add(name.len()); }
                        if let Some(input) = item.get("input") { add_completion_payload(add, input); }
                    }
                }
            }
        }
        None => {}
    }
    if let Some(text) = message.get("refusal").and_then(|item| item.as_str()).filter(|text| !text.is_empty()) {
        let duplicated = message.get("content").and_then(|item| item.as_str()) == Some(text)
            || message.get("content").and_then(|item| item.as_array()).is_some_and(|items| items.iter().any(|item| item.get("refusal").and_then(|part| part.as_str()) == Some(text)));
        if !duplicated { add(text.len()); }
    }
    if let Some(text) = message.pointer("/audio/transcript").and_then(|item| item.as_str()).filter(|text| !text.is_empty()) {
        let duplicated = message.get("content").and_then(|item| item.as_str()) == Some(text)
            || message.get("content").and_then(|item| item.as_array()).is_some_and(|items| items.iter().any(|item| item.as_str() == Some(text) || item.get("text").and_then(|part| part.as_str()) == Some(text)));
        if !duplicated { add(text.len()); }
    }
    if let Some(phase) = message.get("phase").and_then(|item| item.as_str()).filter(|text| matches!(*text, "commentary" | "final_answer")) {
        if message.get("content").and_then(|item| item.as_str()) != Some(phase) { add(phase.len()); }
    }
    if let Some(text) = message.get("reasoning_content").and_then(|item| item.as_str()) {
        add(text.len());
    } else if let Some(content) = message.get("reasoning_content").filter(|item| item.as_array().is_some_and(|items| !items.is_empty()) || item.as_object().is_some_and(|obj| !obj.is_empty())) {
        let content = if content.is_array() { content.clone() } else { serde_json::json!([content.clone()]) };
        add_completion_message(&serde_json::json!({ "content": content }), add);
    } else if let Some(text) = message.get("reasoning").and_then(|item| item.as_str()) {
        add(text.len());
    } else if let Some(reasoning) = message.get("reasoning").filter(|item| item.is_array() || item.is_object()) {
        let content = if reasoning.is_array() { reasoning.clone() } else { serde_json::json!([reasoning]) };
        add_completion_message(&serde_json::json!({ "content": content }), add);
    }
    let search_bytes = merchant_anthropic_search_result_bytes(message);
    if search_bytes > 0 { add(search_bytes); }
    if let Some(calls) = message.get("tool_calls").and_then(|item| item.as_array()).filter(|calls| !calls.is_empty()) {
        for call in calls {
            if let Some(name) = call.pointer("/function/name").and_then(|item| item.as_str()) { add(name.len()); }
            if let Some(args) = call.pointer("/function/arguments") { add_completion_payload(add, args); }
        }
    } else if let Some(call) = message.get("function_call") {
        if let Some(name) = call.get("name").and_then(|item| item.as_str()) { add(name.len()); }
        if let Some(args) = call.get("arguments") { add_completion_payload(add, args); }
    }
}

pub(crate) fn add_string_list(value: Option<&serde_json::Value>, add: &mut dyn FnMut(usize)) {
    let Some(items) = value.and_then(|item| item.as_array()) else { return };
    for item in items {
        if let Some(text) = item.as_str() { add(text.len()); }
    }
}

pub(crate) fn add_local_shell_action(action: &serde_json::Value, add: &mut dyn FnMut(usize)) {
    add_string_list(action.get("command"), add);
    if let Some(text) = action.get("working_directory").and_then(|item| item.as_str()) { add(text.len()); }
    if let Some(text) = action.get("user").and_then(|item| item.as_str()) { add(text.len()); }
    if let Some(env) = action.get("env").and_then(|item| item.as_object()) {
        for (key, value) in env {
            add(key.len());
            if let Some(text) = value.as_str() { add(text.len()); }
        }
    }
}

pub(crate) fn merchant_anthropic_search_result_bytes(value: &serde_json::Value) -> usize {
    fn walk(value: &serde_json::Value, bytes: &mut usize) {
        if let Some(items) = value.as_array() {
            for item in items { walk(item, bytes); }
            return;
        }
        let Some(obj) = value.as_object() else { return };
        if obj.get("type").and_then(|kind| kind.as_str()) == Some("web_search_result") {
            for key in ["encrypted_content", "title", "url"] {
                if let Some(text) = obj.get(key).and_then(|item| item.as_str()) { *bytes = bytes.saturating_add(text.len()); }
            }
        }
        if let Some(content) = obj.get("content") { walk(content, bytes); }
    }
    let mut bytes = 0usize;
    walk(value, &mut bytes);
    bytes
}

pub(crate) fn merchant_web_search_call_bytes(item: &serde_json::Value) -> usize {
    let Some(action) = item.get("action") else { return 0 };
    let mut bytes = action.get("query").and_then(|value| value.as_str()).map(|text| text.len()).unwrap_or(0);
    if let Some(items) = action.get("queries").and_then(|value| value.as_array()) {
        for query in items {
            if let Some(text) = query.as_str() { bytes = bytes.saturating_add(text.len()); }
        }
    }
    bytes = bytes.saturating_add(action.get("url").and_then(|value| value.as_str()).map(|text| text.len()).unwrap_or(0));
    if let Some(pattern) = action.get("pattern").and_then(|value| value.as_str()).filter(|text| !text.is_empty()) {
        let same = action.get("query").and_then(|value| value.as_str()) == Some(pattern)
            || action.get("url").and_then(|value| value.as_str()) == Some(pattern)
            || action.get("queries").and_then(|value| value.as_array()).is_some_and(|items| items.iter().any(|query| query.as_str() == Some(pattern)));
        if !same { bytes = bytes.saturating_add(pattern.len()); }
    }
    bytes
}

fn remember_interaction_call(index: Option<i64>, snapshot: Option<usize>, chunk: usize, seen: &mut Vec<(i64, usize, usize, usize)>, add: &mut dyn FnMut(usize)) {
    let key = index.unwrap_or(-1);
    if !seen.iter().any(|(idx, _, _, _)| *idx == key) { seen.push((key, 0, 0, 0)); }
    let Some((_, snap, streamed, billed)) = seen.iter_mut().find(|(idx, _, _, _)| *idx == key) else { return };
    if let Some(next) = snapshot { *snap = (*snap).max(next); }
    *streamed = streamed.saturating_add(chunk);
    let covered = (*snap).max(*streamed);
    if covered > *billed {
        add(covered - *billed);
        *billed = covered;
    }
}

fn remember_thinking_signature(index: Option<i64>, bytes: usize, seen: &mut Vec<(i64, usize)>, add: &mut dyn FnMut(usize)) {
    if bytes == 0 { return; }
    let key = index.unwrap_or(-1);
    if let Some((_, kept)) = seen.iter_mut().find(|(idx, _)| *idx == key) {
        if bytes > *kept {
            add(bytes - *kept);
            *kept = bytes;
        }
    } else {
        seen.push((key, bytes));
        add(bytes);
    }
}

fn remember_web_search_call(item: &serde_json::Value, seen: &mut Vec<(String, usize)>, add: &mut dyn FnMut(usize)) {
    if item.get("type").and_then(|kind| kind.as_str()) != Some("web_search_call") { return; }
    let bytes = merchant_web_search_call_bytes(item);
    if bytes == 0 { return; }
    let id = item.get("id").and_then(|value| value.as_str()).unwrap_or("").trim();
    let key = if id.is_empty() {
        let action = item.get("action");
        format!("anon:{}\n{}", action.and_then(|value| value.get("query")).and_then(|value| value.as_str()).unwrap_or(""), action.and_then(|value| value.get("url")).and_then(|value| value.as_str()).unwrap_or(""))
    } else {
        id.to_string()
    };
    if let Some((_, counted)) = seen.iter_mut().find(|(seen_key, _)| seen_key == &key) {
        if bytes > *counted {
            add(bytes - *counted);
            *counted = bytes;
        }
        return;
    }
    seen.push((key, bytes));
    add(bytes);
}

pub(crate) fn add_computer_action_text(value: &serde_json::Value, add: &mut dyn FnMut(usize)) {
    if let Some(items) = value.as_array() {
        for item in items { add_computer_action_text(item, add); }
        return;
    }
    if let Some(text) = value.get("text").and_then(|item| item.as_str()) { add(text.len()); }
    add_string_list(value.get("keys"), add);
}

pub(crate) fn add_computer_safety_text(item: &serde_json::Value, add: &mut dyn FnMut(usize)) {
    let Some(checks) = item.get("pending_safety_checks").and_then(|value| value.as_array()) else { return };
    for check in checks {
        if let Some(text) = check.get("code").and_then(|value| value.as_str()) { add(text.len()); }
        if let Some(text) = check.get("message").and_then(|value| value.as_str()) { add(text.len()); }
    }
}

fn add_response_summary_text(value: &serde_json::Value, add: &mut dyn FnMut(usize)) {
    if let Some(items) = value.as_array() {
        for item in items { add_response_summary_text(item, add); }
        return;
    }
    if let Some(text) = value.get("text").and_then(|item| item.as_str()) { add(text.len()); }
}

fn summary_contains_text(summary: &serde_json::Value, text: &str) -> bool {
    if let Some(items) = summary.as_array() {
        return items.iter().any(|item| item.as_str() == Some(text) || item.get("text").and_then(|part| part.as_str()) == Some(text));
    }
    summary.as_str() == Some(text) || summary.get("text").and_then(|part| part.as_str()) == Some(text)
}

fn add_reasoning_content_text(content: &serde_json::Value, summary: Option<&serde_json::Value>, add: &mut dyn FnMut(usize)) {
    let Some(items) = content.as_array() else { return };
    for item in items {
        let Some(text) = item.get("text").and_then(|part| part.as_str()).filter(|text| !text.is_empty()) else { continue };
        if summary.is_some_and(|summary| summary_contains_text(summary, text)) { continue; }
        add(text.len());
    }
}

fn response_media_flags(value: &serde_json::Value) -> (bool, bool) {
    if let Some(items) = value.as_array() {
        return items.iter().fold((false, false), |acc, item| {
            let next = response_media_flags(item);
            (acc.0 || next.0, acc.1 || next.1)
        });
    }
    let Some(obj) = value.as_object() else { return (false, false) };
    let mut image = false;
    let mut audio = false;
    for key in ["inline_data", "inlineData", "file_data", "fileData"] {
        if let Some(field) = obj.get(key) {
            let mime = field.get("mime_type").or_else(|| field.get("mimeType")).and_then(|item| item.as_str()).unwrap_or("");
            let file_uri = field.get("file_uri").or_else(|| field.get("fileUri")).and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty());
            let nonempty = field.as_str().is_some_and(|text| !text.is_empty()) || field.get("data").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) || file_uri;
            if nonempty {
                if mime.to_ascii_lowercase().starts_with("audio/") { audio = true; } else { image = true; }
            }
        }
    }
    if obj.get("b64_json").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) { image = true; }
    if obj.get("image_url").is_some_and(media_payload) || obj.get("image_file").is_some_and(media_payload) || obj.get("video_url").is_some_and(media_payload) { image = true; }
    if let Some(kind) = obj.get("type").and_then(|item| item.as_str()) {
        let kind = kind.to_ascii_lowercase();
        if matches!(kind.as_str(), "image" | "image_url" | "image_file" | "input_image" | "video" | "video_url" | "input_video") && (media_payload(value) || obj.get("uri").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty())) {
            image = true;
        }
        if kind == "audio" && (media_payload(value) || obj.get("uri").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty())) {
            audio = true;
        }
        if kind == "document" && (obj.get("data").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) || obj.get("uri").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) || remote_document_url(value)) {
            image = true;
        }
        if matches!(kind.as_str(), "document" | "file" | "input_file") && file_body_outside_request(value) {
            image = true;
        }
        if kind == "image_generation_call" && (obj.get("result").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) || obj.get("revised_prompt").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty())) {
            image = true;
        }
    }
    if obj.get("partial_image_b64").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) { image = true; }
    if obj.get("audio").and_then(|item| item.get("data")).and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) {
        audio = true;
    }
    if image && audio { return (true, true); }
    for child in obj.values() {
        let next = response_media_flags(child);
        image |= next.0;
        audio |= next.1;
        if image && audio { break; }
    }
    (image, audio)
}

pub(crate) fn merchant_unpriced_response_media(body: &str) -> (bool, bool) {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        return response_media_flags(&value);
    }
    body.lines().filter_map(|line| line.trim().strip_prefix("data:")).fold((false, false), |acc, data| {
        let next = serde_json::from_str::<serde_json::Value>(data.trim()).map(|value| response_media_flags(&value)).unwrap_or((false, false));
        (acc.0 || next.0, acc.1 || next.1)
    })
}

fn file_body_outside_request(value: &serde_json::Value) -> bool {
    value.get("file_id").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty())
        || value.get("file_url").and_then(|item| item.as_str()).is_some_and(|text| {
            let text = text.trim();
            !text.is_empty() && !text.to_ascii_lowercase().starts_with("data:")
        })
}

fn remote_document_url(value: &serde_json::Value) -> bool {
    let Some(source) = value.get("source") else { return false };
    source.get("type").and_then(|item| item.as_str()) == Some("url")
        && source.get("url").and_then(|item| item.as_str()).is_some_and(|text| {
            let text = text.trim();
            !text.is_empty() && !text.to_ascii_lowercase().starts_with("data:")
        })
}

fn nonempty_url_list(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(text) => !text.trim().is_empty(),
        serde_json::Value::Array(items) => items.iter().any(nonempty_url_list),
        serde_json::Value::Object(obj) => obj.get("url").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty()) || obj.values().any(nonempty_url_list),
        _ => false,
    }
}

fn media_payload(value: &serde_json::Value) -> bool {
    value.as_str().is_some_and(|text| !text.is_empty())
        || value.get("url").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty())
        || value.get("data").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty())
        || value.get("file_id").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty())
        || value.get("image_url").is_some_and(media_payload)
        || value.get("image_file").is_some_and(media_payload)
        || value.get("video_url").is_some_and(media_payload)
        || value.get("source").is_some_and(media_payload)
}

pub(crate) fn request_unpriced_input_media(value: &serde_json::Value) -> (bool, bool) {
    if let Some(items) = value.as_array() {
        return items.iter().fold((false, false), |acc, item| {
            let next = request_unpriced_input_media(item);
            (acc.0 || next.0, acc.1 || next.1)
        });
    }
    let Some(obj) = value.as_object() else { return (false, false) };
    let mut visual = false;
    let mut audio = false;
    if obj.get("input_audio").is_some_and(media_payload) { audio = true; }
    if obj.get("audio").and_then(|item| item.get("data")).and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) { audio = true; }
    if obj.get("file_id").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty())
        || obj.get("file_ids").and_then(|item| item.as_array()).is_some_and(|items| items.iter().any(|item| item.as_str().is_some_and(|text| !text.trim().is_empty())))
        || obj.get("vector_store_ids").and_then(|item| item.as_array()).is_some_and(|items| items.iter().any(|item| item.as_str().is_some_and(|text| !text.trim().is_empty()))) {
        visual = true;
    }
    if obj.get("type").and_then(|item| item.as_str()) == Some("code_interpreter") && obj.get("container").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty()) {
        visual = true;
    }
    for key in ["inline_data", "inlineData", "file_data", "fileData"] {
        if let Some(field) = obj.get(key) {
            let mime = field.get("mime_type").or_else(|| field.get("mimeType")).or_else(|| obj.get("mime_type")).or_else(|| obj.get("mimeType")).and_then(|item| item.as_str()).unwrap_or("");
            let file_uri = field.get("file_uri").or_else(|| field.get("fileUri")).and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty());
            if media_payload(field) || file_uri {
                if mime.to_ascii_lowercase().starts_with("audio/") { audio = true; } else { visual = true; }
            }
        }
    }
    if let Some(kind) = obj.get("type").and_then(|item| item.as_str()) {
        let kind = kind.to_ascii_lowercase();
        let nested_file = obj.get("file");
        let mime = obj.get("mime_type").or_else(|| obj.get("mimeType")).or_else(|| obj.get("media_type")).or_else(|| obj.get("mediaType")).or_else(|| nested_file.and_then(|file| file.get("mime_type").or_else(|| file.get("mimeType")).or_else(|| file.get("media_type")).or_else(|| file.get("mediaType")))).and_then(|item| item.as_str()).unwrap_or("").to_ascii_lowercase();
        let file_payload = media_payload(value) || nested_file.is_some_and(media_payload);
        match kind.as_str() {
            "input_audio" | "audio" if media_payload(value) || obj.get("uri").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) => audio = true,
            "image" | "image_url" | "image_file" | "input_image" | "video" | "video_url" | "input_video" if media_payload(value) || obj.get("uri").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) => visual = true,
            "input_file" | "file" if file_payload && mime.starts_with("audio/") => audio = true,
            "input_file" | "file" if file_payload && (mime.starts_with("image/") || mime.starts_with("video/")) => visual = true,
            "input_file" | "file" if file_body_outside_request(value) || nested_file.is_some_and(file_body_outside_request) => visual = true,
            "document" if remote_document_url(value) => visual = true,
            "first_frame" | "last_frame" | "middle_frame" | "reference_image" | "refer_image" | "reference" | "subject" | "reference_video" | "feature_video" | "base_video" | "video" if obj.get("url").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty()) => visual = true,
            "reference_audio" if obj.get("url").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty()) => audio = true,
            "file" | "link" | "webpage" if obj.get("url").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty()) => visual = true,
            _ => {}
        }
    }
    if obj.get("image_url").is_some_and(media_payload) || obj.get("image_file").is_some_and(media_payload) || obj.get("video_url").is_some_and(media_payload) || obj.get("image").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty()) || obj.get("subject_image").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty()) { visual = true; }
    if obj.get("audio_url").is_some_and(media_payload) { audio = true; }
    if let Some(items) = obj.get("media").and_then(|item| item.as_array()) {
        for item in items {
            if item.get("url").and_then(|url| url.as_str()).is_some_and(|text| !text.trim().is_empty()) {
                if item.get("type").and_then(|kind| kind.as_str()).is_some_and(|kind| kind.to_ascii_lowercase().contains("audio")) { audio = true; } else { visual = true; }
            }
        }
    }
    for key in ["content", "contents"] {
        if let Some(items) = obj.get(key).and_then(|item| item.as_array()) {
            for item in items {
                let Some(kind) = item.get("type").and_then(|kind| kind.as_str()) else { continue };
                let kind = kind.to_ascii_lowercase();
                if kind == "text" || kind == "prompt" { continue; }
                if item.get("url").and_then(|url| url.as_str()).is_some_and(|text| !text.trim().is_empty()) {
                    if kind.contains("audio") { audio = true; } else { visual = true; }
                }
            }
        }
    }
    if obj.get("reference_image_urls").is_some_and(nonempty_url_list) || obj.get("reference_video_urls").is_some_and(nonempty_url_list) { visual = true; }
    if obj.get("reference_audio_urls").is_some_and(nonempty_url_list) || obj.get("sounds").is_some_and(nonempty_url_list) { audio = true; }
    let tc_url = obj.get("Type").and_then(|item| item.as_str()).is_some_and(|text| text.eq_ignore_ascii_case("Url")) && obj.get("Url").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty());
    let tc_audio = obj.get("Category").and_then(|item| item.as_str()).is_some_and(|text| text.eq_ignore_ascii_case("Audio"));
    let tc_b64 = obj.get("Type").and_then(|item| item.as_str()).is_some_and(|text| text.eq_ignore_ascii_case("Base64")) && obj.get("Base64").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty());
    if tc_url || tc_b64 {
        if tc_audio { audio = true; } else { visual = true; }
    }
    if visual && audio { return (true, true); }
    for child in obj.values() {
        let next = request_unpriced_input_media(child);
        visual |= next.0;
        audio |= next.1;
        if visual && audio { break; }
    }
    (visual, audio)
}

pub(crate) fn merchant_forwarded_context_reference(body: &serde_json::Value, target_type: &str, interactions: bool, upstream_path: &str) -> bool {
    let referenced = |key: &str| {
        match body.get(key) {
            Some(serde_json::Value::String(text)) => !text.trim().is_empty(),
            Some(serde_json::Value::Object(obj)) => !obj.is_empty(),
            _ => false,
        }
    };
    if interactions { return referenced("previous_interaction_id"); }
    let responses_path = upstream_path.split(['|', '?']).next().unwrap_or(upstream_path).trim_end_matches('/').ends_with("/responses");
    if responses_path && matches!(target_type, "" | "openai" | "volcengine_chat") {
        if referenced("previous_response_id") || referenced("conversation") { return true; }
        return body.get("input").and_then(|item| item.as_array()).is_some_and(|items| items.iter().any(|item| {
            item.get("type").and_then(|kind| kind.as_str()) == Some("item_reference")
                && item.get("id").and_then(|id| id.as_str()).is_some_and(|id| !id.trim().is_empty())
        }));
    }
    matches!(target_type, "gemini" | "gemini_image") && (referenced("cachedContent") || referenced("cached_content"))
}

fn merchant_interaction_step_bytes(step: &serde_json::Value, skip_text: Option<&str>) -> usize {
    fn text_len(value: &serde_json::Value, skip: Option<&str>, bytes: &mut usize) {
        if let Some(items) = value.as_array() {
            for item in items { text_len(item, skip, bytes); }
            return;
        }
        if let Some(text) = value.as_str() {
            if skip != Some(text) { *bytes = bytes.saturating_add(text.len()); }
            return;
        }
        let Some(obj) = value.as_object() else { return };
        if obj.get("type").and_then(|item| item.as_str()).is_some_and(|kind| matches!(kind, "image" | "audio" | "video")) { return; }
        if let Some(text) = obj.get("text").and_then(|item| item.as_str()) {
            if skip != Some(text) { *bytes = bytes.saturating_add(text.len()); }
        }
    }
    let mut bytes = 0usize;
    if let Some(content) = step.get("content") { text_len(content, skip_text, &mut bytes); }
    if step.get("type").and_then(|item| item.as_str()).is_some_and(|kind| matches!(kind, "thought" | "thinking")) {
        if let Some(summary) = step.get("summary") { text_len(summary, skip_text, &mut bytes); }
    }
    if step.get("type").and_then(|item| item.as_str()).is_some_and(interaction_model_call) {
        bytes = bytes.saturating_add(interaction_call_name_len(step)).saturating_add(interaction_call_arguments_len(step));
    }
    bytes
}

fn interaction_model_call(kind: &str) -> bool {
    matches!(kind, "function_call" | "code_execution_call" | "url_context_call" | "mcp_server_tool_call" | "google_search_call" | "google_maps_call" | "file_search_call")
}

fn interaction_call_name_len(step: &serde_json::Value) -> usize {
    step.get("name").and_then(|item| item.as_str()).map(|text| text.len()).unwrap_or(0)
}

fn interaction_call_arguments_len(step: &serde_json::Value) -> usize {
    step.get("arguments").map(|value| value.as_str().map(|text| text.len()).unwrap_or_else(|| value.to_string().len())).unwrap_or(0)
}

fn add_gemini_executed_code(part: &serde_json::Value, add: &mut dyn FnMut(usize)) {
    if let Some(code) = part.get("executableCode").or_else(|| part.get("executable_code")).and_then(|item| item.get("code")) {
        add_completion_payload(add, code);
    }
    if let Some(output) = part.get("codeExecutionResult").or_else(|| part.get("code_execution_result")).and_then(|item| item.get("output")) {
        add_completion_payload(add, output);
    }
}

fn response_output_item_bytes(item: &serde_json::Value) -> usize {
    let mut bytes = 0usize;
    let mut add = |count: usize| { bytes = bytes.saturating_add(count); };
    let add_payload = |add: &mut dyn FnMut(usize), value: &serde_json::Value| {
        add(value.as_str().map(|text| text.len()).unwrap_or_else(|| value.to_string().len()));
    };
    match item.get("type").and_then(|kind| kind.as_str()) {
        Some("message") => add_completion_message(item, &mut add),
        Some("function_call") => {
            if let Some(name) = item.get("name").and_then(|part| part.as_str()) { add(name.len()); }
            if let Some(args) = item.get("arguments") { add_payload(&mut add, args); }
        }
        Some("custom_tool_call") => {
            if let Some(name) = item.get("name").and_then(|part| part.as_str()) { add(name.len()); }
            if let Some(input) = item.get("input") { add_payload(&mut add, input); }
        }
        Some("code_interpreter_call") => { if let Some(code) = item.get("code").and_then(|part| part.as_str()) { add(code.len()); } }
        Some("mcp_call") => {
            if let Some(name) = item.get("name").and_then(|part| part.as_str()) { add(name.len()); }
            if let Some(args) = item.get("arguments") { add_payload(&mut add, args); }
        }
        Some("local_shell_call") => { if let Some(action) = item.get("action") { add_local_shell_action(action, &mut add); } }
        Some("mcp_approval_request") => {
            if let Some(name) = item.get("name").and_then(|part| part.as_str()) { add(name.len()); }
            if let Some(args) = item.get("arguments") { add_payload(&mut add, args); }
        }
        Some("shell_call") => add_string_list(item.pointer("/action/commands"), &mut add),
        Some("apply_patch_call") => {
            if let Some(diff) = item.pointer("/operation/diff").and_then(|part| part.as_str()) { add(diff.len()); }
            if let Some(path) = item.pointer("/operation/path").and_then(|part| part.as_str()) { add(path.len()); }
        }
        Some("file_search_call") => add_string_list(item.get("queries"), &mut add),
        Some("web_search_call") => add(merchant_web_search_call_bytes(item)),
        Some("computer_call") => {
            if let Some(action) = item.get("action") { add_computer_action_text(action, &mut add); }
            add_computer_safety_text(item, &mut add);
        }
        Some("reasoning") => {
            if let Some(summary) = item.get("summary") { add_response_summary_text(summary, &mut add); }
            if let Some(secret) = item.get("encrypted_content").and_then(|part| part.as_str()) { add(secret.len()); }
            if let Some(content) = item.get("content") { add_reasoning_content_text(content, item.get("summary"), &mut add); }
        }
        Some("compaction") => {
            if let Some(secret) = item.get("encrypted_content").and_then(|part| part.as_str()) { add(secret.len()); }
        }
        _ => {}
    }
    bytes
}

fn add_unstreamed_response_item(item: &serde_json::Value, key: i64, streamed_at: &[(i64, usize)], seen: &mut Vec<(i64, usize)>, add: &mut dyn FnMut(usize)) {
    if item.get("type").and_then(|kind| kind.as_str()) == Some("web_search_call") { return; }
    let payload = response_output_item_bytes(item);
    let streamed = streamed_at.iter().find(|(idx, _)| *idx == key).map(|(_, count)| *count).unwrap_or(0);
    let covered = payload.saturating_sub(streamed);
    let billed = seen.iter().find(|(idx, _)| *idx == key).map(|(_, count)| *count).unwrap_or(0);
    if covered > billed {
        add(covered - billed);
        if let Some((_, slot)) = seen.iter_mut().find(|(idx, _)| *idx == key) { *slot = covered; }
        else { seen.push((key, covered)); }
    }
}

pub(crate) fn merchant_unpriced_completion_tokens(body: &str, streamed: bool) -> (i32, bool) {
    let mut total_bytes = 0usize;
    let mut overflow = false;
    let mut add = |bytes: usize| {
        match total_bytes.checked_add(bytes) {
            Some(next) => total_bytes = next,
            None => { overflow = true; total_bytes = total_bytes.wrapping_add(bytes); }
        }
    };
    let add_payload = |add: &mut dyn FnMut(usize), value: &serde_json::Value| {
        let bytes = value.as_str().map(|text| text.len()).unwrap_or_else(|| value.to_string().len());
        add(bytes);
    };
    if streamed {
        let mut seen_web_search = Vec::<(String, usize)>::new();
        let mut seen_signature = Vec::<(i64, usize)>::new();
        let mut seen_call_args = Vec::<(i64, usize, usize, usize)>::new();
        let mut seen_call_names = Vec::<i64>::new();
        let mut streamed_at = Vec::<(i64, usize)>::new();
        let mut seen_response_item = Vec::<(i64, usize)>::new();
        for line in body.lines() {
            let Some(data) = line.trim().strip_prefix("data:") else { continue };
            let data = data.trim();
            if data.is_empty() || data == "[DONE]" { continue; }
            let Ok(value) = serde_json::from_str::<serde_json::Value>(data) else { continue };
            if let Some(choices) = value.get("choices").and_then(|item| item.as_array()) {
                for choice in choices {
                    if let Some(reasoning) = choice.pointer("/delta/reasoning") {
                        if let Some(text) = reasoning.as_str() { add(text.len()); }
                        else if reasoning.is_array() || reasoning.is_object() {
                            let content = if reasoning.is_array() { reasoning.clone() } else { serde_json::json!([reasoning]) };
                            add_completion_message(&serde_json::json!({ "content": content }), &mut add);
                        }
                    }
                    if let Some(content) = choice.pointer("/delta/content").filter(|item| item.is_array()) {
                        add_completion_message(&serde_json::json!({ "content": content }), &mut add);
                    }
                    if let Some(content) = choice.pointer("/delta/reasoning_content").filter(|item| item.is_array()) {
                        add_completion_message(&serde_json::json!({ "content": content }), &mut add);
                    }
                    if let Some(calls) = choice.pointer("/delta/tool_calls").and_then(|item| item.as_array()).filter(|calls| !calls.is_empty()) {
                        for call in calls {
                            if let Some(name) = call.pointer("/function/name").and_then(|item| item.as_str()) { add(name.len()); }
                            if let Some(args) = call.pointer("/function/arguments") { add_payload(&mut add, args); }
                        }
                    } else if let Some(call) = choice.pointer("/delta/function_call") {
                        if let Some(name) = call.get("name").and_then(|item| item.as_str()) { add(name.len()); }
                        if let Some(args) = call.get("arguments") { add_payload(&mut add, args); }
                    }
                    if let Some(text) = choice.pointer("/delta/refusal").and_then(|item| item.as_str()) { add(text.len()); }
                    if let Some(text) = choice.pointer("/delta/audio/transcript").and_then(|item| item.as_str()) { add(text.len()); }
                }
            }
            if let Some(candidates) = value.get("candidates").and_then(|item| item.as_array()) {
                for candidate in candidates {
                    if let Some(parts) = candidate.pointer("/content/parts").and_then(|item| item.as_array()) {
                        for part in parts {
                            if let Some(call) = part.get("functionCall").or_else(|| part.get("function_call")) {
                                if let Some(name) = call.get("name").and_then(|item| item.as_str()) { add(name.len()); }
                                if let Some(args) = call.get("args") { add_payload(&mut add, args); }
                            }
                            add_gemini_executed_code(part, &mut add);
                        }
                    }
                }
            }
            if let Some(item) = value.get("item") { remember_web_search_call(item, &mut seen_web_search, &mut add); }
            if let Some(items) = value.get("output").and_then(|item| item.as_array()) {
                for item in items { remember_web_search_call(item, &mut seen_web_search, &mut add); }
            }
            if let Some(items) = value.pointer("/response/output").and_then(|item| item.as_array()) {
                for item in items { remember_web_search_call(item, &mut seen_web_search, &mut add); }
            }
            if value.get("type").and_then(|kind| kind.as_str()) == Some("content_block_start") {
                if let Some(block) = value.get("content_block") {
                    let bytes = merchant_anthropic_search_result_bytes(block);
                    if bytes > 0 { add(bytes); }
                    if block.get("type").and_then(|kind| kind.as_str()) == Some("thinking") {
                        let bytes = block.get("signature").and_then(|item| item.as_str()).map(|text| text.len()).unwrap_or(0);
                        remember_thinking_signature(value.get("index").and_then(|item| item.as_i64()), bytes, &mut seen_signature, &mut add);
                    }
                }
            }
            if let Some(step) = value.get("step") {
                let all = merchant_interaction_step_bytes(step, value.pointer("/delta/text").and_then(|item| item.as_str()));
                let args = step.get("type").and_then(|item| item.as_str()).is_some_and(interaction_model_call).then(|| interaction_call_arguments_len(step)).unwrap_or(0);
                let name = step.get("type").and_then(|item| item.as_str()).is_some_and(interaction_model_call).then(|| interaction_call_name_len(step)).unwrap_or(0);
                let index = value.get("index").and_then(|item| item.as_i64());
                let key = index.unwrap_or(-1);
                let name_bytes = if name > 0 && !seen_call_names.contains(&key) { seen_call_names.push(key); name } else { 0 };
                add(all.saturating_sub(args).saturating_sub(name).saturating_add(name_bytes));
                remember_interaction_call(index, Some(args), 0, &mut seen_call_args, &mut add);
            }
            if value.pointer("/delta/type").and_then(|item| item.as_str()) == Some("arguments_delta") {
                let partial = value.pointer("/delta/partial_arguments").and_then(|item| item.as_str());
                let arguments = value.pointer("/delta/arguments").and_then(|item| item.as_str());
                let chunk = match (partial, arguments) {
                    (Some(left), Some(right)) if left == right => left.len(),
                    (Some(left), Some(right)) => left.len().saturating_add(right.len()),
                    (Some(left), None) => left.len(),
                    (None, Some(right)) => right.len(),
                    _ => 0,
                };
                remember_interaction_call(value.get("index").and_then(|item| item.as_i64()), None, chunk, &mut seen_call_args, &mut add);
            }
            if value.get("type").and_then(|kind| kind.as_str()) == Some("content_block_delta") && value.pointer("/delta/type").and_then(|kind| kind.as_str()) == Some("signature_delta") {
                let bytes = value.pointer("/delta/signature").and_then(|item| item.as_str()).map(|text| text.len()).unwrap_or(0);
                remember_thinking_signature(value.get("index").and_then(|item| item.as_i64()), bytes, &mut seen_signature, &mut add);
            }
            if let Some(text) = value.get("delta").and_then(|item| item.as_str()) {
                let key = value.get("output_index").and_then(|item| item.as_i64()).unwrap_or(-1);
                if let Some((_, total)) = streamed_at.iter_mut().find(|(idx, _)| *idx == key) { *total = total.saturating_add(text.len()); }
                else { streamed_at.push((key, text.len())); }
            }
            let done_kind = value.get("type").and_then(|kind| kind.as_str());
            if matches!(done_kind, Some("response.output_text.done") | Some("response.refusal.done") | Some("response.reasoning_summary_text.done")) {
                let text = value.get("text").or_else(|| value.get("refusal")).and_then(|item| item.as_str());
                if let Some(text) = text {
                    let key = value.get("output_index").and_then(|index| index.as_i64()).unwrap_or(-1);
                    let item = if done_kind == Some("response.refusal.done") {
                        serde_json::json!({ "type": "message", "refusal": text })
                    } else if done_kind == Some("response.reasoning_summary_text.done") {
                        serde_json::json!({ "type": "reasoning", "summary": [{ "text": text }] })
                    } else {
                        serde_json::json!({ "type": "message", "content": text })
                    };
                    add_unstreamed_response_item(&item, key, &streamed_at, &mut seen_response_item, &mut add);
                }
            }
            if matches!(done_kind, Some("response.function_call_arguments.done") | Some("response.code_interpreter_call_code.done") | Some("response.custom_tool_call_input.done") | Some("response.mcp_call_arguments.done")) {
                let key = value.get("output_index").and_then(|index| index.as_i64()).unwrap_or(-1);
                let item = if done_kind == Some("response.function_call_arguments.done") {
                    value.get("arguments").filter(|item| !item.is_null()).map(|arguments| serde_json::json!({ "type": "function_call", "arguments": arguments }))
                } else if done_kind == Some("response.code_interpreter_call_code.done") {
                    value.get("code").and_then(|item| item.as_str()).map(|code| serde_json::json!({ "type": "code_interpreter_call", "code": code }))
                } else if done_kind == Some("response.mcp_call_arguments.done") {
                    value.get("arguments").filter(|item| !item.is_null()).map(|arguments| serde_json::json!({ "type": "mcp_call", "arguments": arguments }))
                } else {
                    value.get("input").filter(|item| !item.is_null()).map(|input| serde_json::json!({ "type": "custom_tool_call", "input": input }))
                };
                if let Some(item) = item {
                    add_unstreamed_response_item(&item, key, &streamed_at, &mut seen_response_item, &mut add);
                }
            }
            if done_kind == Some("response.reasoning_text.done") {
                if let Some(text) = value.get("text").and_then(|item| item.as_str()).filter(|text| !text.is_empty()) {
                    let key = value.get("output_index").and_then(|index| index.as_i64()).unwrap_or(-1);
                    let item = serde_json::json!({ "type": "reasoning", "content": [{ "type": "reasoning_text", "text": text }] });
                    add_unstreamed_response_item(&item, key, &streamed_at, &mut seen_response_item, &mut add);
                }
            }
            if done_kind == Some("response.content_part.done") {
                if let Some(part) = value.get("part") {
                    let key = value.get("output_index").and_then(|index| index.as_i64()).unwrap_or(-1);
                    let item = match part.get("type").and_then(|kind| kind.as_str()) {
                        Some("output_text") => part.get("text").and_then(|item| item.as_str()).filter(|text| !text.is_empty()).map(|text| serde_json::json!({ "type": "message", "content": text })),
                        Some("refusal") => part.get("refusal").and_then(|item| item.as_str()).filter(|text| !text.is_empty()).map(|text| serde_json::json!({ "type": "message", "refusal": text })),
                        Some("reasoning_text") => part.get("text").and_then(|item| item.as_str()).filter(|text| !text.is_empty()).map(|text| serde_json::json!({ "type": "reasoning", "content": [{ "type": "reasoning_text", "text": text }] })),
                        _ => None,
                    };
                    if let Some(item) = item {
                        add_unstreamed_response_item(&item, key, &streamed_at, &mut seen_response_item, &mut add);
                    }
                }
            }
            if done_kind == Some("response.reasoning_summary_part.done") {
                if let Some(text) = value.pointer("/part/text").and_then(|item| item.as_str()).filter(|text| !text.is_empty()) {
                    let key = value.get("output_index").and_then(|index| index.as_i64()).unwrap_or(-1);
                    let item = serde_json::json!({ "type": "reasoning", "summary": [{ "text": text }] });
                    add_unstreamed_response_item(&item, key, &streamed_at, &mut seen_response_item, &mut add);
                }
            }
            if done_kind == Some("response.output_item.added") {
                if let Some(item) = value.get("item") {
                    let key = value.get("output_index").and_then(|index| index.as_i64()).unwrap_or(-1);
                    let name = item.get("name").and_then(|part| part.as_str()).filter(|text| !text.is_empty());
                    let named = match item.get("type").and_then(|kind| kind.as_str()) {
                        Some("function_call") => name.map(|text| serde_json::json!({ "type": "function_call", "name": text })),
                        Some("custom_tool_call") => name.map(|text| serde_json::json!({ "type": "custom_tool_call", "name": text })),
                        Some("mcp_call") => name.map(|text| serde_json::json!({ "type": "mcp_call", "name": text })),
                        _ => None,
                    };
                    if let Some(named) = named {
                        add_unstreamed_response_item(&named, key, &streamed_at, &mut seen_response_item, &mut add);
                    }
                }
            }
            if done_kind == Some("response.output_item.done") {
                if let Some(item) = value.get("item") {
                    let key = value.get("output_index").and_then(|index| index.as_i64()).unwrap_or(-1);
                    add_unstreamed_response_item(item, key, &streamed_at, &mut seen_response_item, &mut add);
                }
            }
            if value.get("type").and_then(|kind| kind.as_str()) == Some("response.completed") {
                if let Some(items) = value.pointer("/response/output").and_then(|item| item.as_array()) {
                    for (index, item) in items.iter().enumerate() {
                        add_unstreamed_response_item(item, index as i64, &streamed_at, &mut seen_response_item, &mut add);
                    }
                }
            }
        }
    } else if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(choices) = value.get("choices").and_then(|item| item.as_array()) {
            for choice in choices {
                if let Some(message) = choice.get("message") { add_completion_message(message, &mut add); }
            }
        } else if value.get("content").is_some() {
            add_completion_message(&value, &mut add);
        } else if let Some(output) = value.get("output").and_then(|item| item.as_array()) {
            for item in output { add(response_output_item_bytes(item)); }
        }
        if let Some(candidates) = value.get("candidates").and_then(|item| item.as_array()) {
            for candidate in candidates {
                if let Some(parts) = candidate.pointer("/content/parts").and_then(|item| item.as_array()) {
                    for part in parts {
                        if let Some(text) = part.get("text").and_then(|item| item.as_str()) { add(text.len()); }
                        if let Some(call) = part.get("functionCall").or_else(|| part.get("function_call")) {
                            if let Some(name) = call.get("name").and_then(|item| item.as_str()) { add(name.len()); }
                            if let Some(args) = call.get("args") { add_payload(&mut add, args); }
                        }
                        add_gemini_executed_code(part, &mut add);
                    }
                }
            }
        }
        if let Some(steps) = value.get("steps").and_then(|item| item.as_array()) {
            for step in steps {
                let bytes = merchant_interaction_step_bytes(step, None);
                if bytes > 0 { add(bytes); }
            }
        }
    }
    if overflow || total_bytes > (i32::MAX as usize).saturating_mul(4) { return (0, true); }
    let tokens = total_bytes.saturating_add(3) / 4;
    (tokens as i32, false)
}

const MAX_STREAM_BUFFER_BYTES: usize = 4 * 1024 * 1024;
const STREAM_HEAD_KEEP_BYTES: usize = 1024 * 1024;
const MAX_LINE_BUFFER_BYTES: usize = 64 * 1024 * 1024;
const CLIENT_SEND_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);
const POST_FINISH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(8);

/// 检测单行是否已携带流结束信号（OpenAI `[DONE]`、Anthropic `message_stop`、
/// Responses `response.completed` 或含有效非空 `finishReason`/`finish_reason` 的终态帧）
#[inline]
fn is_sse_terminal_line(line: &str) -> bool {
    let trimmed = line.trim();
    let data = trimmed
        .strip_prefix("data:")
        .map(str::trim)
        .unwrap_or(trimmed);
    if data.len() < 6 {
        return false;
    }
    let has_finish = |key: &str| {
        data.find(key)
            .and_then(|i| data[i + key.len()..].trim_start().strip_prefix(':'))
            .and_then(|r| r.trim_start().strip_prefix('"'))
            .and_then(|s| s.split_once('"'))
            .is_some_and(|(val, _)| {
                !val.is_empty() && !val.eq_ignore_ascii_case("FINISH_REASON_UNSPECIFIED")
            })
    };
    data == "[DONE]"
        || has_finish("\"finishReason\"")
        || has_finish("\"finish_reason\"")
        || data.contains("\"message_stop\"")
        || data.contains("\"response.completed\"")
}

/// 检查原始响应缓冲末尾是否已落入 OpenAI 协议绝对终帧 `data: [DONE]`（O(1) 反向查末行）
#[inline]
fn ends_with_sse_done(raw: &str) -> bool {
    raw.trim_end()
        .lines()
        .next_back()
        .and_then(|l| l.trim().strip_prefix("data:"))
        .is_some_and(|d| d.trim() == "[DONE]")
}

#[cfg(feature = "commercial_plugins")]
fn rewrite_sse_error_chunk(bytes: &[u8]) -> Option<Bytes> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    for seg in text.split_inclusive('\n') {
        let (body, nl) = if let Some(b) = seg.strip_suffix("\r\n") {
            (b, "\r\n")
        } else if let Some(b) = seg.strip_suffix('\n') {
            (b, "\n")
        } else {
            (seg, "")
        };
        if let Some(after_data) = body.trim_start().strip_prefix("data:") {
            let data = after_data.trim();
            if data.contains("\"error\"") {
                if let Some(rw) =
                    crate::api::plugins::error_mapping::rewrite_relay_payload_only(data)
                {
                    out.push_str("data: ");
                    out.push_str(&crate::relay::proxy::sanitize_error_message(&rw.text));
                    out.push_str(nl);
                    changed = true;
                    continue;
                }
            }
        }
        out.push_str(seg);
    }
    changed.then(|| Bytes::from(out))
}

#[inline]
async fn send_sse_bytes(
    tx: &mpsc::Sender<Result<Bytes, axum::Error>>,
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))] mut bytes: Bytes,
) -> bool {
    #[cfg(feature = "commercial_plugins")]
    if crate::api::plugins::error_mapping::is_relay_replace_enabled()
        && bytes.windows(7).any(|w| w == b"\"error\"")
    {
        if let Some(rewritten) = rewrite_sse_error_chunk(&bytes) {
            bytes = rewritten;
        }
    }
    matches!(
        tokio::time::timeout(CLIENT_SEND_TIMEOUT, tx.send(Ok(bytes))).await,
        Ok(Ok(()))
    )
}

/// 限制单路流式响应内存累积上限（4MB），超出时按行边界保留首部（含 message_start 等起始帧）与最新尾部（含末尾 usage 帧），
/// 同时累加被裁剪中间段的估算 completion tokens，兼顾防 OOM 与计费零漏算。
fn append_stream_bounded(buf: &mut String, chunk: &str, overflow_tokens: &mut i32, estimate_overflow: &mut bool, buffer_trimmed: &mut bool) {
    if buf.len().saturating_add(chunk.len()) <= MAX_STREAM_BUFFER_BYTES {
        buf.push_str(chunk);
        return;
    }
    buf.push_str(chunk);
    if buf.len() > MAX_STREAM_BUFFER_BYTES {
        let mut head_end = STREAM_HEAD_KEEP_BYTES.min(buf.len());
        while head_end < buf.len() && !buf.is_char_boundary(head_end) {
            head_end += 1;
        }
        if let Some(nl) = buf[head_end..].find('\n') {
            head_end += nl + 1;
        }
        let target_drop = buf.len().saturating_sub(MAX_STREAM_BUFFER_BYTES / 2);
        let mut drop_end = (head_end + target_drop).min(buf.len());
        while drop_end < buf.len() && !buf.is_char_boundary(drop_end) {
            drop_end += 1;
        }
        if let Some(nl) = buf[drop_end..].find('\n') {
            drop_end += nl + 1;
        }
        if drop_end > head_end && drop_end <= buf.len() {
            let (estimated, estimated_overflow) = estimate_stream_completion_tokens(&buf[head_end..drop_end]);
            *estimate_overflow |= estimated_overflow || (estimated > 0 && *overflow_tokens > i32::MAX - estimated);
            *overflow_tokens = overflow_tokens.saturating_add(estimated);
            *buffer_trimmed = true;
            buf.replace_range(head_end..drop_end, "\n");
        }
    }
}

struct SseTransformCtx<'a> {
    target_type: &'a str,
    model: &'a str,
    stream_id: &'a str,
    created: i64,
    out_batch: &'a mut String,
}

#[derive(Default)]
struct MerchantStreamObservation {
    usage: crate::relay::usage_extractor::MerchantUsageGuard,
    upstream_error: Option<(u16, String)>,
}

struct SseCacheCtx<'a> {
    policy: &'a super::cache_control::CachePolicyCtx,
    real_acc: &'a mut crate::relay::usage_extractor::UsageTokens,
    /// 原生透传流（transform=None）按行改写后的字节缓冲
    passthrough_out: Option<&'a mut Vec<u8>>,
}

/// 单行字节解码、内嵌大 Base64 保前缀脱敏入缓冲，以及可选的缓存改写与 SSE 协议转换；返回该行是否已携带流结束信号。
#[inline]
fn process_sse_line_bytes(
    raw_line: &[u8],
    raw_response_text: &mut String,
    overflow_tokens: &mut i32,
    estimate_overflow: &mut bool,
    buffer_trimmed: &mut bool,
    merchant_guard: &mut Option<MerchantStreamObservation>,
    transform: &mut Option<SseTransformCtx<'_>>,
    cache: &mut Option<SseCacheCtx<'_>>,
) -> bool {
    let line_cow = String::from_utf8_lossy(raw_line);
    let mut first_upstream_error = false;
    if let Some(guard) = merchant_guard.as_mut() {
        // Save the first error before the response buffer can trim this frame.
        if guard.upstream_error.is_none() {
            guard.upstream_error = merchant_stream_frame_error(&line_cow);
            first_upstream_error = guard.upstream_error.is_some();
        }
        if !first_upstream_error && !crate::relay::usage_extractor::observe_merchant_usage(&mut guard.usage, &line_cow) { return false; }
    }
    let rewritten = cache
        .as_mut()
        .and_then(|c| c.policy.rewrite_sse_line(&line_cow, c.real_acc));
    let effective_line: &str = rewritten.as_deref().unwrap_or(&line_cow);
    if effective_line.len() > 512 && effective_line.contains('"') {
        let sanitized = crate::relay::proxy::sanitize_base64_keep_prefix(effective_line);
        append_stream_bounded(raw_response_text, &sanitized, overflow_tokens, estimate_overflow, buffer_trimmed);
    } else {
        append_stream_bounded(raw_response_text, effective_line, overflow_tokens, estimate_overflow, buffer_trimmed);
    }
    if let Some(ctx) = transform {
        let trimmed = effective_line.trim();
        if !trimmed.is_empty() {
            let transformed = crate::relay::forward::transform_sse_line_with_meta(
                ctx.target_type,
                trimmed,
                ctx.model,
                ctx.stream_id,
                ctx.created,
            ).or_else(|| {
                // Vendor adapters can discard error frames when converting content deltas.
                if !first_upstream_error { return None; }
                let payload = trimmed.strip_prefix("data:").unwrap_or(trimmed);
                let error = serde_json::from_str(payload).ok()?;
                crate::relay::response_formatter::format_as_openai_error(&error).map(Into::into)
            });
            if let Some(transformed) = transformed {
                ctx.out_batch.push_str("data: ");
                ctx.out_batch.push_str(&transformed);
                ctx.out_batch.push_str("\n\n");
            }
        }
    } else if let Some(out) = cache.as_mut().and_then(|c| c.passthrough_out.as_deref_mut()) {
        if let Some(ref rw) = rewritten {
            out.extend_from_slice(rw.as_bytes());
        } else {
            out.extend_from_slice(raw_line);
        }
    }
    is_sse_terminal_line(effective_line)
}

/// 按字节边界 `\n` 提取完整行（杜绝多字节 UTF-8 字符跨 TCP 包截断产生 `U+FFFD` 乱码）
fn consume_complete_lines(
    line_buf: &mut Vec<u8>,
    chunk: &[u8],
    raw_response_text: &mut String,
    overflow_tokens: &mut i32,
    estimate_overflow: &mut bool,
    buffer_trimmed: &mut bool,
    merchant_guard: &mut Option<MerchantStreamObservation>,
    mut transform: Option<SseTransformCtx<'_>>,
    mut cache: Option<SseCacheCtx<'_>>,
) -> bool {
    let mut feed = |raw: &[u8], merchant_guard: &mut Option<MerchantStreamObservation>| {
        process_sse_line_bytes(
            raw,
            raw_response_text,
            overflow_tokens,
            estimate_overflow,
            buffer_trimmed,
            merchant_guard,
            &mut transform,
            &mut cache,
        )
    };
    if line_buf.is_empty() && chunk.ends_with(b"\n") {
        return chunk
            .split_inclusive(|&b| b == b'\n')
            .fold(false, |fin, l| fin | feed(l, merchant_guard));
    }
    line_buf.extend_from_slice(chunk);
    if let Some(last_nl) = line_buf.iter().rposition(|&b| b == b'\n') {
        let fin = line_buf[..=last_nl]
            .split_inclusive(|&b| b == b'\n')
            .fold(false, |acc, l| acc | feed(l, merchant_guard));
        line_buf.drain(..=last_nl);
        fin
    } else if line_buf.len() >= MAX_LINE_BUFFER_BYTES {
        if let Some(guard) = merchant_guard.as_mut() { guard.usage.invalidate(); }
        let fin = feed(line_buf, merchant_guard);
        line_buf.clear();
        fin
    } else {
        false
    }
}

/// 流结束时冲刷未以 `\n` 结尾的尾部残余字节，确保末帧 `usage` 绝不遗漏
fn flush_trailing_line(
    line_buf: &mut Vec<u8>,
    raw_response_text: &mut String,
    overflow_tokens: &mut i32,
    estimate_overflow: &mut bool,
    buffer_trimmed: &mut bool,
    merchant_guard: &mut Option<MerchantStreamObservation>,
    mut transform: Option<SseTransformCtx<'_>>,
    mut cache: Option<SseCacheCtx<'_>>,
) {
    if !line_buf.is_empty() {
        process_sse_line_bytes(line_buf, raw_response_text, overflow_tokens, estimate_overflow, buffer_trimmed, merchant_guard, &mut transform, &mut cache);
        line_buf.clear();
    }
}

/// Anthropic / Gemini → OpenAI 转换流：按全流合并的真实上游用量（Anthropic message_start + message_delta、
/// Gemini 累计 usageMetadata）在 `[DONE]` 前统一补发 1 条 usage 帧；与结算同源，上游无用量则不发
fn converted_usage_chunk(
    target_type: &str,
    model: &str,
    stream_id: &str,
    created: i64,
    response_text: &str,
) -> Option<String> {
    if !matches!(target_type, "anthropic" | "gemini" | "gemini_image") {
        return None;
    }
    let u = crate::relay::usage_extractor::parse_usage(response_text);
    if u.context_input_tokens() <= 0 && u.completion <= 0 {
        return None;
    }
    let is_anthropic = target_type == "anthropic";
    let mut chunk = serde_json::json!({
        "id": stream_id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [],
        "usage": u.to_openai_usage(is_anthropic, response_text)
    });
    if !is_anthropic {
        if let Some(st) = u.service_tier.as_deref() {
            chunk["service_tier"] = serde_json::json!(st);
        }
    }
    Some(format!("data: {}\n\n", chunk))
}

struct PumpedStream {
    response_text: String,
    overflow_tokens: i32,
    completion_estimate_overflow: bool,
    stream_fail: Option<(u16, String)>,
    upstream_error: Option<(u16, String)>,
    merchant_review_reason: Option<&'static str>,
    merchant_image_refs: Option<i32>,
    merchant_output_images: Option<i32>,
    buffer_trimmed: bool,
    merchant_observed_usage: Option<(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64)>,
    client_disconnected: bool,
    real_usage: Option<crate::relay::usage_extractor::UsageTokens>,
}

/// 统一 SSE 流泵：负责空闲超时监控、客户端断连感知、按行 UTF-8 解码与内嵌 Base64 脱敏、
/// 可选缓存改写与协议转换、断连尾部排空、末帧无换行冲刷及立即释放 `tx` 发送 EOF。
async fn pump_sse_stream(
    response: ReqwestResponse,
    tx: mpsc::Sender<Result<Bytes, axum::Error>>,
    idle_timeout: std::time::Duration,
    (drain_timeout, drain_max_bytes): (std::time::Duration, usize),
    transform_meta: Option<(&str, &str)>,
    merchant: bool,
    cache_ctx: Option<&super::cache_control::CachePolicyCtx>,
) -> PumpedStream {
    let mut upstream_stream = response.bytes_stream();
    let mut line_buf: Vec<u8> = Vec::with_capacity(1024);
    let mut response_text = String::with_capacity(4096);
    let mut overflow_tokens: i32 = 0;
    let mut completion_estimate_overflow = false;
    let mut buffer_trimmed = false;
    let mut merchant_guard = merchant.then(MerchantStreamObservation::default);
    let mut stream_fail: Option<(u16, String)> = None;
    let mut client_disconnected = false;
    let mut stream_finished = false;
    let mut real_acc = crate::relay::usage_extractor::UsageTokens::default();
    let stream_id = transform_meta
        .map(|_| uuid::Uuid::new_v4().to_string())
        .unwrap_or_default();
    let stream_created = if transform_meta.is_some() {
        chrono::Utc::now().timestamp()
    } else {
        0
    };

    loop {
        let step_timeout = if stream_finished {
            POST_FINISH_TIMEOUT.min(idle_timeout)
        } else {
            idle_timeout
        };
        tokio::select! {
            biased;
            () = tx.closed() => {
                client_disconnected = true;
                break;
            }
            step = tokio::time::timeout(step_timeout, upstream_stream.next()) => {
                match step {
                    Ok(Some(Ok(bytes))) => {
                        if let Some((target_type, model)) = transform_meta {
                            let mut out_batch = String::with_capacity(bytes.len());
                            stream_finished |= consume_complete_lines(
                                &mut line_buf,
                                &bytes,
                                &mut response_text,
                                &mut overflow_tokens,
                                &mut completion_estimate_overflow,
                                &mut buffer_trimmed,
                                &mut merchant_guard,
                                Some(SseTransformCtx {
                                    target_type,
                                    model,
                                    stream_id: &stream_id,
                                    created: stream_created,
                                    out_batch: &mut out_batch,
                                }),
                                cache_ctx.map(|policy| SseCacheCtx {
                                    policy,
                                    real_acc: &mut real_acc,
                                    passthrough_out: None,
                                }),
                            );
                            if !out_batch.is_empty()
                                && !send_sse_bytes(&tx, Bytes::from(out_batch)).await
                            {
                                client_disconnected = true;
                                break;
                            }
                            if stream_finished && ends_with_sse_done(&response_text) {
                                break;
                            }
                        } else if let Some(policy) = cache_ctx {
                            let mut out_bytes = Vec::with_capacity(bytes.len());
                            stream_finished |= consume_complete_lines(
                                &mut line_buf,
                                &bytes,
                                &mut response_text,
                                &mut overflow_tokens,
                                &mut completion_estimate_overflow,
                                &mut buffer_trimmed,
                                &mut merchant_guard,
                                None,
                                Some(SseCacheCtx {
                                    policy,
                                    real_acc: &mut real_acc,
                                    passthrough_out: Some(&mut out_bytes),
                                }),
                            );
                            if !out_bytes.is_empty()
                                && !send_sse_bytes(&tx, Bytes::from(out_bytes)).await
                            {
                                client_disconnected = true;
                                break;
                            }
                        } else {
                            stream_finished |= consume_complete_lines(
                                &mut line_buf,
                                &bytes,
                                &mut response_text,
                                &mut overflow_tokens,
                                &mut completion_estimate_overflow,
                                &mut buffer_trimmed,
                                &mut merchant_guard,
                                None,
                                None,
                            );
                            if !send_sse_bytes(&tx, bytes).await {
                                client_disconnected = true;
                                break;
                            }
                        }
                    }
                    Ok(Some(Err(e))) => {
                        stream_fail = Some((502, format!("上游流式传输中断: {}", e)));
                        break;
                    }
                    Ok(None) => break,
                    Err(_) => {
                        stream_fail = Some((504, "上游流式响应空闲超时中断".to_string()));
                        break;
                    }
                }
            }
        }
    }
    // 已收到终态帧后的断流/超时（如上游反代漏发 chunk 终止符）不算失败
    if stream_finished {
        stream_fail = None;
    }

    if client_disconnected && (!stream_finished || merchant) {
        let mut drained = 0usize;
        let drained_to_end = tokio::time::timeout(drain_timeout, async {
            loop {
                let bytes = match upstream_stream.next().await {
                    Some(Ok(bytes)) => bytes,
                    Some(Err(_)) => return false,
                    None => return true,
                };
                drained += bytes.len();
                stream_finished |= consume_complete_lines(
                    &mut line_buf,
                    &bytes,
                    &mut response_text,
                    &mut overflow_tokens,
                    &mut completion_estimate_overflow,
                    &mut buffer_trimmed,
                    &mut merchant_guard,
                    None,
                    cache_ctx.map(|policy| SseCacheCtx {
                        policy,
                        real_acc: &mut real_acc,
                        passthrough_out: None,
                    }),
                );
                if stream_finished && !merchant { return true; }
                if drained >= drain_max_bytes {
                    return false;
                }
            }
        })
        .await;
        if merchant && !stream_finished && !matches!(drained_to_end, Ok(true)) {
            stream_fail = Some((502, "客户端连接关闭后未读完上游流".into()));
        }
    }

    let mut trailing_out = String::new();
    let mut trailing_passthrough = Vec::new();
    let send_passthrough_tail = transform_meta.is_none() && !client_disconnected;
    flush_trailing_line(
        &mut line_buf,
        &mut response_text,
        &mut overflow_tokens,
        &mut completion_estimate_overflow,
        &mut buffer_trimmed,
        &mut merchant_guard,
        if !client_disconnected && stream_fail.is_none() {
            transform_meta.map(|(target_type, model)| SseTransformCtx {
                target_type,
                model,
                stream_id: &stream_id,
                created: stream_created,
                out_batch: &mut trailing_out,
            })
        } else {
            None
        },
        cache_ctx.map(|policy| SseCacheCtx {
            policy,
            real_acc: &mut real_acc,
            passthrough_out: send_passthrough_tail.then_some(&mut trailing_passthrough),
        }),
    );
    if send_passthrough_tail && !trailing_passthrough.is_empty() {
        let _ = send_sse_bytes(&tx, Bytes::from(trailing_passthrough)).await;
    }
    if !client_disconnected && !trailing_out.is_empty() {
        let _ = send_sse_bytes(&tx, Bytes::from(trailing_out)).await;
    }
    if transform_meta.is_some() && !client_disconnected && stream_fail.is_none() {
        if let Some(chunk) = transform_meta.and_then(|(target_type, model)| {
            converted_usage_chunk(target_type, model, &stream_id, stream_created, &response_text)
        }) {
            let _ = send_sse_bytes(&tx, Bytes::from(chunk)).await;
        }
        let _ = send_sse_bytes(&tx, Bytes::from_static(b"data: [DONE]\n\n")).await;
    }
    // 立即释放发送端，使客户端零延迟收到流结束 EOF，不阻塞在后续计费与落库上
    drop(tx);

    let upstream_error = merchant_guard.as_mut().and_then(|guard| guard.upstream_error.take())
        .or_else(|| detect_stream_error(&response_text));
    PumpedStream {
        response_text,
        overflow_tokens,
        completion_estimate_overflow,
        stream_fail,
        upstream_error,
        merchant_review_reason: merchant_guard.as_ref().filter(|guard| !guard.usage.is_valid())
            .map(|_| "上游流式用量未通过校验"),
        merchant_image_refs: merchant_guard.as_ref().and_then(|guard| guard.usage.image_refs()),
        merchant_output_images: merchant_guard.as_ref().and_then(|guard| guard.usage.output_images()),
        buffer_trimmed,
        merchant_observed_usage: merchant_guard.as_ref().map(|guard| guard.usage.observed_priced_usage()),
        client_disconnected,
        real_usage: cache_ctx.map(|_| real_acc),
    }
}

/// 构建流式响应：原生透传且上游为 `application/json`（如 Gemini JSON 数组流）时保留 JSON 头，否则返回 SSE 头。
fn build_stream_response(
    upstream_hdrs: &axum::http::HeaderMap,
    rx: mpsc::Receiver<Result<Bytes, axum::Error>>,
    passthrough: bool,
) -> axum::response::Response {
    let body = axum::body::Body::from_stream(tokio_stream::wrappers::ReceiverStream::new(rx));
    if passthrough
        && upstream_headers::header_str(upstream_hdrs, "content-type")
            .is_some_and(|s| s.contains("application/json"))
    {
        upstream_headers::json_with_upstream_headers(upstream_hdrs, body)
    } else {
        upstream_headers::sse_with_upstream_headers(upstream_hdrs, body)
    }
}

/// Chat / Responses 流式
pub async fn handle_chat_stream(
    state: Arc<AppState>,
    token: ApiToken,
    channel: Channel,
    model: String,
    response: ReqwestResponse,
    ctx: crate::relay::proxy::UserContext,
    prompt_tokens: i32,
    prompt_estimate_overflow: bool,
    mut features: crate::relay::usage_extractor::ExtractedFeatures,
    request_content_str: String,
    start_time: std::time::Instant,
    target_type: String,
    upstream_path: String,
    upstream_req_content: Option<String>,
    pre_deducted: f64,
    pre_deduct_gift: f64,
    entry_endpoint: String,
    smart_router_ep: Option<String>,
    pending_log_id: Option<i64>,
    db_model: Option<Model>,
    mut db_rule: Option<BillingRule>,
    cache_ctx: Option<super::cache_control::CachePolicyCtx>,
) -> impl IntoResponse {
    let upstream_hdrs = response.headers().clone();
    let up_req_id = upstream_headers::extract_upstream_request_id(&upstream_hdrs);
    let idle_timeout = crate::relay::relay_settings::get_cached_relay_settings(&state.db)
        .await
        .stream_idle
        .chat();
    let (tx, rx) = mpsc::channel::<Result<Bytes, axum::Error>>(100);
    let drain_guard = state.relay_drain.enter();
    let passthrough = sse_body_passthrough(&entry_endpoint);

    tokio::spawn(async move {
        let _drain_guard = drain_guard;
        let (pumped, ()) = tokio::join!(
            pump_sse_stream(
                response,
                tx,
                idle_timeout,
                (std::time::Duration::from_millis(1500), 256 * 1024),
                (!passthrough).then_some((target_type.as_str(), model.as_str())),
                ctx.merchant_id != 0,
                cache_ctx.as_ref(),
            ),
            super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, up_req_id.as_deref()),
        );
        let PumpedStream {
            response_text: raw_response_text,
            overflow_tokens,
            mut completion_estimate_overflow,
            mut stream_fail,
            upstream_error,
            merchant_review_reason,
            merchant_image_refs,
            merchant_output_images,
            buffer_trimmed,
            merchant_observed_usage,
            client_disconnected,
            real_usage: pumped_real_usage,
        } = pumped;

        let mut usage = crate::relay::usage_extractor::UsageTokens {
            prompt: prompt_tokens,
            completion: 0,
            ..Default::default()
        };
        let mut billed_request_estimate = raw_response_text.is_empty();
        let mut merchant_discarded_priced_usage = false;
        let mut merchant_estimated_completion = false;
        let mut official_prompt_missing = true;
        let (mut got_prompt, mut got_completion) = (false, false);
        if !raw_response_text.is_empty() {
            if features.image_count.is_none() {
                if let Some(img_cnt) =
                    crate::relay::usage_extractor::count_response_images(&raw_response_text)
                        .filter(|&c| c > 0)
                {
                    features.image_count = Some(img_cnt);
                }
            }
            let actual = crate::relay::usage_extractor::parse_usage(&raw_response_text);
            let mut prompt_tokens = prompt_tokens;
            if ctx.merchant_id != 0 && actual.context_input_tokens() == 0 {
                let sent = upstream_req_content.as_deref().and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()).or_else(|| serde_json::from_str::<serde_json::Value>(&request_content_str).ok());
                let base = serde_json::from_str::<serde_json::Value>(&request_content_str).ok();
                if let (Some(sent), Some(base)) = (sent, base) {
                    let interactions = crate::relay::forward::is_google_interactions_path(&upstream_path);
                    match crate::relay::chat::merchant_sent_text_increase(&base, &sent, interactions) {
                        None => { completion_estimate_overflow = true; }
                        Some(extra) if extra > 0 && prompt_tokens > i32::MAX - extra => { completion_estimate_overflow = true; }
                        Some(extra) => { prompt_tokens += extra; }
                    }
                }
            }
            (got_prompt, got_completion) =
                (actual.context_input_tokens() > 0, actual.completion > 0);
            if actual.context_input_tokens() > 0 || actual.completion > 0 {
                usage = actual;
                official_prompt_missing = !got_prompt;
                if usage.context_input_tokens() == 0 && prompt_tokens > 0 {
                    usage.prompt = prompt_tokens;
                    billed_request_estimate = true;
                    merchant_discarded_priced_usage |= ctx.merchant_id != 0 && (crate::relay::usage_extractor::merchant_total_exceeds_parts(&usage) || usage.cached > 0 || usage.cache_write > 0 || usage.cache_write_30m > 0 || usage.cache_write_12h > 0 || usage.cache_creation > 0 || usage.cache_creation_1h > 0 || usage.image_tokens > 0 || usage.audio_tokens > 0 || usage.audio_cached_tokens > 0);
                }
            } else {
                billed_request_estimate = true;
                merchant_discarded_priced_usage = ctx.merchant_id != 0 && crate::relay::usage_extractor::has_priced_usage_beside_prompt(&actual);
                usage.service_tier = actual.service_tier;
                usage.web_search = actual.web_search;
            }
            if usage.completion == 0 {
                merchant_estimated_completion = ctx.merchant_id != 0;
                let (estimated, estimated_overflow) = estimate_stream_completion_tokens(&raw_response_text);
                completion_estimate_overflow |= estimated_overflow || (estimated > 0 && overflow_tokens > i32::MAX - estimated);
                usage.completion = overflow_tokens.saturating_add(estimated);
                if ctx.merchant_id != 0 {
                    let (tool_tokens, tool_overflow) = merchant_unpriced_completion_tokens(&raw_response_text, true);
                    completion_estimate_overflow |= tool_overflow || (tool_tokens > 0 && usage.completion > i32::MAX - tool_tokens);
                    usage.completion = usage.completion.saturating_add(tool_tokens);
                }
                merchant_discarded_priced_usage |= ctx.merchant_id != 0 && usage.output_image_tokens > 0;
            }
        }
        if ctx.merchant_id != 0 && official_prompt_missing {
            match upstream_req_content.as_deref().and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()).or_else(|| serde_json::from_str::<serde_json::Value>(&request_content_str).ok()) {
                Some(request) => {
                    if merchant_forwarded_context_reference(&request, target_type.as_str(), crate::relay::forward::is_google_interactions_path(&upstream_path), &upstream_path) {
                        merchant_discarded_priced_usage = true;
                    }
                }
                None => { merchant_discarded_priced_usage = true; }
            }
        }

        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 {
            if let Some(count) = merchant_image_refs.filter(|count| *count > 0) {
                features.image_ref_count = Some(features.image_ref_count.map_or(count, |current| current.max(count)));
                features.has_image_ref = true;
            }
            if let Some(count) = merchant_output_images.filter(|count| *count > features.image_count.unwrap_or(0)) {
                features.image_count = Some(count);
            }
        }
        #[cfg(not(feature = "commercial_plugins"))]
        let _ = (merchant_image_refs, merchant_output_images);
        // 缓存命中控制：客户端与落库文本均已逐行改写，`usage` 即对外口径（无法逐行解析的格式自然按上游原样计费）；
        // 仅当真实读缓确被压低时挂载真实用量（输出侧不受策略影响，同步 completion/reasoning/output_image 与 OpenAI 语义 total，防供站成本误判）
        if let Some(r) = pumped_real_usage.filter(|r| r.cached > usage.cached) {
            features.real_cached = Some(r.cached);
            features.real_usage = Some(crate::relay::usage_extractor::UsageTokens {
                completion: usage.completion,
                total: if r.has_total_tokens {
                    r.prompt.saturating_add(usage.completion)
                } else {
                    r.total
                },
                reasoning_tokens: usage.reasoning_tokens,
                output_image_tokens: usage.output_image_tokens,
                web_search: usage.web_search,
                service_tier: usage.service_tier.clone(),
                ..r
            });
        }

        let has_output = usage.completion > 0 || features.image_count.unwrap_or(0) > 0;
        let transport_ok = stream_fail.is_none();
        let fatal_err = take_stream_failure(upstream_error, &mut stream_fail, has_output);
        if let Some(reason) = merchant_review_reason.filter(|_| fatal_err.is_none()) {
            let reason = format!("{}：{}", super::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON, reason);
            super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, &reason).await;
            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
            return;
        }
        if transport_ok && (ctx.merchant_id == 0 || fatal_err.is_none()) {
            crate::relay::ha::confirm_selected_node_success(&state, &channel);
        }
        if ctx.merchant_id != 0 {
            crate::relay::usage_extractor::apply_merchant_usage_roots(&mut usage, &raw_response_text);
            if merchant_estimated_completion {
                let (image, audio) = merchant_unpriced_response_media(&raw_response_text);
                if (image && usage.output_image_tokens == 0) || audio {
                    merchant_discarded_priced_usage = true;
                }
            }
            if official_prompt_missing || billed_request_estimate {
                match upstream_req_content.as_deref().and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()).or_else(|| serde_json::from_str::<serde_json::Value>(&request_content_str).ok()) {
                    Some(value) => {
                        let (visual, audio) = request_unpriced_input_media(&value);
                        if (audio && usage.audio_tokens == 0) || (visual && usage.image_tokens == 0) {
                            merchant_discarded_priced_usage = true;
                        }
                    }
                    None => { merchant_discarded_priced_usage = true; }
                }
            }
        }
        if usage.context_input_tokens() == 0 && usage.completion == 0 {
            let token_rule = db_rule.as_ref().is_none_or(|rule| rule.billing_type == "tokens");
            if ctx.merchant_id != 0 && token_rule && !raw_response_text.is_empty() && features.image_count.unwrap_or(0) == 0 {
                merchant_discarded_priced_usage = true;
            } else {
                usage.completion = 1;
            }
        }
        if ctx.merchant_id != 0 && fatal_err.is_none() && (merchant_discarded_priced_usage || completion_estimate_overflow || (buffer_trimmed && crate::relay::usage_extractor::parsed_below_observed(features.real_usage.as_ref().unwrap_or(&usage), merchant_observed_usage)) || (billed_request_estimate && prompt_estimate_overflow) || i64::from(usage.prompt) + i64::from(usage.completion) > i64::from(i32::MAX)) {
            tracing::warn!("[StreamSettlement] 商户流用量不能按剩余正文安全计价，保留预扣待核对 log_id={:?}", pending_log_id);
            super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
            return;
        }
        let used_estimate =
            (!got_prompt && usage.prompt > 0) || (!got_completion && usage.completion > 0);
        let detail_note = used_estimate.then_some(if client_disconnected {
            "客户端提前断开(估算兜底)"
        } else {
            "上游未返回用量(估算兜底)"
        });

        crate::relay::usage_extractor::enrich_features_from_usage(&mut features, &usage);
        settle_after_stream(
            &state,
            &token,
            &channel,
            &model,
            db_model.as_ref(),
            &mut db_rule,
            &ctx,
            usage,
            features,
            smart_router_ep.as_deref(),
            start_time,
            &entry_endpoint,
            &upstream_path,
            pre_deducted,
            pre_deduct_gift,
            request_content_str,
            raw_response_text,
            upstream_req_content,
            "聊天",
            pending_log_id,
            stream_fail,
            detail_note,
            up_req_id,
            fatal_err,
        )
        .await;
    });

    build_stream_response(&upstream_hdrs, rx, passthrough)
}

/// 图片流是否有实质产出：仅以响应侧真实出图张数或 usage 判定（禁止用请求 `n` 推断，否则超时零产出也会被按张数扣费）
#[inline]
fn image_stream_has_output(
    resp_image_count: Option<i32>,
    usage: &crate::relay::usage_extractor::UsageTokens,
) -> bool {
    resp_image_count.unwrap_or(0) > 0 || usage.total > 0 || usage.completion > 0
}

fn merchant_image_stream_has_count(response_text: &str) -> bool {
    crate::relay::usage_extractor::count_response_images(response_text).is_some_and(|count| count > 0)
}

/// 图片流式
pub async fn handle_image_stream(
    state: Arc<AppState>,
    token: ApiToken,
    channel: Channel,
    model: String,
    response: ReqwestResponse,
    ctx: crate::relay::proxy::UserContext,
    mut features: crate::relay::usage_extractor::ExtractedFeatures,
    request_content_str: String,
    start_time: std::time::Instant,
    upstream_path: String,
    upstream_req_content: Option<String>,
    pre_deducted: f64,
    pre_deduct_gift: f64,
    entry_endpoint: String,
    smart_router_ep: Option<String>,
    pending_log_id: Option<i64>,
    db_model: Option<Model>,
    mut db_rule: Option<BillingRule>,
) -> impl IntoResponse {
    let upstream_hdrs = response.headers().clone();
    let up_req_id = upstream_headers::extract_upstream_request_id(&upstream_hdrs);
    let idle_timeout = crate::relay::relay_settings::get_cached_relay_settings(&state.db)
        .await
        .stream_idle
        .image();
    let (tx, rx) = mpsc::channel::<Result<Bytes, axum::Error>>(100);
    let drain_guard = state.relay_drain.enter();

    tokio::spawn(async move {
        let _drain_guard = drain_guard;
        let (pumped, ()) = tokio::join!(
            pump_sse_stream(
                response,
                tx,
                idle_timeout,
                (idle_timeout.min(std::time::Duration::from_secs(180)), usize::MAX),
                None,
                ctx.merchant_id != 0,
                None,
            ),
            super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, up_req_id.as_deref()),
        );
        let PumpedStream {
            response_text: full_response_text,
            overflow_tokens: _,
            completion_estimate_overflow,
            mut stream_fail,
            upstream_error,
            merchant_review_reason,
            merchant_image_refs,
            merchant_output_images,
            buffer_trimmed,
            merchant_observed_usage,
            client_disconnected: _,
            real_usage: _,
        } = pumped;

        let req_image_count = features.image_count.take();
        let mut usage = crate::relay::usage_extractor::enrich_features_from_response(
            &mut features,
            &full_response_text,
        );
        #[cfg(not(feature = "commercial_plugins"))]
        let _ = (merchant_image_refs, merchant_output_images);
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 {
            let buffered = crate::relay::usage_extractor::merchant_stream_image_reference_count(&full_response_text);
            if let Some(count) = match (buffered, merchant_image_refs) {
                (Some(buffered), Some(observed)) => Some(buffered.max(observed)),
                (buffered, observed) => buffered.or(observed),
            } {
                features.image_ref_count = Some(count);
                features.has_image_ref |= count > 0;
            }
            if let Some(count) = merchant_output_images {
                features.image_count = Some(count);
            } else {
                let extra = crate::relay::usage_extractor::merchant_response_file_image_extra(&full_response_text);
                if extra > 0 {
                    let total = crate::relay::usage_extractor::count_response_images(&full_response_text).unwrap_or(0).saturating_add(extra);
                    if total > features.image_count.unwrap_or(0) {
                        features.image_count = Some(total);
                    }
                }
            }
        }
        if ctx.merchant_id != 0 {
            crate::relay::usage_extractor::apply_merchant_usage_roots(&mut usage, &full_response_text);
        }
        let transport_ok = stream_fail.is_none();
        let has_output = image_stream_has_output(features.image_count, &usage);
        let fatal_err = take_stream_failure(upstream_error, &mut stream_fail, has_output);
        if let Some(reason) = merchant_review_reason.filter(|_| fatal_err.is_none()) {
            let reason = format!("{}：{}", super::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON, reason);
            super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, &reason).await;
            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
            return;
        }
        if ctx.merchant_id != 0 && fatal_err.is_none() && usage.prompt == 0 && usage.completion > 0 && db_rule.as_ref().is_some_and(|rule| rule.billing_type == "tokens") {
            let request = upstream_req_content.as_deref().and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()).or_else(|| serde_json::from_str::<serde_json::Value>(&request_content_str).ok());
            let Some(request) = request else {
                tracing::warn!("[StreamSettlement] 商户图片流请求无法解析，保留预扣待核对 log_id={:?}", pending_log_id);
                super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                return;
            };
            let interactions = crate::relay::forward::is_google_interactions_path(&upstream_path);
            let target = if interactions || request.get("contents").is_some() { "gemini_image" } else { "" };
            if merchant_forwarded_context_reference(&request, target, interactions, &upstream_path)
                || {
                    let (visual, audio) = request_unpriced_input_media(&request);
                    let image_ref = ["image", "image_url", "image_urls", "images"].iter().any(|key| crate::relay::image::merchant_image_ref_present(request.get(*key)));
                    (audio && usage.audio_tokens == 0) || ((visual || image_ref) && usage.image_tokens == 0)
                }
            {
                tracing::warn!("[StreamSettlement] 商户图片流输入不能按可见提示词结算，保留预扣待核对 log_id={:?}", pending_log_id);
                super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                return;
            }
            let (prompt_tokens, prompt_overflow) = crate::relay::chat::merchant_image_prompt_estimate(&request, target, interactions);
            if crate::relay::usage_extractor::merchant_estimated_prompt_overlaps_input(&usage, prompt_tokens) {
                tracing::warn!("[StreamSettlement] 商户图片流输入文本与媒体或缓存用量归属不明，保留预扣待核对 log_id={:?}", pending_log_id);
                super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                return;
            }
            if prompt_overflow || (prompt_tokens > 0 && usage.completion > i32::MAX - prompt_tokens) {
                tracing::warn!("[StreamSettlement] 商户图片流输入保底超出可计价范围，保留预扣待核对 log_id={:?}", pending_log_id);
                super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                return;
            }
            if prompt_tokens > 0 {
                usage.prompt = prompt_tokens;
                usage.total = usage.prompt + usage.completion;
            }
        }
        let merchant_token_usage_missing = ctx.merchant_id != 0 && db_rule.as_ref().is_none_or(|rule| rule.billing_type == "tokens") && usage.prompt == 0 && usage.completion == 0;
        #[cfg(feature = "commercial_plugins")]
        let merchant_file_images = ctx.merchant_id != 0 && merchant_output_images.is_none() && crate::relay::usage_extractor::merchant_response_file_image_extra(&full_response_text) > 0;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_file_images = false;
        if ctx.merchant_id != 0 && fatal_err.is_none() && (merchant_token_usage_missing || completion_estimate_overflow || (buffer_trimmed && crate::relay::usage_extractor::parsed_below_observed(&usage, merchant_observed_usage)) || !(merchant_output_images.is_some_and(|count| count > 0) || merchant_image_stream_has_count(&full_response_text) || merchant_file_images)) {
            tracing::warn!("[StreamSettlement] 商户图片流用量或出图数量不能按剩余正文安全计价，保留预扣待核对 log_id={:?}", pending_log_id);
            super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
            return;
        }
        if transport_ok && (ctx.merchant_id == 0 || fatal_err.is_none()) {
            crate::relay::ha::confirm_selected_node_success(&state, &channel);
        }
        features.image_count = features.image_count.or(req_image_count);

        settle_after_stream(
            &state,
            &token,
            &channel,
            &model,
            db_model.as_ref(),
            &mut db_rule,
            &ctx,
            usage,
            features,
            smart_router_ep.as_deref(),
            start_time,
            &entry_endpoint,
            &upstream_path,
            pre_deducted,
            pre_deduct_gift,
            request_content_str,
            full_response_text,
            upstream_req_content,
            "图片",
            pending_log_id,
            stream_fail,
            None,
            up_req_id,
            fatal_err,
        )
        .await;
    });

    build_stream_response(&upstream_hdrs, rx, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_failure_refunds_explicit_upstream_errors_and_zero_output_disconnects() {
        for body in [
            r#"{"error":{"code":"invalid_api_key","message":"unauthorized"}}"#,
            r#"{"error":{"code":"invalid_api_key"},"usage":{"prompt_tokens":42}}"#,
            r#"{"error":{"code":"internal_error","message":"generation failed"}}"#,
        ] {
            let error = detect_stream_error(&format!("data: {body}\n\ndata: [DONE]\n\n")).unwrap();
            assert_eq!(take_stream_failure(Some(error.clone()), &mut None, false), Some(error.clone()));
            assert_eq!(take_stream_failure(Some(error.clone()), &mut Some((502, "断流".into())), true), Some(error));
        }
        for status in [502, 504] {
            let mut failure = Some((status, "断流".into()));
            assert!(take_stream_failure(None, &mut failure, true).is_none());
            assert_eq!(take_stream_failure(None, &mut failure, false), Some((status, "断流".into())));
            assert!(failure.is_none());
        }
    }

    #[test]
    fn merchant_stream_keeps_flat_error_even_when_the_frame_leaves_the_buffer() {
        let mut lines = Vec::new();
        let mut raw = " ".repeat(STREAM_HEAD_KEEP_BYTES);
        raw.push('\n');
        let mut overflow_tokens = 0;
        let mut estimate_overflow = false;
        let mut trimmed = false;
        let mut guard = Some(MerchantStreamObservation::default());
        let frame = b"data: {\"ErrorCode\":\"PERMISSION_ERROR\",\"ErrorMessage\":\"denied\"}\n";
        let mut converted = String::new();
        let transform = SseTransformCtx {
            target_type: "gemini",
            model: "test-model",
            stream_id: "test-stream",
            created: 0,
            out_batch: &mut converted,
        };
        assert!(!consume_complete_lines(&mut lines, frame, &mut raw, &mut overflow_tokens, &mut estimate_overflow, &mut trimmed, &mut guard, Some(transform), None));
        let error_frame: serde_json::Value = serde_json::from_str(converted.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(error_frame["error"]["message"], "denied");
        assert!(guard.as_ref().unwrap().usage.is_valid());
        let mut tail = " ".repeat(MAX_STREAM_BUFFER_BYTES);
        tail.push('\n');
        append_stream_bounded(&mut raw, &tail, &mut overflow_tokens, &mut estimate_overflow, &mut trimmed);
        assert!(trimmed);
        assert!(!raw.contains("PERMISSION_ERROR"));
        assert!(consume_complete_lines(&mut lines, b"data: [DONE]\n", &mut raw, &mut overflow_tokens, &mut estimate_overflow, &mut trimmed, &mut guard, None, None));
        assert!(detect_stream_error(&raw).is_none());
        let error = take_stream_failure(guard.unwrap().upstream_error, &mut None, false).unwrap();
        assert_eq!(error, (400, "denied".into()));
    }

    #[tokio::test]
    async fn merchant_stream_distinguishes_transport_interruption_from_complete_response() {
        let app = axum::Router::new().route("/{kind}", axum::routing::get(|axum::extract::Path(kind): axum::extract::Path<String>| async move {
            let fail = kind == "interrupted";
            let delayed = kind == "delayed";
            let stream = futures::stream::unfold(0, move |step| async move {
                match step {
                    0 => Some((Ok::<_, std::io::Error>(Bytes::from_static(b"data: {\"status\":\"running\"}\n\n")), 1)),
                    1 if fail => { tokio::time::sleep(std::time::Duration::from_millis(50)).await; Some((Err(std::io::Error::other("interrupted")), 2)) },
                    1 if delayed => { tokio::time::sleep(std::time::Duration::from_millis(200)).await; Some((Ok(Bytes::from_static(b"data: [DONE]\n\n")), 2)) },
                    _ => None,
                }
            });
            axum::response::Response::builder().header("content-type", "text/event-stream").body(axum::body::Body::from_stream(stream)).unwrap()
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for (path, idle_ms, status) in [
            ("complete", 3000, None),
            ("interrupted", 3000, Some(502)),
            ("delayed", 20, Some(504)),
        ] {
            let response = client.get(format!("http://{address}/{path}")).send().await.unwrap();
            let (tx, mut rx) = mpsc::channel(8);
            let receiver = tokio::spawn(async move { while rx.recv().await.is_some() {} });
            let result = pump_sse_stream(response, tx, std::time::Duration::from_millis(idle_ms), (std::time::Duration::from_secs(1), 1024), None, true, None).await;
            assert_eq!(result.merchant_review_reason, None);
            assert_eq!(result.stream_fail.map(|(code, _)| code), status);
            receiver.await.unwrap();
        }
        for (path, timeout, limit, failure) in [
            ("complete", 1000, 1024, None),
            ("delayed", 20, 1024, Some("客户端连接关闭后未读完上游流")),
            ("complete", 1000, 1, Some("客户端连接关闭后未读完上游流")),
        ] {
            let response = client.get(format!("http://{address}/{path}")).send().await.unwrap();
            let (tx, rx) = mpsc::channel(8);
            drop(rx);
            let result = pump_sse_stream(response, tx, std::time::Duration::from_secs(3), (std::time::Duration::from_millis(timeout), limit), None, true, None).await;
            assert_eq!(result.merchant_review_reason, None);
            assert_eq!(result.stream_fail.as_ref().map(|(_, message)| message.as_str()), failure, "{path}, {timeout}, {limit}");
        }
        server.abort();
    }

    #[test]
    fn test_image_stream_has_output_ignores_request_n() {
        let usage = crate::relay::usage_extractor::UsageTokens::default();
        // 空闲超时零产出：响应里没有图也没有 usage（请求 n 不参与判定）→ 必须判无产出以便全额退款
        assert!(!image_stream_has_output(None, &usage));
        assert!(!image_stream_has_output(None, &usage));
        assert!(!merchant_image_stream_has_count("data: {\"usage\":{\"total_tokens\":100}}\n"));
        assert!(!merchant_image_stream_has_count("data: {\"usage\":{\"generated_images\":0}}\n"));
        assert!(merchant_image_stream_has_count("data: {\"usage\":{\"generated_images\":1}}\n"));
        // 前提：请求带 n 时 features.image_count 恒 >0（旧逻辑据此误判为有产出），而响应侧判定不受其影响
        let mut req_feats = crate::relay::usage_extractor::features_from_values(
            Some(&serde_json::json!({"n": 1})),
            None,
            None,
        );
        assert_eq!(req_feats.image_count, Some(1));
        let req_n = req_feats.image_count.take();
        let u_empty = crate::relay::usage_extractor::enrich_features_from_response(
            &mut req_feats,
            "data: {\"id\":\"x\"}\n",
        );
        assert!(!image_stream_has_output(req_feats.image_count, &u_empty));
        req_feats.image_count = req_feats.image_count.or(req_n);
        assert_eq!(req_feats.image_count, Some(1));

        // 已出图（脱敏后）→ 单次解析得到真实张数 1，有产出，按实收结算
        let img = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"inlineData\":{\"mimeType\":\"image/png\",\"data\":\"base64数据\"}}]}}]}\n";
        let mut img_feats = crate::relay::usage_extractor::ExtractedFeatures::default();
        let u_img =
            crate::relay::usage_extractor::enrich_features_from_response(&mut img_feats, img);
        assert!(image_stream_has_output(img_feats.image_count, &u_img));

        // 仅有 usage 也算有产出
        let used = crate::relay::usage_extractor::UsageTokens {
            completion: 5,
            ..Default::default()
        };
        assert!(image_stream_has_output(None, &used));
    }

    #[test]
    fn test_estimate_completion_tokens_gemini_json_array_without_data_prefix() {
        // Gemini 原生 JSON 数组流（非 SSE）中断且无 usage：不得估成 0
        let resp = "[\n  {\n    \"candidates\": [\n      {\n        \"content\": {\n          \"parts\": [\n            { \"text\": \"hello world, this is a long answer\" }\n          ]\n        }\n      }\n    ]\n  },\n  {\n    \"candidates\": [{ \"content\": { \"parts\": [{ \"text\": \"second \\\"chunk\\\"\" }] } }]\n";
        assert!(estimate_stream_completion_tokens(resp).0 > 0);
        // 既无 data: 行也无 text 字段 → 仍为 0（由上层保底 1 token）
        assert_eq!(estimate_stream_completion_tokens("[{\"x\":1}]").0, 0);
    }

    #[test]
    fn test_estimate_completion_tokens_sse_path_unchanged() {
        let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"12345678\"}}]}\n";
        assert_eq!(estimate_stream_completion_tokens(sse).0, 2);
    }

    #[test]
    fn test_converted_usage_chunk_merges_full_stream() {
        // Anthropic：input 在 message_start、output 在 message_delta → 合并为唯一一条 usage
        let anth = "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n\
                    data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\
                    data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":20}}\n";
        let out = converted_usage_chunk("anthropic", "claude", "id-1", 1, anth).unwrap();
        let v: serde_json::Value =
            serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v["usage"]["prompt_tokens"], 10);
        assert_eq!(v["usage"]["completion_tokens"], 20);
        assert_eq!(v["usage"]["total_tokens"], 30);
        assert_eq!(v["id"], "id-1");

        // Anthropic 含缓存创建/读取、speed 与 server_tool_use 扩展字段
        let anth_ext = "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":106,\"cache_creation_input_tokens\":8801,\"cache_read_input_tokens\":2824,\"cache_creation\":{\"ephemeral_1h_input_tokens\":2702,\"ephemeral_5m_input_tokens\":6099},\"speed\":\"fast\",\"output_tokens\":1}}}\n\
                        data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":414,\"server_tool_use\":{\"web_search_requests\":1}}}\n";
        let out_ext = converted_usage_chunk("anthropic", "claude-haiku-4-5", "id-ext", 1, anth_ext).unwrap();
        let v_ext: serde_json::Value =
            serde_json::from_str(out_ext.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v_ext["usage"]["prompt_tokens"], 106);
        assert_eq!(v_ext["usage"]["completion_tokens"], 414);
        assert_eq!(v_ext["usage"]["total_tokens"], 106 + 8801 + 2824 + 414);
        assert_eq!(v_ext["usage"]["prompt_tokens_details"]["cached_tokens"], 2824);
        assert_eq!(v_ext["usage"]["prompt_tokens_details"]["cache_creation_tokens"], 8801);
        assert_eq!(v_ext["usage"]["cache_creation"]["ephemeral_1h_input_tokens"], 2702);
        assert_eq!(v_ext["usage"]["speed"], "fast");
        assert_eq!(v_ext["usage"]["server_tool_use"]["web_search_requests"], 1);

        // Gemini：中间帧缺 candidatesTokenCount，末帧为累计值 → 取最终值
        let gem = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"a\"}]}}],\"usageMetadata\":{\"promptTokenCount\":8,\"totalTokenCount\":8}}\n\
                   data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"b\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":8,\"candidatesTokenCount\":5,\"thoughtsTokenCount\":3,\"totalTokenCount\":16}}\n";
        let out = converted_usage_chunk("gemini", "gemini-2.5-pro", "id-2", 1, gem).unwrap();
        let v: serde_json::Value =
            serde_json::from_str(out.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(v["usage"]["prompt_tokens"], 8);
        assert_eq!(v["usage"]["completion_tokens"], 8);
        assert_eq!(v["usage"]["completion_tokens_details"]["reasoning_tokens"], 3);

        // Gemini 完整元数据（音频 + Priority + Grounding）转为 OpenAI 末帧 chunk 供下游无损识别
        let gem_ext = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ok\"}]},\"finishReason\":\"STOP\",\"groundingMetadata\":{\"webSearchQueries\":[\"q1\",\"q2\"]}}],\"usageMetadata\":{\"promptTokenCount\":1000,\"toolUsePromptTokenCount\":200,\"cachedContentTokenCount\":300,\"candidatesTokenCount\":400,\"thoughtsTokenCount\":100,\"trafficType\":\"ON_DEMAND_PRIORITY\",\"promptTokensDetails\":[{\"modality\":\"AUDIO\",\"tokenCount\":250}],\"cacheTokensDetails\":[{\"modality\":\"AUDIO\",\"tokenCount\":50}]}}\n";
        let out_g = converted_usage_chunk("gemini", "gemini-3-flash", "id-g", 1, gem_ext).unwrap();
        let vg: serde_json::Value =
            serde_json::from_str(out_g.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(vg["service_tier"], "priority");
        assert_eq!(vg["usage"]["prompt_tokens"], 1200);
        assert_eq!(vg["usage"]["completion_tokens"], 500);
        assert_eq!(vg["usage"]["prompt_tokens_details"]["cached_tokens"], 300);
        assert_eq!(vg["usage"]["prompt_tokens_details"]["audio_tokens"], 200);
        assert_eq!(vg["usage"]["prompt_tokens_details"]["audio_cached_tokens"], 50);
        assert_eq!(vg["usage"]["tool_usage"]["web_search"]["num_requests"], 2);

        // OpenAI 兼容渠道上游自带 usage → 不重复补发；上游无用量 → 不发
        assert!(converted_usage_chunk("openai", "gpt", "id", 1, "data: {\"usage\":{\"prompt_tokens\":1}}\n").is_none());
        assert!(converted_usage_chunk("anthropic", "claude", "id", 1, "data: {\"type\":\"ping\"}\n").is_none());
    }

    #[test]
    fn test_cross_chunk_utf8_and_trailing_usage_flush() {
        // "你好" UTF-8 字节为 [228, 189, 160, 229, 165, 189]
        let line1 = "data: {\"choices\":[{\"delta\":{\"content\":\"你好世界\"}}]}\n";
        let line2_no_nl = "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":34,\"total_tokens\":46}}";
        let mut full_bytes = Vec::new();
        full_bytes.extend_from_slice(line1.as_bytes());
        full_bytes.extend_from_slice(line2_no_nl.as_bytes());

        // 故意在 "好" 的 3 个 UTF-8 字节正中间切分两个 TCP chunk
        let split_pos = line1.find("好").unwrap() + 1;
        let chunk1 = &full_bytes[..split_pos];
        let chunk2 = &full_bytes[split_pos..];

        let mut line_buf = Vec::new();
        let mut raw_response_text = String::new();
        let mut overflow_tokens = 0;
        let mut completion_estimate_overflow = false;
        let mut buffer_trimmed = false;
        let mut merchant_guard = None;
        let mut out_batch = String::new();

        consume_complete_lines(
            &mut line_buf,
            chunk1,
            &mut raw_response_text,
            &mut overflow_tokens,
            &mut completion_estimate_overflow,
            &mut buffer_trimmed,
            &mut merchant_guard,
            Some(SseTransformCtx {
                target_type: "openai",
                model: "gpt-4o",
                stream_id: "id-1",
                created: 1,
                out_batch: &mut out_batch,
            }),
            None,
        );
        // 第一个 chunk 尚未遇到 \n，不提前做有损 UTF-8 解码
        assert!(out_batch.is_empty());

        consume_complete_lines(
            &mut line_buf,
            chunk2,
            &mut raw_response_text,
            &mut overflow_tokens,
            &mut completion_estimate_overflow,
            &mut buffer_trimmed,
            &mut merchant_guard,
            Some(SseTransformCtx {
                target_type: "openai",
                model: "gpt-4o",
                stream_id: "id-1",
                created: 1,
                out_batch: &mut out_batch,
            }),
            None,
        );
        assert!(out_batch.contains("你好世界"));
        assert!(!out_batch.contains('\u{FFFD}'));

        // 冲刷末尾无 \n 的 usage 行
        flush_trailing_line(
            &mut line_buf,
            &mut raw_response_text,
            &mut overflow_tokens,
            &mut completion_estimate_overflow,
            &mut buffer_trimmed,
            &mut merchant_guard,
            Some(SseTransformCtx {
                target_type: "openai",
                model: "gpt-4o",
                stream_id: "id-1",
                created: 1,
                out_batch: &mut out_batch,
            }),
            None,
        );
        let usage = crate::relay::usage_extractor::parse_usage(&raw_response_text);
        assert_eq!(usage.prompt, 12);
        assert_eq!(usage.completion, 34);
    }

    #[test]
    fn merchant_stream_checks_original_lines_before_buffering() {
        let mut line_buf = Vec::new();
        let mut raw = String::new();
        let mut overflow_tokens = 0;
        let mut completion_estimate_overflow = false;
        let mut buffer_trimmed = false;
        let mut guard = Some(MerchantStreamObservation::default());
        consume_complete_lines(&mut line_buf, b"data: {\"usage\":{\"input_tokens\":2147483647}}\n", &mut raw, &mut overflow_tokens, &mut completion_estimate_overflow, &mut buffer_trimmed, &mut guard, None, None);
        assert!(guard.as_ref().unwrap().usage.is_valid());
        raw.clear();
        consume_complete_lines(&mut line_buf, b"data: {\"usage\":{\"output_tokens\":1}}\n", &mut raw, &mut overflow_tokens, &mut completion_estimate_overflow, &mut buffer_trimmed, &mut guard, None, None);
        assert!(!guard.as_ref().unwrap().usage.is_valid());
        assert!(raw.is_empty());
    }

    #[test]
    fn test_is_sse_terminal_line() {
        assert!(is_sse_terminal_line("data: [DONE]\n"));
        assert!(is_sse_terminal_line("data:[DONE]"));
        assert!(is_sse_terminal_line(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"ok\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":10,\"candidatesTokenCount\":5}}\n"
        ));
        assert!(is_sse_terminal_line("        \"finishReason\": \"STOP\",\n"));
        assert!(is_sse_terminal_line(
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n"
        ));
        assert!(is_sse_terminal_line("data: {\"type\":\"message_stop\"}\n"));
        assert!(is_sse_terminal_line("data: {\"type\":\"response.completed\"}\n"));

        // 中间帧（无 finishReason、null、空串或转义在正文字符串内）不得误判为终态
        assert!(!is_sse_terminal_line(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"hi\"}]}}],\"usageMetadata\":{\"promptTokenCount\":10}}\n"
        ));
        assert!(!is_sse_terminal_line(
            "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":null}]}\n"
        ));
        assert!(!is_sse_terminal_line(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"\\\"finishReason\\\": \\\"STOP\\\"\"}]},\"finishReason\":null}]}\n"
        ));
        assert!(!is_sse_terminal_line("data: {\"finishReason\":\"\"}\n"));
        assert!(!is_sse_terminal_line(
            "data: {\"candidates\":[{\"finishReason\":\"FINISH_REASON_UNSPECIFIED\"}]}\n"
        ));

        assert!(ends_with_sse_done("data: {\"id\":\"1\"}\ndata: [DONE]\n\n"));
        assert!(ends_with_sse_done("data:[DONE]\n"));
        assert!(!ends_with_sse_done(
            "data: {\"choices\":[{\"delta\":{\"content\":\"[DONE]\"}}]}\n"
        ));
    }

    #[test]
    fn test_sse_stream_cache_rewrite_passthrough_and_converted() {
        let model = Model {
            id: 1,
            mid: "300001".into(),
            name: "claude-test".into(),
            model_id: "claude-sonnet-4-5".into(),
            original_id: String::new(),
            model_id_alias: String::new(),
            provider_id: None,
            type_id: None,
            api_provider_id: None,
            billing_rule_id: None,
            pre_deduction: 1.0,
            is_active: 1,
            forward_rule_ids: None,
            enable_log_content: 1,
            site_discount: 1.0,
            site_discount_enabled: 0,
            voucher_site_discount: 1.0,
            voucher_site_discount_enabled: 0,
            global_discount: 1.0,
            global_discount_enabled: 0,
            cache_read_site_discount: 1.0,
            cache_read_site_discount_enabled: 0,
            cache_read_voucher_site_discount: 1.0,
            cache_read_voucher_site_discount_enabled: 0,
            cache_read_global_discount: 1.0,
            cache_read_global_discount_enabled: 0,
            discount_schedule: String::new(),
            cache_hit_policy: "{\"read_max_pct\":30}".into(),
            logo: None,
            remark: None,
            description: None,
            feature_attributes: None,
            library_mid: None,
            is_listed: 1,
            listed_count: 0,
            library_kind: None,
            sort_order: 0,
            created_at: crate::time_system::DbTs::default(),
            updated_at: crate::time_system::DbTs::default(),
            last_used_at: None,
            type_name: Some("聊天".into()),
            tkeapi_sources: Vec::new(),
            plugin_source: None,
            has_channel: None,
        };
        let ch = Channel {
            ha_probe_generation: None,
            ha_probe_owner: false,
            id: 1,
            name: "ch".into(),
            provider_type: "anthropic".into(),
            base_url: "https://api.anthropic.com".into(),
            api_key: "sk-test".into(),
            models: "[]".into(),
            model_mapping: "{}".into(),
            user_groups: "[]".into(),
            exclude_user_groups: "[]".into(),
            group_aid: None,
            preset_id: None,
            category_id: None,
            yid: None,
            sort_order: 0,
            priority: 1,
            weight: 1,
            status: 1,
            balance: None,
            max_rps: None,
            quota_limit: -1.0,
            quota_used: 0.0,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            last_reset_day: String::new(),
            last_reset_week: String::new(),
            last_reset_month: String::new(),
            quota_billing_mode: 0,
            config: "{}".into(),
            rate: 1.0,
            created_at: crate::time_system::DbTs::default(),
            updated_at: crate::time_system::DbTs::default(),
            last_used_at: None,
            hosting_mode: String::new(),
            hosting_account_id: None,
            hosting_owner_uid: None,
            hosting_locked_discount: None,
            hosting_self_fee_rate: 0.0,
            hosting_max_retries: 0,
            backup_base_urls: Vec::new(),
        };
        let ctx = crate::relay::cache_control::CachePolicyCtx::new(Some(&model), &ch).unwrap();

        // 1. Anthropic 原生透传流：message_start 携带 800 读缓 + 200 输入（总输入 1000）→ 压至 300 读缓 + 700 输入
        let anth_stream = "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":200,\"cache_read_input_tokens\":800,\"output_tokens\":1}}}\n\
                           data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"hello\"}}\n\
                           data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":25}}\n";
        let mut line_buf = Vec::new();
        let mut resp_text = String::new();
        let mut overflow = 0;
        let mut real_acc = crate::relay::usage_extractor::UsageTokens::default();
        let mut passthrough_out = Vec::new();
        consume_complete_lines(
            &mut line_buf,
            anth_stream.as_bytes(),
            &mut resp_text,
            &mut overflow,
            &mut false,
            &mut false,
            &mut None,
            None,
            Some(SseCacheCtx {
                policy: &ctx,
                real_acc: &mut real_acc,
                passthrough_out: Some(&mut passthrough_out),
            }),
        );
        // 真实上游用量完整保留
        assert_eq!(real_acc.cached, 800);
        assert_eq!(real_acc.context_input_tokens(), 1000);
        // 下发给客户端的流与落库文本均已改写，且总输入不变
        let client_text = String::from_utf8(passthrough_out).unwrap();
        let client_u = crate::relay::usage_extractor::parse_usage(&client_text);
        assert_eq!(client_u.cached, 300);
        assert_eq!(client_u.prompt, 700);
        assert_eq!(client_u.context_input_tokens(), 1000);
        assert_eq!(client_u.completion, 25);
        assert!(client_text.contains("\"text\":\"hello\""));
        // 转换流末帧 usage 也与脱敏后的 resp_text 同源
        let conv = converted_usage_chunk("anthropic", "claude-sonnet-4-5", "id-c", 1, &resp_text).unwrap();
        let cv: serde_json::Value =
            serde_json::from_str(conv.trim().strip_prefix("data: ").unwrap()).unwrap();
        assert_eq!(cv["usage"]["prompt_tokens"], 700);
        assert_eq!(cv["usage"]["prompt_tokens_details"]["cached_tokens"], 300);
        assert_eq!(cv["usage"]["total_tokens"], 1025);
    }
}

