/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::types::{ResolutionTier, SizeTier, VolcSeedreamTier};
use super::utils::{
    calc_input_image_cost, is_request_per_1k, lookup_price_table, lookup_price_table_max,
    lookup_price_table_prefix_max, normalize_pixel_size, parse_pixels_wan_from_size,
    translate_billing_key,
};

/// 从匹配到的档位中提取最终费率：画质独立定价时按 quality 选取；若对应画质单价未填或 <=0，回退至档位基础价/同档最高有效画质价防 0 元击穿
fn resolve_tier_rate(tier: &SizeTier, quality: &Option<String>) -> (f64, String) {
    if tier.quality_pricing {
        let q = quality.as_deref().unwrap_or("medium");
        let picked = match q {
            "low" => tier.rate_low,
            "high" => tier.rate_high,
            _ => tier.rate_medium, // medium 或未知画质默认取中画质
        };
        let r = picked.filter(|&v| v > 0.0).unwrap_or_else(|| {
            if tier.rate > 0.0 {
                tier.rate
            } else {
                [tier.rate_high, tier.rate_medium, tier.rate_low]
                    .into_iter()
                    .flatten()
                    .fold(0.0_f64, f64::max)
            }
        });
        (r, format!("画质:{}", q))
    } else {
        (tier.rate, String::new())
    }
}

/// 取所有启用档位中的最高费率（用于未匹配时兜底）
fn max_tier_rate(tiers: &[SizeTier], quality: &Option<String>) -> Option<(f64, String)> {
    tiers
        .iter()
        .filter(|t| t.enabled)
        .map(|t| {
            let (r, _) = resolve_tier_rate(t, quality);
            (r, t.size.clone())
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// 在启用阶梯中按分辨率忽略大小写精确匹配；未命中则兜底返回单价最高的启用阶梯（第二个返回值为是否精确命中）
fn pick_resolution_tier<'a>(
    tiers: &'a [ResolutionTier],
    res: &str,
) -> (Option<&'a ResolutionTier>, bool) {
    if let Some(t) = tiers
        .iter()
        .find(|t| t.enabled && t.resolution.eq_ignore_ascii_case(res))
    {
        return (Some(t), true);
    }
    let fallback = tiers
        .iter()
        .filter(|t| t.enabled)
        .max_by(|a, b| a.rate.total_cmp(&b.rate));
    (fallback, false)
}

/// 应用提示词扩写倍率（extended_config.prompt_extend_multiplier）
fn apply_prompt_extend(ext_json: &str, prompt_extend: bool, rate: &mut f64, detail_desc: &mut String) {
    if !prompt_extend {
        return;
    }
    if let Ok(ext) = serde_json::from_str::<serde_json::Value>(ext_json) {
        if let Some(m) = ext.get("prompt_extend_multiplier").and_then(|v| v.as_f64()) {
            *rate *= m;
            detail_desc.push_str(&format!(" [提示词扩写 x{}]", m));
        }
    }
}

fn norm_tool_ver(v: Option<&str>) -> &str {
    v.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("standard")
}

/// 火山图像增强前置版本启用门禁：当计费规则为 `volc_image_enhance` 且配置了 `price_table` 时，
/// 校验生效版本（缺省 `standard`）存在于启用项中且未被 `price_table_disabled` 禁用，防管理员下线高价档后产生上游资损
pub fn check_tool_version_enabled(
    db_rule: Option<&crate::models::BillingRule>,
    tool_version: Option<&str>,
) -> Result<(), String> {
    let Some(ext) = db_rule
        .filter(|r| r.billing_rule == "volc_image_enhance")
        .and_then(|r| serde_json::from_str::<serde_json::Value>(&r.extended_config).ok())
        .filter(|v| v.get("price_table").and_then(|p| p.as_object()).is_some_and(|m| !m.is_empty()))
    else {
        return Ok(());
    };
    let ver = norm_tool_ver(tool_version);
    (lookup_price_table(&ext, ver).is_some())
        .then_some(())
        .ok_or_else(|| format!("当前图像画质增强版本 ({ver}) 暂不支持或未开放"))
}

/// 按次/按张/按像素/按字符等固定或规格维度的计费策略
pub fn compute_requests_cost(
    rule: &crate::models::BillingRule,
    discount: f64,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> (f64, String) {
    let mut rate = rule.fixed_rate;
    let mut count = 1.0;
    let per_1k = rule.billing_rule == "volc_image_enhance"
        || (matches!(rule.billing_rule.as_str(), "standard" | "fixed" | "")
            && is_request_per_1k(&rule.extended_config));
    let mut detail_desc = if per_1k {
        "固定按千次计费"
    } else {
        "固定按次计费"
    }
    .to_string();

    if rule.billing_rule == "per_image" {
        // 按张计费：严格使用从响应提取的实际图片数量；无有效图则不计费（由上层判失败）
        count = match features.image_count {
            Some(c) if c > 0 => c as f64,
            _ => {
                crate::relay_debug!(
                    "[Billing] per_image 规则未获取到有效图片数量，按 0 张不计费"
                );
                0.0
            }
        };
        detail_desc = "按张返回计费".to_string();
        apply_prompt_extend(
            &rule.extended_config,
            features.prompt_extend,
            &mut rate,
            &mut detail_desc,
        );
        if features.has_image_ref {
            if let Ok(ext) = serde_json::from_str::<serde_json::Value>(&rule.extended_config) {
                if let Some(m) = ext.get("image_ref_multiplier").and_then(|v| v.as_f64()) {
                    rate *= m;
                    detail_desc.push_str(&format!(" [图生图 x{}]", m));
                }
            }
        }
    } else if rule.billing_rule == "image_resolution" {
        count = features.image_count.map(|c| c.max(0) as f64).unwrap_or(1.0);
        detail_desc = format!("分辨率匹配计费(默认单价: {})", rate);
        let res = features.resolution.as_deref().unwrap_or("1k");
        if let Ok(tiers) = serde_json::from_str::<Vec<ResolutionTier>>(&rule.pricing_tiers) {
            match pick_resolution_tier(&tiers, res) {
                (Some(tier), true) => {
                    rate = tier.rate;
                    detail_desc = format!(
                        "命中分辨率阶梯 {} 单价: {}",
                        res,
                        crate::money::format_clean_money(rate)
                    );
                    if features.has_image_ref {
                        if let Some(m) = tier.image_ref_multiplier.filter(|&m| m != 1.0) {
                            rate *= m;
                            detail_desc.push_str(&format!(" [图生图 x{}]", m));
                        }
                    }
                }
                (Some(tier), false) => {
                    rate = tier.rate;
                    detail_desc = format!(
                        "分辨率{}未命中,兜底最高阶梯({} 单价:{})",
                        res,
                        tier.resolution,
                        crate::money::format_clean_money(rate)
                    );
                }
                (None, _) => {}
            }
        }
        apply_prompt_extend(
            &rule.extended_config,
            features.prompt_extend,
            &mut rate,
            &mut detail_desc,
        );
    } else if rule.billing_rule == "image_resolution_io" {
        let output_n = features.image_count.map(|c| c.max(0)).unwrap_or(1);
        let input_n = features.image_ref_count.unwrap_or(0);
        let res = features.resolution.as_deref().unwrap_or("1k");
        let tiers =
            serde_json::from_str::<Vec<ResolutionTier>>(&rule.pricing_tiers).unwrap_or_default();
        let (in_rate, out_rate, hit_res) =
            pick_resolution_tier(&tiers, res).0.map_or(
                (0.0, rule.fixed_rate, res),
                |t| (t.input_rate, t.rate, &t.resolution),
            );
        let cost = (input_n as f64 * in_rate + output_n as f64 * out_rate) * discount;
        return (
            cost,
            format!(
                "命中分辨率 {} -> (输入:{}张*{} + 生成:{}张*{}) * {:.2}倍率",
                hit_res, input_n, in_rate, output_n, out_rate, discount
            ),
        );
    } else if rule.billing_rule == "image_size_pixel" {
        // 按分辨率像素计费：匹配 size 参数（如 1024x1024），支持画质独立定价
        count = features.image_count.map(|c| c.max(0) as f64).unwrap_or(1.0);
        detail_desc = format!("分辨率像素匹配计费(默认单价: {})", rate);
        let raw_size = features.size.as_deref().unwrap_or("");
        let normalized = normalize_pixel_size(raw_size);

        if let Ok(tiers) = serde_json::from_str::<Vec<SizeTier>>(&rule.pricing_tiers) {
            let matched_tier = (!normalized.is_empty())
                .then(|| {
                    tiers
                        .iter()
                        .find(|t| t.enabled && normalize_pixel_size(&t.size) == normalized)
                })
                .flatten();

            if let Some(tier) = matched_tier {
                let (r, q_desc) = resolve_tier_rate(tier, &features.quality);
                rate = r;
                detail_desc = if q_desc.is_empty() {
                    format!(
                        "命中分辨率像素 {} 单价: {}",
                        normalized,
                        crate::money::format_clean_money(rate)
                    )
                } else {
                    format!(
                        "命中分辨率像素 {} {} 单价: {}",
                        normalized,
                        q_desc,
                        crate::money::format_clean_money(rate)
                    )
                };
                if features.has_image_ref {
                    if let Some(m) = tier.image_ref_multiplier.filter(|&m| m != 1.0) {
                        rate *= m;
                        detail_desc.push_str(&format!(" [图生图 x{}]", m));
                    }
                }
            } else if let Some((mr, ms)) = max_tier_rate(&tiers, &features.quality) {
                rate = mr;
                detail_desc = if normalized.is_empty() {
                    format!(
                        "size({})无法解析,兜底最高阶梯({} 单价:{})",
                        raw_size,
                        ms,
                        crate::money::format_clean_money(mr)
                    )
                } else {
                    format!(
                        "分辨率像素{}未命中,兜底最高阶梯({} 单价:{})",
                        normalized,
                        ms,
                        crate::money::format_clean_money(mr)
                    )
                };
            }
        }
        apply_prompt_extend(
            &rule.extended_config,
            features.prompt_extend,
            &mut rate,
            &mut detail_desc,
        );
    } else if rule.billing_rule == "vidu_image" {
        // 腾讯云 Vidu 图片精确查表：属性×分辨率 → 元/张
        count = features.image_count.map(|c| c.max(0) as f64).unwrap_or(1.0);
        detail_desc = format!("Vidu图片查表(默认单价: {})", rate);
        if let Ok(ext) = serde_json::from_str::<serde_json::Value>(&rule.extended_config) {
            let res = features.resolution.as_deref().unwrap_or("1k");
            let ref_count = features.image_ref_count.unwrap_or(0);
            let attr = if !features.has_image_ref {
                "text"
            } else if ref_count <= 1 {
                "img2img"
            } else if ref_count <= 3 {
                "ref_1_3"
            } else {
                "ref_4_7"
            };
            let table_key = format!("{}|{}", attr, res);
            if let Some(tr) = lookup_price_table(&ext, &table_key) {
                rate = tr;
                detail_desc = format!(
                    "Vidu图片查表({} 单价:{})",
                    translate_billing_key(&table_key),
                    rate
                );
            } else if let Some((mk, mp)) = lookup_price_table_prefix_max(&ext, attr) {
                rate = mp;
                detail_desc = format!(
                    "Vidu图片{}未命中,兜底最高价({} 单价:{})",
                    translate_billing_key(&table_key),
                    translate_billing_key(&mk),
                    mp
                );
            }
        }
    } else if rule.billing_rule == "volc_image_enhance" {
        // 火山 MediaKit 图像画质增强：按 tool_version（standard / professional / max）查 price_table（元/千次），未命中兜底全表最高有效价防击穿
        let ver = norm_tool_ver(features.tool_version.as_deref());
        let ext = serde_json::from_str::<serde_json::Value>(&rule.extended_config).ok();
        detail_desc = if let Some(tr) = ext.as_ref().and_then(|e| lookup_price_table(e, ver)) {
            rate = tr;
            format!("火山图像增强查表({} 单价:{})", translate_billing_key(ver), crate::money::format_clean_money(rate))
        } else if let Some((mk, mp)) = ext.as_ref().and_then(lookup_price_table_max) {
            rate = mp;
            format!("火山图像增强{}未命中,兜底最高价({} 单价:{})", translate_billing_key(ver), translate_billing_key(&mk), crate::money::format_clean_money(mp))
        } else {
            format!("火山图像增强查表(默认单价: {})", crate::money::format_clean_money(rate))
        };
    } else if rule.billing_rule == "characters" {
        // 按字符数计费（语音合成等）：text_characters / 10000 * fixed_rate * discount
        // fixed_rate 单位：元/万字符（如 2.8 表示 2.8元/万字符）
        let chars = features.text_characters.unwrap_or(0) as f64;
        count = chars / 10000.0;
        detail_desc = format!("按字符计费({}字符)", chars as i32);
    } else if rule.billing_rule == "volc_seedream_pro" {
        // 输入图超额（free_image_count，缺省 1）+ 输出逐张按实际像素档位匹配求和
        // layer_decomposition=true 且阶梯填了图层单价则走图层价，否则回退单图价；因审核未成功输出的图片不计费
        if features.output_image_sizes.is_empty() && features.image_count == Some(0) {
            return (
                0.0,
                "火山Seedream计费 -> 未成功输出图片(0张), 不计费".to_string(),
            );
        }

        let (input_cost, input_desc) = calc_input_image_cost(
            &rule.extended_config,
            1,
            features.image_ref_count,
            rule.prompt_rate,
        );
        let fallback_rate = if rule.fixed_rate > 0.0 { rule.fixed_rate } else { 0.60 };
        let mut tiers =
            serde_json::from_str::<Vec<VolcSeedreamTier>>(&rule.pricing_tiers).unwrap_or_default();
        tiers.sort_by(|a, b| a.max_pixels_wan.total_cmp(&b.max_pixels_wan));

        let resolve_one = |raw_size: Option<&str>| -> (f64, f64, String) {
            let parsed_wan = raw_size
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map_or(Some(104.8576), parse_pixels_wan_from_size);
            let wan_val = parsed_wan.unwrap_or(0.0);
            if let Some(tier) = parsed_wan
                .and_then(|wan| tiers.iter().find(|t| t.enabled && wan <= t.max_pixels_wan))
                .or_else(|| tiers.iter().rfind(|t| t.enabled))
            {
                let (r, mode) = tier
                    .layer_rate
                    .filter(|&r| features.layer_decomposition && r > 0.0)
                    .map_or((tier.rate, "单图"), |r| (r, "图层"));
                let desc = format!(
                    "命中阶梯(<= {:.0}万像素 {} 单价: {})",
                    tier.max_pixels_wan,
                    mode,
                    crate::money::format_clean_money(r)
                );
                (r, wan_val, desc)
            } else {
                (fallback_rate, wan_val, "默认输出单价".to_string())
            }
        };

        let (output_cost, output_desc) = if features.output_image_sizes.is_empty() {
            let image_count = features.image_count.map(|c| c.max(0) as f64).unwrap_or(1.0);
            let (output_rate, total_pixels_wan, match_desc) = resolve_one(features.size.as_deref());
            (
                image_count * output_rate,
                format!(
                    "输出图: {}张*[总像素: {:.2}万, {}]",
                    image_count, total_pixels_wan, match_desc
                ),
            )
        } else {
            let mut sum_cost = 0.0;
            let mut groups: Vec<(String, usize)> = Vec::new();
            for sz in &features.output_image_sizes {
                let (r, _, desc) =
                    resolve_one((!sz.is_empty()).then_some(sz.as_str()).or(features.size.as_deref()));
                sum_cost += r;
                if let Some(g) = groups.iter_mut().find(|g| g.0 == desc) {
                    g.1 += 1;
                } else {
                    groups.push((desc, 1));
                }
            }
            let parts: Vec<String> = groups
                .into_iter()
                .map(|(d, n)| format!("{}张*{}", n, d))
                .collect();
            (
                sum_cost,
                format!("输出图: {}张[{}]", features.output_image_sizes.len(), parts.join(" + ")),
            )
        };

        return (
            (input_cost + output_cost) * discount,
            format!(
                "火山Seedream计费 -> ({} + {})*{:.2}倍率",
                input_desc, output_desc, discount
            ),
        );
    }

    if per_1k {
        let cost = (count / 1000.0) * rate * discount;
        (
            cost,
            format!(
                "{} -> ({}次÷1000 * {}单价/千次 * {:.2}倍率)",
                detail_desc,
                count,
                crate::money::format_clean_money(rate),
                discount
            ),
        )
    } else {
        let cost = count * rate * discount;
        (
            cost,
            format!(
                "{} -> ({}量 * {}单价 * {:.2}倍率)",
                detail_desc,
                count,
                crate::money::format_clean_money(rate),
                discount
            ),
        )
    }
}
