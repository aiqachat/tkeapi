/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 级联阶段一（S1）规格校验、画布参数决策与底座提交前准备契约。

use super::cascade_json_root_str;
use crate::error::{AppError, AppResult};
use crate::models::{ApiToken, BillingRule};
use crate::relay::{forward, proxy, usage_extractor::ExtractedFeatures};
use crate::AppState;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[cfg(feature = "plugin_volcengine_enhance")]
use crate::api::plugins::is_volc_enhance_version;
#[cfg(not(feature = "plugin_volcengine_enhance"))]
fn is_volc_enhance_version(_: &str) -> bool {
    false
}

fn cascade_is_res(s: &str) -> bool {
    let norm = crate::relay::usage_extractor::normalize_resolution_label(s);
    !norm.is_empty() && norm.chars().any(|c| c.is_ascii_digit())
}

/// 有分辨率计费时返回已启用集合；非分辨率计费或无配置则返回 None
fn cascade_billing_enabled_resolutions(rule: &BillingRule, cascade_version: &str) -> Option<HashSet<String>> {
    // requests (按次计费) 不参与分辨率拦截
    if rule.billing_type.eq_ignore_ascii_case("requests") {
        return None;
    }
    if (rule.extended_config.is_empty() || rule.extended_config == "{}")
        && (rule.pricing_tiers.is_empty() || rule.pricing_tiers == "[]")
    {
        return None;
    }

    let ext: serde_json::Value = serde_json::from_str(&rule.extended_config).unwrap_or_default();
    let mut has_res_billing = false;
    let mut enabled = HashSet::new();

    if let Some(rates) = ext.get("resolution_rates").and_then(|v| v.as_object()) {
        has_res_billing = true;
        for k in rates.keys().filter(|k| cascade_is_res(k)) {
            enabled.insert(k.to_ascii_lowercase());
        }
    }

    if let Some(pt) = ext.get("price_table").and_then(|v| v.as_object()) {
        let disabled: HashSet<String> = ext
            .get("price_table_disabled")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_ascii_lowercase())).collect())
            .unwrap_or_default();
        let ver_filter = cascade_version.trim();
        for key in pt.keys() {
            let lower = key.to_ascii_lowercase();
            let parts: Vec<&str> = lower.split('|').collect();
            let res = match parts.as_slice() {
                [ver, res, ..] if is_volc_enhance_version(ver) && cascade_is_res(res) => {
                    has_res_billing = true;
                    (ver_filter.is_empty() || ver.eq_ignore_ascii_case(ver_filter)).then_some(*res)
                }
                [attr, res] if !is_volc_enhance_version(attr) && cascade_is_res(res) => {
                    has_res_billing = true;
                    Some(*res)
                }
                _ => None,
            };
            if let Some(res) = res {
                if !disabled.contains(&lower) {
                    enabled.insert(res.to_string());
                }
            }
        }
    }

    if !rule.pricing_tiers.is_empty() && rule.pricing_tiers != "[]" {
        if let Ok(tiers) = serde_json::from_str::<Vec<serde_json::Value>>(&rule.pricing_tiers) {
            for tier in tiers {
                let Some(res) = tier.get("resolution").and_then(|v| v.as_str()) else { continue };
                if !cascade_is_res(res) {
                    continue;
                }
                has_res_billing = true;
                if tier.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true) {
                    enabled.insert(res.trim().to_ascii_lowercase());
                }
            }
        }
    }

    has_res_billing.then_some(enabled)
}

/// 格式与计费启用校验：仅当模型存在生效的分辨率计费配置时才进行开启拦截；非分辨率计费则直接放行。
pub(crate) fn cascade_check_resolution(
    db_rule: Option<&BillingRule>,
    cascade_version: &str,
    res_str: &str,
) -> AppResult<()> {
    let Some(rule) = db_rule else { return Ok(()) };
    let Some(enabled) = cascade_billing_enabled_resolutions(rule, cascade_version) else {
        return Ok(());
    };
    let key = res_str.trim().to_ascii_lowercase();
    if enabled.contains(&key) {
        return Ok(());
    }
    if rule.billing_rule == "video_quality" {
        let (norm_res, _) = crate::relay::pricing::duration::normalize_video_quality_res(res_str);
        if norm_res != "unknown" && enabled.contains(norm_res) {
            return Ok(());
        }
    }
    Err(AppError::BadRequest(format!("当前分辨率 {} 不支持", res_str.trim())))
}

/// `video_quality`（画质与帧率）专属前置门禁：同时校验分辨率与帧率范围在计费阶梯中是否已启用；
/// 请求未携带分辨率（如视频插帧保持原片分辨率）时不假想 `"1080p"`，仅校验存在任意启用阶梯匹配当前帧率。
pub(crate) fn cascade_check_video_quality_fps(
    db_rule: Option<&BillingRule>,
    res_str: Option<&str>,
    fps: Option<f64>,
) -> AppResult<()> {
    let Some(rule) = db_rule.filter(|r| r.billing_rule == "video_quality") else {
        return Ok(());
    };
    let Ok(tiers) = serde_json::from_str::<Vec<crate::relay::pricing::VideoQualityTier>>(&rule.pricing_tiers) else {
        return Ok(());
    };
    if tiers.is_empty() {
        return Ok(());
    }

    let fps_val = fps.unwrap_or(24.0);
    let Some(raw_res) = res_str.map(str::trim).filter(|s| !s.is_empty()) else {
        let fps_enabled = tiers.iter().any(|t| {
            t.enabled && crate::relay::pricing::duration::video_quality_fps_matches(&t.fps_range, fps_val)
        });
        if !fps_enabled {
            return Err(AppError::BadRequest(format!("当前帧率规格 ({}fps) 不支持", fps_val.round() as i64)));
        }
        return Ok(());
    };
    let (target_res, _) = crate::relay::pricing::duration::normalize_video_quality_res(raw_res);

    let mut res_enabled = false;
    let mut tier_enabled = false;
    for tier in tiers.iter().filter(|t| t.enabled) {
        if tier.resolution.eq_ignore_ascii_case(target_res) || tier.resolution.eq_ignore_ascii_case(raw_res) {
            res_enabled = true;
            if crate::relay::pricing::duration::video_quality_fps_matches(&tier.fps_range, fps_val) {
                tier_enabled = true;
                break;
            }
        }
    }

    if !res_enabled {
        return Err(AppError::BadRequest(format!("当前分辨率 {} 不支持", raw_res)));
    }
    if !tier_enabled {
        return Err(AppError::BadRequest(format!(
            "当前画质与帧率规格 ({} / {}fps) 不支持",
            raw_res,
            fps_val.round() as i64
        )));
    }
    Ok(())
}

/// 解析级联底座分辨率：预设档位安全回退默认一级底座，自定义档位未配置底座则抛错避免无意义调用
pub(crate) fn cascade_resolve_base(target: &str, res_base: &HashMap<String, String>) -> AppResult<String> {
    let key = crate::relay::usage_extractor::normalize_resolution_label(target);
    let configured = res_base.get(&key).map(String::as_str).filter(|s| !s.trim().is_empty());

    match key.as_str() {
        "480p" => Ok(configured.filter(|&b| b == "480p" || b == "720p").unwrap_or("480p").into()),
        "540p" => Ok(configured.filter(|&b| b == "480p" || b == "540p").unwrap_or("540p").into()),
        "720p" => Ok(configured.filter(|&b| b == "480p" || b == "720p").unwrap_or("480p").into()),
        "1080p" => Ok(configured.filter(|&b| matches!(b, "720p" | "480p" | "1080p")).unwrap_or("720p").into()),
        "2k" | "4k" => Ok(configured.filter(|&b| matches!(b, "1080p" | "720p" | "480p")).unwrap_or("1080p").into()),
        _ => configured
            .map(|b| b.trim().to_string())
            .ok_or_else(|| AppError::BadRequest(format!("级联规则未配置分辨率 {} 的底座", target.trim()))),
    }
}

/// 根据目标分辨率与成片宽高比（如 "1:1", "3:4" 等），从规则中解析短边限制像素
pub(crate) fn resolve_cascade_res_limit(
    res_limit: &HashMap<String, i64>,
    target_res: &str,
    ratio_opt: Option<&str>,
) -> Option<i64> {
    let norm_res = target_res.trim().to_ascii_lowercase();
    // 1. 优先匹配指定比例（如 "720p@1:1"）
    if let Some(r) = ratio_opt {
        let key = format!("{}@{}", norm_res, r.trim().to_ascii_lowercase());
        if let Some(&limit) = res_limit.get(&key).filter(|&&l| (128..=4320).contains(&l)) {
            return Some(limit);
        }
    }
    // 2. 兜底匹配该分辨率全局短边（如 "720p"）
    res_limit.get(&norm_res).copied().filter(|&l| (128..=4320).contains(&l))
}

/// 级联封装前裁剪角点：720p←480p（crop_480p）：仅 ratio∈{16:9,9:16}，裁 480p 原片（兼容历史未存坐标规则的默认兜底）。
#[cfg_attr(not(any(feature = "plugin_tencent_enhance", feature = "plugin_volcengine_enhance")), allow(dead_code))]
pub(super) fn cascade_crop_rect(
    stage1_resp: &serde_json::Value,
    target_resolution: &str,
    field_hints: &[&serde_json::Value],
    resolved: &forward::ResolvedForward,
) -> Option<(i32, i32, i32, i32)> {
    if !target_resolution.eq_ignore_ascii_case("720p") || !resolved.crop_480p {
        return None;
    }
    let base_is_480p = cascade_json_root_str(stage1_resp, "resolution")
        .map(|r| r.eq_ignore_ascii_case("480p"))
        .unwrap_or_else(|| cascade_resolve_base("720p", &resolved.res_base).is_ok_and(|b| b.eq_ignore_ascii_case("480p")));
    if !base_is_480p {
        return None;
    }
    let ratio = cascade_json_root_str(stage1_resp, "ratio")
        .or_else(|| {
            field_hints
                .iter()
                .find_map(|h| cascade_json_root_str(h, "ratio"))
        })?
        .to_ascii_lowercase();
    cascade_crop_coords(&ratio, resolved)
}

fn cascade_crop_coords(ratio: &str, resolved: &forward::ResolvedForward) -> Option<(i32, i32, i32, i32)> {
    if resolved.crop_timing == "post" {
        return match ratio {
            "16:9" => Some(resolved.crop_coords_720p.get("16:9").copied().unwrap_or((1, 0, 1281, 720))),
            "9:16" => Some(resolved.crop_coords_720p.get("9:16").copied().unwrap_or((0, 1, 720, 1281))),
            _ => None,
        };
    }
    let is_tencent = resolved.cascade_engine.eq_ignore_ascii_case("tencent");
    match ratio {
        "16:9" => Some(resolved.crop_coords_480p.get("16:9").copied().unwrap_or(
            if is_tencent {
                (0, 5, 864, 491)
            } else {
                (2, 6, 862, 490)
            },
        )),
        "9:16" => Some(resolved.crop_coords_480p.get("9:16").copied().unwrap_or(
            if is_tencent {
                (5, 0, 491, 864)
            } else {
                (6, 2, 490, 862)
            },
        )),
        _ => None,
    }
}

/// 480p←720p 目标宽高转码判定：
/// 仅当目标分辨率为 480p 且阶段一底座为 720p 时，按比例从 `resolved.transcode_480p` 查找目标 (宽, 高)；
/// 未命中（如未配置该比例或底座非 720p）返回 None，调用方自动回退原本的 480p 封装增强。
pub(super) fn resolve_cascade_transcode_480p(
    stage1_resp: &serde_json::Value,
    target_resolution: &str,
    ratio_opt: Option<&str>,
    resolved: &forward::ResolvedForward,
) -> Option<(i64, i64)> {
    if !target_resolution.eq_ignore_ascii_case("480p") {
        return None;
    }
    let base_is_720p = cascade_json_root_str(stage1_resp, "resolution")
        .map(|r| r.eq_ignore_ascii_case("720p"))
        .unwrap_or_else(|| cascade_resolve_base("480p", &resolved.res_base).is_ok_and(|b| b.eq_ignore_ascii_case("720p")));
    if !base_is_720p {
        return None;
    }
    let ratio = ratio_opt?.trim().to_ascii_lowercase();
    resolved
        .transcode_480p
        .get(&ratio)
        .copied()
        .filter(|&(w, h)| (128..=4096).contains(&w) && (128..=4096).contains(&h))
}

pub(crate) struct CascadeS1PrepareCtx<'a> {
    #[cfg_attr(not(any(feature = "plugin_tencent_enhance", feature = "plugin_volcengine_enhance")), allow(dead_code))]
    pub state: &'a Arc<AppState>,
    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(dead_code))]
    pub token: &'a ApiToken,
    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(dead_code))]
    pub ctx: &'a proxy::UserContext,
    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(dead_code))]
    pub entry_path: &'a str,
    pub model: &'a str,
    pub body: &'a serde_json::Value,
    pub upstream_body: &'a mut serde_json::Value,
    pub resolved: &'a forward::ResolvedForward,
    pub db_rule: Option<&'a BillingRule>,
    pub req_features: &'a mut ExtractedFeatures,
    pub req_res: Option<&'a str>,
    pub has_draft: bool,
}

/// 级联超分阶段一预处理：校验样片与 MOV 模板、生成 S1 级联标签、校验目标分辨率、回填底座分辨率与参考特征、并按引擎锁定 S2 渠道。
#[cfg_attr(not(all(feature = "plugin_tencent_enhance", feature = "plugin_volcengine_enhance")), allow(unused_variables))]
pub(crate) async fn prepare_s1(c: CascadeS1PrepareCtx<'_>) -> AppResult<serde_json::Value> {
    if c.body["draft"].as_bool().unwrap_or(false) || c.has_draft {
        return Err(AppError::BadRequest("封装模型不支持样片".into()));
    }
    let is_req_mov = c.body["output_format"]
        .as_str()
        .or_else(|| c.upstream_body["output_format"].as_str())
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("mov"));

    let is_tencent = c.resolved.cascade_engine == "tencent";
    if is_req_mov && is_tencent {
        #[cfg(feature = "plugin_tencent_enhance")]
        {
            let mov_check = match crate::api::plugins::tencent_enhance::load_ready_config(c.state).await {
                Ok(cfg) if cfg.template_transcode_mov > 0 => Ok(()),
                Ok(_) => crate::api::plugins::tencent_enhance::ensure_mov_transcode_template(c.state)
                    .await
                    .map(|_| ())
                    .map_err(|_| "未开启 mov格式".to_string()),
                Err(_) => Err("当前服务暂不可用，请稍后重试".to_string()),
            };
            if let Err(msg) = mov_check {
                return Err(AppError::BadRequest(msg));
            }
        }
    }

    let target_key = c.req_res.unwrap_or("720p").trim().to_ascii_lowercase();
    let req_ratio = c.body["ratio"].as_str().or_else(|| c.upstream_body["ratio"].as_str());
    let enhance_enabled = c.resolved.is_res_enhance_enabled(&target_key);
    let mut cascade_val = if !enhance_enabled {
        serde_json::json!({ "resolution": target_key, "skip_s2": true })
    } else if is_tencent {
        #[cfg(feature = "plugin_tencent_enhance")]
        { crate::api::plugins::tencent_cascade_s1_tag(c.state, &target_key, &c.resolved.res_limit).await? }
        #[cfg(not(feature = "plugin_tencent_enhance"))]
        return Err(AppError::BadRequest("当前服务暂不可用，请稍后重试".into()));
    } else {
        #[cfg(feature = "plugin_volcengine_enhance")]
        {
            crate::api::plugins::volc_cascade_s1_tag(
                &target_key, req_ratio, &c.resolved.res_enhance, &c.resolved.res_scene,
                &c.resolved.res_limit, &c.resolved.res_limit_fallback,
            )
        }
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        return Err(AppError::NotFound("模型无可用渠道".into()));
    };

    if is_req_mov {
        cascade_val["output_format"] = serde_json::json!("mov");
    }
    let cascade_version = cascade_val.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string();

    cascade_check_resolution(
        c.db_rule,
        if is_tencent || !enhance_enabled { "" } else { &cascade_version },
        &target_key,
    )?;

    let base_res = cascade_resolve_base(&target_key, &c.resolved.res_base)?;
    #[cfg(feature = "commercial_plugins")]
    if c.ctx.merchant_id != 0 {
        cascade_val["merchant_pricing"] = merchant_cascade_pricing_at_submission(
            c.resolved, &target_key, &base_res, enhance_enabled,
        )?;
    }
    c.upstream_body["resolution"] = serde_json::json!(base_res);
    c.req_features.resolution.get_or_insert_with(|| base_res.clone());
    if c.resolved.cascade_token_mode == "pixel" {
        cascade_val["token_mode"] = serde_json::json!("pixel");
        if c.resolved.is_res_pixel_s1(&target_key) {
            cascade_val["pixel_src"] = serde_json::json!("s1");
        }
    }
    crate::relay_debug!(
        "[Cascade] 模型: {}, 引擎: {}, 用量: {}, 增强: {}({}), 目标: {}, 底座: {}, 场景: {}",
        c.model,
        if !enhance_enabled { "skip_s2" } else { &c.resolved.cascade_engine },
        &c.resolved.cascade_token_mode,
        cascade_version,
        cascade_val.get("mid").and_then(|v| v.as_str()).unwrap_or(""),
        target_key,
        base_res,
        cascade_val.get("scene").and_then(|v| v.as_str()).unwrap_or("-")
    );

    #[cfg(feature = "plugin_volcengine_enhance")]
    if enhance_enabled && !is_tencent {
        cascade_val = crate::api::plugins::lock_volc_cascade_s2_channel(
            c.state, c.token, c.ctx, c.entry_path, cascade_val,
        )
        .await?;
    }
    Ok(cascade_val)
}

/// 仅级联计费规则需要提取输入参考视频 URL（避免每轮重试遍历大体积请求体）
pub(crate) fn collect_s1_ref_video_urls(
    resolved: &forward::ResolvedForward,
    db_rule: Option<&BillingRule>,
    body: &serde_json::Value,
) -> Result<Vec<String>, String> {
    if resolved.is_cascade
        && (resolved.cascade_token_mode == "pixel"
            || db_rule.is_some_and(|r| r.billing_rule == "volc_enhance_cascade"))
    {
        proxy::extract_request_video_urls(body, false)
    } else {
        Ok(Vec::new())
    }
}

/// 探测参考视频总时长并写入 `plugin_tag.cascade.input_duration`
pub(crate) async fn probe_s1_input_duration(
    client: &reqwest::Client,
    video_urls: &[String],
    plugin_tag: &mut Option<String>,
) -> Result<(), String> {
    if video_urls.is_empty() {
        return Ok(());
    }
    let dur = proxy::sum_remote_media_duration(client, video_urls, false).await?;
    if dur > 0.0 {
        if let Some(ref mut tag) = plugin_tag {
            if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(tag) {
                if let Some(c) = v.get_mut("cascade") {
                    c["input_duration"] = serde_json::json!(dur);
                }
                *tag = v.to_string();
            }
        }
    }
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
enum FrozenMerchantCrop {
    Disabled,
    Enabled {
        base: String,
        post: bool,
        landscape: (i32, i32, i32, i32),
        portrait: (i32, i32, i32, i32),
    },
}

#[cfg(feature = "commercial_plugins")]
impl FrozenMerchantCrop {
    fn parse(value: &serde_json::Value) -> Result<Self, sqlx::Error> {
        let invalid = || sqlx::Error::Protocol("merchant cascade: crop policy invalid".into());
        let crop: Self = serde::Deserialize::deserialize(value).map_err(|_| invalid())?;
        if let Self::Enabled { base, landscape, portrait, .. } = &crop {
            let valid = |&(x1, y1, x2, y2): &(i32, i32, i32, i32)| x2 > x1 && y2 > y1;
            if !matches!(base.as_str(), "480p" | "720p") || !valid(landscape) || !valid(portrait) {
                return Err(invalid());
            }
        }
        Ok(crop)
    }
}

/// Capture the selected resolution, multiplier and applicable crop before dispatch.
#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_cascade_pricing_at_submission(
    resolved: &forward::ResolvedForward, resolution: &str, base: &str, enhance_enabled: bool,
) -> Result<serde_json::Value, crate::error::AppError> {
    let key = forward::normalize_res_mul_key(resolution);
    let Some(invalid_keys) = &resolved.invalid_res_mul_keys else { return Err(crate::error::AppError::Conflict("商户级联倍率配置无效".into())) };
    if key.is_empty() || invalid_keys.contains(&key) || resolved.res_mul.get(&key).is_some_and(|value| !value.is_finite() || *value <= 0.0) {
        return Err(crate::error::AppError::Conflict("商户级联倍率配置无效".into()));
    }
    let multiplier = forward::lookup_res_mul(&resolved.res_mul, &key);
    if !multiplier.is_finite() || multiplier <= 0.0 { return Err(crate::error::AppError::Conflict("商户级联倍率配置无效".into())); }
    let mut pricing = serde_json::json!({"resolution": key, "multiplier": multiplier});
    if resolved.cascade_token_mode == "pixel" {
        let use_s1 = resolved.is_res_pixel_s1(&key);
        pricing["pixel_src"] = serde_json::json!(if use_s1 { "s1" } else { "s2" });
        if !use_s1 && key == "720p" && enhance_enabled {
            let invalid = || AppError::Conflict("商户级联裁剪配置无效".into());
            let crop = if resolved.crop_480p {
                FrozenMerchantCrop::Enabled {
                    base: base.to_owned(),
                    post: resolved.crop_timing == "post",
                    landscape: cascade_crop_coords("16:9", resolved).ok_or_else(invalid)?,
                    portrait: cascade_crop_coords("9:16", resolved).ok_or_else(invalid)?,
                }
            } else { FrozenMerchantCrop::Disabled };
            pricing["crop"] = serde_json::to_value(crop).map_err(|_| invalid())?;
        }
    }
    Ok(pricing)
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_cascade_pricing_from_tag(tag: &str) -> Result<Option<serde_json::Value>, sqlx::Error> {
    let value: serde_json::Value = match serde_json::from_str(tag) {
        Ok(value) => value,
        Err(_) if !tag.contains("cascade") => return Ok(None),
        Err(_) => return Err(sqlx::Error::Protocol("merchant cascade: invalid tag".into())),
    };
    let Some(cascade) = value.get("cascade") else { return Ok(None) };
    let pricing = cascade.get("merchant_pricing").and_then(|value| value.as_object())
        .ok_or_else(|| sqlx::Error::Protocol("merchant cascade: pricing missing".into()))?;
    let resolution = pricing.get("resolution").and_then(|value| value.as_str()).filter(|value| !value.is_empty())
        .ok_or_else(|| sqlx::Error::Protocol("merchant cascade: resolution invalid".into()))?;
    let target = cascade.get("resolution").and_then(|value| value.as_str())
        .ok_or_else(|| sqlx::Error::Protocol("merchant cascade: target missing".into()))?;
    let multiplier = pricing.get("multiplier").and_then(|value| value.as_f64()).filter(|value| value.is_finite() && *value > 0.0)
        .ok_or_else(|| sqlx::Error::Protocol("merchant cascade: multiplier invalid".into()))?;
    if resolution != forward::normalize_res_mul_key(target) || resolution != forward::normalize_res_mul_key(resolution) {
        return Err(sqlx::Error::Protocol("merchant cascade: resolution mismatch".into()));
    }
    let mut snapshot = serde_json::json!({"resolution": resolution, "multiplier": multiplier});
    match (cascade.get("token_mode").and_then(serde_json::Value::as_str), pricing.get("pixel_src")) {
        (Some("pixel"), Some(source)) => {
            let tagged_source = cascade.get("pixel_src").and_then(serde_json::Value::as_str).unwrap_or("s2");
            if !matches!(tagged_source, "s1" | "s2") || source.as_str() != Some(tagged_source) {
                return Err(sqlx::Error::Protocol("merchant cascade: pixel source mismatch".into()));
            }
            snapshot["pixel_src"] = source.clone();
        }
        (None, None) => {}
        _ => return Err(sqlx::Error::Protocol("merchant cascade: pixel pricing mismatch".into())),
    }
    if let Some(crop) = pricing.get("crop") {
        if resolution != "720p" || snapshot["pixel_src"].as_str() != Some("s2")
            || cascade.get("skip_s2").and_then(serde_json::Value::as_bool) == Some(true)
        {
            return Err(sqlx::Error::Protocol("merchant cascade: unexpected crop policy".into()));
        }
        FrozenMerchantCrop::parse(crop)?;
        snapshot["crop"] = crop.clone();
    }
    Ok(Some(snapshot))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn restore_merchant_cascade_pricing(merchant_id: i64, features: &str, tag: &str, resolved: &mut forward::ResolvedForward) -> Result<(), sqlx::Error> {
    if merchant_id == 0 { return Ok(()); }
    let candidate = merchant_cascade_pricing_from_tag(tag)?;
    if candidate.is_none() && !features.contains("locked_cascade_pricing") {
        if resolved.is_cascade { return Err(sqlx::Error::Protocol("merchant cascade: pricing missing".into())); }
        return Ok(());
    }
    let features: serde_json::Value = serde_json::from_str(features).map_err(|_| sqlx::Error::Protocol("merchant cascade: invalid billing features".into()))?;
    let frozen = features.get("locked_cascade_pricing").filter(|value| !value.is_null());
    if merchant_id < 0 || frozen != candidate.as_ref() { return Err(sqlx::Error::Protocol("merchant cascade: pricing snapshot mismatch".into())); }
    let Some(pricing) = candidate else { return Ok(()) };
    if !resolved.is_cascade { return Err(sqlx::Error::Protocol("merchant cascade: forwarding rule unavailable".into())); }
    let resolution = pricing["resolution"].as_str().ok_or_else(|| sqlx::Error::Protocol("merchant cascade: resolution invalid".into()))?;
    let multiplier = pricing["multiplier"].as_f64().ok_or_else(|| sqlx::Error::Protocol("merchant cascade: multiplier invalid".into()))?;
    if let Some(crop) = pricing.get("crop") {
        let crop = FrozenMerchantCrop::parse(crop)?;
        match crop {
            FrozenMerchantCrop::Disabled => resolved.crop_480p = false,
            FrozenMerchantCrop::Enabled { base, post, landscape, portrait } => {
                resolved.crop_480p = true;
                resolved.crop_timing = if post { "post" } else { "pre" }.into();
                resolved.res_base.insert("720p".into(), base);
                let coords = if post { &mut resolved.crop_coords_720p } else { &mut resolved.crop_coords_480p };
                coords.insert("16:9".into(), landscape);
                coords.insert("9:16".into(), portrait);
            }
        }
    }
    resolved.res_mul.clear();
    resolved.res_mul.insert(resolution.to_string(), multiplier);
    resolved.invalid_res_mul_keys = Some(Vec::new());
    Ok(())
}
