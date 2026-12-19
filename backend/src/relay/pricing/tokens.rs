/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::utils::split_prompt_subsets;
use super::CostSplit;

/// 计费规则是否包含显式配置（> 0）的缓存读取计费项（前后端与模型源防亏护栏同源 SSOT：决定聊天模型是否启用缓存读取独立折扣）
pub fn billing_rule_has_cache_read_fields(
    billing_type: &str,
    billing_rule: &str,
    cached_rate: f64,
    claude_cache_read_rate: f64,
    pricing_tiers: &str,
    extended_config: &str,
) -> bool {
    if billing_type != "tokens" {
        return false;
    }
    let has_tier = |pred: fn(&crate::models::PricingTier) -> bool| -> Option<bool> {
        let tiers = parse_pricing_tiers(pricing_tiers);
        (!tiers.is_empty()).then(|| tiers.iter().any(pred))
    };
    match billing_rule {
        "tiered" => has_tier(|t| t.cached_rate > 0.0).unwrap_or(false),
        "doubao_chat" => has_tier(|t| {
            t.cached_rate > 0.0
                || t.audio_cached_rate > 0.0
                || t.fast_cached_rate > 0.0
                || t.fast_audio_cached_rate > 0.0
                || t.flex_cached_rate > 0.0
                || t.flex_audio_cached_rate > 0.0
        })
        .unwrap_or(false),
        "claude" => has_tier(|t| t.cached_rate > 0.0)
            .unwrap_or_else(|| claude_cache_read_rate > 0.0 || cached_rate > 0.0),
        "gpt_chat" => has_tier(|t| t.cached_rate > 0.0).unwrap_or(cached_rate > 0.0),
        "gemini" => has_tier(|t| t.cached_rate > 0.0 || t.audio_cached_rate > 0.0).unwrap_or_else(|| {
            cached_rate > 0.0
                || ext_f64(parse_ext_json(extended_config).as_ref(), "audio_cached_rate") > 0.0
        }),
        "kimi_chat" | "glm_5_3" => cached_rate > 0.0,
        "" | "standard" => cached_rate > 0.0 || claude_cache_read_rate > 0.0,
        _ => false,
    }
}

/// 计费规则是否包含显式配置（> 0）的缓存读取计费项（前后端同源 SSOT：决定聊天模型是否启用缓存读取独立折扣）
pub fn billing_rule_has_cache_read(rule: &crate::models::BillingRule) -> bool {
    billing_rule_has_cache_read_fields(
        &rule.billing_type,
        &rule.billing_rule,
        rule.cached_rate,
        rule.claude_cache_read_rate,
        &rule.pricing_tiers,
        &rule.extended_config,
    )
}

/// Tokens 维度拆账计费策略：当 `cache_read_discount = Some(cd)` 时，显式配置了 >0 读缓单价的缓存读取项按 `cd` 折算，其余按 `discount` 折算
pub fn compute_tokens_cost_split(
    rule: &crate::models::BillingRule,
    usage: &crate::relay::usage_extractor::UsageTokens,
    discount: f64,
    cache_read_discount: Option<f64>,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> CostSplit {
    let eff_cache_d = cache_read_discount.unwrap_or(discount);
    let ext_cell = std::cell::OnceCell::new();
    let get_ext = || ext_cell.get_or_init(|| parse_ext_json(&rule.extended_config)).as_ref();
    let apply_web_search_with = |regular_raw: f64,
                                 cache_read_raw: f64,
                                 token_detail_raw: String,
                                 web_search_count: f64,
                                 web_search_rate: f64|
     -> CostSplit {
        let ws_cost_raw = if web_search_count > 0.0 && web_search_rate > 0.0 {
            web_search_count * web_search_rate / 1000.0
        } else {
            0.0
        };
        let total_regular_raw = regular_raw + ws_cost_raw;
        let cost = total_regular_raw * discount + cache_read_raw * eff_cache_d;
        let detail = if ws_cost_raw > 0.0 {
            format!(
                "[ {} + 联网搜索: {}次*{}¤/千次 ] * {:.2}倍率",
                token_detail_raw, web_search_count, web_search_rate, discount
            )
        } else {
            format!("{} * {:.2}倍率", token_detail_raw, discount)
        };
        CostSplit {
            cost,
            detail,
            regular_raw: total_regular_raw,
            cache_read_raw,
        }
    };
    let apply_web_search = |regular_raw: f64, cache_read_raw: f64, token_detail_raw: String| -> CostSplit {
        let ws_count = features.web_search.unwrap_or(usage.web_search).max(0) as f64;
        let ws_rate = if ws_count > 0.0 {
            ext_f64(get_ext(), "web_search_rate")
        } else {
            0.0
        };
        apply_web_search_with(regular_raw, cache_read_raw, token_detail_raw, ws_count, ws_rate)
    };

    let prompt_tokens = usage.prompt;
    let completion_tokens = usage.completion;
    let cached_tokens = usage.cached;
    let cache_write_tokens = usage.cache_write;
    let audio_tokens = usage.audio_tokens;
    let audio_cached_tokens = usage.audio_cached_tokens;

    let mut p_rate = rule.prompt_rate;
    let mut c_rate = rule.completion_rate;
    let mut is_overridden = false;
    let is_glm_5_3 = rule.billing_rule == "glm_5_3";
    let is_claude_rule = rule.billing_rule == "claude";
    let mut detail_desc = "Token 计费".to_string();

    if rule.billing_rule == "seedance2.0" {
        if let Some(rates) = get_ext().and_then(|ext| ext.get("resolution_rates")) {
            let norm_res =
                seedance2_request_resolution(features.resolution.as_deref(), features.size.as_deref());
            let res_key = norm_res.as_deref().unwrap_or("720p");
            let (rate_field, video_label) = if features.has_video {
                ("with_video", "含视频")
            } else {
                ("without_video", "无视频")
            };
            let matched = rates
                .as_object()
                .and_then(|obj| seedance2_match_tier(obj, norm_res.as_deref(), rate_field));
            if let Some((matched_key, tier)) = matched {
                if let Some(rate) = tier.get(rate_field).and_then(|v| v.as_f64()) {
                    p_rate = rate;
                    c_rate = rate;
                    is_overridden = true;
                    let display_res = if matched_key.eq_ignore_ascii_case(res_key) {
                        res_key
                    } else {
                        matched_key.as_str()
                    };
                    detail_desc = format!(
                        "Seedance2规则({}|{}|基本单价:{})",
                        display_res, video_label, rate
                    );
                }
            }
        }
    } else if rule.billing_rule == "seedance1.5pro" {
        if let Some(ext) = get_ext() {
            let mut rate = None;
            let mut desc = String::new();
            if features.has_audio {
                if let Some(ar) = ext.get("audio_rate").and_then(|v| v.as_f64()) {
                    rate = Some(ar);
                    desc = format!("Seedance1.5规则(含语音单价:{})", ar);
                }
            } else if let Some(br) = ext.get("base_rate").and_then(|v| v.as_f64()) {
                rate = Some(br);
                desc = format!("Seedance1.5规则(无语音单价:{})", br);
            }
            if let Some(mut r) = rate {
                if features.service_tier.as_deref() == Some("flex") {
                    if let Some(discount) = ext
                        .get("offline_discount")
                        .and_then(|v| v.as_f64())
                        .filter(|&d| d > 0.0 && d < 1.0)
                    {
                        r *= discount;
                        desc.push_str(&format!(" [离线推理 x{}]", discount));
                    }
                }
                p_rate = r;
                c_rate = r;
                is_overridden = true;
                detail_desc = desc;
            }
        }
    } else if rule.billing_rule == "seedance1.0" {
        if let Some(ext) = get_ext() {
            if features.service_tier.as_deref() == Some("flex") {
                if let Some(off_rate) = ext.get("offline_rate").and_then(|v| v.as_f64()) {
                    p_rate = off_rate;
                    c_rate = off_rate;
                    is_overridden = true;
                    detail_desc = format!("Seedance1规则(离线推理单价:{})", off_rate);
                }
            } else if let Some(on_rate) = ext.get("online_rate").and_then(|v| v.as_f64()) {
                p_rate = on_rate;
                c_rate = on_rate;
                is_overridden = true;
                detail_desc = format!("Seedance1规则(在线推理单价:{})", on_rate);
            }
        }
    }

    let mut is_cached_rate_set = false;
    let mut cached_r = rule.cached_rate;
    if cached_r > 0.0 {
        is_cached_rate_set = true;
    }
    // 仅阶梯档位可配置写入费率；未配置时写入量并入未缓存输入（保持旧行为）
    let mut is_cache_write_rate_set = false;
    let mut cache_write_r = 0.0;

    if !is_overridden && rule.billing_rule == "tiered" {
        // 前端界限单位为千 (K)，兼容 Anthropic 独立缓存总输入长度
        let p_k = usage.context_input_tokens() as f64 / 1000.0;
        let c_k = completion_tokens as f64 / 1000.0;
        if let Some((tier, exact)) = match_tiered_pricing(&rule.pricing_tiers, p_k, c_k) {
            p_rate = tier.prompt_rate;
            c_rate = tier.completion_rate;
            // 阶梯未设置缓存费率时，不继承全局规则
            is_cached_rate_set = tier.cached_rate > 0.0;
            if is_cached_rate_set {
                cached_r = tier.cached_rate;
            }
            is_cache_write_rate_set = tier.cache_write_rate > 0.0;
            if is_cache_write_rate_set {
                cache_write_r = tier.cache_write_rate;
            }
            detail_desc = if !exact {
                format!("阶梯(超限·最高档{}K输入)", tier.max_prompt_tokens)
            } else if let Some(mc) = tier.max_completion_tokens {
                format!("阶梯(≤{}K输入|≤{}K输出)", tier.max_prompt_tokens, mc)
            } else {
                format!("阶梯(≤{}K输入)", tier.max_prompt_tokens)
            };
        }
    } else if !is_overridden && rule.billing_rule == "doubao_chat" {
        // 豆包聊天阶梯计费：兼容 OpenAI/Responses 子集与 Messages 分离缓存语义，支持音频分离及低延迟(fast)/低优(flex)独立档位
        let p_k = usage.context_input_tokens() as f64 / 1000.0;
        let c_k = completion_tokens as f64 / 1000.0;
        if let Some((tier, _)) = match_tiered_pricing(&rule.pricing_tiers, p_k, c_k) {
            let req_mode = match features.service_tier.as_deref() {
                Some("fast") => 1u8,
                Some("flex") => 2u8,
                _ => 0u8,
            };
            let tier_desc = match tier.max_completion_tokens {
                Some(mc) => format!("≤{}K输入|≤{}K输出", tier.max_prompt_tokens, mc),
                None => format!("≤{}K输入", tier.max_prompt_tokens),
            };

            // OpenAI/Responses 缓存是 prompt 子集；Messages(Anthropic) 分离语义 input_tokens 不含缓存且 cache_creation 需计入非缓存输入
            // 注：audio_tokens 在豆包语境下指"非缓存的音频输入 token"，audio_cached_tokens 是"已缓存的音频 token"
            let eff_prompt = if usage.has_total_tokens {
                (prompt_tokens - cached_tokens).max(0)
            } else {
                prompt_tokens.saturating_add(usage.cache_creation.max(0))
            };
            let non_audio_prompt = (eff_prompt - audio_tokens).max(0);
            let non_audio_cached = (cached_tokens - audio_cached_tokens).max(0);

            // fast/flex 优先取对应独立档位费率，未配置(<=0)时逐项回退常规费率；未填缓存/音频回退当档输入价防漏收
            let mut hit_sub = false;
            let mut pick = |fast: f64, flex: f64, base: f64| match req_mode {
                1 if fast > 0.0 => {
                    hit_sub = true;
                    fast
                }
                2 if flex > 0.0 => {
                    hit_sub = true;
                    flex
                }
                _ => base,
            };
            let pr = pick(tier.fast_prompt_rate, tier.flex_prompt_rate, tier.prompt_rate);
            let cr = pick(
                tier.fast_completion_rate,
                tier.flex_completion_rate,
                tier.completion_rate,
            );
            let audio_pr = rate_or_default(
                pick(
                    tier.fast_audio_prompt_rate,
                    tier.flex_audio_prompt_rate,
                    tier.audio_prompt_rate,
                ),
                pr,
            );
            let raw_cache_r = pick(tier.fast_cached_rate, tier.flex_cached_rate, tier.cached_rate);
            let raw_audio_cache_r = pick(
                tier.fast_audio_cached_rate,
                tier.flex_audio_cached_rate,
                tier.audio_cached_rate,
            );
            let cache_r = rate_or_default(raw_cache_r, pr);
            let audio_cache_r = rate_or_default(raw_audio_cache_r, audio_pr);
            let mode_label = match (hit_sub, req_mode) {
                (true, 1) => "低延迟",
                (true, 2) => "低优",
                _ => "常规",
            };

            let base_non_cache = (non_audio_prompt as f64 * pr
                + audio_tokens as f64 * audio_pr
                + completion_tokens as f64 * cr)
                / 1_000_000.0;
            let txt_cache_part = (non_audio_cached as f64 * cache_r) / 1_000_000.0;
            let aud_cache_part = (audio_cached_tokens as f64 * audio_cache_r) / 1_000_000.0;
            let regular_raw = base_non_cache
                + if raw_cache_r > 0.0 { 0.0 } else { txt_cache_part }
                + if raw_audio_cache_r > 0.0 { 0.0 } else { aud_cache_part };
            let cache_read_raw = if raw_cache_r > 0.0 { txt_cache_part } else { 0.0 }
                + if raw_audio_cache_r > 0.0 { aud_cache_part } else { 0.0 };

            let d_raw = format!("Token 阶梯[{}]({}) -> ({}非音频输入*{} + {}音频输入*{} + {}非音频缓存*{} + {}音频缓存*{} + {}输出*{})/1M",
                mode_label, tier_desc,
                non_audio_prompt, pr, audio_tokens, audio_pr,
                non_audio_cached, cache_r, audio_cached_tokens, audio_cache_r,
                completion_tokens, cr);
            return apply_web_search(regular_raw, cache_read_raw, d_raw);
        }
    } else if !is_overridden && rule.billing_rule == "kimi_chat" {
        // Kimi 上下文缓存计费：显式配置(>0)按配置计，未配置统一回退输入单价
        let is_1h = features.cache_ttl.as_deref() == Some("1h");
        let w_key = if is_1h { "cache_write_1h_rate" } else { "cache_write_rate" };
        p_rate = rule.prompt_rate;
        c_rate = rule.completion_rate;
        is_cached_rate_set = true;
        cached_r = rate_or_default(rule.cached_rate, p_rate);
        is_cache_write_rate_set = true;
        cache_write_r = rate_or_default(ext_f64(get_ext(), w_key), p_rate);
        detail_desc = format!("Token 缓存({})", if is_1h { "1h写" } else { "5m写" });
    } else if !is_overridden && rule.billing_rule == "gpt_chat" {
        // GPT 聊天完整计费（兼容 Chat Completions 与 Responses API）：
        // 支持可选上下文阶梯、读写缓存（填>0生效，未填回退输入单价）及 Service Tier 倍率
        let total_w = usage
            .cache_write
            .max(usage.cache_write_30m + usage.cache_write_12h)
            .max(usage.cache_creation);
        let is_sep_cache = !usage.has_total_tokens
            && (usage.cache_creation > 0 || prompt_tokens < cached_tokens + total_w);
        let total_in = if is_sep_cache {
            prompt_tokens.saturating_add(cached_tokens).saturating_add(total_w)
        } else {
            prompt_tokens
        };
        let (pr, cr, raw_cr, raw_w30, raw_w12, tier_label) =
            if let Some((t, l)) = match_input_pricing_tier(&rule.pricing_tiers, total_in) {
                (t.prompt_rate, t.completion_rate, t.cached_rate, t.cache_write_rate, t.cache_write_12h_rate, l)
            } else {
                (rule.prompt_rate, rule.completion_rate, rule.cached_rate, ext_f64(get_ext(), "cache_write_rate"), ext_f64(get_ext(), "cache_write_12h_rate"), String::new())
            };
        let cached_r = rate_or_default(raw_cr, pr);
        let w_30m_r = rate_or_default(raw_w30, pr);
        let w_12h_r = rate_or_default(raw_w12, pr);

        // OpenAI 子集语义从 prompt_tokens 拆分；Anthropic 分离语义独立叠加
        let (eff_prompt, eff_cached, eff_write) =
            split_prompt_subsets(prompt_tokens, cached_tokens, total_w, true, true, !is_sep_cache);
        let (w_30m, w_12h) = if usage.cache_write_30m > 0 || usage.cache_write_12h > 0 {
            let c12 = usage.cache_write_12h.max(0).min(eff_write);
            (eff_write - c12, c12)
        } else if features.cache_ttl.as_deref() == Some("12h") {
            (0, eff_write)
        } else {
            (eff_write, 0)
        };

        let (st_mult, st_desc) = match features.service_tier.as_deref() {
            Some("flex") => tier_mult_tag(get_ext(), "service_tier_flex_multiplier", 0.5, "Flex"),
            Some("fast" | "priority") => tier_mult_tag(get_ext(), "service_tier_fast_multiplier", 2.0, "Priority"),
            _ => (1.0, String::new()),
        };

        let non_cache_part = ((eff_prompt as f64 * pr
            + w_30m as f64 * w_30m_r
            + w_12h as f64 * w_12h_r
            + completion_tokens as f64 * cr)
            / 1_000_000.0)
            * st_mult;
        let cache_part = ((eff_cached as f64 * cached_r) / 1_000_000.0) * st_mult;
        let (regular_raw, cache_read_raw) = if raw_cr > 0.0 {
            (non_cache_part, cache_part)
        } else {
            (non_cache_part + cache_part, 0.0)
        };

        let mut parts = vec![format!("{}输入*{}", eff_prompt, pr)];
        if eff_cached > 0 {
            parts.push(format!("{}缓存*{}", eff_cached, cached_r));
        }
        if w_30m > 0 {
            parts.push(format!("{}写缓(30m)*{}", w_30m, w_30m_r));
        }
        if w_12h > 0 {
            parts.push(format!("{}写缓(12h)*{}", w_12h, w_12h_r));
        }
        parts.push(format!("{}输出*{}", completion_tokens, cr));

        let d_raw = format!("Token 计费{}{} -> ({})/1M", tier_label, st_desc, parts.join(" + "));
        return apply_web_search(regular_raw, cache_read_raw, d_raw);
    } else if !is_overridden && rule.billing_rule == "gemini" {
        // Google Gemini 完整计费（兼容 Gemini 4 / 3 / 2.5 / 2.0 / Nano Banana 全系）：
        // 支持可选上下文阶梯（如 ≤200K / >200K）、读写缓存（未填回退当档输入单价）、
        // 可选音频输入与音频缓存分离计价、可选图片输出独立单价（Nano Banana）、
        // Priority(1.8x) / Flex(0.5x) 服务档位倍率及 Grounding 联网搜索（按查询次 / 按请求次）
        let total_w = usage.cache_write.max(usage.cache_creation);
        let is_sep_cache = !usage.has_total_tokens
            && (usage.cache_creation > 0 || prompt_tokens < cached_tokens + total_w);
        let total_in = if is_sep_cache {
            prompt_tokens.saturating_add(cached_tokens).saturating_add(total_w)
        } else {
            prompt_tokens
        };
        let (pr, cr, raw_cr, raw_cw, raw_aud_p, raw_aud_c, tier_label) =
            if let Some((t, l)) = match_input_pricing_tier(&rule.pricing_tiers, total_in) {
                (t.prompt_rate, t.completion_rate, t.cached_rate, t.cache_write_rate, t.audio_prompt_rate, t.audio_cached_rate, l)
            } else {
                (rule.prompt_rate, rule.completion_rate, rule.cached_rate, ext_f64(get_ext(), "cache_write_rate"), ext_f64(get_ext(), "audio_prompt_rate"), ext_f64(get_ext(), "audio_cached_rate"), String::new())
            };
        let cached_r = rate_or_default(raw_cr, pr);
        let write_r = rate_or_default(raw_cw, pr);
        let audio_pr = rate_or_default(raw_aud_p, pr);
        let audio_cr = rate_or_default(raw_aud_c, audio_pr);
        let img_out_r = rate_or_default(ext_f64(get_ext(), "image_completion_rate"), cr);

        let (eff_prompt, eff_cached, eff_write) =
            split_prompt_subsets(prompt_tokens, cached_tokens, total_w, true, true, !is_sep_cache);
        let aud_in = if raw_aud_p > 0.0 { audio_tokens.max(0).min(eff_prompt.max(0)) } else { 0 };
        let txt_in = eff_prompt - aud_in;
        let aud_cached = if raw_aud_c > 0.0 || raw_aud_p > 0.0 { audio_cached_tokens.max(0).min(eff_cached.max(0)) } else { 0 };
        let txt_cached = eff_cached - aud_cached;
        let img_out = usage.output_image_tokens.max(0).min(completion_tokens.max(0));
        let txt_out = completion_tokens - img_out;

        let (st_mult, st_desc) = match features.service_tier.as_deref() {
            Some("flex") => tier_mult_tag(get_ext(), "service_tier_flex_multiplier", 0.5, "Flex"),
            Some("fast" | "priority") => tier_mult_tag(get_ext(), "service_tier_fast_multiplier", 1.8, "Priority"),
            _ => (1.0, String::new()),
        };

        let non_cache_part = ((txt_in as f64 * pr
            + aud_in as f64 * audio_pr
            + eff_write as f64 * write_r
            + txt_out as f64 * cr
            + img_out as f64 * img_out_r)
            / 1_000_000.0)
            * st_mult;
        let txt_cache_part = ((txt_cached as f64 * cached_r) / 1_000_000.0) * st_mult;
        let aud_cache_part = ((aud_cached as f64 * audio_cr) / 1_000_000.0) * st_mult;
        let regular_raw = non_cache_part
            + if raw_cr > 0.0 { 0.0 } else { txt_cache_part }
            + if raw_aud_c > 0.0 { 0.0 } else { aud_cache_part };
        let cache_read_raw = if raw_cr > 0.0 { txt_cache_part } else { 0.0 }
            + if raw_aud_c > 0.0 { aud_cache_part } else { 0.0 };

        let mut parts = vec![format!("{}输入*{}", txt_in, pr)];
        if aud_in > 0 { parts.push(format!("{}音频输入*{}", aud_in, audio_pr)); }
        if txt_cached > 0 { parts.push(format!("{}缓存*{}", txt_cached, cached_r)); }
        if aud_cached > 0 { parts.push(format!("{}音频缓存*{}", aud_cached, audio_cr)); }
        if eff_write > 0 { parts.push(format!("{}写缓*{}", eff_write, write_r)); }
        if img_out > 0 {
            if txt_out > 0 { parts.push(format!("{}输出*{}", txt_out, cr)); }
            parts.push(format!("{}图片输出*{}", img_out, img_out_r));
        } else {
            parts.push(format!("{}输出*{}", completion_tokens, cr));
        }

        let d_raw = format!("Token 计费{}{} -> ({})/1M", tier_label, st_desc, parts.join(" + "));
        let ws_raw = features.web_search.unwrap_or(usage.web_search).max(0);
        let is_per_prompt = get_ext().and_then(|v| v.get("grounding_billing_mode")?.as_str()) == Some("per_prompt");
        let ws_count = if is_per_prompt { ws_raw.min(1) } else { ws_raw } as f64;
        return apply_web_search_with(regular_raw, cache_read_raw, d_raw, ws_count, ext_f64(get_ext(), "web_search_rate"));
    } else if !is_overridden && rule.billing_rule == "multimodal" {
        // 多模态 tokens 全双工分类计价：
        // 输入端：文本输入按 prompt_rate，图片输入按 image_prompt_rate（从 prompt_tokens 拆分）
        // 输出端：文本与思考输出同价合并按 completion_rate，图片输出按 image_completion_rate（从 completion_tokens 拆分）
        let img_prompt_rate = get_ext().and_then(|e| e.get("image_prompt_rate")?.as_f64()).unwrap_or(rule.prompt_rate);
        let img_completion_rate = get_ext().and_then(|e| e.get("image_completion_rate")?.as_f64()).unwrap_or(rule.completion_rate);

        // prompt_tokens / completion_tokens 为上游返回的总量，需扣除图片部分防止双重计费
        let text_prompt = (prompt_tokens - usage.image_tokens).max(0);
        let text_completion = (completion_tokens - usage.output_image_tokens).max(0);

        let cost_raw = (text_prompt as f64 * p_rate
            + usage.image_tokens as f64 * img_prompt_rate
            + text_completion as f64 * c_rate
            + usage.output_image_tokens as f64 * img_completion_rate)
            / 1_000_000.0;

        let mut parts = Vec::with_capacity(4);
        if text_prompt > 0 { parts.push(format!("{}文本输入*{}", text_prompt, p_rate)); }
        if usage.image_tokens > 0 { parts.push(format!("{}图片输入*{}", usage.image_tokens, img_prompt_rate)); }
        if text_completion > 0 { parts.push(format!("{}文本输出*{}", text_completion, c_rate)); }
        if usage.output_image_tokens > 0 { parts.push(format!("{}图片输出*{}", usage.output_image_tokens, img_completion_rate)); }
        if parts.is_empty() {
            parts.push(format!("{}总输入*{}", prompt_tokens, p_rate));
        }

        return apply_web_search(cost_raw, 0.0, format!("多模态计费 -> ({})/1M", parts.join(" + ")));
    } else if !is_overridden && rule.billing_rule == "gpt_billing" {
        // GPT 官方计费逻辑：对输入文本、输入图片、输出图片、输入文本缓存、输入图片缓存等分别计费，每一项可开启关闭，开启即使用
        let mut cost_raw = 0.0;
        let mut detail_parts = Vec::new();

        if let Some(gpt_config) = get_ext().and_then(|ext| ext.get("gpt_config")) {
            // 推导各项 tokens 消耗
            let total_input = prompt_tokens;
            let img_input = usage.image_tokens;
            let text_input = (total_input - img_input).max(0);
            let total_cached = cached_tokens;

            // 根据请求特征是否包含图片直接区分文本缓存和图片缓存
            let (img_cached, text_cached) = if total_cached > 0 {
                if features.has_image_ref {
                    (total_cached, 0)
                } else {
                    (0, total_cached)
                }
            } else {
                (0, 0)
            };

            let is_en = |k: &str| {
                gpt_config
                    .pointer(&format!("/{}/enabled", k))
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
            };
            // 未开启对应缓存子项时，缓存 Token 保留在输入项按输入价计费，杜绝被白白扣除造成少收
            let eff_text_cached = if is_en("cached_input_text") { text_cached } else { 0 };
            let eff_img_cached = if is_en("cached_input_image") { img_cached } else { 0 };
            let non_cached_text = (text_input - eff_text_cached).max(0);
            let non_cached_image = (img_input - eff_img_cached).max(0);
            let img_output = completion_tokens; // 直接复用 completion

            let items = [
                ("input_text", "文本输入", non_cached_text),
                ("input_image", "图片输入", non_cached_image),
                ("cached_input_text", "文本缓存", eff_text_cached),
                ("cached_input_image", "图片缓存", eff_img_cached),
                ("output_image", "图片输出", img_output),
            ];

            for &(key, label, tokens) in &items {
                if is_en(key) {
                    let rate = gpt_config
                        .pointer(&format!("/{}/rate", key))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    cost_raw += tokens as f64 * rate;
                    detail_parts.push(format!("{}:{}*{}", label, tokens, rate));
                }
            }
            cost_raw /= 1_000_000.0;
        }

        // 仅在一个计费子项都未启用时回退规则自带基础输入/输出价；子项已启用（含显式 0 元免费）一律按配置，不再套用写死兜底价
        let d_raw = if detail_parts.is_empty() {
            let (fb_in, fb_out) = (rule.prompt_rate, rule.completion_rate);
            cost_raw = (prompt_tokens as f64 * fb_in + completion_tokens as f64 * fb_out) / 1_000_000.0;
            format!(
                "图片分项计费(未启用任何计费子项,兜底保底 -> {}输入*{} + {}输出*{})/1M",
                prompt_tokens, fb_in, completion_tokens, fb_out
            )
        } else {
            format!("图片分项计费 -> ({})/1M", detail_parts.join(" + "))
        };

        let cost = cost_raw * discount;
        let detail = format!("{} * {:.2}倍率", d_raw, discount);
        return CostSplit {
            cost,
            detail,
            regular_raw: cost_raw,
            cache_read_raw: 0.0,
        };
    }

    // 常规单价规则：prompt_tokens 通常已包含多模态图片输入（如 OpenAI、火山方舟等规范），
    // 仅当 prompt_tokens 小于 image_tokens 时（极少数非标上游未计入图片）才补充差额，防止双重计费
    let prompt_tokens = if usage.image_tokens > prompt_tokens {
        usage.image_tokens
    } else {
        prompt_tokens
    };

    // 补充兜底的 flex 离线折扣检查（仅当规则 extended_config 显式配置了 0 < offline_discount < 1 时才打折，杜绝未配置规则被默认半价）
    // 确保不与其他已经自带离线的策略(如已被拦截处理过的描述中包含了"离线")产生重复折扣
    // 注意：火山的 Seedance 2.0/2.0 fast 已不支持 flex 离线降级
    if features.service_tier.as_deref() == Some("flex")
        && !detail_desc.contains("离线")
        && rule.billing_rule != "seedance2.0"
    {
        if let Some(off_discount) = get_ext()
            .and_then(|ext| ext.get("offline_discount")?.as_f64())
            .filter(|&d| d > 0.0 && d < 1.0)
        {
            p_rate *= off_discount;
            c_rate *= off_discount;
            if is_cached_rate_set {
                cached_r *= off_discount;
            }
            if is_cache_write_rate_set {
                cache_write_r *= off_discount;
            }
            detail_desc = format!("{} [叠加Flex离线折扣: {}倍]", detail_desc, off_discount);
        }
    }

    // 缓存独立计价：claude 专属规则支持可选输入阶梯（缓存单价未填回退输入单价）；老规则仅在对应费率>0时开启
    let cc = usage
        .cache_creation
        .max(if is_claude_rule { cache_write_tokens } else { 0 })
        .max(0);
    let is_1h_ttl = features.cache_ttl.as_deref() == Some("1h");
    let cc_rate = rule.claude_cache_creation_rate;
    let cr_rate = rule.claude_cache_read_rate;
    let bill_cc = !is_glm_5_3 && cc > 0 && (is_claude_rule || cc_rate > 0.0);
    let bill_cr = !is_glm_5_3 && cached_tokens > 0 && (is_claude_rule || cr_rate > 0.0);
    let is_claude = is_claude_rule || bill_cc || bill_cr;

    // 若请求带有 1h TTL，且非 kimi_chat 或 claude 规则，支持通用 1h 写入费率
    if is_1h_ttl && is_cache_write_rate_set && rule.billing_rule != "kimi_chat" && !is_claude_rule {
        let r_1h = ext_f64(get_ext(), "cache_write_1h_rate");
        if r_1h > 0.0 {
            cache_write_r = r_1h;
        } else if cache_write_r > 0.0 {
            cache_write_r *= 2.0;
        }
    }

    // 上游显式 total_tokens 且 total==prompt+completion → OpenAI 子集语义（回填 total 不算）
    let is_openai_format = is_glm_5_3
        || (usage.has_total_tokens && usage.total == prompt_tokens + completion_tokens);

    let (regular_raw, cache_read_raw, detail_str) = if is_claude {
        let sub_cr = cached_tokens.max(0);
        let effective_prompt = if is_openai_format && prompt_tokens >= cc + sub_cr {
            prompt_tokens - cc - sub_cr
        } else {
            prompt_tokens
        };
        // Claude 官方阶梯口径：请求总输入长度 = 未缓存输入 + 缓存写入 + 缓存读取
        let total_in = effective_prompt.saturating_add(cc).saturating_add(sub_cr);
        let fallback_cr = if !is_claude_rule && cr_rate <= 0.0 && is_cached_rate_set {
            cached_r
        } else {
            cr_rate
        };
        let (pr, cr, raw_cr, raw_cc5m, raw_cc1h, tier_label) = match is_claude_rule
            .then(|| match_input_pricing_tier(&rule.pricing_tiers, total_in))
            .flatten()
        {
            Some((t, l)) => (t.prompt_rate, t.completion_rate, t.cached_rate, t.cache_write_rate, t.cache_write_1h_rate, l),
            None => (p_rate, c_rate, fallback_cr, cc_rate, ext_f64(get_ext(), "claude_cache_creation_1h_rate"), String::new()),
        };

        let eff_cr_rate = rate_or_default(raw_cr, pr);
        let eff_cc_rate = rate_or_default(raw_cc5m, pr);
        let eff_cc_1h_rate = rate_or_default(raw_cc1h, pr);
        let cc_1h = if usage.cache_creation_1h > 0 {
            usage.cache_creation_1h.min(cc)
        } else if is_1h_ttl {
            cc
        } else {
            0
        };
        let cc_5m = cc - cc_1h;
        let (st_mult, st_desc) = if is_claude_rule && matches!(features.service_tier.as_deref(), Some("fast" | "priority")) {
            tier_mult_tag(get_ext(), "service_tier_fast_multiplier", 2.0, "Fast")
        } else {
            (1.0, String::new())
        };

        let creation = cc_5m as f64 * eff_cc_rate + cc_1h as f64 * eff_cc_1h_rate;
        let read = sub_cr as f64 * eff_cr_rate;
        let non_cache_part = ((effective_prompt as f64 * pr
            + completion_tokens as f64 * cr
            + creation)
            / 1_000_000.0)
            * st_mult;
        let read_part = (read / 1_000_000.0) * st_mult;
        let (reg_raw, cache_raw) = if raw_cr > 0.0 {
            (non_cache_part, read_part)
        } else {
            (non_cache_part + read_part, 0.0)
        };
        let mut d = format!(
            "{}{}{} -> ({}输入*{} + {}输出*{}",
            detail_desc, tier_label, st_desc, effective_prompt, pr, completion_tokens, cr
        );
        if cc_5m > 0 {
            d.push_str(&format!(" + {}创建*{}", cc_5m, eff_cc_rate));
        }
        if cc_1h > 0 {
            d.push_str(&format!(" + {}创建(1h)*{}", cc_1h, eff_cc_1h_rate));
        }
        if sub_cr > 0 {
            d.push_str(&format!(" + {}读取*{}", sub_cr, eff_cr_rate));
        }
        d.push_str(")/1M");
        (reg_raw, cache_raw, d)
    } else {
        let total_write = cache_write_tokens.max(cc);
        let (mut effective_prompt, bill_cache, bill_write) = split_prompt_subsets(
            prompt_tokens,
            cached_tokens,
            total_write,
            is_cached_rate_set,
            is_cache_write_rate_set,
            is_openai_format,
        );
        // Anthropic 等独立分离缓存语义下（未含在 input_tokens 内），未单设缓存费率的部分回填按输入价计费，绝不 0 元漏收
        if !is_openai_format && !usage.has_total_tokens {
            if !is_cached_rate_set && cached_tokens > 0 {
                effective_prompt = effective_prompt.saturating_add(cached_tokens);
            }
            if !is_cache_write_rate_set && total_write > 0 {
                effective_prompt = effective_prompt.saturating_add(total_write);
            }
        }

        let has_explicit_cached_rate = if rule.billing_rule == "kimi_chat" {
            rule.cached_rate > 0.0
        } else {
            is_cached_rate_set
        };
        let non_cache_part = (effective_prompt as f64 * p_rate
            + completion_tokens as f64 * c_rate
            + bill_write as f64 * cache_write_r)
            / 1_000_000.0;
        let cache_part = (bill_cache as f64 * cached_r) / 1_000_000.0;
        let (reg_raw, cache_raw) = if has_explicit_cached_rate {
            (non_cache_part, cache_part)
        } else {
            (non_cache_part + cache_part, 0.0)
        };

        let mut d = format!(
            "{} -> ({:.0}输入*{} + {:.0}输出*{}",
            detail_desc, effective_prompt, p_rate, completion_tokens, c_rate
        );
        if bill_cache > 0 {
            d.push_str(&format!(" + {:.0}缓存读*{}", bill_cache, cached_r));
        }
        if bill_write > 0 {
            let tag = if is_1h_ttl { "缓存写(1h)" } else { "缓存写" };
            d.push_str(&format!(" + {:.0}{}*{}", bill_write, tag, cache_write_r));
        }
        d.push_str(")/1M");
        if is_openai_format && cached_tokens > 0 && bill_cache == 0 {
            d.push_str(&format!(" [含{:.0}缓存读·按输入价]", cached_tokens));
        }
        if is_openai_format && cache_write_tokens > 0 && bill_write == 0 {
            d.push_str(&format!(" [含{:.0}缓存写·按输入价]", cache_write_tokens));
        }
        (reg_raw, cache_raw, d)
    };
    if is_glm_5_3 {
        CostSplit {
            cost: regular_raw * discount + cache_read_raw * eff_cache_d,
            detail: format!("{} * {:.2}倍率", detail_str, discount),
            regular_raw,
            cache_read_raw,
        }
    } else {
        apply_web_search(regular_raw, cache_read_raw, detail_str)
    }
}

/// 从计费明细解析缓存创建/写入量（与上方 Claude `{}创建*` / `{}创建(1h)*`、GPT `{}写缓(30m)*` / `{}写缓(12h)*` 及 Gemini `{}写缓*` 生成格式同源，供日志列表展示）
pub fn parse_cache_creation(detail: &str) -> i64 {
    detail
        .split(" + ")
        .filter_map(|seg| {
            let n = if let Some((n, r)) = seg.split_once("创建") {
                r.trim_start_matches("(1h)").starts_with('*').then_some(n)
            } else if let Some((n, r)) = seg.split_once("写缓") {
                (r.starts_with('*') || r.starts_with("(30m)*") || r.starts_with("(12h)*")).then_some(n)
            } else {
                None
            }?;
            n.parse::<i64>().ok()
        })
        .sum()
}

/// 按视频像素面积（宽×高）换算分辨率档位，兼容 16:9 / 9:16 / 1:1 / 21:9 等比例（如 960x960 与 1280x720 同为 720p）
fn video_resolution_from_pixels(size: &str) -> Option<String> {
    let s = size.trim().to_lowercase();
    let (w_str, h_str) = s
        .split_once('x')
        .or_else(|| s.split_once('*'))
        .or_else(|| s.split_once('×'))?;
    let w = w_str.trim().parse::<u64>().ok()?;
    let h = h_str.trim().parse::<u64>().ok()?;
    let area = w * h;
    if area == 0 {
        return None;
    }
    let label = if area <= 620_000 {
        "480p"
    } else if area <= 1_400_000 {
        "720p"
    } else if area <= 2_800_000 {
        "1080p"
    } else if area <= 5_500_000 {
        "2k"
    } else {
        "4k"
    };
    Some(label.to_string())
}

/// Seedance 2 请求分辨率标签（规范化）。由 `size` 像素推导出的图片档（1k/2k/4k）改按视频像素面积换算，
/// 避免 `1920x1080` 被判成 `2k` 后落到错误档位。
pub fn seedance2_request_resolution(resolution: Option<&str>, size: Option<&str>) -> Option<String> {
    let pixel_label = size.and_then(video_resolution_from_pixels);
    let Some(norm) = resolution
        .map(crate::relay::usage_extractor::normalize_resolution_label)
        .filter(|s| !s.is_empty())
    else {
        return pixel_label;
    };
    let from_size = size
        .and_then(crate::relay::usage_extractor::parse_pixel_resolution)
        .is_some_and(|tier| tier == norm);
    if from_size {
        if let Some(label) = pixel_label {
            return Some(label);
        }
    }
    Some(norm)
}

/// Seedance 2 单价档位匹配：命中请求分辨率；缺省分辨率按上游默认 720p；
/// 显式分辨率未配置或无法识别时取最高单价档，杜绝回落低价档少扣。
fn seedance2_match_tier<'a>(
    rates: &'a serde_json::Map<String, serde_json::Value>,
    resolution: Option<&str>,
    rate_field: &str,
) -> Option<(&'a String, &'a serde_json::Value)> {
    let find = move |key: &str| {
        rates
            .iter()
            .find(|(k, _)| crate::relay::usage_extractor::normalize_resolution_label(k) == key)
    };
    find(resolution.unwrap_or("720p")).or_else(|| {
        rates.iter().max_by(|(_, a), (_, b)| {
            let ra = a.get(rate_field).and_then(|v| v.as_f64()).unwrap_or(0.0);
            let rb = b.get(rate_field).and_then(|v| v.as_f64()).unwrap_or(0.0);
            ra.partial_cmp(&rb).unwrap_or(std::cmp::Ordering::Equal)
        })
    })
}

/// Seedance 2 单价实际命中的分辨率档位（规范化），供限时折扣按同一档位取值，杜绝价格与折扣口径不一致。
/// 非 Seedance 2 规则返回 `None`（限时折扣只认单值）；未配置分辨率单价时回退请求分辨率或 720p。
pub fn seedance2_rate_tier(
    rule: &crate::models::BillingRule,
    resolution: Option<&str>,
    size: Option<&str>,
    has_video: bool,
) -> Option<String> {
    if rule.billing_rule != "seedance2.0" {
        return None;
    }
    let req_res = seedance2_request_resolution(resolution, size);
    let rate_field = if has_video { "with_video" } else { "without_video" };
    let tier = parse_ext_json(&rule.extended_config).and_then(|ext| {
        let rates = ext.get("resolution_rates")?.as_object()?;
        seedance2_match_tier(rates, req_res.as_deref(), rate_field)
            .map(|(k, _)| crate::relay::usage_extractor::normalize_resolution_label(k))
    });
    Some(tier.or(req_res).unwrap_or_else(|| "720p".to_string()))
}

#[inline]
fn rate_or_default(val: f64, default: f64) -> f64 {
    if val > 0.0 { val } else { default }
}

#[inline]
fn parse_ext_json(raw_ext: &str) -> Option<serde_json::Value> {
    (raw_ext.len() > 2)
        .then(|| serde_json::from_str(raw_ext).ok())
        .flatten()
}

#[inline]
fn ext_f64(ext: Option<&serde_json::Value>, key: &str) -> f64 {
    ext.and_then(|v| v.get(key)?.as_f64()).unwrap_or(0.0)
}

#[inline]
fn tier_mult_tag(
    ext: Option<&serde_json::Value>,
    key: &str,
    default: f64,
    tag: &str,
) -> (f64, String) {
    let m = rate_or_default(ext_f64(ext, key), default);
    (m, if (m - 1.0).abs() > 1e-9 { format!("[{tag}*{m}]") } else { String::new() })
}

#[inline]
fn parse_pricing_tiers(raw_tiers: &str) -> Vec<crate::models::PricingTier> {
    if raw_tiers.len() <= 2 {
        return Vec::new();
    }
    serde_json::from_str(raw_tiers).unwrap_or_default()
}

/// 按 `(p_k, c_k)` 升序匹配阶梯档位（超限时回落末档），返回 `(档位, 是否在界限内命中)`，供 `tiered` 与 `doubao_chat` 共用
fn match_tiered_pricing(
    raw_tiers: &str,
    p_k: f64,
    c_k: f64,
) -> Option<(crate::models::PricingTier, bool)> {
    let mut tiers = parse_pricing_tiers(raw_tiers);
    tiers.sort_by(|a, b| a.max_prompt_tokens.total_cmp(&b.max_prompt_tokens));
    match tiers
        .iter()
        .position(|t| p_k <= t.max_prompt_tokens && t.max_completion_tokens.is_none_or(|mc| c_k <= mc))
    {
        Some(idx) => Some((tiers.swap_remove(idx), true)),
        None => tiers.pop().map(|t| (t, false)),
    }
}

/// 按输入上下文长度（单位 K）升序匹配阶梯档位（超出最高档自动落入末档），供 `gpt_chat` 与 `claude` 共用
fn match_input_pricing_tier(raw_tiers: &str, input_tokens: i32) -> Option<(crate::models::PricingTier, String)> {
    let mut tiers = parse_pricing_tiers(raw_tiers);
    if tiers.is_empty() {
        return None;
    }
    tiers.sort_by(|a, b| a.max_prompt_tokens.total_cmp(&b.max_prompt_tokens));
    let p_k = input_tokens as f64 / 1000.0;
    let idx = tiers.iter().position(|t| p_k <= t.max_prompt_tokens).unwrap_or(tiers.len() - 1);
    let label = if idx + 1 == tiers.len() && tiers.len() > 1 && p_k > tiers[idx - 1].max_prompt_tokens {
        format!("(>{}K输入)", tiers[idx - 1].max_prompt_tokens)
    } else {
        format!("(≤{}K输入)", tiers[idx].max_prompt_tokens)
    };
    Some((tiers.swap_remove(idx), label))
}
