/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 级联用量算费核心：`token_mode=pixel` 三级优先级（同档直取 → 16 组官方面积表 → 表外探测宽高）与 `res_mul` 倍率放大。

use super::{cascade_json_root_str, cascade_json_str, s2_first_video_url};
use crate::relay::{forward, proxy, response_formatter};

#[cfg(feature = "commercial_plugins")]
fn contains_nonzero_token_detail(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Number(number) => number.as_f64().is_some_and(|value| value != 0.0),
        serde_json::Value::String(text) => text.parse::<f64>().ok().is_some_and(|value| !value.is_finite() || value != 0.0),
        serde_json::Value::Array(values) => values.iter().any(contains_nonzero_token_detail),
        serde_json::Value::Object(values) => values.values().any(contains_nonzero_token_detail),
        _ => false,
    }
}

#[cfg(feature = "commercial_plugins")]
fn scale_merchant_token_fields(object: &mut serde_json::Map<String, serde_json::Value>, fields: &[&str], multiplier: f64) -> bool {
    for key in fields {
        let Some(value) = object.get_mut(*key) else { continue };
        let Some(count) = value.as_i64() else {
            if contains_nonzero_token_detail(value) { return false; }
            continue;
        };
        if count < 0 { return false; }
        let scaled = (count as f64 * multiplier).round();
        if !scaled.is_finite() || scaled > f64::from(i32::MAX) || (count > 0 && scaled < 1.0) { return false; }
        *value = serde_json::json!(scaled as i64);
    }
    true
}

/// Scale the standard billing fields in one pass; the caller checks a clone before mutating output.
#[cfg(feature = "commercial_plugins")]
fn scale_merchant_usage(value: &mut serde_json::Value, multiplier: f64) -> bool {
    let mut maxima = (0_i64, 0_i64);
    scale_merchant_usage_inner(value, multiplier, &mut maxima) && maxima.0 + maxima.1 <= i64::from(i32::MAX)
}

#[cfg(feature = "commercial_plugins")]
fn scale_merchant_usage_inner(value: &mut serde_json::Value, multiplier: f64, maxima: &mut (i64, i64)) -> bool {
    if let Some(items) = value.as_array_mut() {
        return items.iter_mut().all(|item| scale_merchant_usage_inner(item, multiplier, maxima));
    }
    if let Some(metadata) = value.get_mut("usageMetadata") {
        let Some(metadata) = metadata.as_object_mut() else { return false };
        if !scale_merchant_token_fields(metadata, &["promptTokenCount", "thoughtsTokenCount", "thoughtTokenCount", "candidatesTokenCount", "cachedContentTokenCount", "totalTokenCount"], multiplier) { return false; }
        for key in ["promptTokensDetails", "candidatesTokensDetails"] {
            if let Some(items) = metadata.get_mut(key).and_then(|v| v.as_array_mut()) {
                let mut sum = 0_i64;
                for item in items {
                    if let Some(object) = item.as_object_mut() {
                        if !scale_merchant_token_fields(object, &["tokenCount"], multiplier) { return false; }
                        sum = match sum.checked_add(object.get("tokenCount").and_then(|v| v.as_i64()).unwrap_or(0)) { Some(total) => total, None => return false };
                    }
                }
                if sum > i64::from(i32::MAX) { return false; }
            }
        }
        let prompt = metadata.get("promptTokenCount").and_then(|v| v.as_i64()).unwrap_or(0);
        let thoughts = metadata.get("thoughtsTokenCount").and_then(|v| v.as_i64()).unwrap_or(0)
            .max(metadata.get("thoughtTokenCount").and_then(|v| v.as_i64()).unwrap_or(0));
        let completion = metadata.get("candidatesTokenCount").and_then(|v| v.as_i64()).unwrap_or(0) + thoughts;
        if completion > i64::from(i32::MAX) { return false; }
        maxima.0 = maxima.0.max(prompt);
        maxima.1 = maxima.1.max(completion);
    }
    if crate::relay::usage_extractor::tencent_output_usage(value).is_some() {
        let root = if value.get("Response").is_some() {
            let Some(root) = value.get_mut("Response") else { return false };
            root
        } else { &mut *value };
        let Some(root) = root.as_object_mut() else { return false };
        let task = root.get("TaskType").and_then(|v| v.as_str()).filter(|key| root.contains_key(*key))
            .or_else(|| root.contains_key("AigcVideoTask").then_some("AigcVideoTask"))
            .or_else(|| root.contains_key("AigcImageTask").then_some("AigcImageTask"))
            .map(str::to_string);
        let Some(task) = task else { return false };
        let Some(usage) = root.get_mut(&task).and_then(|v| v.get_mut("Output")).and_then(|v| v.get_mut("Usage")).and_then(|v| v.as_object_mut()) else { return false };
        if !scale_merchant_token_fields(usage, &["InputTokens", "ThoughtTokens"], multiplier) { return false; }
        let prompt = usage.get("InputTokens").and_then(|v| v.as_i64()).unwrap_or(0);
        let completion = usage.get("ThoughtTokens").and_then(|v| v.as_i64()).unwrap_or(0);
        maxima.0 = maxima.0.max(prompt);
        maxima.1 = maxima.1.max(completion);
    }
    for pointer in ["/usage", "/tokenhub_usage", "/message/usage", "/response/usage", "/interaction/usage", "/data/usage"] {
        let Some(usage) = value.pointer_mut(pointer).and_then(|v| v.as_object_mut()) else { continue };
        let fields = ["prompt_tokens", "completion_tokens", "total_tokens", "input_tokens", "output_tokens", "image_tokens", "output_image_tokens", "total_input_tokens", "total_output_tokens", "total_thought_tokens", "total_cached_tokens", "claude_cache_creation_5_m_tokens", "claude_cache_creation_1_h_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "prompt_cache_hit_tokens", "prompt_cache_miss_tokens"];
        if !scale_merchant_token_fields(usage, &fields, multiplier) { return false; }
        for key in ["prompt_tokens_details", "input_tokens_details", "completion_tokens_details", "output_tokens_details"] {
            if let Some(details) = usage.get_mut(key).and_then(|v| v.as_object_mut()) {
                if !scale_merchant_token_fields(details, &["cached_tokens", "cache_write_tokens", "audio_tokens", "audio_cached_tokens", "image_tokens", "reasoning_tokens"], multiplier) { return false; }
            }
        }
        for key in ["input_tokens_by_modality", "output_tokens_by_modality"] {
            if let Some(items) = usage.get_mut(key).and_then(|v| v.as_array_mut()) {
                let mut sum = 0_i64;
                for item in items {
                    if let Some(object) = item.as_object_mut() {
                        if !scale_merchant_token_fields(object, &["tokens"], multiplier) { return false; }
                        sum = match sum.checked_add(object.get("tokens").and_then(|v| v.as_i64()).unwrap_or(0)) { Some(total) => total, None => return false };
                    }
                }
                if sum > i64::from(i32::MAX) { return false; }
            }
        }
        for (a, b) in [("total_output_tokens", "total_thought_tokens"), ("claude_cache_creation_5_m_tokens", "claude_cache_creation_1_h_tokens"), ("prompt_cache_hit_tokens", "prompt_cache_miss_tokens")] {
            let sum = usage.get(a).and_then(|v| v.as_i64()).unwrap_or(0) + usage.get(b).and_then(|v| v.as_i64()).unwrap_or(0);
            if sum > i64::from(i32::MAX) { return false; }
        }
        let prompt = ["prompt_tokens", "input_tokens", "total_input_tokens"].iter().filter_map(|k| usage.get(*k).and_then(|v| v.as_i64())).max().unwrap_or(0)
            .max(usage.get("prompt_cache_hit_tokens").and_then(|v| v.as_i64()).unwrap_or(0) + usage.get("prompt_cache_miss_tokens").and_then(|v| v.as_i64()).unwrap_or(0));
        let completion = ["completion_tokens", "output_tokens"].iter().filter_map(|k| usage.get(*k).and_then(|v| v.as_i64())).max().unwrap_or(0)
            .max(usage.get("total_output_tokens").and_then(|v| v.as_i64()).unwrap_or(0) + usage.get("total_thought_tokens").and_then(|v| v.as_i64()).unwrap_or(0));
        maxima.0 = maxima.0.max(prompt);
        maxima.1 = maxima.1.max(completion);
    }
    true
}

#[cfg(feature = "commercial_plugins")]
pub(super) fn is_merchant_cascade(billing_features: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(billing_features).ok()
        .and_then(|value| value.get("locked_merchant").cloned()).is_some_and(|value| !value.is_null())
}

/// Check merchant token scaling before the original upstream usage is overwritten.
#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_cascade_usage_scale_valid(
    billing_features: &str, body: &str, plugin_tag: &str, request_content: &str, resolved: &forward::ResolvedForward,
) -> bool {
    if !is_merchant_cascade(billing_features) { return true; }
    let resolution = cascade_json_str(plugin_tag, "/cascade/resolution")
        .or_else(|| cascade_json_str(request_content, "/resolution"))
        .unwrap_or_else(|| "720p".into());
    let key = forward::normalize_res_mul_key(&resolution);
    let Some(invalid_keys) = &resolved.invalid_res_mul_keys else { return false };
    if invalid_keys.contains(&key) || resolved.res_mul.get(&key).is_some_and(|value| !value.is_finite() || *value <= 0.0) { return false; }
    let multiplier = forward::lookup_res_mul(&resolved.res_mul, &resolution);
    if !multiplier.is_finite() || multiplier <= 0.0 { return false; }
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return multiplier == 1.0 };
    let mut scaled = value;
    scale_merchant_usage(&mut scaled, multiplier)
}

fn json_pos_f64(v: &serde_json::Value, ptr: &str) -> Option<f64> {
    let x = v.pointer(ptr)?.as_f64()?;
    (x > 0.0).then_some(x)
}

/// Seedance 2.0 / 2.5 官方输出像素面积表（24fps，16 组全覆盖）。
/// 仅 480p 的 16:9/9:16 区分代际（2.5 = 854×480，2.0 = 864×496），其余 15 组两代完全一致。
pub(super) fn seedance_area(res: &str, ratio: &str, is_2_5: bool) -> Option<f64> {
    let shape = match ratio.trim() {
        "16:9" | "9:16" => 0,
        "4:3" | "3:4" => 1,
        "1:1" => 2,
        "21:9" => 3,
        _ => return None,
    };
    let row = match res.trim().to_ascii_lowercase().as_str() {
        "480p" => [
            if is_2_5 { 409_920.0 } else { 428_544.0 },
            421_120.0,
            409_600.0,
            428_544.0,
        ],
        "720p" => [921_600.0, 927_408.0, 921_600.0, 926_100.0],
        "1080p" => [2_073_600.0, 2_076_672.0, 2_073_600.0, 2_086_876.0],
        "4k" => [8_294_400.0, 8_295_044.0, 8_294_400.0, 8_294_628.0],
        _ => return None,
    };
    Some(row[shape])
}

/// `pixel` 模式三级用量来源（① 同档复用 → ② 16 组官方面积表 → ③ 表外探测 URL）
#[derive(Debug, PartialEq)]
pub(super) enum PixelPlan {
    ReuseS1(i64),
    Area(f64),
    FrozenArea(f64),
    ProbeUrl(String),
}

/// 同步决策 `pixel` 模式的像素/Token 来源，供离线单测直接覆盖全路径。
pub(super) fn decide_pixel_plan(
    cascade: &serde_json::Value,
    s1: &serde_json::Value,
    req_content: &str,
    s2_raw: Option<&str>,
) -> Option<PixelPlan> {
    if cascade["token_mode"].as_str() != Some("pixel") {
        return None;
    }
    let target = cascade_json_root_str(cascade, "resolution").unwrap_or("");
    // ① 同档直取：S1 completion_tokens 已含官方代际像素/保底/取整，0 网络且无代际歧义
    if !target.is_empty()
        && cascade_json_root_str(s1, "resolution").is_some_and(|b| b.eq_ignore_ascii_case(target))
    {
        if let Some(t) = s1
            .pointer("/usage/completion_tokens")
            .and_then(|x| x.as_i64())
            .filter(|&t| t > 0)
        {
            return Some(PixelPlan::ReuseS1(t));
        }
    }
    // ② 480p/720p/1080p/4k 查官方面积表（0 网络；仅 480p 才需判断 2.5 模型代际）
    let ratio = cascade_json_root_str(s1, "ratio")
        .map(str::to_string)
        .or_else(|| cascade_json_str(req_content, "/ratio"));
    if let Some(ref ratio_str) = ratio {
        let is_2_5 = target.eq_ignore_ascii_case("480p")
            && cascade_json_root_str(s1, "model")
                .map(str::to_string)
                .or_else(|| cascade_json_str(req_content, "/model"))
                .is_some_and(|m| m.contains("2-5") || m.contains("2.5"));
        if let Some(area) = seedance_area(target, ratio_str, is_2_5) {
            return Some(PixelPlan::Area(area));
        }
    }
    // ③ 表外档位（2k / 540p / 非标准比例）：探测 S2 成片（skip_s2 无 S2 时产物即 S1）
    let url = match s2_raw {
        Some(raw) => serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .and_then(|v| s2_first_video_url(&v)),
        None => s2_first_video_url(s1),
    }?;
    Some(PixelPlan::ProbeUrl(url))
}

/// 同步算费内核：写入 pixel 用量（同档复用或面积×公式×保底）或回退 `res_mul` 放大 S1 `usage`。
pub(super) fn apply_s1_res_mul_with_plan(
    body: &mut String,
    cascade: Option<&serde_json::Value>,
    req_content: &str,
    resolved: &forward::ResolvedForward,
    plan: Option<&PixelPlan>,
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_variables))]
    billing_features: &str,
) -> Option<f64> {
    let res = cascade
        .and_then(|c| cascade_json_root_str(c, "resolution"))
        .map(str::to_string)
        .or_else(|| cascade_json_str(req_content, "/resolution"))
        .unwrap_or_else(|| "720p".into());
    let mul = forward::lookup_res_mul(&resolved.res_mul, &res);
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(body) else {
        #[cfg(feature = "commercial_plugins")]
        if is_merchant_cascade(billing_features) { return None; }
        return Some(mul);
    };
    if let (Some(c), Some(p)) = (cascade, plan) {
        let tokens = match *p {
            PixelPlan::ReuseS1(t) => Some((t as f64 * mul).round() as i64),
            PixelPlan::Area(area) | PixelPlan::FrozenArea(area) => json_pos_f64(&v, "/duration").map(|raw_out| {
                let fps = json_pos_f64(&v, "/framespersecond").unwrap_or(24.0);
                let raw_in = json_pos_f64(c, "/input_duration").unwrap_or(0.0);
                let frames = if matches!(p, PixelPlan::FrozenArea(_)) {
                    // 商户已冻结的像素价按原始秒数与交付面积结算。
                    (raw_in + raw_out) * fps
                } else {
                    let out_dur = super::super::pricing::ceil_billable_seconds(raw_out);
                    let in_dur = super::super::pricing::ceil_billable_seconds(raw_in);
                    let in_dur = if in_dur > 0.0 { in_dur.max((out_dur * 2.0 / 3.0).ceil()) } else { 0.0 };
                    // 官方像素公式包含首帧，输入视频至少计输出时长的三分之二。
                    (in_dur + out_dur) * fps + 1.0
                };
                (area * frames / 1024.0 * mul).round() as i64
            }),
            PixelPlan::ProbeUrl(_) => None,
        };
        if let Some(tokens) = tokens.filter(|&t| t > 0) {
            crate::relay_debug!(
                "[Cascade Usage] 模式=pixel 档位={} 方案={:?} 倍率={} -> Token={}",
                res,
                p,
                mul,
                tokens
            );
            v["usage"] = serde_json::json!({ "completion_tokens": tokens, "total_tokens": tokens });
            *body = v.to_string();
            #[cfg(feature = "commercial_plugins")]
            if is_merchant_cascade(billing_features) && crate::relay::usage_extractor::parse_merchant_usage(body).is_none() { return None; }
            return Some(mul);
        }
    }
    #[cfg(feature = "commercial_plugins")]
    if cascade.is_some_and(|tag| tag.pointer("/merchant_pricing/crop").is_some())
        && serde_json::from_str::<serde_json::Value>(billing_features).ok().is_some_and(|features| {
            features.pointer("/locked_merchant_rule/rule/billing_type").and_then(serde_json::Value::as_str) == Some("tokens")
        })
    {
        // The frozen S2 crop promises pixel metering of the delivered video.
        // A transient probe failure cannot authorize a different tariff basis.
        return None;
    }
    crate::relay_debug!("[Cascade Usage] 模式=mul(倍率放大) 分辨率={} 倍率={}", res, mul);
    #[cfg(feature = "commercial_plugins")]
    let should_scale = if is_merchant_cascade(billing_features) { mul != 1.0 } else { (mul - 1.0).abs() > 1e-9 };
    #[cfg(not(feature = "commercial_plugins"))]
    let should_scale = (mul - 1.0).abs() > 1e-9;
    if should_scale {
        #[cfg(feature = "commercial_plugins")]
        if is_merchant_cascade(billing_features) {
            if !scale_merchant_usage(&mut v, mul) { return None; }
            *body = v.to_string();
            return Some(mul);
        }
        forward::scale_usage_in_json(&mut v, mul);
        if v.get("usage").is_none_or(|u| !response_formatter::json_root_set(body, "usage", &u.to_string())) {
            *body = v.to_string();
        }
    }
    Some(mul)
}

/// 级联唯一用量收口：`token_mode=pixel` 按三级优先级（①同档直取 → ②16 组官方面积表 → ③表外探测成片宽高）
/// 算 Token × `res_mul`；探测失败常驻 `tracing::warn!` 并回退按 `res_mul` 放大 S1 `usage`。
/// 显式 S1 与商户冻结的视频源沿用实测口径，冻结裁剪缺少实测值时保持待核对。
pub(crate) async fn cascade_apply_s1_res_mul(
    body: &mut String,
    plugin_tag: &str,
    req_content: &str,
    resolved: &forward::ResolvedForward,
    s2_raw: Option<&str>,
    billing_features: &str,
) -> Option<f64> {
    let tag_val = serde_json::from_str::<serde_json::Value>(plugin_tag).ok();
    let cascade = tag_val.as_ref().and_then(|v| v.get("cascade"));
    let plan = match (cascade, serde_json::from_str::<serde_json::Value>(body).ok()) {
        (Some(c), Some(s1)) => {
            let frozen_source = c.get("merchant_pricing").is_some() || c["pixel_src"].as_str() == Some("s1");
            let plan = if frozen_source {
                pixel_video_url(c, body, s2_raw).map(|(_, url)| PixelPlan::ProbeUrl(url))
            } else {
                decide_pixel_plan(c, &s1, req_content, s2_raw)
            };
            match plan {
                Some(PixelPlan::ProbeUrl(url)) => match proxy::probe_remote_video_wh(&url).await {
                    Ok((w, h)) if frozen_source => Some(PixelPlan::FrozenArea(w as f64 * h as f64)),
                    Ok((w, h)) => Some(PixelPlan::Area(w as f64 * h as f64)),
                    Err(e) => {
                        let s1_id = cascade_json_root_str(&s1, "id").unwrap_or("-");
                        let target = cascade_json_root_str(c, "resolution").unwrap_or("720p");
                        let mul = forward::lookup_res_mul(&resolved.res_mul, target);
                        tracing::warn!(
                            "[Cascade Pixel] 产物宽高探测失败，回退倍率 | s1_id={} target={} mul={} err={}",
                            s1_id,
                            target,
                            mul,
                            e
                        );
                        None
                    }
                },
                other => other,
            }
        },
        _ => None,
    };
    apply_s1_res_mul_with_plan(body, cascade, req_content, resolved, plan.as_ref(), billing_features)
}

/// 按 `token_mode` 与 `pixel_src` 提取待测宽高的视频 URL（`s1` 取阶段一底座，缺省/`s2` 取阶段二成片）。
fn pixel_video_url(
    cascade: &serde_json::Value,
    s1_raw: &str,
    s2_raw: Option<&str>,
) -> Option<(bool, String)> {
    if cascade["token_mode"].as_str() != Some("pixel") {
        return None;
    }
    let use_s1 = cascade["pixel_src"].as_str() == Some("s1");
    let raw = if use_s1 { s1_raw } else { s2_raw? };
    let val = serde_json::from_str::<serde_json::Value>(raw).ok()?;
    Some((use_s1, s2_first_video_url(&val)?))
}
