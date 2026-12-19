/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: POST /v1/images/generations
//! OpenAI-compatible image generation endpoint with forward-rule-driven protocol adaptation.

use super::{forward, proxy, router, upstream_headers};
#[cfg(feature = "plugin_volcengine_enhance")]
use crate::api::plugins::{
    apply_volc_enhance_path, link_volcengine_enhance_log, resolve_volc_image_model,
};
use crate::models::ApiToken;
use crate::{
    error::{AppError, AppResult},
    AppState,
};
use axum::{
    extract::{Extension, State},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

/// Content-Type 是否为 multipart/form-data（大小写不敏感的子串匹配，兼容带 boundary）
fn content_type_is_multipart(content_type: Option<&str>) -> bool {
    const MARKER: &[u8] = b"multipart/form-data";
    content_type
        .map(|ct| {
            ct.as_bytes()
                .windows(MARKER.len())
                .any(|w| w.eq_ignore_ascii_case(MARKER))
        })
        .unwrap_or(false)
}

/// 即梦异步受理的 plugin_tag：保留 client_ct + 轮询上下文
fn plugin_tag_jimeng_poll(
    client_ct: &str,
    req_key: &str,
    response_format: &str,
    watermark: bool,
) -> String {
    serde_json::json!({
        "client_ct": client_ct,
        "jimeng_poll": {
            "req_key": req_key,
            "response_format": response_format,
            "watermark": watermark
        }
    })
    .to_string()
}

/// 图片请求里会转发出去的参考图。字符串地址、数组和对象里的非空文本都算。
pub(crate) fn merchant_image_ref_present(value: Option<&serde_json::Value>) -> bool {
    match value {
        Some(serde_json::Value::String(text)) => !text.trim().is_empty(),
        Some(serde_json::Value::Array(items)) => items.iter().any(|item| merchant_image_ref_present(Some(item))),
        Some(serde_json::Value::Object(obj)) => obj.values().any(|item| merchant_image_ref_present(Some(item))),
        _ => false,
    }
}

#[cfg(feature = "commercial_plugins")]
fn apply_merchant_gemini_image_resolution(features: &mut crate::relay::usage_extractor::ExtractedFeatures, merchant_id: i64, target_type: &str, body: &serde_json::Value) {
    if merchant_id == 0 || target_type != "gemini_image" { return; }
    let resolution = [
        "/generationConfig/imageConfig/imageSize",
        "/generationConfig/imageConfig/image_size",
        "/generation_config/image_config/imageSize",
        "/generation_config/image_config/image_size",
    ].into_iter().find_map(|pointer| {
        let value = body.pointer(pointer).filter(|value| value.as_str().is_some_and(|text| !text.trim().is_empty()))?;
        crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": value }))
    });
    if let Some(resolution) = resolution {
        if features.resolution.as_deref() != Some(resolution.as_str()) {
            features.resolution = Some(resolution);
        }
    }
}

#[cfg(feature = "commercial_plugins")]
fn apply_merchant_explicit_pixel_size(features: &mut crate::relay::usage_extractor::ExtractedFeatures, merchant_id: i64, target_type: &str, body: &serde_json::Value) {
    if merchant_id == 0 || !matches!(target_type, "jimeng_image" | "minimax_image") { return; }
    let dimension = |key: &str| {
        let value = body.get(key)?;
        value.as_i64().filter(|n| *n > 0).or_else(|| value.as_f64().filter(|n| n.fract() == 0.0 && *n > 0.0 && *n <= i64::MAX as f64).map(|n| n as i64)).or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok()).filter(|n| *n > 0))
    };
    let parsed = if let (Some(width), Some(height)) = (dimension("width"), dimension("height")) {
        Some((width, height))
    } else if target_type == "jimeng_image" && body.get("width").is_none() && body.get("height").is_none() {
        body.get("size").and_then(|value| value.as_str()).and_then(|size| {
            let (width, height) = size.split_once('x').or_else(|| size.split_once('X')).or_else(|| size.split_once('×')).or_else(|| size.split_once('*'))?;
            let width = width.parse::<i64>().ok()?;
            let height = height.parse::<i64>().ok()?;
            (width > 0 && height > 0).then_some((width, height))
        })
    } else {
        None
    };
    let Some((width, height)) = parsed else { return };
    let size = format!("{width}x{height}");
    if features.size.as_deref() != Some(size.as_str()) {
        features.size = Some(size.clone());
    }
    if let Some(resolution) = crate::relay::usage_extractor::parse_pixel_resolution(&size) {
        let keeps_forwarded_resolution = target_type == "jimeng_image" && body.get("resolution").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty());
        if !keeps_forwarded_resolution && features.resolution.as_deref() != Some(resolution.as_str()) {
            features.resolution = Some(resolution);
        }
    }
}

#[cfg(feature = "commercial_plugins")]
fn merchant_output_count(value: &serde_json::Value) -> Option<i32> {
    let count = value.as_i64().or_else(|| {
        let count = value.as_f64()?;
        (count.is_finite() && count.fract() == 0.0 && (1.0..=100.0).contains(&count)).then_some(count as i64)
    })?;
    (1..=100).contains(&count).then_some(count as i32)
}

#[cfg(feature = "commercial_plugins")]
fn tencent_file_info_image_count(files: &[serde_json::Value]) -> i32 {
    files.iter().filter(|item| {
        let category = item.get("Category").and_then(|value| value.as_str()).unwrap_or("");
        if category.eq_ignore_ascii_case("Audio") || category.eq_ignore_ascii_case("Video") { return false; }
        item.get("Url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.get("Base64").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty())
    }).fold(0i32, |count, _| count.saturating_add(1))
}

#[cfg(feature = "commercial_plugins")]
fn mps_openai_image_count(body: &serde_json::Value) -> i32 {
    ["image", "image_urls"].into_iter().map(|field| body.get(field).map(mps_media_count).unwrap_or(0)).fold(0i32, i32::saturating_add)
}

#[cfg(feature = "commercial_plugins")]
fn mps_media_count(value: &serde_json::Value) -> i32 {
    let one = |item: &serde_json::Value| item.as_str().is_some_and(|text| !text.trim().is_empty()) || item.get("url").or_else(|| item.get("image")).or_else(|| item.get("image_url")).and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.pointer("/image_url/url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty());
    if let Some(items) = value.as_array() {
        items.iter().filter(|item| one(item)).fold(0i32, |count, _| count.saturating_add(1))
    } else if one(value) { 1 } else { 0 }
}

#[cfg(feature = "commercial_plugins")]
fn minimax_subject_reference_count(value: &serde_json::Value) -> i32 {
    let one = |item: &serde_json::Value| item.as_str().is_some_and(|text| !text.trim().is_empty()) || item.get("image_file").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.get("image").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.get("url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty());
    if let Some(items) = value.as_array() {
        items.iter().filter(|item| one(item)).fold(0i32, |count, _| count.saturating_add(1))
    } else if one(value) { 1 } else { 0 }
}

#[cfg(feature = "commercial_plugins")]
fn kling_forwarded_image_count(body: &serde_json::Value) -> Option<i32> {
    if body.get("image_list").is_none() && body.get("subject_image_list").is_none() {
        return None;
    }
    Some(["image", "image_list", "subject_image_list"].into_iter().map(|field| body.get(field).map(media_object_count).unwrap_or(0)).fold(0i32, i32::saturating_add))
}

#[cfg(feature = "commercial_plugins")]
fn media_object_count(value: &serde_json::Value) -> i32 {
    if value.as_str().is_some_and(|text| !text.is_empty()) || value.is_object() {
        return 1;
    }
    value.as_array().map(|items| items.iter().filter(|item| item.as_str().is_some_and(|text| !text.is_empty()) || item.is_object()).fold(0i32, |count, _| count.saturating_add(1))).unwrap_or(0)
}

#[cfg(feature = "commercial_plugins")]
fn media_field_count(value: &serde_json::Value) -> i32 {
    let one = |item: &serde_json::Value| item.as_str().is_some_and(|text| !text.trim().is_empty()) || item.get("url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.get("image_url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.pointer("/image_url/url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty());
    if let Some(items) = value.as_array() {
        items.iter().filter(|item| one(item)).fold(0i32, |count, _| count.saturating_add(1))
    } else if one(value) { 1 } else { 0 }
}

#[cfg(feature = "commercial_plugins")]
fn dashscope_message_image_count(messages: &serde_json::Value) -> i32 {
    let Some(messages) = messages.as_array() else { return 0 };
    let mut count = 0i32;
    for message in messages {
        let Some(content) = message.get("content").and_then(|value| value.as_array()) else { continue };
        for item in content {
            let typed = item.get("type").and_then(|value| value.as_str());
            let image_url = typed == Some("image_url") && item.pointer("/image_url/url").and_then(|value| value.as_str()).is_some_and(|url| !url.is_empty());
            let native = typed.is_none() && item.get("image").and_then(|value| value.as_str()).is_some_and(|url| !url.is_empty());
            if image_url || native { count = count.saturating_add(1); }
        }
    }
    count
}

#[cfg(feature = "commercial_plugins")]
fn gemini_part_is_image(part: &serde_json::Value) -> bool {
    let blob_is_image = |blob: &serde_json::Value| match blob.get("mime_type").or_else(|| blob.get("mimeType")).and_then(|mime| mime.as_str()) {
        Some(mime) => mime.to_ascii_lowercase().contains("image"),
        None => true,
    };
    part.get("inline_data").or_else(|| part.get("inlineData")).is_some_and(blob_is_image)
        || part.get("file_data").or_else(|| part.get("fileData")).is_some_and(|blob| blob.get("mime_type").or_else(|| blob.get("mimeType")).and_then(|mime| mime.as_str()).is_some_and(|mime| mime.to_ascii_lowercase().contains("image")))
}

#[cfg(feature = "commercial_plugins")]
fn gemini_input_image_count(input: &serde_json::Value) -> i32 {
    let mut count = 0i32;
    let mut add = |item: &serde_json::Value| {
        let kind = item.get("type").and_then(|value| value.as_str());
        if kind.is_some_and(|kind| kind == "image" || kind == "image_url") || gemini_part_is_image(item) {
            count = count.saturating_add(1);
        }
    };
    if let Some(items) = input.as_array() {
        for item in items { add(item); }
    } else if input.is_object() {
        add(input);
    }
    count
}

#[cfg(feature = "commercial_plugins")]
fn gemini_contents_image_count(body: &serde_json::Value) -> Option<i32> {
    let contents = body.get("contents")?;
    let mut count = 0i32;
    let mut add_content = |item: &serde_json::Value| {
        if let Some(parts) = item.get("parts").or_else(|| item.get("Parts")) {
            if let Some(parts) = parts.as_array() {
                for part in parts {
                    if gemini_part_is_image(part) { count = count.saturating_add(1); }
                }
            } else if gemini_part_is_image(parts) {
                count = count.saturating_add(1);
            }
        } else if gemini_part_is_image(item) {
            count = count.saturating_add(1);
        }
    };
    if let Some(items) = contents.as_array() {
        for item in items { add_content(item); }
    } else if contents.is_object() {
        add_content(contents);
    } else {
        return None;
    }
    Some(count)
}

#[cfg(feature = "commercial_plugins")]
fn tencent_enhance_prompt_enabled(body: &serde_json::Value) -> bool {
    if let Some(value) = body.get("EnhancePrompt").and_then(|value| value.as_str()) {
        return value.eq_ignore_ascii_case("enabled");
    }
    let Some(value) = body.get("prompt_extend").or_else(|| body.get("enhance_prompt")) else { return false };
    value.as_bool().unwrap_or(false) || value.as_str() == Some("true") || value.as_str().is_some_and(|text| text.eq_ignore_ascii_case("enabled"))
}

#[cfg(feature = "commercial_plugins")]
fn apply_merchant_image_vendor_resolution(features: &mut crate::relay::usage_extractor::ExtractedFeatures, merchant_id: i64, target_type: &str, body: &serde_json::Value, interactions: bool) {
    if merchant_id == 0 { return; }
    if target_type == "volcengine_image" && body.get("n").is_some() {
        let count = body.get("n").and_then(|value| value.as_i64().or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))).unwrap_or(1).clamp(1, 15) as i32;
        if features.image_count != Some(count) {
            features.image_count = Some(count);
        }
    }
    if target_type == "tencent_vod_image" && !features.prompt_extend && tencent_enhance_prompt_enabled(body) {
        features.prompt_extend = true;
    }
    if target_type == "jimeng_image" {
        if let Some(urls) = body.get("image_urls") {
            let count = media_field_count(urls).max(body.get("images").map(media_field_count).unwrap_or(0));
            if count > features.image_ref_count.unwrap_or(0) {
                features.image_ref_count = Some(count);
                features.has_image_ref = true;
            }
        }
    }
    if target_type == "minimax_image" {
        if let Some(refs) = body.get("subject_reference").filter(|value| !value.is_null()) {
            let count = minimax_subject_reference_count(refs);
            if count != features.image_ref_count.unwrap_or(0) {
                features.image_ref_count = (count > 0).then_some(count);
                features.has_image_ref = count > 0;
            }
        }
    }
    if target_type == "kling" {
        if let Some(count) = kling_forwarded_image_count(body) {
            if count != features.image_ref_count.unwrap_or(0) {
                features.image_ref_count = (count > 0).then_some(count);
                features.has_image_ref = count > 0;
            }
        }
        if let Some(count) = crate::relay::proxy::merchant_kling_series_output_count(body) {
            if features.image_count != Some(count) {
                features.image_count = Some(count);
            }
        }
    }
    if target_type == "tencent_vod_image" {
        if let Some(count) = body.pointer("/OutputConfig/OutputImageCount").and_then(merchant_output_count) {
            if features.image_count != Some(count) {
                features.image_count = Some(count);
            }
        }
        let sent = if body.get("OutputConfig").is_some() {
            body.pointer("/OutputConfig/OutputImageCount").and_then(|value| value.as_i64())
        } else {
            body.get("n").and_then(|value| value.as_i64())
        };
        if let Some(count) = sent.and_then(|count| i32::try_from(count).ok()) {
            if count > features.image_count.unwrap_or(0) {
                features.image_count = Some(count);
            }
        }
    }
    if target_type == "tencent_vod_image" {
        if let Some(files) = body.get("FileInfos").and_then(|value| value.as_array()) {
            let count = tencent_file_info_image_count(files);
            if count > 0 || files.is_empty() {
                if count != features.image_ref_count.unwrap_or(0) {
                    features.image_ref_count = (count > 0).then_some(count);
                    features.has_image_ref = count > 0;
                }
            }
        }
    }
    if matches!(target_type, "tencent_mps_create_image" | "tencent_mps_image") && body.get("InputInfo").is_none() && (target_type != "tencent_mps_create_image" || body.get("ImageTask").is_none()) {
        let count = mps_openai_image_count(body);
        if count > features.image_ref_count.unwrap_or(0) {
            features.image_ref_count = Some(count);
            features.has_image_ref = true;
        }
    }
    if target_type == "tencent_tokenhub_v35_image" {
        if let Some(messages) = body.get("messages").filter(|value| value.as_array().is_some()) {
            let count = dashscope_message_image_count(messages);
            if count > features.image_ref_count.unwrap_or(0) {
                features.image_ref_count = Some(count);
                features.has_image_ref = true;
            }
        }
    }
    if target_type == "dashscope_image" {
        if body.get("input").is_some() {
            let count = body.pointer("/input/messages").map(dashscope_message_image_count).unwrap_or(0);
            if count > features.image_ref_count.unwrap_or(0) {
                features.image_ref_count = Some(count);
                features.has_image_ref = true;
            }
        } else if body.get("messages").and_then(|value| value.as_array()).is_some() {
            let count = dashscope_message_image_count(&body["messages"]);
            features.image_ref_count = (count > 0).then_some(count);
            features.has_image_ref = count > 0;
        }
    }
    if target_type == "gemini_image" {
        if let Some(count) = body.pointer("/generationConfig/candidateCount").or_else(|| body.pointer("/generationConfig/candidate_count")).or_else(|| body.pointer("/generation_config/candidateCount")).or_else(|| body.pointer("/generation_config/candidate_count")).and_then(merchant_output_count) {
            if features.image_count != Some(count) {
                features.image_count = Some(count);
            }
        }
        let explicit = body.pointer("/generationConfig/candidateCount").or_else(|| body.pointer("/generationConfig/candidate_count")).or_else(|| body.pointer("/generation_config/candidateCount")).or_else(|| body.pointer("/generation_config/candidate_count"));
        let sent = explicit.and_then(|value| value.as_i64()).or_else(|| explicit.is_none().then(|| body.get("n")).flatten().and_then(|value| value.as_i64()).filter(|count| *count > 1));
        if let Some(count) = sent.and_then(|count| i32::try_from(count).ok()) {
            if count > features.image_count.unwrap_or(0) {
                features.image_count = Some(count);
            }
        }
    }
    if target_type == "gemini_image" && interactions {
        if let Some(resolution) = body.pointer("/response_format/image_size").or_else(|| body.pointer("/response_format/imageSize")).and_then(|value| crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": value }))) {
            if features.resolution.as_deref() != Some(resolution.as_str()) {
                features.resolution = Some(resolution);
            }
        }
    }
    if target_type == "gemini_image" && interactions {
        if let Some(count) = body.get("input").map(gemini_input_image_count) {
            features.image_ref_count = (count > 0).then_some(count);
            features.has_image_ref = count > 0;
        }
    }
    if target_type == "gemini_image" && !(interactions && body.get("input").is_some()) {
        if let Some(count) = gemini_contents_image_count(body) {
            features.image_ref_count = (count > 0).then_some(count);
            features.has_image_ref = count > 0;
        }
    }
    if target_type == "dashscope_image" && body.get("input").is_some() {
        if let Some(count) = body.pointer("/parameters/n").and_then(merchant_output_count) {
            if features.image_count != Some(count) {
                features.image_count = Some(count);
            }
        }
        if let Some(count) = body.pointer("/parameters/n").and_then(|value| value.as_i64()).and_then(|count| i32::try_from(count).ok()) {
            if count > features.image_count.unwrap_or(0) {
                features.image_count = Some(count);
            }
        }
    } else if target_type == "dashscope_image" {
        if let Some(count) = body.get("n").and_then(|value| value.as_i64()).and_then(|count| i32::try_from(count).ok()) {
            if count > features.image_count.unwrap_or(0) {
                features.image_count = Some(count);
            }
        }
    }
    if target_type == "dashscope_image" && body.get("input").is_some() {
        if let Some(size) = body.pointer("/parameters/size").and_then(|value| value.as_str()).map(str::trim).filter(|size| !size.is_empty()) {
            if crate::relay::usage_extractor::parse_pixel_resolution(size).is_some() && features.size.as_deref() != Some(size) {
                features.size = Some(size.to_owned());
            }
        }
    }
    if target_type == "apimart" {
        let size_is_k = body.get("size").and_then(|value| value.as_str()).is_some_and(|size| size.trim().to_lowercase().ends_with('k'));
        if size_is_k {
            if let Some(ratio) = body.get("ratio").and_then(|value| value.as_str()).map(str::trim).filter(|ratio| !ratio.is_empty()) {
                if features.size.as_deref() != Some(ratio) {
                    features.size = Some(ratio.to_owned());
                }
            }
        }
    }
    if target_type == "tencent_mps_create_image" && body.get("InputInfo").is_none() && body.get("ImageTask").is_none() {
        if let Some(size) = body.get("size").and_then(|value| value.as_str()).map(str::trim).filter(|size| !size.is_empty() && !size.contains(':') && !size.contains(['k', 'K'])) {
            if crate::relay::usage_extractor::parse_pixel_resolution(size).is_some() && features.size.as_deref() != Some(size) {
                features.size = Some(size.to_owned());
            }
        }
    }
    let resolution = if target_type == "tencent_vod_image" {
        body.pointer("/OutputConfig/Resolution").and_then(|value| crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": value }))).or_else(|| {
            let root = body.get("resolution").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty());
            let size_k = body.get("size").and_then(|value| value.as_str()).is_some_and(|text| text.contains(['k', 'K']));
            let held_by_pixels = features.size.as_deref().and_then(crate::relay::usage_extractor::parse_pixel_resolution).is_some_and(|tier| features.resolution.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(&tier)));
            (body.get("OutputConfig").is_none() && !root && !size_k && !held_by_pixels).then_some("1k".to_string())
        })
    } else if target_type == "volcengine_image" {
        if body.get("size").is_none() {
            body.get("resolution").and_then(|value| value.as_str()).filter(|size| !size.is_empty()).or(Some("2k")).and_then(crate::relay::usage_extractor::parse_pixel_resolution)
        } else {
            body.get("size").and_then(|value| value.as_str()).and_then(crate::relay::usage_extractor::parse_pixel_resolution)
        }
    } else if target_type == "dashscope_image" && body.get("input").is_some() {
        body.pointer("/parameters/size").and_then(|value| value.as_str()).and_then(crate::relay::usage_extractor::parse_pixel_resolution)
    } else if target_type == "dashscope_image" {
        body.get("size").and_then(|value| value.as_str()).and_then(crate::relay::usage_extractor::parse_pixel_resolution)
    } else if target_type == "tencent_mps_create_image" && body.get("InputInfo").is_none() && body.get("ImageTask").is_none() {
        let pixel = body.get("size").and_then(|value| value.as_str()).map(str::trim).filter(|size| !size.is_empty() && !size.contains(':') && !size.contains(['k', 'K'])).and_then(crate::relay::usage_extractor::parse_pixel_resolution);
        if pixel.is_some() {
            pixel
        } else {
            let sent = body.get("resolution").and_then(|value| value.as_str()).map(str::trim).filter(|text| !text.is_empty()).or_else(|| body.get("size").and_then(|value| value.as_str()).map(str::trim).filter(|text| text.contains(['k', 'K']))).unwrap_or("1k");
            let held_by_pixels = features.size.as_deref().and_then(crate::relay::usage_extractor::parse_pixel_resolution).is_some_and(|tier| features.resolution.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(&tier)));
            if held_by_pixels { None } else { crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": sent })) }
        }
    } else if target_type == "tencent_mps_create_image" {
        body.pointer("/ImageTask/CreateImageConfig/Resolution").and_then(|value| crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": value })))
    } else if target_type == "kling" && body.get("resolution").is_none() {
        let sent = body.get("size").and_then(|value| value.as_str()).map(str::trim).filter(|text| !text.is_empty()).unwrap_or("1k");
        let held_by_pixels = features.size.as_deref().and_then(crate::relay::usage_extractor::parse_pixel_resolution).is_some_and(|tier| features.resolution.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(&tier)));
        if held_by_pixels { None } else { crate::relay::usage_extractor::parse_pixel_resolution(sent) }
    } else if target_type == "tencent_mps_image" && body.get("InputInfo").is_none() {
        body.get("resolution").or_else(|| body.get("Resolution")).and_then(|value| crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": value }))).or_else(|| {
            let held_by_pixels = features.size.as_deref().and_then(crate::relay::usage_extractor::parse_pixel_resolution).is_some_and(|tier| features.resolution.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(&tier)));
            if held_by_pixels { None } else { Some("1k".to_string()) }
        })
    } else if target_type == "tencent_mps_image" {
        body.pointer("/ImageTask/AiTryOnConfig/Resolution").and_then(|value| crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": value })))
    } else if matches!(target_type, "openai" | "gpt" | "tencent_tokenhub_image" | "tencent_tokenhub_v35_image") {
        let held_by_pixels = features.size.as_deref().and_then(crate::relay::usage_extractor::parse_pixel_resolution).is_some_and(|tier| features.resolution.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(&tier)));
        if held_by_pixels { None } else { body.get("size").and_then(|value| value.as_str()).and_then(crate::relay::usage_extractor::parse_pixel_resolution) }
    } else {
        None
    };
    let Some(resolution) = resolution else { return };
    let pixel_size = target_type == "tencent_mps_create_image"
        && body.get("InputInfo").is_none()
        && body.get("ImageTask").is_none()
        && body.get("size").and_then(|value| value.as_str()).is_some_and(|size| {
            let size = size.trim();
            !size.is_empty() && !size.contains(':') && !size.contains(['k', 'K']) && crate::relay::usage_extractor::parse_pixel_resolution(size).is_some()
        });
    if !pixel_size && matches!(target_type, "tencent_mps_image" | "tencent_mps_create_image") && resolution.to_ascii_lowercase().ends_with('k') && features.size.as_deref() != Some(resolution.as_str()) {
        features.size = Some(resolution.clone());
    }
    if features.resolution.as_deref() != Some(resolution.as_str()) {
        features.resolution = Some(resolution);
    }
}

/// 从 multipart/form-data 请求中解析字段为 JSON 对象。
/// - text 字段：尝试解析为 JSON 原始值（数值/布尔/null），失败则作为字符串
/// - file 字段（image/mask 等）：读取字节 → base64 编码 → `data:{mime};base64,{data}` 格式
async fn parse_multipart_to_json(
    state: Arc<AppState>,
    parts: axum::http::request::Parts,
    body: axum::body::Body,
) -> Result<serde_json::Value, AppError> {
    use axum::extract::FromRequest;
    use base64::Engine;
    let request = axum::http::Request::from_parts(parts, body);
    let mut multipart = axum::extract::Multipart::from_request(request, &state)
        .await
        .map_err(|e| AppError::BadRequest(format!("Failed to parse multipart: {}", e)))?;
    let mut map = serde_json::Map::new();
    while let Some(field) = multipart.next_field().await.unwrap_or(None) {
        let name = field.name().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let value = if field.file_name().is_some() {
            // 文件字段：转为 base64 data URI，与 collect_urls 兼容
            let mime = field
                .content_type()
                .unwrap_or("application/octet-stream")
                .to_string();
            let data = field.bytes().await.map_err(|e| {
                AppError::BadRequest(format!("Failed to read file field '{}': {}", name, e))
            })?;

            // 尝试读取为 UTF-8 字符串以判定是否已是 Base64 或 Data URI，避免发生二次编码
            let data_uri = std::str::from_utf8(&data)
                .ok()
                .map(|s| s.trim())
                .and_then(|s| {
                    if s.starts_with("data:") && s.contains(";base64,") {
                        Some(s.to_string())
                    } else if !s.is_empty()
                        && s.chars().all(|c| {
                            c.is_ascii_alphanumeric()
                                || c == '+'
                                || c == '/'
                                || c == '='
                                || c.is_ascii_whitespace()
                        })
                        && base64::engine::general_purpose::STANDARD.decode(s).is_ok()
                    {
                        Some(format!("data:{};base64,{}", mime, s))
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&data);
                    format!("data:{};base64,{}", mime, b64)
                });
            serde_json::Value::String(data_uri)
        } else {
            // text 字段：尝试解析为 JSON 原始值（数值/布尔/null），失败则保留字符串
            let text = field.text().await.map_err(|e| {
                AppError::BadRequest(format!("Failed to read field '{}': {}", name, e))
            })?;
            serde_json::from_str::<serde_json::Value>(&text)
                .unwrap_or(serde_json::Value::String(text))
        };
        // 支持同名字段（文件或文本，如多个 image[]）合并为数组
        if let Some(existing) = map.remove(&name) {
            let mut arr = match existing {
                serde_json::Value::Array(a) => a,
                v => vec![v],
            };
            arr.push(value);
            map.insert(name, serde_json::Value::Array(arr));
        } else {
            map.insert(name, value);
        }
    }
    Ok(serde_json::Value::Object(map))
}

pub async fn image_generations(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
    mut request: axum::http::Request<axum::body::Body>,
) -> AppResult<Response> {
    let req_start = std::time::Instant::now();
    let raw_path = uri.path();
    // 只把这个编辑别名收成生图入口。其余路径原样交给转发规则。
    let request_path = if raw_path == "/v1/images/edits" {
        "/v1/images/generations"
    } else {
        raw_path
    };

    let log_id =
        upstream_headers::resolve_request_log_id_with_headers(request.headers(), Some("图片"));

    // 根据 Content-Type 统一解析请求体为 JSON（兼容 application/json 和 multipart/form-data）
    let is_multipart = content_type_is_multipart(
        request
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
    );
    let header_rf = request
        .headers()
        .get("x-response-format")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let mut ext_req = request.extensions_mut().remove::<super::RawRequestContent>();
    let mut body: serde_json::Value = if let Some(super::RawRequestContent(_, parsed)) = &mut ext_req {
        std::mem::take(parsed)
    } else if is_multipart {
        let (parts, body) = request.into_parts();
        parse_multipart_to_json(state.clone(), parts, body).await?
    } else {
        let bytes = axum::body::to_bytes(request.into_body(), 50 * 1024 * 1024)
            .await
            .map_err(|e| AppError::BadRequest(format!("Failed to read request body: {}", e)))?;
        serde_json::from_slice(&bytes)
            .map_err(|e| AppError::BadRequest(format!("Invalid JSON: {}", e)))?
    };
    let user_rf = body["response_format"]
        .as_str()
        .map(str::to_string)
        .or(header_rf);

    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(unused_mut))]
    let mut model_opt = body["model"]
        .as_str()
        .or_else(|| body["model_name"].as_str())
        .map(|s| s.to_string());

    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(unused_mut))]
    let mut category = "图片";
    let mut db_model = None;

    #[cfg(feature = "plugin_volcengine_enhance")]
    if model_opt.is_none() {
        if let Some(model_data) = resolve_volc_image_model(&state, &token, raw_path).await? {
            model_opt = Some(model_data.model_id.clone());
            db_model = Some(model_data);
            category = "媒体工具";
        }
    }

    let model_str = model_opt
        .ok_or_else(|| AppError::BadRequest("Missing required parameter: model".to_string()))?;

    body["model"] = serde_json::json!(model_str);

    let request_content_str = ext_req.map(|r| r.0).unwrap_or_else(|| {
        proxy::sanitize_base64(&serde_json::to_string(&body).unwrap_or_default())
    });
    let model = model_str.as_str();
    // 1. Token 模型权限校验（渠道选择前快速拦截）
    proxy::check_model_permission(&state, &token, model, request_path, Some(category)).await?;

    let ctx = proxy::get_user_context(&state, &token.user_id, token.team_id).await?;
    proxy::require_merchant_pricing(&ctx)?;

    // 循环外一次性提取请求体基础特征，供路由分辨率/分场景映射与计费结算复用（避免 HA 切渠与计费阶段重复扫描大体积 body）
    let base_req_features = crate::relay::usage_extractor::extract_request_features(&body);

    // 2. 渠道选择 + HA failover（仅插件开且令牌 HA 开才切换）
    let mut ha = crate::relay::ha::HaAttempt::begin(&state, token.high_availability, req_start).await;
    let mut billing_rule_cache = None;
    let mut access_cache = None;

    while ha.cont() {
        let attempt_start = std::time::Instant::now();
        let mut ha_pool = ha.init_pool();
        let channel = match proxy::select_channel_with_db(
            &state,
            &token,
            model,
            &ctx,
            request_path,
            db_model.as_ref(),
            &ha.exclude_aids,
            !ha.had_upstream,
            Some(category),
            &mut ha_pool,
        )
        .await
        {
            Ok(c) => {
                ha.note_pool(ha_pool);
                ha.on_channel(&c);
                c
            }
            Err(e) => {
                // 已有上游错误则保留上游文案；否则 e 已按 log_miss 落库（No available channels）
                ha.note_pool(ha_pool);
                ha.on_select_err(e);
                break;
            }
        };

        // 3. 预扣费检查（带 channel 精确匹配同名模型的预扣费金额，同时复用基准 Model）
        // 余额不足等不可 failover，必须 break（不可 ? 直接退出 HA 环，以免跳过 finish）
        let (pre_deduction, resolved_cat) = match proxy::check_access_with_model(
            &state,
            &token,
            model,
            &ctx,
            Some("图片"),
            &channel,
            db_model.as_ref(),
            &mut access_cache,
            &mut billing_rule_cache,
        )
        .await
        {
            Ok((pre, m, cat)) => {
                if db_model.is_none() {
                    db_model = m;
                }
                (pre, cat)
            }
            Err(e) => {
                if ha.retry_channel_quota(&channel, &e) {
                    continue;
                }
                ha.on_access_err(e);
                break;
            }
        };

        let is_stream = body["stream"].as_bool().unwrap_or(false);

        // 解析转发规则（复用 db_model 避免重查 models 表）
        let mut resolved = match forward::resolve_or_infer_forward(
            &state,
            &token,
            &channel,
            model,
            &resolved_cat,
            request_path,
            raw_path,
            db_model.as_ref(),
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                ha.on_access_err(e);
                break;
            }
        };
        forward::apply_channel_provider(&mut resolved, &channel);
        if let Err(e) = resolved.check_merchant_access(&channel, ctx.merchant_id) {
            ha.on_access_err(e);
            break;
        }
        #[cfg(feature = "plugin_volcengine_enhance")]
        if resolved.target_type == "volcengine_media_enhance" {
            apply_volc_enhance_path(&mut resolved, model);
        }

        // 如果转发规则类型为 gpt, openai 或 apimart，上游路径直接与用户请求路径保持一致
        if resolved.target_type == "gpt"
            || resolved.target_type == "openai"
            || resolved.target_type == "apimart"
        {
            resolved.upstream_path = raw_path.to_string();
        }
        let is_stream =
            is_stream || resolved.upstream_path.contains("streamGenerateContent");
        forward::apply_gemini_stream_path(&mut resolved, raw_path, uri.query(), is_stream);

        // 查询计费规则（同 billing_rule_id 复用，供前置版本门禁与 spawn 内计费阶段使用）
        let mut db_rule =
            proxy::get_model_billing_rule(&state, db_model.as_ref(), &mut billing_rule_cache)
                .await
                .cloned();

        // 转发规则参数校验与版本启用门禁（前置快速拦截，避免无效的图片下载与资损）
        if let Err(err_msg) = forward::constraints::validate_and_adjust_image_request(&resolved, &mut body)
            .and_then(|()| {
                crate::relay::pricing::requests::check_tool_version_enabled(
                    db_rule.as_ref(),
                    base_req_features.tool_version.as_deref(),
                )
            })
        {
            proxy::record_error_log(
                &state,
                &token,
                Some(&channel),
                model,
                400,
                raw_path,
                &resolved_cat,
                &err_msg,
            )
            .await;
            ha.on_access_err(AppError::BadRequest(err_msg));
            break;
        }

        // 模型映射：置于前置校验之后（400 拦截免算），复用循环外预提取的 base_req_features
        let (mut resolved_model, mut mapping_source) = router::resolve_model_with_features(
            &channel,
            model,
            db_model.as_ref(),
            &base_req_features,
        );

        // 【一条日志原则】在耗时的参数转换（含图片下载转 base64）之前预记录日志，用户立即可见"处理中"状态
        let ep = format!(
            "{}|{}",
            raw_path,
            resolved.upstream_path.replace("${model}", &resolved_model)
        );
        let preferred_base =
            super::domain_pool::preferred_base_url(&channel.base_url, &channel.backup_base_urls);
        let initial_url = forward::build_upstream_url(
            &preferred_base,
            &resolved,
            &resolved_model,
            &channel.api_key,
        );
        if ha.pending_log_id.is_none() {
            match proxy::record_pending_log(proxy::PendingLog {
                    state: &state,
                    token: &token,
                    model,
                    endpoint: &ep,
                    is_stream: if is_stream { 1 } else { 0 },
                    request_content: Some(&request_content_str),
                    upstream_url: Some(&initial_url),
                    channel: &channel,
                    // 仅 multipart/form-data 提交时记录 client_ct；常规 JSON 保持 NULL（前端图片日志默认按 application/json 展示）
                    plugin_tag: is_multipart.then_some(r#"{"client_ct":"multipart/form-data"}"#),
                    category: Some(resolved_cat.as_str()),
                    db_model: db_model.as_ref(),
                    billing_rule: db_rule.as_ref(),
                    forward_eid: Some(&resolved.eid),
                    requested_log_id: Some(&log_id),
                    task_id: None,
                    inflight_seq: proxy::take_inflight_seq(&mut access_cache),
                })
                .await {
                Ok(id) => ha.set_pending(Some(id)),
                Err(e) => { ha.on_access_err(e); break; }
            }
            #[cfg(feature = "plugin_volcengine_enhance")]
            if resolved.target_type == "volcengine_media_enhance" {
                if let Some(pk) = ha.pending_log_id {
                    link_volcengine_enhance_log(&state, pk).await;
                }
            }
        } else if let Some(id) = ha.pending_log_id {
            if let Err(e) = proxy::sync_fallback_pending_holds(&state, &token, id, &channel, &mut access_cache).await {
                ha.on_access_err(e);
                break;
            }
        }

        // 【连接保护】参数转换+上游请求+计费放独立 task，客户端断开后仍能完成
        let pending_log_id = ha.pending_log_id;
        let timeout_ctx = ha.timeout_ctx();
        let fail_buf = ha.buf();

        let result_rx = super::spawn_protected(&state, &ha, {
            let (state, token, mut channel, ctx) = (state.clone(), token.clone(), channel.clone(), ctx.clone());
            let (model, raw_path, resolved_cat, ep) = (model.to_string(), raw_path.to_string(), resolved_cat.clone(), ep.clone());
            let (body, request_content_str, db_model, user_rf, base_req_features) = (body.clone(), request_content_str.clone(), db_model.clone(), user_rf.clone(), base_req_features.clone());
            async move {
                let (pre_deduct_gift, pre_deduction) = proxy::pre_deduct_or_intercept(
                    &state,
                    &token,
                    &channel,
                    &model,
                    pre_deduction,
                    &ep,
                    req_start,
                    if is_stream { 1 } else { 0 },
                    &request_content_str,
                    &request_content_str,
                    None,
                    pending_log_id,
                    db_model.as_ref(),
                    Some(resolved_cat.as_str()),
                    ctx.merchant_id,
                )
                .await?;

                // 参数转换（含图片并发下载转 base64，耗时操作）
                let mut upstream_body: serde_json::Value = forward::transform_request_body(
                    &resolved,
                    &resolved_model,
                    &body,
                    &resolved_cat,
                    db_rule.as_ref(),
                    Some(&state.http_client),
                )
                .await;
                let mut features = if resolved.image_options && resolved.auto_downgrade {
                    crate::relay::usage_extractor::features_from_values(
                        Some(&body),
                        Some(&upstream_body),
                        None,
                    )
                } else {
                    crate::relay::usage_extractor::features_from_pre_extracted(
                        base_req_features,
                        Some(&upstream_body),
                        None,
                    )
                };
                router::align_sent_model(
                    &channel,
                    &model,
                    db_model.as_ref(),
                    &features,
                    &mut upstream_body,
                    &mut resolved_model,
                    &mut mapping_source,
                );
                // 可灵动态路径：根据请求体内容调整实际端点（generations/multi-image2image）
                forward::resolve_kling_dynamic_path(&mut resolved, &upstream_body);
                let url = forward::build_upstream_url(
                    &preferred_base,
                    &resolved,
                    &resolved_model,
                    &channel.api_key,
                );
                // 动态路径可能变更（可灵/GPT），重建 ep 确保计费日志 endpoint 准确
                let ep = format!(
                    "{}|{}",
                    raw_path,
                    resolved.upstream_path.replace("${model}", &resolved_model)
                );
                let is_openai_compat = body.get("model_name").is_none();
                let jimeng_poll_tag = resolved.target_type.starts_with("jimeng_").then(|| {
                    plugin_tag_jimeng_poll(
                        if is_multipart { "multipart/form-data" } else { "application/json" },
                        upstream_body["req_key"].as_str().unwrap_or(&model),
                        body["response_format"].as_str().unwrap_or(""),
                        body["watermark"].as_bool().unwrap_or(false),
                    )
                });

                // 上游 Content-Type 与客户端一致透传（不再因 gpt+图片强制改写）
                crate::relay_debug!(
                    "[Image] 目标类型={} URL={}",
                    resolved.target_type,
                    forward::mask_key_in_string(&url, &channel.api_key)
                );

                let use_multipart =
                    is_multipart && forward::supports_multipart_edits(&resolved.target_type);
                let upstream_bytes = if use_multipart {
                    axum::body::Bytes::new()
                } else {
                    forward::prepare_request_auth_bytes(&resolved, &channel.api_key, &mut upstream_body)
                };
                // multipart 参考图仅下载解码一次，多域名切域时按分片零拷贝重建表单
                let edits_parts = if use_multipart {
                    Some(forward::prepare_edits_multipart(Some(&state.http_client), &upstream_body).await)
                } else {
                    None
                };
                let upstream_body_str = proxy::sanitize_base64(&upstream_body.to_string());

                // 流式不加总超时；备渠在 send 前按剩余墙钟预算收紧；多域名预设自动容灾切域
                let (hit_base, _, upstream_resp) = match super::domain_pool::send_ha(
                    &channel,
                    timeout_ctx,
                    is_stream,
                    ctx.merchant_id,
                    &fail_buf,
                    |base_url| {
                        let req_url = forward::build_upstream_url(
                            base_url,
                            &resolved,
                            &resolved_model,
                            &channel.api_key,
                        );
                        let builder = if let Some(parts) = &edits_parts {
                            forward::build_auth_headers(&resolved, &channel.api_key, true)
                                .iter()
                                .fold(
                                    super::outbound_request(
                                        &channel,
                                        reqwest::Method::POST,
                                        &req_url,
                                    ),
                                    |b, (k, v)| b.header(k.as_str(), v.as_str()),
                                )
                                .multipart(parts.to_form())
                        } else {
                            let mut b = super::outbound_request(
                                &channel,
                                reqwest::Method::POST,
                                &req_url,
                            )
                            .header("Content-Type", "application/json");
                            if let Some(rf) = user_rf.as_deref() {
                                b = b.header("x-response-format", rf);
                            }
                            forward::apply_request_auth_bytes(
                                b,
                                &resolved,
                                &channel.api_key,
                                upstream_bytes.clone(),
                                base_url,
                            )
                        };
                        (req_url, crate::services::http_client::with_timeout_if(builder, !is_stream, timeout_ctx.resolve()))
                    },
                )
                .await
                {
                    Ok(pair) => pair,
                    Err(err_msg) => {
                        let latency_ms = attempt_start.elapsed().as_millis() as u32;
                        let bill = crate::relay::ha::FailBill::transport(
                            latency_ms,
                            err_msg,
                            &request_content_str,
                            upstream_body_str,
                        )
                        .pre(pre_deduction, pre_deduct_gift)
                        .stream(if is_stream { 1 } else { 0 });
                        return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, None));
                    }
                };
                // 记账日志 upstream_url 按实际命中域名拼接（管理员可见切域，用户侧日志不返回该字段）
                channel.base_url = hit_base;

                #[cfg(test)]
                if std::env::var_os("MERCHANT_E2E_ALL_PROTECTED_PANIC").is_some() && token.user_id == "e2e-image-drop" { panic!("injected image protected task termination"); }
                let upstream_req_id =
                    upstream_headers::extract_upstream_request_id(upstream_resp.headers());
                let status = upstream_resp.status().as_u16();
                if !upstream_resp.status().is_success() {
                    let upstream_hdrs = upstream_resp.headers().clone();
                    let err = upstream_resp.text().await.unwrap_or_default();
                    let latency_ms = attempt_start.elapsed().as_millis() as u32;
                    let bill = crate::relay::ha::FailBill::http(
                        latency_ms,
                        status,
                        err,
                        &request_content_str,
                        upstream_body_str,
                    )
                    .pre(pre_deduction, pre_deduct_gift)
                    .stream(if is_stream { 1 } else { 0 });
                    return Err(crate::relay::ha::HaAttempt::park(
                        &fail_buf,
                        bill,
                        Some(upstream_hdrs),
                    ));
                }
                let model = &model;

                // 流式判定（读 header 不消费 body）
                let is_upstream_stream = upstream_headers::is_sse(upstream_resp.headers());

                if is_stream || is_upstream_stream {
                    crate::relay_debug!(
                        "[Image] 路径=STREAM 流式={} 上游流式={}",
                        is_stream,
                        is_upstream_stream
                    );
                    features.clear_unverified_flex();
                    #[cfg(feature = "commercial_plugins")]
                    apply_merchant_gemini_image_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                    #[cfg(feature = "commercial_plugins")]
                    apply_merchant_explicit_pixel_size(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                    #[cfg(feature = "commercial_plugins")]
                    apply_merchant_image_vendor_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body, crate::relay::forward::is_google_interactions_path(&resolved.upstream_path));
                    Ok(super::ProtectOut::Live(
                        crate::relay::stream::handle_image_stream(
                            state,
                            token,
                            channel,
                            model.to_string(),
                            upstream_resp,
                            ctx.clone(),
                            features,
                            request_content_str,
                            req_start,
                            resolved.upstream_path.replace("${model}", &resolved_model),
                            Some(upstream_body_str),
                            pre_deduction,
                            pre_deduct_gift,
                            raw_path.to_string(),
                            None,
                            pending_log_id,
                            db_model,
                            db_rule,
                        )
                        .await
                        .into_response(),
                    ))
                } else {
                    // 非流式：先抓头再读 body → 检测业务级错误
                    let upstream_hdrs = upstream_resp.headers().clone();
                    let data = match upstream_resp.bytes().await {
                        Ok(b) => b,
                        Err(e) => {
                            if ctx.merchant_id != 0 {
                                tracing::warn!("[Image] 商户上游响应读取失败，保留冻结记录: {}", e);
                                super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, upstream_req_id.as_deref()).await;
                                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                                return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                            }
                            let latency_ms = attempt_start.elapsed().as_millis() as u32;
                            let err_msg = format!("上游传输数据中断: {}", e);
                            let bill = crate::relay::ha::FailBill::transport(
                                latency_ms,
                                err_msg.clone(),
                                &request_content_str,
                                upstream_body_str,
                            )
                            .client(err_msg)
                            .pre(pre_deduction, pre_deduct_gift);
                            return Err(crate::relay::ha::HaAttempt::park(
                                &fail_buf,
                                bill,
                                Some(upstream_hdrs),
                            ));
                        }
                    };
                    let original_response = String::from_utf8_lossy(&data);

                    // 上游 body 级错误检测（腾讯云/即梦等 HTTP 200 但业务失败）
                    let (mut response_content_str, post_err) = forward::check_upstream_post_error(
                        &original_response,
                        resolved_cat.as_str(),
                        crate::relay::response_formatter::is_openai_compatible_path(&raw_path)
                            && is_openai_compat,
                    );
                    if let Some(err_response) = post_err {
                        let latency_ms = attempt_start.elapsed().as_millis() as u32;
                        // 返回 Err 以进入外环 HA failover（不可用 Ok(400) 伪装成功）
                        let bill = crate::relay::ha::FailBill::biz(
                            latency_ms,
                            response_content_str,
                            err_response,
                            request_content_str,
                            upstream_body_str,
                        )
                        .pre(pre_deduction, pre_deduct_gift)
                        .detail("请求失败")
                        .upstream_request_id(upstream_req_id);
                        let bill = bill.original_response(&original_response);
                        return Err(crate::relay::ha::HaAttempt::park(
                            &fail_buf,
                            bill,
                            Some(upstream_hdrs),
                        ));
                    }

                    if let Some(response) = super::merchant_usage_review_response(&state, ctx.merchant_id, &response_content_str, pending_log_id) {
                        return Ok(super::ProtectOut::Review(response));
                    }
                    let mut resp_json: serde_json::Value = serde_json::from_str(&response_content_str)
                        .unwrap_or(serde_json::json!({}));

                    // 异步任务判定：直接提取 task_id，非空即有异步任务（省去 has_task_id 的二次遍历）
                    let task_id_str =
                        crate::relay::response_formatter::extract_async_task_id(&resp_json);
                    let has_task_id = !task_id_str.is_empty();
                    // 同步终态已含媒体（全面覆盖 URL 与 b64_json，如 MiniMax 或 Seedream 携 ID 的同步响应）：不可误判为待轮询任务
                    let sync_has_media =
                        crate::relay::usage_extractor::count_response_images(&response_content_str)
                            .unwrap_or(0)
                            > 0
                            || !crate::relay::response_formatter::find_urls(&resp_json).is_empty();

                    // 异步任务路由策略（图片）：
                    // OpenAI 兼容模式（请求体含 model 参数）：
                    //   1. 无 poll_path + 有 task_id + 无媒体 → 同步轮询到终态再返回
                    //   2. 有 poll_path + 有 task_id → 走异步冻结通道，商户已明确完成且有媒体时走同步结算
                    //   3. 无 task_id → 直接同步返回
                    // 官方模式（请求体含 model_name，如可灵等）：有 task_id 且无媒体才异步冻结
                    let mut is_async = false;
                    let merchant_sync_poll = ctx.merchant_id != 0 && is_openai_compat && has_task_id && resolved.poll_path.is_none() && !sync_has_media;

                    if is_openai_compat {
                        if has_task_id && resolved.poll_path.is_none() && !sync_has_media {
                            // OpenAI 兼容 + 无 poll_path：同步轮询直到获取终态
                            // task_id 已在上方通过 find_id 提取，直接复用
                            let tid = &task_id_str;
                            if merchant_sync_poll {
                                // Commit the normal frozen submission before any registered poll.
                                // Terminal billing then uses task settlement, never the synchronous BillRecord.
                                is_async = true;
                            } else {
                            crate::relay_debug!(
                                "[Image] 路径=SYNC_POLL 目标类型={} 任务ID={}",
                                resolved.target_type,
                                tid
                            );

                            // 轮询上下文：即梦等厂商需要原始请求内容来组装 req_json（如 return_url）
                            let jimeng_ctx = if resolved.target_type.starts_with("jimeng_") {
                                Some((upstream_body_str.as_str(), request_content_str.as_str()))
                            } else {
                                None
                            };

                            match super::task::poll_task_result(
                                &state,
                                &channel,
                                &resolved,
                                tid,
                                super::task::PollTaskOpts {
                                    model: &resolved_model,
                                    category: "图片",
                                    timeout_secs: 1800,
                                    jimeng_ctx,
                                    require_explicit_status: ctx.merchant_id != 0,
                                },
                            )
                            .await
                            {
                                super::task::PollOutcome::Succeeded(success_body) => {
                                    crate::relay_debug!(
                                        "[ImageSyncPoll] 模型={}, 任务ID={}, 状态=成功, 响应长度={}",
                                        model,
                                        tid,
                                        success_body.len()
                                    );
                                    response_content_str = success_body;
                                    resp_json = serde_json::from_str(&response_content_str)
                                        .unwrap_or_default();
                                }
                                super::task::PollOutcome::Failed(fail) => {
                                    if ctx.merchant_id != 0 && fail.body.is_none() {
                                        tracing::warn!("[ImageSyncPoll] 商户任务状态无法确认，保留冻结记录 log_id={:?}", pending_log_id);
                                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                                    }
                                    let latency_ms = attempt_start.elapsed().as_millis() as u32;
                                    let billing_detail =
                                        match (fail.timed_out, pre_deduction > 0.0) {
                                            (true, true) => "同步轮询超时，预扣费已退回",
                                            (true, false) => "同步轮询超时",
                                            (false, true) => "同步轮询任务失败，预扣费已退回",
                                            (false, false) => "同步轮询任务失败",
                                        }
                                        .to_string();
                                    let content =
                                        fail.body.unwrap_or_else(|| response_content_str.clone());
                                    let bill = crate::relay::ha::FailBill::http(
                                        latency_ms,
                                        fail.http_status,
                                        fail.message.clone(),
                                        request_content_str,
                                        upstream_body_str,
                                    )
                                    .content(Some(content))
                                    .client(fail.message)
                                    .pre(pre_deduction, pre_deduct_gift)
                                    .detail(billing_detail)
                                    .upstream_request_id(upstream_req_id);
                                    return Err(crate::relay::ha::HaAttempt::park(
                                        &fail_buf, bill, None,
                                    ));
                                }
                            }
                            }
                        } else if has_task_id && resolved.poll_path.is_some() {
                            // 模型源直通的同步图可带根级 ID 而无任务状态。其他商户任务须确认终态才能同步结算。
                            is_async = !sync_has_media || (ctx.merchant_id != 0 && {
                                let status = crate::relay::response_formatter::extract_raw_status(&resp_json);
                                super::task::normalize_task_status(&status) != "succeeded"
                                    && !(resolved.target_type == "tkeapi" && status.is_empty())
                            });
                        }
                        // OpenAI 兼容 + 无 task_id → is_async 保持 false，直接同步返回
                    } else if has_task_id && !sync_has_media {
                        // 官方模式（model_name）：有 task_id 且响应尚无媒体 → 异步冻结
                        is_async = true;
                    }

                    // 同步出图 / 同步轮询终态：在 TOS 转存前校验产物域名白名单；开启重生成时走 FailBill 触发 HA 换渠
                    // 对外固定 502 与中性「生成失败」（不泄露上游域名与内部措辞），关渠详情见 relay_debug
                    if !is_async
                        && super::ha::check_asset_domains(&state, &channel, &resp_json, pending_log_id)
                            .await
                            .is_some()
                    {
                        let bill = crate::relay::ha::FailBill::http(
                            attempt_start.elapsed().as_millis() as u32,
                            502,
                            crate::relay::ha::ASSET_DOMAIN_CLIENT_MSG,
                            request_content_str,
                            upstream_body_str,
                        )
                        .pre(pre_deduction, pre_deduct_gift)
                        .upstream_request_id(upstream_req_id)
                        .skip_kw_match();
                        return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, None));
                    }
                    drop(resp_json);

                    // 渠道 TOS 存储：Google 原生路由默认跳过转存以保持原生 Base64 契约；仅当显式指定 response_format=url（含级联透传）时转存
                    let response_content_str = if forward::is_google_native_path(&raw_path)
                        && !user_rf.as_deref().is_some_and(|rf| rf.trim().eq_ignore_ascii_case("url"))
                    {
                        response_content_str
                    } else {
                        super::tos_persist::persist_for_channel(
                            &state,
                            &channel,
                            &response_content_str,
                            "图片",
                            user_rf.as_deref(),
                        )
                        .await
                    };

                    // 全链路端到端总消耗时间（自方法入口 req_start 起算）
                    let total_latency_ms = req_start.elapsed().as_millis() as u32;

                    #[cfg(feature = "commercial_plugins")]
                    let merchant_image_io = if ctx.merchant_id != 0 {
                        let stored: Option<(String, String)> = if let Some(id) = pending_log_id {
                            sqlx::query_as("SELECT COALESCE(billing_features, ''), COALESCE(model_mid, '') FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3")
                                .bind(id).bind(&ctx.user_id).bind(ctx.merchant_id).fetch_optional(&state.db.pool).await.ok().flatten()
                        } else { None };
                        let rule = stored.and_then(|(raw, mid)| serde_json::from_str::<serde_json::Value>(&raw).ok()
                            .and_then(|value| proxy::frozen_merchant_rule(&value, &mid).ok()));
                        let Some(rule) = rule else {
                            super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
                            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                            return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                        };
                        rule.rule.billing_type == "requests" && rule.rule.billing_rule == "image_resolution_io"
                    } else { false };

                    if is_async {
                        crate::relay_debug!("[Image] 路径=ASYNC_SUBMIT 预扣费={}", pre_deduction);
                        let billing_detail = if pre_deduction > 0.0 {
                            "异步任务预扣费冻结".to_string()
                        } else {
                            "异步任务处理中(冻结)".to_string()
                        };
                        let _ = crate::relay::usage_extractor::enrich_features_from_response(&mut features, &response_content_str);
                        let committed = proxy::record_recoverable_async_bill(proxy::BillRecord {
                            ctx: crate::relay::ha::HaBillCtx::new(&state, &token, model, &ep)
                                .category(resolved_cat.as_str())
                                .db(db_model.as_ref())
                                .forward_eid(&resolved.eid),
                            channel: &channel,
                            log_id: pending_log_id,
                            usage: Default::default(),
                            cost: pre_deduction,
                            pre_deducted: pre_deduction,
                            pre_deduct_gift,
                            latency_ms: total_latency_ms,
                            is_stream: 0,
                            status_code: 200,
                            error_msg: None,
                            request: Some(request_content_str),
                            response: Some(response_content_str.clone()),
                            upstream_req: Some(upstream_body_str),
                            detail: Some(billing_detail),
                            features: {
                                #[cfg(feature = "commercial_plugins")]
                                if merchant_image_io {
                                    let mut features = crate::relay::usage_extractor::features_from_values(Some(&body), Some(&upstream_body), Some(&response_content_str));
                                    let request = crate::relay::usage_extractor::features_from_values(Some(&body), Some(&upstream_body), None);
                                    let response = serde_json::from_str::<serde_json::Value>(&response_content_str).ok()
                                        .map(|value| crate::relay::usage_extractor::merchant_image_io_response_features(&value));
                                    features.image_ref_count = response.as_ref().and_then(|value| value.image_ref_count).or(request.image_ref_count);
                                    features.has_image_ref = request.has_image_ref || response.as_ref().is_some_and(|value| value.has_image_ref);
                                    apply_merchant_gemini_image_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                                    apply_merchant_explicit_pixel_size(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                                    apply_merchant_image_vendor_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body, crate::relay::forward::is_google_interactions_path(&resolved.upstream_path));
                                    Some(features)
                                } else {
                                    let mut features = crate::relay::usage_extractor::features_from_values(Some(&body), Some(&upstream_body), Some(&response_content_str));
                                    features.clear_unverified_flex();
                                    apply_merchant_gemini_image_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                                    apply_merchant_explicit_pixel_size(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                                    apply_merchant_image_vendor_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body, crate::relay::forward::is_google_interactions_path(&resolved.upstream_path));
                                    Some(features)
                                }
                                #[cfg(not(feature = "commercial_plugins"))]
                                { Some(features) }
                            },
                            time_multiplier: db_rule.as_ref().map(|r| r.applied_multiplier),
                            db_rule: None,
                            plugin_tag: jimeng_poll_tag.as_deref().or_else(|| {
                                is_multipart.then_some(r#"{"client_ct":"multipart/form-data"}"#)
                            }),
                            upstream_request_id: upstream_req_id.clone(),
                        }, ctx.merchant_id, &resolved, &resolved_model)
                        .await;
                        if ctx.merchant_id != 0 && !committed {
                            return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                        }

                        if merchant_sync_poll {
                            let Some(id) = pending_log_id else {
                                return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                            };
                            // A read-only retry keeps the accepted order and its original poll route.
                            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(1800);
                            let mut attempt = 0;
                            let body = loop {
                                attempt += 1;
                                if !super::task::poll_wait_before_query(attempt, deadline).await {
                                    state.in_flight_logs.remove(&id);
                                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                                }
                                match tokio::time::timeout_at(deadline, super::task::sync_single_task(&state, id, false)).await {
                                    Ok(Ok(_)) => {}
                                    Ok(Err(error)) if matches!(error.downcast_ref::<super::task::UpstreamPollFail>(),
                                        Some(super::task::UpstreamPollFail::Retryable { .. })) => continue,
                                    _ => {
                                        state.in_flight_logs.remove(&id);
                                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                                    }
                                }
                                let terminal: Option<(String, i64)> = sqlx::query_as(&state.db.format_query("SELECT COALESCE(response_content, ''), is_completed FROM logs WHERE id = ? AND user_id = ? AND merchant_id = ?"))
                                    .bind(id).bind(&token.user_id).bind(ctx.merchant_id).fetch_optional(&state.db.pool).await.ok().flatten();
                                match terminal {
                                    Some((body, 1)) => break body,
                                    Some((_, 0)) => continue,
                                    _ => {
                                        state.in_flight_logs.remove(&id);
                                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                                    }
                                }
                            };
                            return Ok(super::ProtectOut::Raw(super::UpstreamRaw { headers: upstream_hdrs, body, task_id: task_id_str }));
                        }
                    } else {
                        // 同步成功路径：无有效图片且未被拦截 → 记失败不扣费，Err 触发 HA
                        #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
                        let mut resp_image_count = crate::relay::usage_extractor::count_response_images(
                            &response_content_str,
                        );
                        let resp_val: Option<serde_json::Value> =
                            serde_json::from_str(&response_content_str).ok();
                        #[cfg(feature = "commercial_plugins")]
                        if ctx.merchant_id != 0 && resolved.target_type == "kling" {
                            if let Some(count) = resp_val.as_ref().and_then(crate::relay::usage_extractor::kling_series_result_count) {
                                if count > resp_image_count.unwrap_or(0) {
                                    resp_image_count = Some(count);
                                }
                            }
                        }
                        #[cfg(feature = "commercial_plugins")]
                        if ctx.merchant_id != 0 {
                            if let Some(count) = resp_val.as_ref().and_then(crate::relay::usage_extractor::merchant_file_data_output_images) {
                                if count > resp_image_count.unwrap_or(0) {
                                    resp_image_count = Some(count);
                                }
                            }
                        }
                        let finish_reason = resp_val
                            .as_ref()
                            .and_then(crate::relay::response_formatter::extract_finish_reason);
                        let is_intercepted =
                            finish_reason.is_some_and(|f| !f.eq_ignore_ascii_case("stop"));

                        if resp_image_count.unwrap_or(0) <= 0 && !is_intercepted {
                            if ctx.merchant_id != 0 {
                                tracing::warn!("[Image] 商户上游响应无有效图片，保留冻结记录 log_id={:?}", pending_log_id);
                                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                                return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                            }
                            let err_msg = "上游返回空响应或无有效图片";
                            crate::relay_debug!(
                                "[ImageSync] 模型={}, 空响应/无有效图片 响应长度={} 图片数量={:?}",
                                model,
                                response_content_str.len(),
                                resp_image_count
                            );
                            let billing_detail = if pre_deduction > 0.0 {
                                "同步空响应，预扣费已退回".to_string()
                            } else {
                                "同步空响应".to_string()
                            };
                            let bill = crate::relay::ha::FailBill::transport(
                                attempt_start.elapsed().as_millis() as u32,
                                err_msg,
                                request_content_str,
                                upstream_body_str,
                            )
                            .content(Some(response_content_str))
                            .client(err_msg)
                            .pre(pre_deduction, pre_deduct_gift)
                            .detail(billing_detail)
                            .upstream_request_id(upstream_req_id);
                            return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, None));
                        }

                        if let Some(response) = super::merchant_usage_review_response(&state, ctx.merchant_id, &response_content_str, pending_log_id) {
                            return Ok(super::ProtectOut::Review(response));
                        }
                        let mut features = crate::relay::usage_extractor::features_from_values(
                            Some(&body),
                            Some(&upstream_body),
                            None,
                        );
                        features.clear_unverified_flex();
                        let mut usage_tokens = crate::relay::usage_extractor::enrich_features_from_response(
                            &mut features,
                            &response_content_str,
                        );
                        if ctx.merchant_id != 0 { crate::relay::usage_extractor::apply_merchant_usage_roots(&mut usage_tokens, &response_content_str); }
                        #[cfg(feature = "commercial_plugins")]
                        if merchant_image_io {
                                let request_features = crate::relay::usage_extractor::features_from_values(Some(&body), Some(&upstream_body), None);
                                let response = serde_json::from_str::<serde_json::Value>(&response_content_str).ok()
                                    .map(|value| crate::relay::usage_extractor::merchant_image_io_response_features(&value));
                                features.image_ref_count = response.as_ref().and_then(|value| value.image_ref_count).or(request_features.image_ref_count);
                                features.has_image_ref = request_features.has_image_ref || response.as_ref().is_some_and(|value| value.has_image_ref);
                        }
                        #[cfg(feature = "commercial_plugins")]
                        apply_merchant_gemini_image_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                        #[cfg(feature = "commercial_plugins")]
                        apply_merchant_explicit_pixel_size(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body);
                        #[cfg(feature = "commercial_plugins")]
                        apply_merchant_image_vendor_resolution(&mut features, ctx.merchant_id, resolved.target_type.as_str(), &body, crate::relay::forward::is_google_interactions_path(&resolved.upstream_path));
                        // 闸口已确认有图或被拦截；强制与闸口同源张数，避免二次解析差异
                        features.image_count = resp_image_count.or(Some(0));
                        crate::relay_debug!(
                            "[Image] 路径=SYNC Tokens={}+{} 图片数量={:?} 拦截={:?} 耗时={}ms",
                            usage_tokens.prompt,
                            usage_tokens.completion,
                            features.image_count,
                            finish_reason,
                            total_latency_ms
                        );
                        if ctx.merchant_id != 0 && usage_tokens.prompt == 0 && usage_tokens.completion > 0 && db_rule.as_ref().is_some_and(|rule| rule.billing_type == "tokens") {
                            let interactions = crate::relay::forward::is_google_interactions_path(&resolved.upstream_path);
                            if crate::relay::stream::merchant_forwarded_context_reference(&upstream_body, resolved.target_type.as_str(), interactions, &resolved.upstream_path) {
                                tracing::warn!("[Image] 商户图片请求引用了正文以外的上下文，保留冻结记录");
                                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                                return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                            }
                            let (visual, audio) = crate::relay::stream::request_unpriced_input_media(&upstream_body);
                            let image_ref = ["image", "image_url", "image_urls", "images"].iter().any(|key| merchant_image_ref_present(upstream_body.get(*key)));
                            if (audio && usage_tokens.audio_tokens == 0) || ((visual || image_ref) && usage_tokens.image_tokens == 0) {
                                tracing::warn!("[Image] 商户图片请求含参考图或输入音频但没有对应用量，保留冻结记录");
                                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                                return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                            }
                            let (prompt_tokens, prompt_overflow) = crate::relay::chat::merchant_image_prompt_estimate(&upstream_body, resolved.target_type.as_str(), interactions);
                            if crate::relay::usage_extractor::merchant_estimated_prompt_overlaps_input(&usage_tokens, prompt_tokens) {
                                tracing::warn!("[Image] 商户图片输入文本与媒体或缓存用量归属不明，保留冻结记录");
                                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                                return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                            }
                            if prompt_overflow || (prompt_tokens > 0 && usage_tokens.completion > i32::MAX - prompt_tokens) {
                                tracing::warn!("[Image] 商户图片输入保底超出可计价范围，保留冻结记录");
                                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                                return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                            }
                            if prompt_tokens > 0 {
                                usage_tokens.prompt = prompt_tokens;
                                usage_tokens.total = usage_tokens.prompt + usage_tokens.completion;
                            }
                        }
                        let (c, mut d) = crate::relay::calculate_relay_cost(
                            &state,
                            db_model.as_ref(),
                            db_rule.as_mut(),
                            &channel,
                            &ctx,
                            &usage_tokens,
                            &mut features,
                            mapping_source.as_deref(),
                            model,
                            &resolved_model,
                            pending_log_id,
                        )
                        .await;
                        if is_intercepted {
                            if let Some(reason) = finish_reason {
                                d = format!("[安全拦截({})] {}", reason, d);
                            }
                        }

                        #[cfg(feature = "commercial_plugins")]
                        if ctx.merchant_id != 0 && usage_tokens.prompt == 0 && usage_tokens.completion == 0 && crate::relay::generic::merchant_zero_usage_requires_review(&features) {
                            tracing::warn!("[Image] 商户 Token 响应缺少有效用量，保留冻结记录");
                            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                            return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                        }

                        let committed = proxy::record_recoverable_bill(proxy::BillRecord {
                            ctx: crate::relay::ha::HaBillCtx::new(&state, &token, model, &ep)
                                .category(resolved_cat.as_str())
                                .db(db_model.as_ref()),
                            channel: &channel,
                            log_id: pending_log_id,
                            usage: usage_tokens,
                            cost: c,
                            pre_deducted: pre_deduction,
                            pre_deduct_gift,
                            latency_ms: total_latency_ms,
                            is_stream: 0,
                            status_code: 200,
                            error_msg: None,
                            request: Some(request_content_str),
                            response: Some(response_content_str.clone()),
                            upstream_req: Some(upstream_body_str),
                            detail: Some(d),
                            features: Some(features),
                            time_multiplier: db_rule.as_ref().map(|r| r.applied_multiplier),
                            db_rule: db_rule.as_ref(),
                            plugin_tag: is_multipart.then_some(r#"{"client_ct":"multipart/form-data"}"#),
                            upstream_request_id: upstream_req_id.clone(),
                        }, ctx.merchant_id)
                        .await;
                        if ctx.merchant_id != 0 && !committed {
                            return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                        }

                        // record_and_bill_inner 内部 find_id 无法提取，需补写 task_id 到日志，比如即梦模型就是这样
                        if !task_id_str.is_empty() {
                            if let Some(log_id) = pending_log_id {
                                let _ = sqlx::query(&state.db.format_query("UPDATE logs SET task_id = ? WHERE id = ? AND (task_id IS NULL OR task_id = '')"))
                                        .bind(&task_id_str).bind(log_id)
                                        .execute(&state.db.pool).await;
                            }
                        }
                    }

                    Ok(super::ProtectOut::Raw(super::UpstreamRaw {
                        headers: upstream_hdrs,
                        body: response_content_str,
                        task_id: task_id_str,
                    }))
                }
            }
        });

        let bill_ctx = crate::relay::ha::HaBillCtx::new(&state, &token, model, &ep)
            .category(resolved_cat.as_str())
            .db(db_model.as_ref());
        match super::join_protected(&mut ha, result_rx, &bill_ctx, &channel, Some(&initial_url))
            .await
        {
            super::ProtectJoin::Ok(super::ProtectOut::Raw(raw)) => {
                let ms = attempt_start.elapsed().as_millis() as u32;
                ha.ok(&state, &channel, &initial_url, ms).await;
                let mut final_response_str = if body.get("model_name").is_some() {
                    raw.body
                } else {
                    let fallback_id = if raw.task_id.is_empty() {
                        Some(log_id.as_str())
                    } else {
                        Some(raw.task_id.as_str())
                    };
                    crate::relay::response_formatter::apply_format(
                        raw_path,
                        "图片",
                        &raw.body,
                        false,
                        fallback_id,
                    )
                };
                if let Ok(m) = serde_json::to_string(model) {
                    crate::relay::response_formatter::json_root_set(&mut final_response_str, "model", &m);
                }
                let final_response_str = super::tos_persist::align_response_format(
                    &final_response_str,
                    body.get("response_format").and_then(|v| v.as_str()),
                )
                .await;
                return Ok(upstream_headers::with_request_id(
                    upstream_headers::json_with_upstream_headers(&raw.headers, final_response_str),
                    &log_id,
                ));
            }
            super::ProtectJoin::Ok(super::ProtectOut::Review(resp)) => {
                if ctx.merchant_id != 0 { super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await; }
                ha.retain_pending_for_review();
                ha.save(&state).await;
                return Ok(upstream_headers::with_request_id(resp, &log_id));
            }
            super::ProtectJoin::Ok(super::ProtectOut::Live(resp)) => {
                return Ok(upstream_headers::with_request_id(resp, &log_id));
            }
            super::ProtectJoin::Retry => {
                ha.bump();
                continue;
            }
            super::ProtectJoin::Terminated if ctx.merchant_id != 0 => {
                ha.retain_pending_for_review();
                super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, "请求处理异常终止，请核对上游后处理").await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                ha.save(&state).await;
                return Ok(upstream_headers::with_request_id(super::merchant_settlement_review_response(), &log_id));
            }
            super::ProtectJoin::Stop | super::ProtectJoin::Terminated => break,
        }
    } // end while

    Err(ha
        .finish(
            &crate::relay::ha::HaBillCtx::new(&state, &token, model, raw_path)
                .category(category)
                .db(db_model.as_ref()),
        )
        .await)
}
