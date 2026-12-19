/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::relay::response_formatter::find_id;
use serde_json::{json, Value};

#[inline]
pub(super) fn nonempty_scalar(v: &Value) -> bool {
    v.as_str().is_some_and(|s| !s.trim().is_empty()) || v.is_i64() || v.is_u64()
}

#[inline]
pub(super) fn first_non_empty<'a>(objs: [&'a Value; 2], keys: &[&str]) -> Option<&'a str> {
    objs.into_iter()
        .flat_map(|o| keys.iter().filter_map(move |k| o.get(*k)?.as_str()))
        .map(str::trim)
        .find(|s| !s.is_empty())
}

#[derive(Default, serde::Deserialize)]
pub(super) struct ParsedBillingFeatures {
    pub(super) duration_seconds: Option<f64>,
    pub(super) video_ref_seconds: Option<f64>,
    pub(super) resolution: Option<String>,
    pub(super) fps: Option<f64>,
}

#[inline]
pub(super) fn parse_billing_features(s: &str) -> ParsedBillingFeatures {
    if s.is_empty() {
        ParsedBillingFeatures::default()
    } else {
        serde_json::from_str(s).unwrap_or_default()
    }
}

#[inline]
pub(super) fn parse_req_json(s: &str) -> Value {
    if s.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(s).unwrap_or(Value::Null)
    }
}

pub(super) struct VideoMeta<'a> {
    pub(super) duration: Option<i64>,
    pub(super) resolution: Option<&'a str>,
    pub(super) ratio: Option<&'a str>,
    pub(super) seed: Option<i64>,
    pub(super) fps: Option<i64>,
}

pub(super) fn extract_video_meta<'a>(v: &'a Value, req: &'a Value) -> VideoMeta<'a> {
    let pos_f64 = |val: &Value| {
        val.as_f64()
            .or_else(|| {
                val.as_str()
                    .and_then(|s| s.trim().trim_end_matches('s').parse::<f64>().ok())
            })
            .filter(|&d| d.is_finite() && d > 0.0)
    };
    let non_empty = |val: &'a Value| val.as_str().map(str::trim).filter(|s| !s.is_empty());
    let valid_ratio = |val: &'a Value| non_empty(val).filter(|s| !s.eq_ignore_ascii_case("adaptive"));

    let duration = v
        .get("duration")
        .and_then(pos_f64)
        .or_else(|| v.pointer("/output/duration").and_then(pos_f64))
        .or_else(|| v.pointer("/usage/output_seconds").and_then(pos_f64))
        .or_else(|| {
            v.pointer("/Response/AigcVideoTask/Output/FileInfos/0/MetaData/Duration")
                .and_then(pos_f64)
        })
        .or_else(|| req.get("duration").and_then(pos_f64))
        .map(|f| f.round() as i64)
        .filter(|&d| d > 0);

    let resolution = v
        .get("resolution")
        .and_then(non_empty)
        .or_else(|| v.pointer("/output/resolution").and_then(non_empty))
        .or_else(|| req.get("resolution").and_then(non_empty));

    let ratio = v
        .get("ratio")
        .and_then(valid_ratio)
        .or_else(|| v.get("aspectRatio").and_then(valid_ratio))
        .or_else(|| v.pointer("/output/aspectRatio").and_then(valid_ratio))
        .or_else(|| req.get("ratio").and_then(valid_ratio))
        .or_else(|| req.get("aspectRatio").and_then(valid_ratio))
        .or_else(|| req.get("aspect_ratio").and_then(valid_ratio));

    let seed = v
        .get("seed")
        .or_else(|| req.get("seed"))
        .and_then(Value::as_i64)
        .filter(|&n| n >= 0);

    let fps = v
        .get("framespersecond")
        .or_else(|| v.get("fps"))
        .and_then(pos_f64)
        .map(|f| f.round() as i64)
        .filter(|&f| f > 0);

    VideoMeta {
        duration,
        resolution,
        ratio,
        seed,
        fps,
    }
}

#[inline]
pub(super) fn unix_ms(v: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|&k| {
        let val = v.get(k)?;
        val.as_i64()
            .filter(|&t| t > 0)
            .map(|t| if t < 10_000_000_000 { t * 1000 } else { t })
            .or_else(|| {
                chrono::DateTime::parse_from_rfc3339(val.as_str()?)
                    .ok()
                    .map(|d| d.timestamp_millis())
            })
    })
}

#[inline]
pub(super) fn unix_secs(v: &Value, keys: &[&str]) -> Option<i64> {
    unix_ms(v, keys).map(|ms| ms / 1000)
}

/// 创建仅返回 `{"id": "..."}` 最小信封（火山方舟 / Sand.ai Ark / MAGI-2 原生共用）
pub(super) fn wrap_id_only_create(raw: &str) -> String {
    let v: Value = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(_) => return raw.to_string(),
    };
    if v.get("error").is_some_and(|e| !e.is_null()) || v.pointer("/Response/Error").is_some() {
        return raw.to_string();
    }
    let id = find_id(&v);
    if id.is_empty() {
        return raw.to_string();
    }
    json!({ "id": id }).to_string()
}
