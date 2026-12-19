/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 轮询后处理扩展点：厂商 status 与结果体分离时在此补齐。
//! 新队列类厂商：在 `enrich_poll_response` 增加 match arm，逻辑放 `vendors/`。
//! 轮询 URL 仍由 `task` 按规则 `poll_path` / 原有默认逻辑解析。

use super::{build_auth_headers, vendors, ResolvedForward};
use crate::models::Channel;

/// 轮询后处理失败（由 task 映射为 PollReqErr）
#[derive(Debug)]
pub struct PollEnrichErr {
    pub http_status: Option<u16>,
    pub message: String,
}

/// 客户端轮询出口补齐所需的上下文（解耦持久层 `TaskRelayLogRow`）
#[derive(Clone, Copy, Default)]
pub struct ClientPollCtx<'a> {
    pub path: &'a str,
    pub model: &'a str,
    pub request_content: &'a str,
    pub billing_features: &'a str,
    pub task_id: &'a str,
}

/// 归一化客户端出口响应中的非标 `content.origin_video_url`，并原位剥离根级及嵌套对象中的上游私有标识（`official_task_id` / `vendor_task_id`）与根级空占位 `error`：
/// 优先取 `origin_video_url` 写入 `content.video_url`（若为空则保留原 `video_url`），并移除 `origin_video_url` 保持官方响应结构一致。
pub fn normalize_origin_video_url(mut body: String) -> String {
    crate::relay::response_formatter::json_remove_fields(
        &mut body,
        &["official_task_id", "vendor_task_id"],
    );
    crate::relay::response_formatter::strip_empty_root_error(&mut body);
    if !body.contains("\"origin_video_url\"") {
        return body;
    }
    let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&body) else {
        return body;
    };
    let Some(origin) = val
        .get_mut("content")
        .and_then(serde_json::Value::as_object_mut)
        .and_then(|c| c.remove("origin_video_url"))
    else {
        return body;
    };
    if let Some(u) = origin.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        val["content"]["video_url"] = serde_json::json!(u);
    }
    val.to_string()
}

/// 规整火山中转轮询体：
/// 1. 扁平火山体同时带官方 `id` 与非官方根级 `task_id` 时，原位剥离 `task_id`，交由后续 `force_json_task_id` 将 `id` 对齐为系统任务 ID；
/// 2. 扁平轮询体仅带根级 `task_id` 不含 `id`（如 LoopToken）时，将 `task_id` 转为 `id`、`pending` 转为 `queued`，将 `video_url`/`jm_video_url` 收口至 `content.video_url`，剥离 `credits_charged`/`expires_at` 并补齐 `updated_at`；
/// 3. 原位剥离中转站零值序列化产生的根级空占位 `error`（如 `{"code":"","message":""}`），保留真实错误载荷；
/// 4. 拆包双层信封（`{code, data: {task_id, status, fail_reason, data: {...}}}`，如可当 AI / OneAPI）为标准扁平任务体；
///
/// 标准火山响应 O(1) 原样直通。
pub(crate) fn normalize_volcengine_poll_body(mut body: String) -> String {
    if body.contains("\"task_id\"")
        && crate::relay::response_formatter::json_root_raw_value(&body, "id").is_some()
    {
        crate::relay::response_formatter::json_root_remove(&mut body, "task_id");
    }
    crate::relay::response_formatter::strip_empty_root_error(&mut body);
    if !body.contains("\"data\"") && !body.contains("\"task_id\"") {
        return body;
    }
    let Ok(mut root) = serde_json::from_str::<serde_json::Value>(&body) else {
        return body;
    };
    if let Some(obj) = root.as_object_mut().filter(|o| !o.contains_key("id")) {
        if let Some(tid) = obj.remove("task_id") {
            obj.insert("id".into(), tid);
            if obj
                .get("status")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| s.eq_ignore_ascii_case("pending"))
            {
                obj.insert("status".into(), serde_json::json!("queued"));
            }
            let non_empty = |v: &serde_json::Value| v.as_str().is_some_and(|s| !s.trim().is_empty());
            let video_url = obj.remove("video_url").filter(non_empty);
            let jm_url = obj.remove("jm_video_url").filter(non_empty);
            if let Some(u) = video_url.or(jm_url) {
                obj.entry("content")
                    .or_insert_with(|| serde_json::json!({}))["video_url"] = u;
            }
            obj.remove("credits_charged");
            obj.remove("expires_at");
            if let Some(ts) = obj.remove("completed_at").filter(|v| !v.is_null()) {
                obj.entry("updated_at").or_insert(ts);
            }
            return root.to_string();
        }
    }
    let Some(obj) = root.as_object_mut().filter(|o| {
        o.contains_key("code")
            && o.get("data")
                .and_then(serde_json::Value::as_object)
                .is_some_and(|d| d.contains_key("task_id") || d.contains_key("status"))
    }) else {
        return body;
    };
    let Some(serde_json::Value::Object(mut outer)) = obj.remove("data") else {
        return body;
    };
    let mut out = match outer.remove("data") {
        Some(serde_json::Value::Object(inner)) => inner,
        _ => serde_json::Map::new(),
    };
    let str_of = |k: &str| {
        outer
            .get(k)
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    if let Some(tid) = str_of("task_id") {
        out.insert("id".into(), serde_json::json!(tid));
    }
    for k in ["created_at", "updated_at"] {
        if let Some(ts) = outer.get(k).filter(|v| !v.is_null()) {
            out.entry(k).or_insert_with(|| ts.clone());
        }
    }
    if let Some(st) = str_of("status").filter(|_| {
        out.get("status")
            .and_then(serde_json::Value::as_str)
            .is_none_or(|s| s.trim().is_empty())
    }) {
        let mapped = match st.to_ascii_uppercase().as_str() {
            "SUCCESS" => "succeeded",
            "FAILURE" | "FAILED" => "failed",
            "NOT_START" | "SUBMITTED" => "queued",
            "IN_PROGRESS" => "running",
            _ => st,
        };
        out.insert("status".into(), serde_json::json!(mapped));
    }
    if let Some(err) =
        str_of("fail_reason").filter(|_| out.get("error").is_none_or(serde_json::Value::is_null))
    {
        out.insert("error".into(), serde_json::json!({ "message": err }));
    }
    serde_json::Value::Object(out).to_string()
}

/// 轮询 GET 成功后的厂商补齐。默认原样返回。
pub async fn enrich_poll_response(
    resolved: &ResolvedForward,
    http_client: &reqwest::Client,
    channel: &Channel,
    poll_url: &str,
    body: String,
    require_explicit_status: bool,
    task_id: &str,
) -> Result<(String, String), PollEnrichErr> {
    let auth = || build_auth_headers(resolved, &channel.api_key, false);
    match resolved.target_type.as_str() {
        "volcengine" | "volcengine_no_expires" | "looptoken_kling" => {
            Ok((poll_url.to_string(), normalize_volcengine_poll_body(body)))
        }
        "fal_video" => vendors::fal_enrich_queue_poll(http_client, auth(), poll_url, body, require_explicit_status, task_id).await,
        "arklin_video_sr" => {
            vendors::arklin_enrich_video_poll(http_client, auth(), poll_url, body).await
        }
        "magi_video" => vendors::magi_enrich_video_poll(http_client, auth(), poll_url, body).await,
        _ => Ok((poll_url.to_string(), body)),
    }
}

/// 客户端轮询出口补齐：fal 注入消耗；可灵官方查询及腾讯云/fal 官方路由组装信封。
pub fn enrich_client_poll(target_type: &str, json_str: &str, ctx: ClientPollCtx<'_>) -> String {
    let p = super::trim_route_path(ctx.path);
    let is_kling_query = p.strip_prefix("/v1").unwrap_or(p) == "/tasks";

    if target_type == "fal_video" {
        if super::is_official_route(ctx.path) {
            let fallback_id = (!ctx.task_id.is_empty()).then_some(ctx.task_id);
            let openai_json = crate::relay::response_formatter::format_openai(
                "视频",
                json_str,
                true,
                fallback_id,
            );
            let with_usage = vendors::inject_fal_poll_usage(&openai_json, ctx.billing_features);
            return super::wrap_official_client(
                ctx.path,
                &with_usage,
                ctx.model,
                ctx.request_content,
                ctx.billing_features,
            );
        }
        return vendors::inject_fal_poll_usage(json_str, ctx.billing_features);
    }
    if is_kling_query {
        let s = normalize_origin_video_url(json_str.to_string());
        return super::wrap_official_client(
            ctx.path,
            &s,
            ctx.model,
            ctx.request_content,
            ctx.billing_features,
        );
    }
    if super::needs_official_client_wrap(ctx.path, target_type) {
        return super::wrap_official_client(
            ctx.path,
            json_str,
            ctx.model,
            ctx.request_content,
            ctx.billing_features,
        );
    }
    let body = normalize_origin_video_url(json_str.to_string());
    if target_type == "token103_dashscope" {
        return super::ensure_dashscope_succeeded_usage(
            body,
            ctx.request_content,
            ctx.billing_features,
        );
    }
    body
}
