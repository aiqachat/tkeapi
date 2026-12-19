/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::common::{nonempty_scalar, parse_billing_features, unix_ms};
use crate::relay::response_formatter::{
    extract_error_message_from_value, extract_raw_status, find_id, find_urls,
    is_upstream_error_response, parse_raw_status_to_standard,
};
use serde_json::{json, Value};

pub(super) fn wrap(clean: &str, raw: &str, billing_features: &str) -> String {
    if clean == "/tasks" {
        wrap_kling_query(raw, billing_features)
    } else {
        wrap_kling_create(raw)
    }
}

fn kling_status_and_times(v: &Value) -> (&'static str, i64, i64) {
    let status = match parse_raw_status_to_standard(&extract_raw_status(v)) {
        "completed" => "succeeded",
        "in_progress" => "processing",
        "failed" => "failed",
        _ => "submitted",
    };
    let create_time = unix_ms(v, &["created_at", "created", "createdAt"])
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    let update_time = unix_ms(v, &["finished_at", "completed_at", "updated_at", "updated"])
        .unwrap_or(create_time);
    (status, create_time, update_time)
}

#[inline]
fn kling_req_id<'a>(v: &'a Value, fallback: &'a str) -> &'a str {
    v.pointer("/Response/RequestId")
        .or_else(|| v.get("request_id"))
        .or_else(|| v.get("id"))
        .and_then(Value::as_str)
        .unwrap_or(fallback)
}

fn wrap_kling_create(raw: &str) -> String {
    let v: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return raw.to_string(),
    };
    if v.get("code")
        .and_then(Value::as_i64)
        .is_some_and(|c| c != 0)
    {
        return raw.to_string();
    }
    // 已具备纯净新版官方结构则原样返回
    if v.pointer("/data/id").is_some_and(nonempty_scalar)
        && v.pointer("/data/task_id").is_none_or(Value::is_null)
    {
        return raw.to_string();
    }

    if is_upstream_error_response(&v) {
        let msg = extract_error_message_from_value(&v).unwrap_or_else(|| "request failed".to_string());
        return json!({
            "code": 400,
            "message": msg,
            "request_id": kling_req_id(&v, "")
        })
        .to_string();
    }

    let id = find_id(&v);
    if id.is_empty() {
        return raw.to_string();
    }

    let (status, create_time, update_time) = kling_status_and_times(&v);
    let mut data = json!({
        "id": id,
        "status": status,
        "create_time": create_time,
        "update_time": update_time,
    });
    if let Some(ext) = v.get("external_id").and_then(Value::as_str) {
        data["external_id"] = json!(ext);
    }

    json!({
        "code": 0,
        "message": v.get("message").and_then(Value::as_str).unwrap_or("SUCCEED"),
        "request_id": kling_req_id(&v, &id),
        "data": data
    })
    .to_string()
}

/// 一次反序列化计费特征，同时提取输出视频时长与输入参考视频时长（官方字符串格式）
fn parse_kling_billing(billing_features: &str) -> (Option<String>, Option<String>) {
    let bf = parse_billing_features(billing_features);
    let out_dur = bf
        .duration_seconds
        .filter(|&d| d.is_finite() && d > 0.0)
        .map(|d| d.to_string());
    let in_dur = bf
        .video_ref_seconds
        .filter(|&d| d.is_finite() && d > 0.0)
        .map(|d| format!("{:.2}", d));
    (out_dur, in_dur)
}

/// 原地补齐并规范化可灵终态 `usage`（有值即返回，不覆写已有字符串字段，历史数字型转字符串）
fn fill_kling_usage(
    item: &mut serde_json::Map<String, Value>,
    out_dur: Option<&str>,
    in_dur: Option<&str>,
) -> bool {
    if !item.get("usage").is_some_and(Value::is_object) {
        if out_dur.is_none() && in_dur.is_none() {
            return false;
        }
        item.insert("usage".into(), json!({}));
    }
    let Some(u) = item.get_mut("usage").and_then(Value::as_object_mut) else {
        return false;
    };
    let mut changed = false;
    if let Some(n) = u.get("input_duration").and_then(Value::as_f64).filter(|&d| d > 0.0) {
        u.insert("input_duration".into(), json!(format!("{:.2}", n)));
        changed = true;
    } else if let Some(s) = in_dur.filter(|_| u.get("input_duration").is_none()) {
        u.insert("input_duration".into(), json!(s));
        changed = true;
    }
    if let Some(s) = out_dur.filter(|_| u.get("output_duration").is_none()) {
        u.insert("output_duration".into(), json!(s));
        changed = true;
    }
    changed
}

fn wrap_kling_query(raw: &str, billing_features: &str) -> String {
    let mut v: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return raw.to_string(),
    };
    if v.get("code")
        .and_then(Value::as_i64)
        .is_some_and(|c| c != 0)
    {
        return raw.to_string();
    }
    // 已具备可灵官方查询信封：剥离上游 billing 防泄露进价；成功态补齐缺失 outputs[].duration 与 usage
    if v.get("code").and_then(Value::as_i64) == Some(0)
        && v.pointer("/data/0/id").is_some_and(nonempty_scalar)
        && v.pointer("/data/0/task_id").is_none_or(Value::is_null)
    {
        let mut changed = false;
        if let Some(root) = v.as_object_mut() {
            for k in ["tokenhub_usage", "usage", "id", "status", "model", "created_at", "error"] {
                changed |= root.remove(k).is_some();
            }
        }
        if let Some(item) = v.pointer_mut("/data/0").and_then(Value::as_object_mut) {
            changed |= item.remove("billing").is_some();
            if item.get("status").and_then(Value::as_str) == Some("succeeded") {
                let (bf_dur, bf_in_dur) = parse_kling_billing(billing_features);
                if let Some(outputs) = item.get_mut("outputs").and_then(Value::as_array_mut) {
                    for o in outputs.iter_mut().filter_map(Value::as_object_mut) {
                        if o.get("type").and_then(Value::as_str).unwrap_or("video") == "video"
                            && o.get("duration").and_then(Value::as_str).unwrap_or("").is_empty()
                        {
                            o.insert("duration".into(), json!(bf_dur.as_deref().unwrap_or("5")));
                            changed = true;
                        }
                    }
                }
                changed |= fill_kling_usage(item, bf_dur.as_deref(), bf_in_dur.as_deref());
            }
        }
        return if changed { v.to_string() } else { raw.to_string() };
    }

    let id = find_id(&v);
    if id.is_empty() {
        return raw.to_string();
    }

    let (status, create_time, update_time) = kling_status_and_times(&v);
    let message = if status == "failed" {
        extract_error_message_from_value(&v).unwrap_or_default()
    } else {
        String::new()
    };

    let mut item = json!({
        "id": id,
        "status": status,
        "message": message,
        "create_time": create_time,
        "update_time": update_time,
    });
    if status == "succeeded" {
        let (bf_dur, bf_in_dur) = parse_kling_billing(billing_features);
        let duration = bf_dur.as_deref().unwrap_or("5");
        let outputs: Vec<Value> = find_urls(&v)
            .into_iter()
            .enumerate()
            .map(|(idx, u)| {
                json!({
                    "type": "video",
                    "id": if idx == 0 { id.clone() } else { format!("{id}_{idx}") },
                    "url": u,
                    "duration": duration
                })
            })
            .collect();
        item["outputs"] = json!(outputs);
        if let Some(obj) = item.as_object_mut() {
            fill_kling_usage(obj, bf_dur.as_deref(), bf_in_dur.as_deref());
        }
    }
    if let Some(ext) = v.get("external_id").and_then(Value::as_str) {
        item["external_id"] = json!(ext);
    }

    json!({
        "code": 0,
        "message": "SUCCEED",
        "request_id": kling_req_id(&v, &id),
        "data": [item]
    })
    .to_string()
}
