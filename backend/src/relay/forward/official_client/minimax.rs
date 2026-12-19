/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::common::{extract_video_meta, nonempty_scalar, parse_req_json};
use crate::relay::response_formatter::{
    extract_error_code_from_value, extract_error_message_from_value, extract_raw_status, find_id,
    find_urls, is_cancelled_task_status, is_upstream_error_response, parse_raw_status_to_standard,
};
use serde_json::{json, Value};

pub(super) fn wrap(clean: &str, raw: &str, model: &str, request_content: &str) -> String {
    if clean == "/v2/video_generation" {
        wrap_minimax_v2_create(raw)
    } else {
        wrap_minimax_v2_query(raw, model, request_content)
    }
}

fn wrap_minimax_v2_create(raw: &str) -> String {
    let v: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return raw.to_string(),
    };
    if v.get("error").is_some_and(|e| !e.is_null()) || v.pointer("/Response/Error").is_some() {
        return raw.to_string();
    }
    if v.get("task_id").is_some_and(nonempty_scalar)
        && v.get("object").is_none()
        && v.get("task").is_none()
    {
        return raw.to_string();
    }
    let id = find_id(&v);
    if id.is_empty() {
        return raw.to_string();
    }
    json!({ "task_id": id }).to_string()
}

fn wrap_minimax_v2_query(raw: &str, model: &str, request_content: &str) -> String {
    let mut v: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return raw.to_string(),
    };
    if let Some(task) = v.get_mut("task").and_then(Value::as_object_mut) {
        if model.is_empty() || task.get("model").and_then(Value::as_str) == Some(model) {
            return raw.to_string();
        }
        task.insert("model".to_string(), json!(model));
        return v.to_string();
    }

    let raw_status = extract_raw_status(&v);
    let status = if is_cancelled_task_status(&raw_status) {
        "cancelled"
    } else {
        match parse_raw_status_to_standard(&raw_status) {
            "completed" => "succeeded",
            "failed" => "failed",
            "pending" => "queued",
            "in_progress" => "running",
            _ if is_upstream_error_response(&v) => "failed",
            _ => "running",
        }
    };

    let req = parse_req_json(request_content);
    let meta = extract_video_meta(&v, &req);
    let mut task = json!({
        "id": find_id(&v),
        "model": model,
        "status": status,
        "task_type": "generation",
        "modality": "video",
    });
    if let Some(r) = meta.resolution {
        task["resolution"] = json!(r);
    }
    if let Some(d) = meta.duration {
        task["duration"] = json!(d);
    }
    if let Some(r) = meta.ratio {
        task["ratio"] = json!(r);
    }

    if status == "succeeded" {
        let url = v
            .pointer("/data/0/url")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .or_else(|| find_urls(&v).into_iter().next());
        if let Some(u) = url {
            task["content"] = json!({ "url": u });
        }
        task["usage"] = minimax_task_usage(v.get("usage"), meta.duration);
    } else if status == "failed" {
        let code = extract_error_code_from_value(&v).unwrap_or_else(|| "1026".to_string());
        let msg =
            extract_error_message_from_value(&v).unwrap_or_else(|| "generation failed".to_string());
        task["error"] = json!({ "code": code, "message": msg });
        task["usage"] = json!({});
    }

    json!({ "task": task }).to_string()
}

fn minimax_task_usage(usage: Option<&Value>, out_duration: Option<i64>) -> Value {
    let mut out = usage
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(d) = out_duration {
        out.entry("output_seconds".to_string()).or_insert(json!(d));
    }

    out.entry("prompt_tokens".to_string()).or_insert(json!(0));
    out.entry("completion_tokens".to_string())
        .or_insert(json!(0));
    out.entry("input_seconds".to_string()).or_insert(json!(0));
    out.entry("output_seconds".to_string()).or_insert(json!(0));

    let num = |k: &str| -> f64 {
        out.get(k)
            .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64)))
            .unwrap_or(0.0)
    };
    let total_sec = num("output_seconds") + num("input_seconds");
    let total_sec_val = if total_sec.fract() == 0.0 {
        json!(total_sec as i64)
    } else {
        json!(total_sec)
    };
    out.insert("total_seconds".to_string(), total_sec_val);

    let p = out
        .get("prompt_tokens")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let c = out
        .get("completion_tokens")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    out.insert("total_tokens".to_string(), json!(p + c));

    Value::Object(out)
}
