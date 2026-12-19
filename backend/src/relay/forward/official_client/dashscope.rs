/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::common::{parse_billing_features, parse_req_json, unix_secs};
use crate::relay::forward::normalize_origin_video_url;
use crate::relay::response_formatter::{
    extract_error_code_from_value, extract_error_message_from_value, extract_raw_status, find_id,
    find_last_frame_url, find_urls, is_cancelled_task_status, is_upstream_error_response,
    parse_raw_status_to_standard,
};
use serde_json::{json, Value};

pub(super) const VIDEO_CREATE_PATH: &str = "/api/v1/services/aigc/video-generation/video-synthesis";

pub(super) fn wrap(clean: &str, raw: &str, request_content: &str, billing_features: &str) -> String {
    if clean == VIDEO_CREATE_PATH {
        wrap_dashscope_create(raw)
    } else {
        wrap_dashscope_query(raw, request_content, billing_features)
    }
}

fn dashscope_req_id(v: &Value) -> String {
    v.get("request_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map_or_else(|| uuid::Uuid::new_v4().to_string(), str::to_string)
}

fn dashscope_time(v: &Value, ts_keys: &[&str]) -> Option<String> {
    chrono::DateTime::from_timestamp(unix_secs(v, ts_keys)?, 0)
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S.000").to_string())
}

fn dashscope_query_usage(raw_usage: Option<&Value>, req: &Value, billing_features: &str) -> Value {
    let pos = |x: Option<f64>| x.filter(|&d| d.is_finite() && d > 0.0);
    let parse_sr =
        |s: &str| s.trim().trim_end_matches(['p', 'P']).parse::<i64>().ok().filter(|&n| n > 0);
    let non_adaptive = |s: &&str| !s.is_empty() && !s.eq_ignore_ascii_case("adaptive");
    let bf = parse_billing_features(billing_features);
    let param = |k: &str| req.get("parameters").and_then(|p| p.get(k)).or_else(|| req.get(k));
    let param_str = |k: &str| param(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let raw = |k: &str| raw_usage.and_then(|u| u.get(k));
    let raw_f64 = |k: &str| raw(k).and_then(Value::as_f64);

    let video_count = raw("video_count").and_then(Value::as_i64).filter(|&n| n > 0).unwrap_or(1);
    let raw_in = pos(raw_f64("input_video_duration"));
    let in_dur = raw_in.or_else(|| pos(bf.video_ref_seconds)).unwrap_or(0.0);
    let out_dur = pos(raw_f64("output_video_duration"))
        .or_else(|| {
            let r_in = raw_in.unwrap_or(0.0);
            pos(raw_f64("duration")).map(|t| if t > r_in { t - r_in } else { t })
        })
        .or_else(|| pos(bf.duration_seconds))
        .or_else(|| pos(param("duration").and_then(Value::as_f64)))
        .unwrap_or(5.0);
    let fps = pos(raw_f64("fps")).or_else(|| pos(bf.fps)).map_or(24, |f| f.round() as i64);
    let sr = raw("SR")
        .and_then(|v| v.as_f64().map(|f| f.round() as i64).or_else(|| v.as_str().and_then(parse_sr)))
        .filter(|&n| n > 0)
        .or_else(|| bf.resolution.as_deref().and_then(parse_sr))
        .or_else(|| param_str("resolution").and_then(parse_sr))
        .unwrap_or(1080);
    let ratio = raw("ratio")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(non_adaptive)
        .or_else(|| param_str("ratio").filter(non_adaptive))
        .unwrap_or("16:9");

    json!({
        "video_count": video_count,
        "duration": in_dur + out_dur,
        "input_video_duration": in_dur,
        "output_video_duration": out_dur,
        "fps": fps,
        "SR": sr,
        "ratio": ratio,
    })
}

/// 103Token 等百炼渠道走 OpenAI 兼容路由成功态（`status == "completed"`）时，原位补齐完整官方 7 字段 `usage`
pub fn ensure_dashscope_succeeded_usage(
    raw: String,
    request_content: &str,
    billing_features: &str,
) -> String {
    if !raw.contains("\"completed\"") {
        return raw;
    }
    let Ok(mut v) = serde_json::from_str::<Value>(&raw) else {
        return raw;
    };
    if v.get("status").and_then(Value::as_str) != Some("completed") {
        return raw;
    }
    let req = parse_req_json(request_content);
    v["usage"] = dashscope_query_usage(v.get("usage"), &req, billing_features);
    v.to_string()
}

fn wrap_dashscope_create(raw: &str) -> String {
    let Ok(v) = serde_json::from_str::<Value>(raw) else {
        return raw.to_string();
    };
    if v.pointer("/output/task_id")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
    {
        return raw.to_string();
    }
    let request_id = dashscope_req_id(&v);
    if is_upstream_error_response(&v) {
        return json!({
            "request_id": request_id,
            "code": extract_error_code_from_value(&v).unwrap_or_else(|| "InvalidParameter".into()),
            "message": extract_error_message_from_value(&v).unwrap_or_else(|| "request failed".into()),
        })
        .to_string();
    }
    let id = find_id(&v);
    if id.is_empty() {
        return raw.to_string();
    }
    json!({
        "request_id": request_id,
        "output": { "task_id": id, "task_status": "PENDING" }
    })
    .to_string()
}

fn wrap_dashscope_query(raw: &str, request_content: &str, billing_features: &str) -> String {
    let clean_raw = normalize_origin_video_url(raw.to_string());
    let Ok(mut v) = serde_json::from_str::<Value>(&clean_raw) else {
        return clean_raw;
    };
    fn out_fmt(req: &Value) -> &str {
        req.pointer("/parameters/output_format")
            .or_else(|| req.get("output_format"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("mp4")
    }
    if let Some(status) = v
        .pointer("/output/task_status")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !status.eq_ignore_ascii_case("SUCCEEDED") {
            return clean_raw;
        }
        let req = parse_req_json(request_content);
        if let Some(out_obj) = v.get_mut("output").and_then(Value::as_object_mut) {
            out_obj
                .entry("output_format")
                .or_insert_with(|| json!(out_fmt(&req)));
        }
        v["usage"] = dashscope_query_usage(v.get("usage"), &req, billing_features);
        return v.to_string();
    }
    let id = find_id(&v);
    if id.is_empty() {
        return clean_raw;
    }
    let raw_status = extract_raw_status(&v);
    let status = if is_cancelled_task_status(&raw_status) {
        "CANCELED"
    } else {
        match parse_raw_status_to_standard(&raw_status) {
            "completed" => "SUCCEEDED",
            "failed" => "FAILED",
            "pending" => "PENDING",
            _ => "RUNNING",
        }
    };
    let mut output = json!({ "task_id": id, "task_status": status });
    if let Some(st) = dashscope_time(&v, &["created_at", "created", "createdAt"]) {
        output["submit_time"] = json!(st);
    }
    if matches!(status, "SUCCEEDED" | "FAILED" | "CANCELED") {
        if let Some(et) = dashscope_time(&v, &["finished_at", "updated_at", "updated"]) {
            output["end_time"] = json!(et);
        }
    }
    let mut out = json!({ "request_id": dashscope_req_id(&v), "output": output });
    if status == "SUCCEEDED" {
        let req = parse_req_json(request_content);
        if let Some(prompt) = req
            .pointer("/input/prompt")
            .or_else(|| req.get("prompt"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            out["output"]["orig_prompt"] = json!(prompt);
        }
        if let Some(u) = find_urls(&v).into_iter().next() {
            out["output"]["video_url"] = json!(u);
        }
        if let Some(lf) = find_last_frame_url(&v) {
            out["output"]["last_frame_url"] = json!(lf);
        }
        out["output"]["output_format"] = json!(out_fmt(&req));
        out["usage"] = dashscope_query_usage(v.get("usage"), &req, billing_features);
    } else if status == "FAILED" {
        out["output"]["code"] = json!(
            extract_error_code_from_value(&v).unwrap_or_else(|| "InternalError".to_string())
        );
        out["output"]["message"] = json!(
            extract_error_message_from_value(&v).unwrap_or_else(|| "generation failed".to_string())
        );
    }
    out.to_string()
}
