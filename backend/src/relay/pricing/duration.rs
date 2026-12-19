/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::types::{ResolutionTier, VideoQualityTier};
use super::utils::{
    calc_input_image_cost, ceil_billable_seconds, is_duration_per_minute, lookup_price_table,
    lookup_price_table_max, lookup_price_table_prefix_max, pre_deduct_video_seconds, translate_billing_key,
};

/// 按生成时长（秒/分钟）及视频相关高级阶梯的计费策略
pub fn compute_duration_cost(
    rule: &crate::models::BillingRule,
    discount: f64,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> (f64, String) {
    // 统一按整秒向上取整计费（按分钟规则也先整秒向上取整再折算分钟）
    let out_dur = ceil_billable_seconds(features.duration_seconds.unwrap_or(0.0));
    let in_dur = ceil_billable_seconds(features.video_ref_seconds.unwrap_or(0.0));
    let dur = out_dur + in_dur;
    let per_minute = rule.billing_rule == "volc_audio_gen"
        || (matches!(rule.billing_rule.as_str(), "standard" | "video_quality")
            && is_duration_per_minute(&rule.extended_config));
    let mut rate = rule.duration_rate;
    let mut detail_desc = if per_minute {
        "固定按分钟时长计费"
    } else {
        "固定按秒时长计费"
    }
    .to_string();

    // 分辨率阶梯匹配（video_resolution / minimax_h3 共用）
    let match_res_rate = |resolution: Option<&str>, allow_max_without_res: bool| -> (f64, String) {
        if resolution.is_none() && !allow_max_without_res {
            return (rate, format!("默认单价: {}", rate));
        }
        let Ok(tiers) = serde_json::from_str::<Vec<ResolutionTier>>(&rule.pricing_tiers) else {
            return (rate, format!("默认单价: {}", rate));
        };
        let mut max_rate: Option<f64> = None;
        let mut max_res = String::new();
        for tier in &tiers {
            if !tier.enabled {
                continue;
            }
            if max_rate.is_none_or(|mr| tier.rate > mr) {
                max_rate = Some(tier.rate);
                max_res = tier.resolution.clone();
            }
            if let Some(res) = resolution {
                if tier.resolution.eq_ignore_ascii_case(res) {
                    return (tier.rate, format!("命中分辨率 {} 单价: {}", res, tier.rate));
                }
            }
        }
        if let Some(mr) = max_rate {
            let desc = match resolution {
                Some(res) => {
                    format!("分辨率{}未命中，兜底最高阶梯({} 单价:{})", res, max_res, mr)
                }
                None => format!("无分辨率，兜底最高阶梯({} 单价:{})", max_res, mr),
            };
            return (mr, desc);
        }
        (rate, format!("默认单价: {}", rate))
    };

    // 双向视频秒价（生成秒 + 输入秒）+ 可选输入图超额公共结算闭包（video_seconds_io / video_seconds_ref 共用）
    let settle_video_io = |detail: String, out_dur: f64, out_rate: f64, in_dur: f64, in_rate: f64| -> (f64, String) {
        let (img_cost, img_desc) = if rule.prompt_rate > 0.0 {
            let (c, d) = calc_input_image_cost(
                &rule.extended_config,
                5,
                features.image_ref_count,
                rule.prompt_rate,
            );
            (c, Some(d))
        } else {
            (0.0, None)
        };
        let total_cost = (out_dur * out_rate + in_dur * in_rate + img_cost) * discount;
        use std::fmt::Write as _;
        let mut msg = String::with_capacity(detail.len() + 64);
        let _ = write!(msg, "{} -> (生成:{:.0}秒*{}", detail, out_dur, out_rate);
        if in_dur > 0.0 || img_desc.is_some() {
            let _ = write!(msg, " + 输入:{:.0}秒*{}", in_dur, in_rate);
        }
        if let Some(d) = img_desc {
            let _ = write!(msg, " + {}", d);
        }
        let _ = write!(msg, ")*{:.2}倍率", discount);
        (total_cost, msg)
    };

    if rule.billing_rule == "video_resolution" {
        detail_desc = format!("视频分辨率阶梯找寻(默认单价: {})", rate);
        if let Some(res) = features.resolution.as_deref() {
            let (r, desc) = match_res_rate(Some(res), false);
            rate = r;
            detail_desc = desc;
        }
    } else if rule.billing_rule == "minimax_h3" {
        // 分辨率秒单价 × total_seconds + 输入图超额（free_image_count，缺省 5）
        let (r, desc) = match_res_rate(features.resolution.as_deref(), true);
        rate = r;
        detail_desc = format!("视频秒价+输入图 {}", desc);

        let (img_cost, img_desc) = calc_input_image_cost(
            &rule.extended_config,
            5,
            features.image_ref_count,
            rule.prompt_rate,
        );
        let total_cost = (dur * rate + img_cost) * discount;
        return (
            total_cost,
            format!(
                "{} -> ({:.0}秒*{} + {})*{:.2}倍率",
                detail_desc, dur, rate, img_desc, discount
            ),
        );
    } else if rule.billing_rule == "video_seconds_io" {
        // 输出生成秒数 × 生成秒单价 + 输入参考秒数 × 输入秒单价 + 输入图超额（free_image_count，缺省 5）
        let res = features.resolution.as_deref();
        let tiers =
            serde_json::from_str::<Vec<ResolutionTier>>(&rule.pricing_tiers).unwrap_or_default();
        let exact = res.and_then(|r| {
            tiers
                .iter()
                .find(|t| t.enabled && t.resolution.eq_ignore_ascii_case(r))
        });
        let (in_rate, out_rate, match_desc) = if let Some(t) = exact {
            (t.input_rate, t.rate, format!("命中分辨率 {}", t.resolution))
        } else if let Some(t) = tiers
            .iter()
            .filter(|t| t.enabled)
            .max_by(|a, b| a.rate.total_cmp(&b.rate))
        {
            let desc = match res {
                Some(r) => format!("分辨率{}未命中，兜底最高阶梯({})", r, t.resolution),
                None => format!("无分辨率，兜底最高阶梯({})", t.resolution),
            };
            (t.input_rate, t.rate, desc)
        } else {
            (0.0, rate, format!("默认单价: {}", rate))
        };

        let title = if rule.prompt_rate > 0.0 {
            format!("视频秒价(输入/生成)+输入图 {}", match_desc)
        } else {
            format!("视频秒价(输入/生成) {}", match_desc)
        };
        return settle_video_io(
            title,
            out_dur,
            out_rate,
            in_dur,
            in_rate,
        );
    } else if rule.billing_rule == "video_seconds_ref" {
        // 区分参考视频：输出生成秒数 × 生成秒单价 + 输入参考秒数 × 输入秒单价 + 输入图超额（free_image_count，缺省 5）
        let has_ref_video = in_dur > 0.0 || features.has_video;
        let res = features.resolution.as_deref();

        let is_ref_aware_enabled = serde_json::from_str::<serde_json::Value>(&rule.extended_config)
            .ok()
            .and_then(|v| v.get("enable_video_ref").and_then(|b| b.as_bool()))
            .unwrap_or(true);

        let pick_rates = |t: &ResolutionTier| -> (f64, f64) {
            if !is_ref_aware_enabled {
                (t.input_rate, t.rate)
            } else if has_ref_video {
                (
                    t.input_rate_ref.unwrap_or(t.input_rate),
                    t.rate_ref.unwrap_or(t.rate),
                )
            } else {
                (0.0, t.rate_no_ref.unwrap_or(t.rate))
            }
        };

        let tiers =
            serde_json::from_str::<Vec<ResolutionTier>>(&rule.pricing_tiers).unwrap_or_default();
        let exact = res.and_then(|r| {
            tiers.iter().find(|t| {
                t.enabled
                    && (t
                        .resolution
                        .split('/')
                        .any(|part| part.trim().eq_ignore_ascii_case(r))
                        || t.resolution.eq_ignore_ascii_case(r))
            })
        });

        let (in_rate, out_rate, match_desc) = if let Some(t) = exact {
            let (ir, or) = pick_rates(t);
            (ir, or, format!("命中分辨率 {}", t.resolution))
        } else if let Some(t) = tiers
            .iter()
            .filter(|t| t.enabled)
            .max_by(|a, b| a.rate.total_cmp(&b.rate))
        {
            let (ir, or) = pick_rates(t);
            let desc = match res {
                Some(r) => format!("分辨率{}未命中，兜底最高阶梯({})", r, t.resolution),
                None => format!("无分辨率，兜底最高阶梯({})", t.resolution),
            };
            (ir, or, desc)
        } else {
            (0.0, rate, format!("默认单价: {}", rate))
        };

        let mode_desc = if !is_ref_aware_enabled {
            "标准双向秒价"
        } else if has_ref_video {
            "有参考视频"
        } else {
            "无参考视频"
        };

        return settle_video_io(
            format!("双向秒价+参考视频({}): {}", mode_desc, match_desc),
            out_dur,
            out_rate,
            in_dur,
            in_rate,
        );
    } else if rule.billing_rule == "fal_ref_video" {
        // fal MiniMax H3 Max 官方公式计费：成片秒价 + 参考素材 Token 池超额
        let output_cost = out_dur * rule.duration_rate;

        let ext: serde_json::Value =
            serde_json::from_str(&rule.extended_config).unwrap_or_default();
        let free_ref_tokens = ext
            .get("free_ref_tokens")
            .and_then(|v| v.as_f64())
            .unwrap_or(4096.0);
        let ref_token_rate_per_1k = ext
            .get("ref_token_rate_per_1k")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.02);
        let image_tokens_default = ext
            .get("image_tokens_default")
            .and_then(|v| v.as_f64())
            .unwrap_or(1024.0);
        let audio_tokens_per_sec = ext
            .get("audio_ref_tokens_per_sec")
            .and_then(|v| v.as_f64())
            .unwrap_or(80.0);

        let is_480p = features
            .resolution
            .as_deref()
            .is_some_and(|r| r.to_lowercase().contains("480"));
        let video_tokens_per_sec = if is_480p {
            ext.pointer("/video_ref_tokens_per_sec/480p")
                .and_then(|v| v.as_f64())
                .unwrap_or(2886.0)
        } else {
            ext.pointer("/video_ref_tokens_per_sec/768p")
                .and_then(|v| v.as_f64())
                .unwrap_or(7459.0)
        };

        let image_count = features.image_ref_count.unwrap_or(0).max(0) as f64;
        let image_tokens = image_count * image_tokens_default;

        let video_ref_sec = in_dur;
        let video_tokens = (video_ref_sec * video_tokens_per_sec).round();

        let audio_ref_sec = ceil_billable_seconds(features.audio_ref_seconds.unwrap_or(0.0));
        let audio_tokens = (audio_ref_sec * audio_tokens_per_sec).round();

        let total_ref_tokens = features.fal_reference_tokens.map(|value| value as f64).unwrap_or(image_tokens + video_tokens + audio_tokens);
        let billable_ref_tokens = (total_ref_tokens - free_ref_tokens).max(0.0);
        let ref_cost = (billable_ref_tokens / 1000.0) * ref_token_rate_per_1k;

        let total_cost = (output_cost + ref_cost) * discount;

        let mut ref_parts = Vec::new();
        if image_count > 0.0 {
            ref_parts.push(format!("图:{}张({:.0}Token)", image_count, image_tokens));
        }
        if video_ref_sec > 0.0 {
            ref_parts.push(format!(
                "视频:{:.0}秒({:.0}Token@{})",
                video_ref_sec,
                video_tokens,
                if is_480p { "480p" } else { "768p" }
            ));
        }
        if audio_ref_sec > 0.0 {
            ref_parts.push(format!(
                "音频:{:.0}秒({:.0}Token)",
                audio_ref_sec, audio_tokens
            ));
        }
        let ref_desc = if features.fal_reference_tokens.is_some() {
            "上游实际用量".to_string()
        } else if ref_parts.is_empty() {
            "无参考素材".to_string()
        } else {
            ref_parts.join("+")
        };

        let detail = format!(
            "fal H3-MAX 视频 -> (成片:{:.0}秒*{}¤ + 参考Token:[{} -> 总{:.0}-免{:.0}=计费{:.0}]*{}¤/千Token)*{:.2}倍率",
            out_dur,
            rule.duration_rate,
            ref_desc,
            total_ref_tokens,
            free_ref_tokens,
            billable_ref_tokens,
            ref_token_rate_per_1k,
            discount
        );

        return (total_cost, detail);
    } else if rule.billing_rule == "video_quality" {
        detail_desc = format!("视频画质阶梯找寻(默认单价: {})", rate);
        if let Ok(tiers) = serde_json::from_str::<Vec<VideoQualityTier>>(&rule.pricing_tiers) {
            let fps_val = features.fps.unwrap_or(30.0);

            let (target_res, short_side) = match features.resolution.as_deref() {
                Some(res) => normalize_video_quality_res(res),
                None => ("unknown", None),
            };

            let mut matched = false;
            let mut max_rate: Option<f64> = None;
            let mut max_tier_desc = String::new();

            for tier in &tiers {
                if !tier.enabled {
                    continue;
                }
                if max_rate.is_none_or(|mr| tier.rate > mr) {
                    max_rate = Some(tier.rate);
                    max_tier_desc = format!("{} {}", tier.resolution, tier.fps_range);
                }

                let res_match = tier.resolution.eq_ignore_ascii_case(target_res);
                let fps_match = video_quality_fps_matches(&tier.fps_range, fps_val);

                if res_match && fps_match {
                    rate = tier.rate;
                    if let Some(side) = short_side {
                        detail_desc = format!(
                            "命中视频画质阶梯 [{}] [帧率: {}] (解析短边: {}) 单价: {}",
                            target_res, tier.fps_range, side, rate
                        );
                    } else {
                        detail_desc = format!(
                            "命中视频画质阶梯 [{}] [帧率: {}] 单价: {}",
                            target_res, tier.fps_range, rate
                        );
                    }
                    matched = true;
                    break;
                }
            }

            if !matched {
                if let Some(mr) = max_rate {
                    rate = mr;
                    if let Some(side) = short_side {
                        detail_desc = format!("视频画质阶梯未命中 [{}] (解析短边: {}, 帧率: {})，兜底最高阶梯({} 单价:{})", target_res, side, fps_val, max_tier_desc, mr);
                    } else {
                        detail_desc = format!("视频画质阶梯未命中 [{}] (帧率: {})，兜底最高阶梯({} 单价:{})", target_res, fps_val, max_tier_desc, mr);
                    }
                }
            }
        }
    } else if rule.billing_rule == "kling_video" {
        // 可灵视频按秒计费：price_table 精确查表优先，倍率乘法兜底
        detail_desc = format!("可灵视频按秒计费(基准: {})", rate);
        if let Ok(ext) = serde_json::from_str::<serde_json::Value>(&rule.extended_config) {
            let mapped_mode;
            let mode_key = match features.resolution.as_deref() {
                _ if !ext["enable_mode"].as_bool().unwrap_or(true) => "std",
                Some(r) if r.eq_ignore_ascii_case("720p") || r.eq_ignore_ascii_case("480p") => "std",
                Some(r) if r.eq_ignore_ascii_case("1080p") => "pro",
                Some(r) => {
                    mapped_mode = r.to_ascii_lowercase();
                    &mapped_mode
                }
                _ => "std",
            };
            let sound_key = if ext["enable_sound"].as_bool().unwrap_or(true) {
                features.sound.as_deref().unwrap_or("off")
            } else {
                "off"
            };
            let video_key = if features.has_video && ext["enable_video_ref"].as_bool().unwrap_or(false) {
                "yes"
            } else {
                "no"
            };

            let table_key = format!("{}|{}|{}", mode_key, sound_key, video_key);
            if let Some(tr) = lookup_price_table(&ext, &table_key) {
                rate = tr;
                detail_desc = format!(
                    "可灵视频查表({} 单价:{})",
                    translate_billing_key(&table_key),
                    rate
                );
            } else {
                let m_mult = ext["mode_multipliers"][mode_key].as_f64().unwrap_or(1.0);
                let s_mult = ext["sound_multipliers"][sound_key].as_f64().unwrap_or(1.0);
                rate *= m_mult * s_mult;
                detail_desc = format!(
                    "可灵视频倍率(mode:{}x{} sound:{}x{} 单价:{})",
                    mode_key, m_mult, sound_key, s_mult, rate
                );
            }
        }
    } else if rule.billing_rule == "kling4_video" {
        // 可灵 4.0 视频计费：动态分辨率矩阵 × 输入输出时长阶梯比（支持 HDR 按输出秒额外加收）
        // 规则公式：
        // 1. 无视频输入：计费时长 = 输出时长，适用单价 = no_input
        // 2. 有输入视频且输入时长 <= 输出时长：计费时长 = 输出时长 * 2，适用单价 = with_input
        // 3. 有输入视频且输入时长 > 输出时长：计费时长 = 输入时长 + 输出时长，适用单价 = with_input
        // 4. 开启 HDR 时额外按输出时长加收 hdr_rate
        let ext_val: serde_json::Value =
            serde_json::from_str(&rule.extended_config).unwrap_or_default();
        let rates_map = ext_val.get("resolution_rates").and_then(|v| v.as_object());

        let t_out = pre_deduct_video_seconds(features.duration_seconds);
        let t_in = in_dur;
        let has_in = features.has_video || t_in > 0.0;
        let rate_field = if has_in { "with_input" } else { "no_input" };

        let res_raw = features
            .resolution
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let (mut matched, mut max_tier) = (None, None);
        if let Some(m) = rates_map {
            for (k, v) in m {
                if res_raw.is_some_and(|r| k.trim().eq_ignore_ascii_case(r)) {
                    matched = Some((k.as_str(), v));
                    break;
                }
                let Some(price) = v
                    .get(rate_field)
                    .and_then(|x| x.as_f64())
                    .filter(|x| x.is_finite() && *x >= 0.0)
                else {
                    continue;
                };
                if max_tier.is_none_or(|(_, _, mp)| price > mp) {
                    max_tier = Some((k.as_str(), v, price));
                }
            }
        }
        let (matched_res, tier_obj) = matched
            .or_else(|| max_tier.map(|(k, v, _)| (k, v)))
            .unwrap_or(("720p", &serde_json::Value::Null));

        let active_rate = tier_obj
            .get(rate_field)
            .and_then(|v| v.as_f64())
            .unwrap_or(if has_in { 0.6 } else { 1.0 });
        let hdr_rate = if features.hdr {
            tier_obj
                .get("hdr_rate")
                .and_then(|v| v.as_f64())
                .filter(|&r| r.is_finite() && r > 0.0)
                .unwrap_or(0.0)
        } else {
            0.0
        };

        let (t_bill, scene_desc) = if !has_in {
            (t_out, format!("无视, 计费时长:{t_out:.0}s[输出{t_out:.0}s]"))
        } else if t_in <= t_out {
            (
                t_out * 2.0,
                format!("含视(入<=出), 计费时长:{:.0}s[输出{t_out:.0}s*2, 输入{t_in:.0}s]", t_out * 2.0),
            )
        } else {
            (
                t_in + t_out,
                format!("含视(入>出), 计费时长:{:.0}s[输入{t_in:.0}s+输出{t_out:.0}s]", t_in + t_out),
            )
        };

        let total_cost = (t_bill * active_rate + t_out * hdr_rate) * discount;
        let detail = if hdr_rate > 0.0 {
            format!(
                "可灵4.0视频[{matched_res}|HDR] {scene_desc} -> ({t_bill:.0}秒*{active_rate} + HDR:{t_out:.0}秒*{hdr_rate}) * {discount:.2}倍率"
            )
        } else {
            format!(
                "可灵4.0视频[{matched_res}] {scene_desc} 单价:{active_rate} -> ({t_bill:.0}秒 * {active_rate}单价 * {discount:.2}倍率)"
            )
        };
        return (total_cost, detail);
    } else if rule.billing_rule == "video_res_ref" {
        // 通用视频分辨率+参考视频按输出秒计费（复用 resolution_rates.{no_input, with_input}，纯按输出秒计费）
        let ext_val: serde_json::Value =
            serde_json::from_str(&rule.extended_config).unwrap_or_default();
        let t_out = pre_deduct_video_seconds(features.duration_seconds);
        let (rate_field, scene_label) = if features.has_video || in_dur > 0.0 {
            ("with_input", "含参考视频")
        } else {
            ("no_input", "无参考视频")
        };
        let res_raw = features.resolution.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let (mut matched, mut max_tier) = (None, None);
        if let Some(m) = ext_val.get("resolution_rates").and_then(|v| v.as_object()) {
            for (k, v) in m {
                let Some(val) = v.get(rate_field).and_then(|x| x.as_f64()).filter(|x| x.is_finite() && *x >= 0.0) else {
                    continue;
                };
                if max_tier.is_none_or(|(_, mr)| val > mr) {
                    max_tier = Some((k.as_str(), val));
                }
                if res_raw.is_some_and(|r| k.trim().eq_ignore_ascii_case(r)) {
                    matched = Some((k.as_str(), val));
                    break;
                }
            }
        }
        let (active_rate, res_desc) = match (matched, max_tier) {
            (Some((k, r)), _) => (r, k.to_string()),
            (None, Some((k, r))) => (r, res_raw.map_or_else(|| format!("无分辨率,兜底{k}"), |req| format!("{req}未命中,兜底{k}"))),
            (None, None) => (rule.duration_rate, format!("默认单价:{}", rule.duration_rate)),
        };
        return (
            t_out * active_rate * discount,
            format!("分辨率+参考视频[{res_desc}|{scene_label}] -> ({t_out:.0}秒 * {active_rate}单价 * {discount:.2}倍率)"),
        );
    } else if rule.billing_rule == "vidu_video" {
        // 腾讯云 Vidu 视频精确查表：属性×分辨率 → 元/秒
        detail_desc = format!("Vidu视频查表(基准: {})", rate);
        if let Ok(ext) = serde_json::from_str::<serde_json::Value>(&rule.extended_config) {
            let res = features.resolution.as_deref().unwrap_or("540p");
            let is_ref = features.has_video
                || features.has_audio
                || features.image_ref_count.unwrap_or(0) > 2;
            let attr = if is_ref {
                "ref"
            } else if features.has_image_ref {
                "image"
            } else {
                "text"
            };
            let table_key = format!("{}|{}", attr, res);
            if let Some(tr) = lookup_price_table(&ext, &table_key) {
                rate = tr;
                detail_desc = format!(
                    "Vidu视频查表({} 单价:{})",
                    translate_billing_key(&table_key),
                    rate
                );
            } else if let Some((mk, mp)) = lookup_price_table_prefix_max(&ext, attr) {
                rate = mp;
                detail_desc = format!(
                    "Vidu视频{}未命中,兜底最高价({} 单价:{})",
                    translate_billing_key(&table_key),
                    translate_billing_key(&mk),
                    mp
                );
            }
            // 错峰模式：优先检查请求体的 OutputConfig.OffPeak，其次 service_tier=flex
            let is_offpeak = features.service_tier.as_deref() == Some("flex");
            if is_offpeak {
                let offpeak_discount = ext
                    .get("offpeak_discount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                if offpeak_discount.is_finite() && offpeak_discount > 0.0 && offpeak_discount < 1.0 {
                    rate *= offpeak_discount;
                    detail_desc.push_str(&format!(" [错峰 x{}]", offpeak_discount));
                }
            }
        }
    } else if rule.billing_rule == "volc_enhance_cascade" {
        // 级联封装查表：version(fast|standard|pro|ai，优先规则 res_enhance，缺省 standard)×分辨率×是否有视频输入
        detail_desc = format!("火山级联封装查表(基准: {})", rate);
        if let Ok(ext) = serde_json::from_str::<serde_json::Value>(&rule.extended_config) {
            let raw_version = features.version.as_deref().unwrap_or("standard");
            // 与级联 cascade.resolution / 阶段二目标缺省一致
            let raw_res = features.resolution.as_deref().unwrap_or("720p");
            let raw_video = if features.has_video { "yes" } else { "no" };

            let table_key = format!("{}|{}|{}", raw_version, raw_res, raw_video);
            if let Some(tr) = lookup_price_table(&ext, &table_key) {
                rate = tr;
                detail_desc = format!(
                    "火山级联封装查表({} 单价:{})",
                    translate_billing_key(&table_key),
                    rate
                );
            } else if let Some((mk, mp)) = lookup_price_table_prefix_max(&ext, raw_version) {
                rate = mp;
                detail_desc = format!(
                    "火山级联封装{}未命中,兜底最高价({} 单价:{})",
                    translate_billing_key(&table_key),
                    translate_billing_key(&mk),
                    mp
                );
            }
        }
    } else if rule.billing_rule == "volc_audio_gen" {
        // 火山方舟音频生成 1.5：按任务类型（text/ref_no_video/ref_video/dubbing/separate）查 price_table（默认元/分钟），未命中兜底全表最高价防击穿
        detail_desc = format!("火山音频生成查表(默认单价: {})", rate);
        if let Ok(ext) = serde_json::from_str::<serde_json::Value>(&rule.extended_config) {
            let matched = features
                .audio_task
                .as_deref()
                .and_then(|task| lookup_price_table(&ext, task).map(|tr| (task, tr)));
            if let Some((task, tr)) = matched {
                rate = tr;
                detail_desc = format!(
                    "火山音频生成查表({} 单价:{})",
                    translate_billing_key(task),
                    rate
                );
            } else if let Some((mk, mp)) = lookup_price_table_max(&ext) {
                rate = mp;
                let task_desc = features
                    .audio_task
                    .as_deref()
                    .map(translate_billing_key)
                    .unwrap_or_else(|| "未知任务".to_string());
                detail_desc = format!(
                    "火山音频生成{}未命中,兜底最高价({} 单价:{})",
                    task_desc,
                    translate_billing_key(&mk),
                    mp
                );
            }
        }
    }

    let (units, div_tag, unit_tag) = if per_minute {
        (dur / 60.0, "÷60", "/分钟")
    } else {
        (dur, "", "")
    };
    (
        units * rate * discount,
        format!(
            "{} -> ({:.0}秒{} * {}单价{} * {:.2}倍率)",
            detail_desc, dur, div_tag, rate, unit_tag, discount
        ),
    )
}

/// 判断 `video_quality` 阶梯的 `fps_range` 是否匹配当前帧率：
/// - 兼容旧两档：`<=30` / `<30`（≤30fps）、`>30`（>30fps）
/// - 支持三档细化：`<=30`（≤30fps）、`30-60` / `30~60`（30<fps≤60）、`>60` / `60-120`（>60fps）
#[inline]
pub(crate) fn video_quality_fps_matches(fps_range: &str, fps_val: f64) -> bool {
    let r = fps_range.trim();
    if r.contains("30") && r.contains("60") {
        fps_val > 30.0 && fps_val <= 60.0
    } else if r.contains(">60") || r.contains("> 60") || r.contains("120") {
        fps_val > 60.0
    } else if r.contains(">30") || r.contains("> 30") {
        fps_val > 30.0
    } else {
        (r.contains("<30") || r.contains("<=30") || r.contains("<= 30")) && fps_val <= 30.0
    }
}

/// 将分辨率字符串（如 `1080P`、`2K`、`6K`、`8K`、`1920x1080`、`6144x3456`）按短边阈值规整为 `video_quality` 标准档位与短边像素
pub(crate) fn normalize_video_quality_res(res: &str) -> (&'static str, Option<i32>) {
    let res_normalized = res.trim().to_lowercase().replace(['*', '×'], "x");
    if res_normalized.contains("720p") || res_normalized == "720" {
        return ("720p", Some(720));
    }
    if res_normalized.contains("1080p") || res_normalized == "1080" {
        return ("1080p", Some(1080));
    }
    if res_normalized.contains("2k") || res_normalized.contains("1440p") || res_normalized == "1440"
    {
        return ("2k", Some(1440));
    }
    if res_normalized.contains("4k") || res_normalized.contains("2160p") || res_normalized == "2160"
    {
        return ("4k", Some(2160));
    }
    if res_normalized.contains("6k") || res_normalized.contains("3456p") || res_normalized == "3456"
    {
        return ("6k", Some(3456));
    }
    if res_normalized.contains("8k") || res_normalized.contains("4320p") || res_normalized == "4320"
    {
        return ("8k", Some(4320));
    }

    let parts: Vec<&str> = res_normalized.split('x').collect();
    let mut side: Option<i32> = None;
    if parts.len() == 2 {
        if let (Ok(w), Ok(h)) = (
            parts[0].trim().parse::<i32>(),
            parts[1].trim().parse::<i32>(),
        ) {
            side = Some(std::cmp::min(w, h));
        }
    }
    if side.is_none() {
        let num_str: String = res_normalized
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        if let Ok(num) = num_str.parse::<i32>() {
            if num > 100 {
                side = Some(num);
            }
        }
    }

    if let Some(s) = side {
        let target_res = if s <= 720 {
            "720p"
        } else if s <= 1080 {
            "1080p"
        } else if s <= 1440 {
            "2k"
        } else if s <= 2160 {
            "4k"
        } else if s <= 3456 {
            "6k"
        } else {
            "8k"
        };
        return (target_res, Some(s));
    }

    ("unknown", None)
}
