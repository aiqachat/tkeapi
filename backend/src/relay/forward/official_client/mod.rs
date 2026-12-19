/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use serde_json::{json, Value};

mod common;
mod dashscope;
mod kling;
mod magi;
mod minimax;
mod vidu;
mod volcengine;

#[cfg(test)]
mod tests;

pub use dashscope::ensure_dashscope_succeeded_usage;

#[inline]
pub(crate) fn trim_route_path(path: &str) -> &str {
    path.split(['|', '?'])
        .next()
        .unwrap_or(path)
        .trim_end_matches('/')
}

#[derive(Clone, Copy)]
enum OfficialFamily {
    Minimax,
    Volcengine,
    MagiArk,
    Kling,
    Vidu,
    Magi,
    DashScope,
}

impl OfficialFamily {
    #[inline]
    fn parse(path: &str) -> Option<(Self, &str)> {
        let trimmed = trim_route_path(path);
        let c = trimmed
            .strip_prefix("/compatible/ark")
            .or_else(|| trimmed.strip_prefix("/v1"))
            .unwrap_or(trimmed);
        if trimmed == "/compatible/ark/api/v3/contents/generations/tasks"
            || trimmed.starts_with("/compatible/ark/api/v3/contents/generations/tasks/")
        {
            return Some((Self::MagiArk, c));
        }
        let family = if c == "/api/v3/contents/generations/tasks"
            || c.starts_with("/api/v3/contents/generations/tasks/")
        {
            Self::Volcengine
        } else if c == "/tasks"
            || c.starts_with("/text-to-video/")
            || c.starts_with("/image-to-video/")
            || c.starts_with("/omni-video/")
            || c.starts_with("/draft-to-video/")
        {
            Self::Kling
        } else if c == "/v2/video_generation"
            || c == "/v2/query/video_generation"
            || c.starts_with("/v2/query/video_generation/")
        {
            Self::Minimax
        } else if c.starts_with("/ent/v2/") {
            Self::Vidu
        } else if c == "/v2/generations" || c.starts_with("/v2/generations/") {
            Self::Magi
        } else if c == dashscope::VIDEO_CREATE_PATH || c.starts_with("/api/v1/tasks/") {
            Self::DashScope
        } else {
            return None;
        };
        Some((family, c))
    }
}

/// 异构上游（腾讯/fal/EdgeOne/第三方中转）命中官方路由时转译为目标官方信封，其它路径原样返回。
/// `billing_features`：结算特征 JSON，仅可灵/百炼轮询用于补齐 usage，其余传空串。
pub fn wrap_official_client(
    path: &str,
    json_str: &str,
    model: &str,
    request_content: &str,
    billing_features: &str,
) -> String {
    let Some((family, clean)) = OfficialFamily::parse(path) else {
        return json_str.to_string();
    };
    match family {
        OfficialFamily::Minimax => minimax::wrap(clean, json_str, model, request_content),
        OfficialFamily::Volcengine => {
            volcengine::wrap(clean, json_str, model, request_content, false)
        }
        OfficialFamily::MagiArk => volcengine::wrap(clean, json_str, model, request_content, true),
        OfficialFamily::Kling => kling::wrap(clean, json_str, billing_features),
        OfficialFamily::Vidu => vidu::wrap(clean, json_str, model, request_content),
        OfficialFamily::Magi => magi::wrap(clean, json_str, request_content),
        OfficialFamily::DashScope => {
            dashscope::wrap(clean, json_str, request_content, billing_features)
        }
    }
}

/// 将官方创建路径映射为其对应的轮询/查询路径；非官方路径则原样返回
pub fn to_official_query_path(path: &str, task_id: &str) -> String {
    let Some((family, clean)) = OfficialFamily::parse(path) else {
        return path.to_string();
    };
    let tid = if task_id.is_empty() { "poll" } else { task_id };
    match family {
        OfficialFamily::MagiArk => (clean == "/api/v3/contents/generations/tasks")
            .then(|| format!("/compatible/ark/api/v3/contents/generations/tasks/{tid}")),
        OfficialFamily::Minimax => {
            (clean == "/v2/video_generation").then(|| "/v2/query/video_generation".to_string())
        }
        OfficialFamily::DashScope => {
            (clean == dashscope::VIDEO_CREATE_PATH).then(|| format!("/api/v1/tasks/{tid}"))
        }
        OfficialFamily::Volcengine => {
            (clean == "/api/v3/contents/generations/tasks").then(|| format!("{clean}/{tid}"))
        }
        OfficialFamily::Magi => (clean == "/v2/generations").then(|| format!("{clean}/{tid}")),
        OfficialFamily::Kling => Some("/tasks".to_string()),
        OfficialFamily::Vidu => {
            (!clean.ends_with("/creations")).then(|| format!("/ent/v2/tasks/{tid}/creations"))
        }
    }
    .unwrap_or_else(|| path.to_string())
}

/// 判断路径是否命中已支持的厂商官方视频路由
#[inline]
pub fn is_official_route(path: &str) -> bool {
    OfficialFamily::parse(path).is_some()
}

/// 官方路由下判定上游 `target_type` 是否异构、需转译为目标官方信封（同源直连与 `tkeapi`/`fal_video` O(1) 直通）
#[inline]
pub fn needs_official_client_wrap(path: &str, target_type: &str) -> bool {
    if matches!(target_type, "tkeapi" | "fal_video") {
        return false;
    }
    let Some((family, _)) = OfficialFamily::parse(path) else {
        return false;
    };
    match family {
        OfficialFamily::Volcengine | OfficialFamily::MagiArk => {
            !matches!(target_type, "volcengine" | "volcengine_no_expires" | "volcengine_3d")
        }
        OfficialFamily::Kling => !matches!(target_type, "kling_video" | "kling"),
        OfficialFamily::Minimax => !matches!(target_type, "minimax_video" | "minimax"),
        OfficialFamily::Vidu => target_type != "vidu",
        OfficialFamily::Magi => target_type != "magi_video",
        OfficialFamily::DashScope => !matches!(target_type, "dashscope" | "volcengine_media_enhance"),
    }
}

/// 日志还没有上游响应时，按本次请求路径组装受理体。
pub fn route_accept_body(path: &str, task_id: &str, model: &str) -> String {
    let p = trim_route_path(path);
    let now = chrono::Utc::now().timestamp();
    if crate::relay::response_formatter::is_openai_compatible_path(p) {
        let obj = if p.starts_with("/v1/3d/") {
            "3d.generation"
        } else {
            "video.generation"
        };
        return json!({
            "id": task_id,
            "object": obj,
            "status": "pending",
            "created": now,
        })
        .to_string();
    }
    let seed = json!({
        "id": task_id,
        "task_id": task_id,
        "request_id": uuid::Uuid::new_v4().to_string(),
        "status": "pending",
        "created": now,
    })
    .to_string();
    wrap_official_client(p, &seed, model, "", "")
}

/// 本次视频受理（POST 已返回系统任务号，上游提交在后台）。
pub fn tag_is_video_accept(tag: &str) -> bool {
    tag.contains("\"la\"")
        && serde_json::from_str::<Value>(tag)
            .ok()
            .and_then(|v| v.get("la").and_then(Value::as_i64))
            == Some(1)
}

/// 新受理且响应仍为空、上游号还没写下：轮询只回受理体。
pub fn awaiting_video_submit(response: &str, tag: &str) -> bool {
    if !response.trim().is_empty() || !tag.contains("\"la\"") {
        return false;
    }
    let Ok(v) = serde_json::from_str::<Value>(tag) else {
        return false;
    };
    v.get("la").and_then(Value::as_i64) == Some(1)
        && v.get("upstream_task")
            .and_then(Value::as_str)
            .unwrap_or("")
            .is_empty()
}

pub fn remember_upstream_task(tag: &mut Option<String>, upstream_id: &str) {
    let id = upstream_id.trim();
    if id.is_empty() {
        return;
    }
    let mut v: Value = tag
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| json!({}));
    let Some(obj) = v.as_object_mut() else {
        return;
    };
    obj.insert("la".into(), json!(1));
    obj.insert("upstream_task".into(), json!(id));
    *tag = Some(v.to_string());
}
