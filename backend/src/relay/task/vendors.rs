/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::relay::response_formatter::{extract_async_task_id, format_openai, parse_raw_status_to_standard};

/// 从提交响应 JSON 字符串中提取 task_id（复用 response_formatter::extract_async_task_id 统一搜索路径）
pub fn extract_task_id(response: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(response).ok()?;
    let id = extract_async_task_id(&v);
    if id.is_empty() {
        None
    } else {
        Some(id)
    }
}

/// 统一任务状态归一化：将各厂商返回的状态字符串映射为 succeeded / failed / 原值
pub(crate) fn normalize_task_status(raw: &str) -> &str {
    let standard = parse_raw_status_to_standard(raw);
    match standard {
        "completed" => "succeeded",
        "failed" => "failed",
        "pending" => "pending",
        "in_progress" => "in_progress",
        _ => {
            if raw.is_empty() {
                "pending"
            } else {
                raw
            }
        }
    }
}

/// 腾讯云 POST 响应统一转换：原始响应 → OpenAI 格式（复用 response_formatter::format_openai 统一逻辑）
/// 返回 (转换后的响应字符串, 是否为错误)
pub fn convert_tencent_post_response(raw_response: &str, category: &str) -> (String, bool) {
    let formatted = format_openai(category, raw_response, false, None);
    let is_error = formatted.contains("\"error\":");
    (formatted, is_error)
}

/// 即梦轮询 ctx（无 request 时从 plugin_tag.jimeng_poll 恢复）
pub(crate) fn build_jimeng_poll_ctx<'a>(
    target_type: &str,
    log_upstream_req: &'a str,
    log_request_content: &'a str,
    plugin_tag: &str,
    fallback_buf: &'a mut Option<String>,
) -> Option<(&'a str, &'a str)> {
    if !target_type.starts_with("jimeng_") {
        return None;
    }
    let req: &str = if log_request_content.is_empty() {
        *fallback_buf = serde_json::from_str::<serde_json::Value>(plugin_tag)
            .ok()
            .and_then(|pt| pt.get("jimeng_poll").map(|jp| jp.to_string()));
        fallback_buf.as_deref().unwrap_or("")
    } else {
        log_request_content
    };
    let upstream = if log_upstream_req.is_empty() {
        ""
    } else {
        log_upstream_req
    };
    Some((upstream, req))
}
