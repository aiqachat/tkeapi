/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::common::{nonempty_scalar, parse_req_json};
use crate::relay::forward::normalize_origin_video_url;
use crate::relay::response_formatter::{
    extract_error_code_from_value, extract_error_message_from_value, extract_raw_status, find_id,
    find_last_frame_url, find_urls, is_upstream_error_response, parse_raw_status_to_standard,
};
use serde_json::{json, Value};

pub(super) fn wrap(clean: &str, raw: &str, model: &str, request_content: &str) -> String {
    // 创建：/ent/v2/text2video, /ent/v2/img2video, /ent/v2/start-end2video, /ent/v2/reference2video
    if matches!(
        clean,
        "/ent/v2/text2video"
            | "/ent/v2/img2video"
            | "/ent/v2/start-end2video"
            | "/ent/v2/reference2video"
    ) {
        return wrap_vidu_create(clean, raw, model, request_content);
    }
    // 轮询：GET /ent/v2/tasks/{task_id}/creations
    if clean.starts_with("/ent/v2/tasks/") && clean.ends_with("/creations") {
        return wrap_vidu_query(clean, raw, model);
    }
    raw.to_string()
}

fn infer_vidu_type(clean: &str) -> &'static str {
    if clean.contains("text2video") {
        "text2video"
    } else if clean.contains("start-end2video") {
        "start-end2video"
    } else if clean.contains("reference2video") {
        "reference2video"
    } else {
        "img2video"
    }
}

fn wrap_vidu_create(path: &str, raw: &str, model: &str, request_content: &str) -> String {
    let v: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return raw.to_string(),
    };

    // 已具备纯净 Vidu 官方创建结构则原样返回
    if v.get("task_id").is_some_and(nonempty_scalar)
        && v.get("state").is_some_and(nonempty_scalar)
        && v.get("type").is_some_and(nonempty_scalar)
        && v.get("object").is_none()
    {
        return raw.to_string();
    }

    if is_upstream_error_response(&v) {
        let msg = extract_error_message_from_value(&v).unwrap_or_else(|| "request failed".to_string());
        let code = extract_error_code_from_value(&v)
            .and_then(|c| c.parse::<i64>().ok())
            .unwrap_or(400);
        return json!({
            "code": code,
            "message": msg
        })
        .to_string();
    }

    let id = find_id(&v);
    if id.is_empty() {
        return raw.to_string();
    }

    let vidu_type = infer_vidu_type(path);

    let created_at = v
        .get("created_at")
        .and_then(Value::as_str)
        .map(String::from)
        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true));

    let final_model = if !model.is_empty() {
        model
    } else {
        v.get("model").and_then(Value::as_str).unwrap_or("")
    };

    let mut out = json!({
        "task_id": id,
        "type": vidu_type,
        "state": "created",
        "created_at": created_at
    });
    if !final_model.is_empty() {
        out["model"] = json!(final_model);
    }

    // 从请求体同步基础参数（style, prompt, images, duration, seed, aspect_ratio, resolution, movement_amplitude）
    let req = parse_req_json(request_content);
    for key in [
        "style",
        "prompt",
        "images",
        "duration",
        "seed",
        "aspect_ratio",
        "resolution",
        "movement_amplitude",
    ] {
        if let Some(val) = req.get(key) {
            out[key] = val.clone();
        }
    }
    if let Some(c) = v.get("credits") {
        out["credits"] = c.clone();
    }

    out.to_string()
}

fn wrap_vidu_query(clean_path: &str, raw: &str, model: &str) -> String {
    let clean_raw = normalize_origin_video_url(raw.to_string());
    let v: Value = match serde_json::from_str(&clean_raw) {
        Ok(v) => v,
        Err(_) => return clean_raw,
    };

    // 已是纯净 Vidu 官方查询结构（使用 id 且含 state、type、err_code 且无 OpenAI 标识）则原样返回
    if v.get("id").is_some_and(nonempty_scalar)
        && v.get("state").is_some_and(nonempty_scalar)
        && v.get("type").is_some_and(nonempty_scalar)
        && v.get("err_code").is_some()
        && v.get("object").is_none()
    {
        return clean_raw;
    }

    let id = find_id(&v);
    if id.is_empty() {
        return clean_raw;
    }

    let raw_status = extract_raw_status(&v);
    let standard = parse_raw_status_to_standard(&raw_status);
    let final_model = if !model.is_empty() {
        model
    } else {
        v.get("model").and_then(Value::as_str).unwrap_or("")
    };
    let vidu_type = v
        .get("type")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| infer_vidu_type(clean_path));

    let mut out = json!({
        "id": id,
        "type": vidu_type,
        "state": if standard == "pending" { "queueing" } else { "processing" },
        "err_code": "",
        "err_msg": ""
    });
    if !final_model.is_empty() {
        out["model"] = json!(final_model);
    }

    if standard == "completed" {
        let creations: Vec<Value> = if let Some(arr) = v.get("creations").and_then(Value::as_array) {
            arr.clone()
        } else {
            let cover_url = find_last_frame_url(&v);
            find_urls(&v)
                .into_iter()
                .enumerate()
                .map(|(idx, u)| {
                    let mut item = json!({ "id": format!("{}_{}", id, idx), "url": u });
                    if let Some(ref c) = cover_url {
                        item["cover_url"] = json!(c);
                    }
                    item
                })
                .collect()
        };
        out["state"] = json!("success");
        out["creations"] = json!(creations);
        if let Some(c) = v.get("credits") {
            out["credits"] = c.clone();
        }
    } else if standard == "failed" || is_upstream_error_response(&v) {
        out["state"] = json!("failed");
        out["err_code"] =
            json!(extract_error_code_from_value(&v).unwrap_or_else(|| "1000".to_string()));
        out["err_msg"] = json!(
            extract_error_message_from_value(&v).unwrap_or_else(|| "generation failed".to_string())
        );
        out["creations"] = json!([]);
    }

    out.to_string()
}
