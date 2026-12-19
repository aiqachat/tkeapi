/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::common::{
    extract_video_meta, first_non_empty, nonempty_scalar, parse_req_json, unix_secs,
    wrap_id_only_create,
};
use crate::relay::forward::normalize_origin_video_url;
use crate::relay::response_formatter::{
    extract_error_code_from_value, extract_error_message_from_value, extract_raw_status, find_id,
    find_last_frame_url, find_urls, is_cancelled_task_status, parse_raw_status_to_standard,
};
use crate::relay::usage_extractor::normalize_resolution_label;
use serde_json::{json, Value};

pub(super) fn wrap(
    clean: &str,
    raw: &str,
    model: &str,
    request_content: &str,
    is_magi_ark: bool,
) -> String {
    if clean == "/api/v3/contents/generations/tasks" {
        wrap_id_only_create(raw)
    } else {
        wrap_volcengine_query(raw, model, request_content, is_magi_ark)
    }
}

#[derive(serde::Serialize)]
struct VolcengineQueryResponse<'a> {
    id: &'a str,
    model: &'a str,
    status: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
    created_at: i64,
    updated_at: i64,
    service_tier: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    execution_expires_after: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    generate_audio: Option<bool>,
    draft: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    priority: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    output_format: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    safety_identifier: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    framespersecond: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolution: Option<std::borrow::Cow<'a, str>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ratio: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    duration: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    usage: Option<Value>,
}

fn wrap_volcengine_query(
    raw: &str,
    model: &str,
    request_content: &str,
    is_magi_ark: bool,
) -> String {
    let raw = normalize_origin_video_url(raw.to_string());
    let mut v: Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return raw,
    };

    if v.get("id").is_some_and(nonempty_scalar)
        && v.get("status").is_some_and(nonempty_scalar)
        && v.get("service_tier").is_some_and(nonempty_scalar)
        && v.get("object").is_none()
        && v.get("task_id").is_none()
        && v.get("progress").is_none()
        && (!is_magi_ark
            || (v.get("execution_expires_after").is_none()
                && v.get("priority").is_none()
                && v.get("output_format").is_none()
                && v.get("seed").and_then(Value::as_i64).is_none_or(|s| s >= 0)))
    {
        if model.is_empty() || v.get("model").and_then(Value::as_str) == Some(model) {
            return raw;
        }
        v["model"] = json!(model);
        return v.to_string();
    }

    let id = find_id(&v);
    if id.is_empty() {
        return raw;
    }

    let raw_status = extract_raw_status(&v);
    let status = if is_cancelled_task_status(&raw_status) {
        "cancelled"
    } else if raw_status.trim().eq_ignore_ascii_case("expired") {
        "expired"
    } else {
        match parse_raw_status_to_standard(&raw_status) {
            "completed" => "succeeded",
            "failed" => "failed",
            "pending" => "queued",
            _ => "running",
        }
    };

    let now_sec = chrono::Utc::now().timestamp();
    let create_time = unix_secs(&v, &["created_at", "created", "createdAt"]).unwrap_or(now_sec);
    let update_time =
        unix_secs(&v, &["finished_at", "completed_at", "updated_at", "updated"]).unwrap_or(now_sec);

    let req = parse_req_json(request_content);
    let safety_keys: &[&str] = if is_magi_ark {
        &["safety_identifier", "safetyIdentifier"]
    } else {
        &["safety_identifier"]
    };
    let safety_identifier = first_non_empty([&v, &req], safety_keys);
    let bool_audio = |o: &Value| {
        o.get("generate_audio")
            .or_else(|| o.get("generateAudio"))
            .and_then(Value::as_bool)
    };
    let generate_audio = if is_magi_ark {
        (status == "succeeded").then(|| bool_audio(&v)).flatten()
    } else {
        Some(bool_audio(&v).or_else(|| bool_audio(&req)).unwrap_or(true))
    };

    let final_model = if !model.is_empty() {
        model
    } else {
        v.get("model")
            .or_else(|| req.get("model"))
            .and_then(Value::as_str)
            .unwrap_or("")
    };

    let service_tier = v
        .get("service_tier")
        .or_else(|| if is_magi_ark { None } else { req.get("service_tier") })
        .and_then(Value::as_str)
        .unwrap_or("default");
    let draft = v
        .get("draft")
        .or_else(|| if is_magi_ark { None } else { req.get("draft") })
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let (execution_expires_after, priority, output_format) = if is_magi_ark {
        (None, None, None)
    } else {
        (
            Some(
                v.get("execution_expires_after")
                    .or_else(|| req.get("execution_expires_after"))
                    .and_then(Value::as_i64)
                    .unwrap_or(3600),
            ),
            Some(
                v.get("priority")
                    .or_else(|| req.get("priority"))
                    .and_then(Value::as_i64)
                    .unwrap_or(0),
            ),
            Some(
                v.get("output_format")
                    .or_else(|| req.get("output_format"))
                    .and_then(Value::as_str)
                    .unwrap_or("mp4"),
            ),
        )
    };

    let (content, seed, framespersecond, resolution, ratio, duration, usage, error) =
        if status == "succeeded" {
            let meta = extract_video_meta(&v, &req);
            let content = v
                .get("content")
                .cloned()
                .map(|mut c| {
                    if c.get("last_frame_url").is_none() {
                        if let Some(lf) = find_last_frame_url(&v) {
                            c["last_frame_url"] = json!(lf);
                        }
                    }
                    c
                })
                .or_else(|| {
                    let u = v
                        .pointer("/data/0/url")
                        .and_then(Value::as_str)
                        .map(String::from)
                        .or_else(|| find_urls(&v).into_iter().next())?;
                    let mut c = json!({ "video_url": u });
                    if let Some(lf) = find_last_frame_url(&v) {
                        c["last_frame_url"] = json!(lf);
                    }
                    Some(c)
                });

            let res = meta
                .resolution
                .map(normalize_resolution_label)
                .filter(|s| !s.is_empty())
                .map(std::borrow::Cow::Owned)
                .or_else(|| is_magi_ark.then_some(std::borrow::Cow::Borrowed("1080p")));
            let u = (!is_magi_ark).then(|| v.get("usage").cloned()).flatten();

            (
                content,
                meta.seed,
                meta.fps,
                res,
                meta.ratio,
                meta.duration,
                u,
                None,
            )
        } else if status == "failed" || status == "expired" {
            let err = v
                .get("error")
                .filter(|e| !e.is_null())
                .cloned()
                .or_else(|| {
                    (status == "failed").then(|| {
                        let code = extract_error_code_from_value(&v)
                            .unwrap_or_else(|| "generation_failed".to_string());
                        let msg = extract_error_message_from_value(&v)
                            .unwrap_or_else(|| "generation failed".to_string());
                        json!({ "code": code, "message": msg })
                    })
                });
            (None, None, None, None, None, None, None, err)
        } else {
            (None, None, None, None, None, None, None, None)
        };

    let resp = VolcengineQueryResponse {
        id: &id,
        model: final_model,
        status,
        error,
        created_at: create_time,
        updated_at: update_time,
        service_tier,
        execution_expires_after,
        generate_audio,
        draft,
        priority,
        output_format,
        safety_identifier,
        content,
        seed,
        framespersecond,
        resolution,
        ratio,
        duration,
        usage,
    };

    serde_json::to_string(&resp).unwrap_or(raw)
}
