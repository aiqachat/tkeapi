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
    find_urls, is_cancelled_task_status, parse_raw_status_to_standard,
};
use crate::relay::usage_extractor::normalize_resolution_label;
use serde_json::Value;

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MagiQueryResponse<'a> {
    id: &'a str,
    status: &'a str,
    output: Option<MagiOutput<'a>>,
    error: Option<MagiError>,
    created_at: &'a str,
    safety_identifier: Option<&'a str>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MagiOutput<'a> {
    video_url: String,
    url_expires_at: Option<&'a str>,
    duration: Option<i64>,
    aspect_ratio: Option<&'a str>,
    resolution: Option<String>,
    seed: Option<i64>,
    width: Option<i64>,
    height: Option<i64>,
    media_duration: Option<i64>,
}

#[derive(serde::Serialize)]
struct MagiError {
    code: String,
    message: String,
}

pub(super) fn wrap(clean: &str, raw: &str, request_content: &str) -> String {
    if clean == "/v2/generations" {
        wrap_id_only_create(raw)
    } else {
        wrap_magi_query(raw, request_content)
    }
}

fn wrap_magi_query(raw: &str, request_content: &str) -> String {
    let clean_raw = normalize_origin_video_url(raw.to_string());
    let Ok(v) = serde_json::from_str::<Value>(&clean_raw) else {
        return clean_raw;
    };
    if v.get("id").is_some_and(nonempty_scalar)
        && v.get("createdAt").is_some_and(nonempty_scalar)
        && v.get("status").and_then(Value::as_str).is_some_and(|s| {
            matches!(s, "queued" | "processing" | "succeeded" | "failed" | "canceled")
        })
    {
        return clean_raw;
    }
    let id = find_id(&v);
    if id.is_empty() {
        return clean_raw;
    }
    let raw_status = extract_raw_status(&v);
    let status = if is_cancelled_task_status(&raw_status) {
        "canceled"
    } else {
        match parse_raw_status_to_standard(&raw_status) {
            "completed" => "succeeded",
            "failed" => "failed",
            "pending" => "queued",
            _ => "processing",
        }
    };
    let created_at = v
        .get("createdAt")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            let secs = unix_secs(&v, &["created_at", "created"])
                .unwrap_or_else(|| chrono::Utc::now().timestamp());
            chrono::DateTime::from_timestamp(secs, 0)
                .unwrap_or_default()
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        });
    let req = parse_req_json(request_content);
    let (output, error) = if status == "succeeded" {
        let out = find_urls(&v).into_iter().next().map(|u| {
            let meta = extract_video_meta(&v, &req);
            let resolution = meta
                .resolution
                .map(normalize_resolution_label)
                .filter(|s| !s.is_empty());
            MagiOutput {
                video_url: u,
                url_expires_at: None,
                duration: meta.duration,
                aspect_ratio: meta.ratio,
                resolution,
                seed: meta.seed,
                width: None,
                height: None,
                media_duration: meta.duration,
            }
        });
        (out, None)
    } else if status == "failed" {
        (
            None,
            Some(MagiError {
                code: extract_error_code_from_value(&v)
                    .unwrap_or_else(|| "generation_failed".into()),
                message: extract_error_message_from_value(&v)
                    .unwrap_or_else(|| "generation failed".into()),
            }),
        )
    } else {
        (None, None)
    };
    let resp = MagiQueryResponse {
        id: &id,
        status,
        output,
        error,
        created_at: &created_at,
        safety_identifier: first_non_empty([&v, &req], &["safetyIdentifier", "safety_identifier"]),
    };
    serde_json::to_string(&resp).unwrap_or(clean_raw)
}
