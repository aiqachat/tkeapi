/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::AppState;

pub(crate) const LATENCY_MS_SQL: &str = "LEAST(2147483647, GREATEST(0, \
    (EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP - created_at)) * 1000)::bigint))::integer";

/// 终态结案原子清理：关闭上下文的 HA 异步冻结任务在途暂存了 `request_content`（标记 `"rc_tmp"`），结案前同事务清空
const CLEAR_TEMP_REQ_SQL: &str =
    "request_content = CASE WHEN COALESCE(plugin_tag, '') LIKE '%\"rc_tmp\"%' THEN NULL ELSE request_content END";

// ── 结算辅助函数 ────────────────────────────────────────────────

#[cfg(feature = "commercial_plugins")]
pub(super) fn merchant_video_prompt_for_settlement(prompt: i32, completion: i32, stage: u8, tag: &str, features: &str, res_mul: &std::collections::HashMap<String, f64>) -> Option<i32> {
    if prompt < 0 || completion < 0 { return None; }
    let prompt = if stage == 0 {
        prompt
    } else {
        if stage > 2 || (stage == 1 && !crate::relay::cascade::cascade_is_skip_s2(tag)) { return None; }
        let tag_pricing = crate::relay::cascade::merchant_cascade_pricing_from_tag(tag).ok()??;
        let stored: serde_json::Value = serde_json::from_str(features).ok()?;
        if stored.get("locked_cascade_pricing") != Some(&tag_pricing) { return None; }
        let resolution = tag_pricing.get("resolution")?.as_str()?;
        let multiplier = tag_pricing.get("multiplier")?.as_f64()?;
        if res_mul.get(resolution).copied() != Some(multiplier) { return None; }
        let scaled = (f64::from(prompt) * multiplier).round();
        if !scaled.is_finite() || (prompt > 0 && scaled < 1.0) || scaled > f64::from(i32::MAX) { return None; }
        scaled as i32
    };
    prompt.checked_add(completion)?;
    Some(prompt)
}

/// 任务成功：提取 token、计费、余额结算
/// cascade_stage: 级联阶段（0=非级联, 1=阶段一, 2=阶段二）
/// log_plugin_tag: 日志 plugin_tag，级联阶段二把 cascade.input_duration 写入 video_ref_seconds
/// res_mul: 级联分辨率倍率（stage2：有 tokens 则已乘入用量，否则乘费用）
pub(crate) async fn settle_success(
    state: &AppState,
    log: &TaskRelayLogRow,
    body: &str,
    resp_json: &serde_json::Value,
    poll_url: &str,
    channel: &crate::models::Channel,
    cascade_stage: u8,
    caller_model: Option<&crate::models::Model>,
    res_mul: &std::collections::HashMap<String, f64>,
    s1_digest: Option<&str>,
) -> bool {
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = s1_digest;
    #[cfg(feature = "commercial_plugins")]
    if matches!(cascade_stage, 1 | 2) && log.merchant_id != 0 && log.poll_evidence.is_none() {
        mark_cascade_pricing_review(state, log).await;
        tracing::warn!("[Settlement] log_id={} 商户级联缺少持久轮询凭证，保留冻结", log.id);
        return false;
    }
    #[cfg(feature = "commercial_plugins")]
    if let Some(digest) = s1_digest {
        if !crate::relay::task::merchant_skip_s2_observation_allows_settle(state, log, digest).await {
            tracing::warn!("[Settlement] log_id={} 级联 S1 转换前观察冲突，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
    }
    if settle_success_once(state, log, body, resp_json, poll_url, channel, cascade_stage, caller_model, res_mul, s1_digest).await { return true; }
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id > 0 && log.is_completed == 0 && log.status_code == 200 {
        let latest: Result<Option<TaskRelayLogRow>, _> = sqlx::query_as(&format_task_relay_sql(state,
            "id = ? AND user_id = ? AND merchant_id = ? AND is_completed = 1 AND status_code BETWEEN 400 AND 599 AND status_code != 499 AND cost = 0 AND pre_deduct_gift = 0 AND billing_detail IN ('失败已退费', '失败（未预扣）', '生成失败', '异步生成失败，预扣费已退回', '异步生成失败（未预扣）')"))
            .bind(log.id).bind(&log.user_id).bind(log.merchant_id).fetch_optional(&state.db.pool).await;
        if let Ok(Some(latest)) = latest {
            if latest.task_id == log.task_id && latest.model == log.model && latest.model_mid == log.model_mid
                && latest.channel_id == log.channel_id && latest.channel_config_id == log.channel_config_id && latest.token_id == log.token_id
                && latest.billing_features == log.billing_features {
                return settle_success_once(state, &latest, body, resp_json, poll_url, channel, cascade_stage, caller_model, res_mul, s1_digest).await;
            }
        }
    }
    false
}

async fn settle_success_once(
    state: &AppState,
    log: &TaskRelayLogRow,
    body: &str,
    resp_json: &serde_json::Value,
    poll_url: &str,
    channel: &crate::models::Channel,
    cascade_stage: u8,
    caller_model: Option<&crate::models::Model>,
    res_mul: &std::collections::HashMap<String, f64>,
    s1_digest: Option<&str>,
) -> bool {
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = s1_digest;
    let model_name = &log.model;
    let category = &log.category;

    // 级联阶段二用量取自 stage1（成功路径 usage 已 × res_mul）
    let usage_str: String;
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
    let mut usage = if cascade_stage == 2 {
        let parsed: serde_json::Value = serde_json::from_str(body).unwrap_or(serde_json::json!({}));
        let s1 = parsed.get("stage1").cloned().unwrap_or(parsed.clone());
        usage_str = s1.to_string();
        if log.merchant_id != 0 {
            let Some(usage) = crate::relay::usage_extractor::parse_merchant_usage(&usage_str) else {
                tracing::warn!("[Settlement] log_id={} 商户上游用量超出可安全计价范围", log.id);
                #[cfg(feature = "commercial_plugins")]
                mark_cascade_pricing_review(state, log).await;
                return false;
            };
            usage
        } else { crate::relay::usage_extractor::parse_usage(&usage_str) }
    } else {
        if log.merchant_id != 0 {
            let Some(usage) = crate::relay::usage_extractor::parse_merchant_usage(body) else {
                tracing::warn!("[Settlement] log_id={} 商户上游用量超出可安全计价范围", log.id);
                #[cfg(feature = "commercial_plugins")]
                mark_cascade_pricing_review(state, log).await;
                return false;
            };
            usage
        } else { crate::relay::usage_extractor::parse_usage(body) }
    };

    // 商户价格依赖冻结规则。原 mid 消失后，同名模型只可能用于路由，
    // 不能把该模型带入旧任务的定价身份校验。
    let owned_model;
    let db_model: Option<&crate::models::Model> = match (log.merchant_id, caller_model) {
        (merchant, model) if merchant != 0 => model.filter(|model| model.mid == log.model_mid),
        (_, Some(model)) => Some(model),
        (_, None) => {
            owned_model = crate::relay::proxy::find_task_model(
                state,
                &log.model_mid,
                model_name,
                category_hint(category),
                Some(channel),
            )
            .await;
            owned_model.as_ref()
        }
    };

    let mut db_rule = if log.merchant_id == 0 {
        crate::relay::proxy::get_model_billing_rule(state, db_model, &mut None).await.cloned()
    } else {
        None
    };

    // 直接复用内存中已有的预扣费、billing_detail 与 billing_features，无需二次回表查询 logs
    let frozen_cost = crate::money::round_money(log.cost);
    let pre_deduction = frozen_cost;
    let pre_deduct_gift = crate::money::round_money(log.pre_deduct_gift);
    let b_detail = log.billing_detail.as_deref();

    // 获取用户折扣上下文（复用 get_user_context，团队调用跳过个人卡券查询与卡券折扣）
    let ctx = if log.user_id.is_empty() {
        crate::relay::proxy::UserContext::from_discounts(1.0, 0, None)
    } else {
        crate::relay::proxy::get_user_context(state, &log.user_id, log.team_id)
            .await
            .unwrap_or_else(|_| crate::relay::proxy::UserContext::from_discounts(1.0, 0, None))
    };
    if log.merchant_id != 0 && ctx.merchant_id != log.merchant_id {
        tracing::warn!("[Settlement] log_id={} 商户用户归属不可用或已变化", log.id);
        #[cfg(feature = "commercial_plugins")]
        mark_cascade_pricing_review(state, log).await;
        return false;
    }

    if log.merchant_id != 0 && !crate::relay::usage_extractor::merchant_response_image_counts_valid(resp_json) {
        tracing::warn!("[Settlement] log_id={} 商户参考图片数量超出可安全计价范围", log.id);
        #[cfg(feature = "commercial_plugins")]
        mark_cascade_pricing_review(state, log).await;
        return false;
    }

    // 计费特征恢复：复用 build_poll_settlement_features 统一逻辑（内部已含 image_count 提取）
    #[cfg(feature = "commercial_plugins")]
    let merchant_rule = if log.merchant_id != 0 {
        let Ok(stored) = serde_json::from_str::<serde_json::Value>(&log.billing_features) else {
            mark_cascade_pricing_review(state, log).await;
            return false;
        };
        let Ok(rule) = crate::relay::proxy::frozen_merchant_rule(&stored, &log.model_mid) else {
            mark_cascade_pricing_review(state, log).await;
            return false;
        };
        Some((stored, rule))
    } else { None };
    #[cfg(feature = "commercial_plugins")]
    let missing_merchant_usage = merchant_rule.as_ref().is_some_and(|(_, rule)| !merchant_task_usage_sufficient(&rule.rule.billing_type, &usage));
    #[cfg(feature = "commercial_plugins")]
    let use_video_prepayment = if missing_merchant_usage {
        let verified_video = log.poll_evidence.as_ref().is_some_and(|proof| {
            proof.allow_video_delivery_pending_usage(body, resp_json, cascade_stage, category)
        });
        if !verified_video {
            tracing::warn!("[Settlement] log_id={} 商户任务缺少有效 Token 用量或成片凭证", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        true
    } else { false };
    #[cfg(feature = "commercial_plugins")]
    if merchant_rule.as_ref().is_some_and(|(_, rule)| rule.rule.billing_type == "tokens" && crate::relay::usage_extractor::merchant_total_exceeds_parts(&usage)) {
        tracing::warn!("[Settlement] log_id={} 商户显式总 Token 高于已解析用量，保留冻结", log.id);
        mark_cascade_pricing_review(state, log).await;
        return false;
    }
    #[cfg(feature = "commercial_plugins")]
    let strict_duration = merchant_rule.as_ref().is_some_and(|(_, rule)| rule.rule.billing_type == "duration");
    #[cfg(feature = "commercial_plugins")]
    let merchant_fixed_rule = merchant_rule.as_ref().is_some_and(|(_, rule)| matches!(rule.rule.billing_type.as_str(), "requests" | "duration"));
    #[cfg(not(feature = "commercial_plugins"))]
    let strict_duration = false;
    let (mut features, adaptive_fallback) =
        build_poll_settlement_features(&log.billing_features, resp_json, body, category, !strict_duration);
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id != 0 {
        if let Some(count) = crate::relay::usage_extractor::kling_series_result_count(resp_json) {
            if count > features.image_count.unwrap_or(0) {
                features.image_count = Some(count);
            }
        }
        if let Some(count) = crate::relay::usage_extractor::merchant_file_data_output_images(resp_json) {
            if count > features.image_count.unwrap_or(0) {
                features.image_count = Some(count);
            }
        }
        let vendor_resolution = resp_json.pointer("/result/resolution").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty())
            || crate::relay::usage_extractor::tencent_output_usage(resp_json).is_some()
            || resp_json.pointer("/Response/AigcVideoTask/Output/FileInfos/0/MetaData").is_some()
            || resp_json.pointer("/AigcVideoTask/Output/FileInfos/0/MetaData").is_some();
        if !vendor_resolution {
            if let Some(reported) = crate::relay::usage_extractor::extract_resolution(resp_json) {
                if higher_same_family_resolution(features.resolution.as_deref(), &reported) {
                    features.resolution = Some(reported);
                }
            }
        }
        if let Some(requested) = serde_json::from_str::<crate::relay::usage_extractor::ExtractedFeatures>(&log.billing_features).ok().and_then(|frozen| frozen.duration_seconds) {
            if let Some(reported) = features.duration_seconds {
                if requested.is_finite() && reported.is_finite() && requested > reported && (reported - reported.floor()).abs() < 1e-6 && (requested.floor() - reported).abs() < 1e-6 {
                    features.duration_seconds = Some(requested);
                }
            }
        }
    }
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id != 0 && log.category == "图片" && usage.prompt == 0 && usage.completion > 0 && merchant_rule.as_ref().is_some_and(|(_, rule)| rule.rule.billing_type == "tokens") {
        let request = serde_json::from_str::<serde_json::Value>(&log.upstream_req_content).or_else(|_| serde_json::from_str::<serde_json::Value>(&log.request_content));
        let Ok(request) = request else {
            tracing::warn!("[Settlement] log_id={} 商户图片请求无法解析，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        };
        let vendor_input = request.pointer("/input/messages").is_some() || request.pointer("/input/prompt").is_some();
        let previous_interaction = request.get("previous_interaction_id").and_then(|item| item.as_str()).is_some_and(|text| !text.trim().is_empty());
        let interactions = previous_interaction || (!vendor_input && request.get("input").is_some() && request.get("contents").is_none());
        let target = if interactions || request.get("contents").is_some() { "gemini_image" } else { "" };
        if crate::relay::stream::merchant_forwarded_context_reference(&request, target, interactions, if interactions { "/v1/interactions" } else { "" }) {
            tracing::warn!("[Settlement] log_id={} 商户图片请求引用了正文以外的上下文，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        let (visual, audio) = crate::relay::stream::request_unpriced_input_media(&request);
        let image_ref = ["image", "image_url", "image_urls", "images"].iter().any(|key| crate::relay::image::merchant_image_ref_present(request.get(*key)));
        if (audio && usage.audio_tokens == 0) || ((visual || image_ref) && usage.image_tokens == 0) {
            tracing::warn!("[Settlement] log_id={} 商户图片请求含参考图或输入音频但没有对应用量，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        let (prompt_tokens, prompt_overflow) = crate::relay::chat::merchant_image_prompt_estimate(&request, target, interactions);
        if crate::relay::usage_extractor::merchant_estimated_prompt_overlaps_input(&usage, prompt_tokens) {
            tracing::warn!("[Settlement] log_id={} 商户图片输入文本与媒体或缓存用量归属不明，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        if prompt_overflow || (prompt_tokens > 0 && usage.completion > i32::MAX - prompt_tokens) {
            tracing::warn!("[Settlement] log_id={} 商户图片输入保底超出可计价范围，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        if prompt_tokens > 0 {
            usage.prompt = prompt_tokens;
            usage.total = usage.prompt + usage.completion;
        }
    }
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id != 0 && log.category == "视频" && usage.prompt == 0 && usage.completion > 0 && merchant_rule.as_ref().is_some_and(|(_, rule)| rule.rule.billing_type == "tokens") {
        let request = serde_json::from_str::<serde_json::Value>(&log.upstream_req_content).or_else(|_| serde_json::from_str::<serde_json::Value>(&log.request_content));
        let Ok(request) = request else {
            tracing::warn!("[Settlement] log_id={} 商户视频请求无法解析，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        };
        let target = if request.get("contents").is_some() || request.get("cachedContent").is_some() || request.get("cached_content").is_some() { "gemini_image" } else { "" };
        if crate::relay::stream::merchant_forwarded_context_reference(&request, target, false, "") {
            tracing::warn!("[Settlement] log_id={} 商户视频请求引用了正文以外的上下文，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        let (visual, audio) = crate::relay::stream::request_unpriced_input_media(&request);
        let image_ref = ["image", "image_url", "image_urls", "images", "video_url"].iter().any(|key| crate::relay::image::merchant_image_ref_present(request.get(*key)));
        let audio_ref = crate::relay::image::merchant_image_ref_present(request.get("audio_url"));
        if ((audio || audio_ref) && usage.audio_tokens == 0) || ((visual || image_ref) && usage.image_tokens == 0) {
            tracing::warn!("[Settlement] log_id={} 商户视频请求含参考媒体但没有对应用量，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        let (prompt_tokens, prompt_overflow) = crate::relay::chat::merchant_video_prompt_estimate(&request);
        if crate::relay::usage_extractor::merchant_estimated_prompt_overlaps_input(&usage, prompt_tokens) {
            tracing::warn!("[Settlement] log_id={} 商户视频输入文本与媒体或缓存用量归属不明，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        }
        let prompt_tokens = (!prompt_overflow).then(|| merchant_video_prompt_for_settlement(prompt_tokens, usage.completion, cascade_stage, &log.plugin_tag, &log.billing_features, res_mul)).flatten();
        let Some(prompt_tokens) = prompt_tokens else {
            tracing::warn!("[Settlement] log_id={} 商户视频输入保底或级联倍率凭证无效，保留冻结", log.id);
            mark_cascade_pricing_review(state, log).await;
            return false;
        };
        if prompt_tokens > 0 {
            usage.prompt = prompt_tokens;
            usage.total = usage.prompt + usage.completion;
        }
    }
    #[cfg(feature = "commercial_plugins")]
    if let Some((stored, rule)) = merchant_rule.as_ref() {
        if rule.rule.billing_type == "requests" && rule.rule.billing_rule == "image_resolution_io" {
            let Ok(frozen) = <crate::relay::usage_extractor::ExtractedFeatures as serde::Deserialize>::deserialize(stored) else {
                mark_cascade_pricing_review(state, log).await;
                return false;
            };
            let response = crate::relay::usage_extractor::merchant_image_io_response_features(resp_json);
            features.image_ref_count = response.image_ref_count.or(frozen.image_ref_count);
            features.has_image_ref = frozen.has_image_ref || response.has_image_ref;
            if frozen.image_ref_count.is_some_and(|count| count < 0 || features.image_ref_count.is_none_or(|actual| actual < count)) {
                tracing::warn!("[Settlement] log_id={} 商户参考图片数量低于冻结快照", log.id);
                let mark = sqlx::query("UPDATE logs SET mc_image_ref_conflict = 1, error_message = CASE WHEN COALESCE(error_message, '') = '' THEN $1 ELSE error_message END WHERE id = $2 AND user_id = $3 AND merchant_id = $4 AND status_code = 200 AND is_completed = 0 AND task_id = $5 AND billing_features = $6")
                    .bind(crate::relay::proxy::MERCHANT_IMAGE_REF_REVIEW_REASON).bind(log.id).bind(&log.user_id).bind(log.merchant_id).bind(&log.task_id).bind(&log.billing_features).execute(&state.db.pool);
                if !matches!(tokio::time::timeout(std::time::Duration::from_secs(1), mark).await, Ok(Ok(_))) {
                    tracing::warn!("[Settlement] log_id={} 商户核对原因写入失败或超时", log.id);
                }
                return false;
            }
        }
        if matches!(rule.rule.billing_rule.as_str(), "video_seconds_io" | "video_seconds_ref" | "kling4_video" | "minimax_h3") {
            let Ok(frozen) = <crate::relay::usage_extractor::ExtractedFeatures as serde::Deserialize>::deserialize(stored) else {
                mark_cascade_pricing_review(state, log).await;
                return false;
            };
            if !merchant_fal_reference_consistent(&frozen, &features) {
                tracing::warn!("[Settlement] log_id={} 商户参考素材用量低于冻结快照", log.id);
                mark_cascade_pricing_review(state, log).await;
                return false;
            }
        }
        if rule.rule.billing_rule == "fal_ref_video" {
            let Ok(frozen) = <crate::relay::usage_extractor::ExtractedFeatures as serde::Deserialize>::deserialize(stored) else {
                mark_cascade_pricing_review(state, log).await;
                return false;
            };
            if !merchant_fal_reference_consistent(&frozen, &features) {
                tracing::warn!("[Settlement] log_id={} 商户参考素材用量低于冻结快照", log.id);
                mark_cascade_pricing_review(state, log).await;
                return false;
            }
            let Some(tokens) = merchant_fal_reference_tokens(resp_json) else {
                tracing::warn!("[Settlement] log_id={} 商户 fal 缺少有效参考 Token", log.id);
                mark_cascade_pricing_review(state, log).await;
                return false;
            };
            features.fal_reference_tokens = Some(tokens);
            features.duration_seconds = frozen.duration_seconds;
        }
    }
    if features.locked_merchant.as_ref().is_some_and(|snapshot| snapshot.merchant_id != ctx.merchant_id) {
        tracing::warn!("[Settlement] log_id={} 商户归属与定价快照不一致", log.id);
        #[cfg(feature = "commercial_plugins")]
        mark_cascade_pricing_review(state, log).await;
        return false;
    }
    #[cfg(not(feature = "commercial_plugins"))]
    if ctx.merchant_id != 0 { return false; }
    // 计费特征恢复：按时长计费的自适应(-1)视频若上游未返时长被 5s 保底，按需 Range 探测成片秒数
    if adaptive_fallback
        && db_rule.as_ref().is_some_and(|r| r.billing_type == "duration")
        && category.contains("视频")
    {
        let pick_url = |v: &serde_json::Value| {
            crate::relay::response_formatter::find_urls(v)
                .into_iter()
                .find(|u| u.starts_with("http://") || u.starts_with("https://"))
        };
        if let Some(url) = serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|v| pick_url(&v))
            .or_else(|| pick_url(resp_json))
        {
            match crate::relay::proxy::sum_remote_media_duration(&state.http_client, &[url], false).await {
                Ok(dur) if dur.is_finite() && dur > 0.0 => {
                    features.duration_seconds = Some(dur.round().max(1.0));
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("[TaskSettle] 自适应视频时长探测失败 log_id={}: {}", log.id, e),
            }
        }
    }
    crate::relay::usage_extractor::enrich_features_from_usage(&mut features, &usage);

    if strict_duration && features.duration_seconds.is_none_or(|seconds| !seconds.is_finite() || seconds <= 0.0) {
        tracing::warn!("[Settlement] log_id={} 商户输出时长不可用", log.id);
        #[cfg(feature = "commercial_plugins")]
        mark_cascade_pricing_review(state, log).await;
        return false;
    }

    // 非级联不解析 tag。pixel 用购买分辨率定价；阶段二把参考视频秒数写入 video_ref_seconds。
    let plugin_tag_val = (cascade_stage != 0)
        .then(|| serde_json::from_str::<serde_json::Value>(&log.plugin_tag).ok())
        .flatten();
    let cascade = plugin_tag_val.as_ref().and_then(|v| v.get("cascade"));
    let pixel = cascade.is_some_and(|c| c["token_mode"].as_str() == Some("pixel"));
    if pixel {
        if let Some(res) = cascade.and_then(|c| c["resolution"].as_str()).filter(|s| !s.is_empty()) {
            features.resolution = Some(res.to_string());
        }
    }
    if cascade_stage == 2 || cascade.is_some_and(|c| c["skip_s2"].as_bool() == Some(true)) {
        if let Some(in_dur) = cascade.and_then(|c| c["input_duration"].as_f64()).filter(|&d| d > 0.0) {
            if log.merchant_id != 0 && !pixel && cascade_stage == 2 {
                features.duration_seconds = Some(features.duration_seconds.unwrap_or(0.0) + in_dur);
            } else {
                features.video_ref_seconds = Some(in_dur);
            }
        }
    }

    // 映射记录：复用已合并的计费特征还原分辨率与生成场景
    let (resolved_model, mapping_source) =
        crate::relay::router::resolve_model_with_features(channel, model_name, db_model, &features);

    // 按任务提交时刻判定用户专属折扣 `end_at`，防止排队跨点失效
    features.discount_at = log.created_at;

    let is_skip_s2 = cascade.and_then(|c| c.get("skip_s2")?.as_bool()).unwrap_or(false);
    let fixed_rule = db_rule.as_ref().is_some_and(|rule| matches!(rule.billing_type.as_str(), "requests" | "duration"));
    #[cfg(feature = "commercial_plugins")]
    let fixed_rule = if log.merchant_id != 0 { merchant_fixed_rule } else { fixed_rule };
    let target_res = if cascade_stage == 2 || (cascade_stage == 1 && is_skip_s2) {
        cascade.and_then(|c| c.get("resolution").and_then(|r| r.as_str()))
            .or(features.resolution.as_deref()).unwrap_or("720p").to_owned()
    } else { String::new() };
    let cascade_cost = if fixed_rule && (cascade_stage == 2 || (cascade_stage == 1 && is_skip_s2)) {
        Some((crate::relay::forward::lookup_res_mul(res_mul, &target_res), target_res.as_str()))
    } else { None };
    let (mut cost, mut detail) = crate::relay::calculate_relay_cost_with_cascade(
        state,
        db_model,
        db_rule.as_mut(),
        channel,
        &ctx,
        &usage,
        &mut features,
        mapping_source.as_deref(),
        model_name,
        &resolved_model,
        Some(log.id),
        cascade_cost,
    )
    .await;

    let mut cascade_scale_target = cascade_cost.map(|(_, res)| res);
    // Token 用量已放大；无 Token 的旧规则与缺规则继续沿用阶段二原有兜底。
    if (cascade_stage == 2 || (cascade_stage == 1 && is_skip_s2 && log.merchant_id == 0)) && !fixed_rule {
        let has_tokens = usage.prompt > 0 || usage.completion > 0;
        if !has_tokens {
            cascade_scale_target = Some(target_res.as_str());
            #[cfg(feature = "commercial_plugins")]
            if let Some(price) = features.merchant_settlement_price.as_mut() {
                if !scale_merchant_settlement(price, res_mul, &target_res) {
                    tracing::warn!("[Settlement] log_id={} 商户级联倍率无效", log.id);
                    mark_cascade_pricing_review(state, log).await;
                    return false;
                }
            }
            #[cfg(feature = "commercial_plugins")]
            let unscaled_cost = cost;
            (cost, detail) = crate::relay::scale_cost_by_res_mul(cost, detail, res_mul, &target_res);
            #[cfg(feature = "commercial_plugins")]
            if features.merchant_settlement_price.is_some() {
                let multiplier = crate::relay::forward::lookup_res_mul(res_mul, &target_res);
                cost = crate::money::round_money(unscaled_cost * multiplier);
                if multiplier != 1.0 && (multiplier - 1.0).abs() <= 1e-9 {
                    detail.push_str(&format!(" | 级联倍率 {multiplier}"));
                }
            }
        }
    }

    // 计费模板失效（任务进行中被下架/停用）：不按无规则兜底重算，至少按提交时预扣金额结算
    if db_rule.is_none() && ctx.merchant_id == 0 {
        (cost, detail) = settle_cost_without_rule(cost, detail, frozen_cost);
    }
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id > 0 && category == "视频" && cost < frozen_cost {
        let fallback_reason = if use_video_prepayment {
            Some("上游未提供有效 Token 用量")
        } else if crate::relay::proxy::get_model_billing_rule(state, db_model, &mut None).await.is_none() {
            Some("计费模板失效")
        } else { None };
        if let (Some(reason), Some(snapshot), Some(price)) = (
            fallback_reason, features.locked_merchant.as_ref(), features.merchant_settlement_price.as_mut(),
        ) {
            // The frozen amount already includes the merchant's sale ratio.
            // Convert it to the corresponding cost basis without charging that ratio twice.
            let base = crate::money::round_money(frozen_cost * (snapshot.cost_discount / snapshot.ratio));
            price.charge = frozen_cost;
            price.base_cost = price.base_cost.max(base);
            cost = frozen_cost;
            detail = format!("{reason}，按商户折后预扣金额 {frozen_cost:.6} 结算 | 原计费明细: {detail}");
        }
    }
    #[cfg(feature = "commercial_plugins")]
    if use_video_prepayment && cost <= 0.0 {
        mark_cascade_pricing_review(state, log).await;
        return false;
    }

    // 任务模型成功结算明确预扣判定与退补留痕（按秒视频或通用异步任务预扣）
    if pre_deduction > 0.0 {
        let is_by_second =
            category.contains("视频") || b_detail.is_some_and(|d| d.contains("按秒"));
        detail.push_str(
            &crate::money::format_settlement_note(state, cost, pre_deduction, None, is_by_second)
                .await,
        );
    }

    let updated_bf = serde_json::to_string(&features).ok();
    let updated_tag = (cascade_stage == 0)
        .then(|| {
            merge_kling_draft_id_tag(
                &log.plugin_tag,
                &log.task_id,
                resp_json,
                features.resolution.as_deref(),
            )
        })
        .flatten();
    let is_self_hosting = log.hosting_mode == crate::models::channel::HOSTING_MODE_SELF;
    let is_supply_hosting = log.hosting_mode == crate::models::channel::HOSTING_MODE_SUPPLY;

    // 事务外解析三方额度统计口径与原价基准（避免持有 logs/users 行锁期间发起额外查询）
    use crate::models::channel_quota::{
        normalize_quota_billing_mode, QUOTA_BILLING_MODE_DISCOUNTED as MODE_DISC,
        QUOTA_BILLING_MODE_ORIGINAL as MODE_ORIG,
    };
    let (channel_quota_mode, config_quota_mode, token_quota_mode, official_base_cost, original_cost) =
        if is_self_hosting {
            (MODE_DISC, MODE_DISC, MODE_DISC, 0.0, cost)
        } else {
            let ch_mode = normalize_quota_billing_mode(channel.quota_billing_mode);
            let cfg_mode = match log.channel_config_id.filter(|&id| id > 0) {
                Some(cid) => crate::relay::router::get_config_quota_billing_mode(&state.db, cid).await,
                None => MODE_DISC,
            };
            let tok_mode = match log.token_id.filter(|&id| id > 0) {
                Some(tid) => query_token_quota_billing_mode(&state.db, tid).await,
                None => MODE_DISC,
            };
            let need_orig = tok_mode == MODE_ORIG || ch_mode == MODE_ORIG || cfg_mode == MODE_ORIG;
            let supply_rule = db_rule.as_ref();
            #[cfg(feature = "commercial_plugins")]
            let supply_rule = merchant_rule.as_ref().map(|(_, snapshot)| &snapshot.rule).or(supply_rule);
            let raw_base = if is_supply_hosting || need_orig {
                crate::relay::pricing::compute_cost(db_model, supply_rule, &usage, 1.0, &features).0
            } else {
                0.0
            };
            let orig = if !need_orig {
                0.0
            } else {
                let scaled = cascade_scale_target.map_or(raw_base, |res| {
                    crate::relay::scale_cost_by_res_mul(raw_base, String::new(), res_mul, res).0
                });
                if supply_rule.is_none() { scaled.max(frozen_cost) } else { scaled }
            };
            (ch_mode, cfg_mode, tok_mode, if is_supply_hosting { raw_base } else { 0.0 }, orig)
        };

    let committed = execute_settlement_tx(
        state,
        log,
        SettlementOutcome {
            prompt_tokens: usage.context_input_tokens() as i64,
            completion_tokens: usage.completion as i64,
            cost,
            original_cost,
            pre_deduction,
            pre_deduct_gift,
            token_quota_mode,
            channel_quota_mode,
            config_quota_mode,
            detail: &detail,
            billing_features: updated_bf.as_deref(),
            plugin_tag: updated_tag.as_deref(),
            response_content: body,
            #[cfg(feature = "commercial_plugins")]
            merchant_snapshot: features.locked_merchant.as_ref(),
            #[cfg(feature = "commercial_plugins")]
            merchant_price: features.merchant_settlement_price.as_ref(),
            #[cfg(feature = "commercial_plugins")]
            require_media_cost: false,
            #[cfg(feature = "commercial_plugins")]
            s1_digest,
            official_base_cost,
        },
    )
    .await;
    #[cfg(feature = "commercial_plugins")]
    if committed && use_video_prepayment {
        if let Some(proof) = log.poll_evidence.as_ref() {
            proof.clear_delivery_pending_usage();
        }
    }
    #[cfg(feature = "commercial_plugins")]
    if !committed && log.merchant_id != 0 {
        mark_cascade_pricing_review(state, log).await;
    }
    crate::relay_debug!(
        "[TaskPoller Billing] log_id={} 模型={} 费用={:.6} 预扣={:.6} tok={}+{}={} 图={:?} url={}",
        log.id,
        model_name,
        cost,
        pre_deduction,
        usage.prompt,
        usage.completion,
        usage.total,
        features.image_count,
        poll_url
    );
    committed
}

#[cfg(feature = "commercial_plugins")]
pub(super) fn merchant_fal_reference_tokens(response: &serde_json::Value) -> Option<i64> {
    response.get("reference_tokens")?.as_i64().filter(|value| (0..=9_007_199_254_740_991).contains(value))
}

#[cfg(feature = "commercial_plugins")]
pub(super) fn scale_merchant_settlement(
    price: &mut crate::relay::usage_extractor::MerchantSettlementPrice,
    map: &std::collections::HashMap<String, f64>, resolution: &str,
) -> bool {
    let key = crate::relay::forward::normalize_res_mul_key(resolution);
    if map.get(&key).is_some_and(|value| !value.is_finite() || *value <= 0.0) {
        return false;
    }
    let multiplier = crate::relay::forward::lookup_res_mul(map, resolution);
    if !multiplier.is_finite() || price.base_cost < 0.0 || price.charge < price.base_cost || [price.charge, price.base_cost].iter().any(|v| {
        !v.is_finite() || !(*v * multiplier * crate::money::MONEY_SCALE).is_finite()
    }) {
        return false;
    }
    let charge = crate::money::round_money(price.charge * multiplier);
    let base_cost = crate::money::round_money(price.base_cost * multiplier);
    if (price.charge > 0.0 && charge == 0.0) || (price.base_cost > 0.0 && base_cost == 0.0) || base_cost > charge {
        return false;
    }
    price.charge = charge;
    price.base_cost = base_cost;
    true
}

/// 按主键点查令牌当前额度统计口径（仅用于异步终态低频结算，缺省回退默认折后价 0）
async fn query_token_quota_billing_mode(db: &crate::db::Database, token_id: i64) -> i64 {
    sqlx::query_scalar::<_, i64>(&db.format_query(
        "SELECT COALESCE(quota_billing_mode, 0) FROM api_tokens WHERE id = ?",
    ))
    .bind(token_id)
    .fetch_optional(&db.pool)
    .await
    .ok()
    .flatten()
    .map(crate::models::channel_quota::normalize_quota_billing_mode)
    .unwrap_or(crate::models::channel_quota::QUOTA_BILLING_MODE_DISCOUNTED)
}

/// 计算异步任务终态成功结算时，令牌、渠道分组与上游配置各自相对冻结额度的增量（正=补扣，负=退款）：
/// - 按次卡券（`used_count_voucher = true`）：冻结时三者均记 `0.0`，令牌遵循「按次抵扣不计金额配额」保持 `0.0`，
///   渠道分组与上游配置仍按各自 `quota_billing_mode` 统计实际折后价 (`settled_cost`) 或模型原价 (`original_cost`)；
/// - 常规/金额卡券：冻结时三者均记 `pre_deduction`，终态各自按 `target_cost - pre_deduction` 精准多退少补。
#[inline]
pub(super) fn compute_async_quota_deltas(
    used_count_voucher: bool,
    settled_cost: f64,
    original_cost: f64,
    pre_deduction: f64,
    token_mode: i64,
    channel_mode: i64,
    config_mode: i64,
) -> (f64, f64, f64) {
    if used_count_voucher {
        let ch_inc = crate::models::channel_quota::select_quota_amount(
            channel_mode,
            settled_cost,
            original_cost,
        );
        let cfg_inc = crate::models::channel_quota::select_quota_amount(
            config_mode,
            settled_cost,
            original_cost,
        );
        return (
            0.0,
            crate::money::round_money(ch_inc),
            crate::money::round_money(cfg_inc),
        );
    }
    let tok_target = crate::models::channel_quota::select_quota_amount(
        token_mode,
        settled_cost,
        original_cost,
    );
    let ch_target = crate::models::channel_quota::select_quota_amount(
        channel_mode,
        settled_cost,
        original_cost,
    );
    let cfg_target = crate::models::channel_quota::select_quota_amount(
        config_mode,
        settled_cost,
        original_cost,
    );
    (
        crate::money::round_money(tok_target - pre_deduction),
        crate::money::round_money(ch_target - pre_deduction),
        crate::money::round_money(cfg_target - pre_deduction),
    )
}

/// 计费模板失效时的结算保底：费用不低于提交时冻结的预扣金额（不退款），杜绝无规则兜底低估造成平台亏损
pub(super) fn settle_cost_without_rule(cost: f64, detail: String, frozen_cost: f64) -> (f64, String) {
    if frozen_cost <= 0.0 || cost >= frozen_cost {
        return (cost, detail);
    }
    (
        frozen_cost,
        format!("计费模板失效，按预扣金额 {:.6} 结算 | 原兜底明细: {}", frozen_cost, detail),
    )
}

/// 终态失败落库单一收口：写 error_message + 终态失败响应体（仅未结案行生效，防覆盖并发真实终态）。
/// 强制结束 / 用户取消 / 轮询终态退款三条路径共用同一 UPDATE，严禁再各写内联副本。
pub(crate) async fn persist_terminal_failure(state: &AppState, log_id: i64, message: &str, body: &str) {
    let _ = sqlx::query(&state.db.format_query(
        "UPDATE logs SET error_message = ?, response_content = ? WHERE id = ? AND is_completed = 0",
    ))
    .bind(message)
    .bind(body)
    .bind(log_id)
    .execute(&state.db.pool)
    .await;
}

/// 强制结案失败收口：管理员强制结束 / 系统僵死冻结兜底等「无上游失败体可落库」的路径专用。
/// 必须先一次性写 error_message + 终态失败响应体（仅未结案行生效，防覆盖并发真实终态）再退款结算；
/// 防坑：execute_refund_tx 不写 response_content，缺此收口会把最后一次「处理中快照」永久留在
/// 后台详情与客户端轮询里（详情仍 running、前端判态仍 pending、轮询 message 被塞整段 JSON）。
pub(crate) async fn settle_forced_failure(
    state: &AppState,
    log_id: i64,
    message: &str,
    status: u16,
) -> bool {
    let row: Option<(String, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT COALESCE(task_id, ''), COALESCE(action_type, ''), COALESCE(endpoint, '') FROM logs WHERE id = ?",
    ))
    .bind(log_id)
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or(None);
    let Some((task_id, category, endpoint)) = row else {
        return false;
    };
    let proto_cat = media_protocol_category(&category, &endpoint);
    let body = crate::relay::response_formatter::format_async_task_failed(
        category_to_entry_path(&category, &endpoint),
        proto_cat,
        &task_id,
        message,
        Some(status),
    );
    persist_terminal_failure(state, log_id, message, &body).await;
    settle_failure(state, log_id, message, status, 0, None).await
}

/// 任务失败：按预扣费钱包来源精准退还（poll_url 语义为上游错误体/错误文本，仅用于提取 error_message）
/// cascade_stage: 级联阶段（0=非级联, 2=阶段二）
pub(crate) async fn settle_failure(
    state: &AppState,
    log_id: i64,
    poll_url: &str,
    status_code: u16,
    cascade_stage: u8,
    meta: Option<SettleFailureMeta<'_>>,
) -> bool {
    // A forced close has no upstream terminal evidence. It is a direct-task
    // policy only, even if the caller's ownership check raced a log update.
    let forced_close = status_code == 499 && meta.is_none();
    let fallback_uid: String;
    let failure_meta = match meta {
        Some(m) => m,
        None => {
            type SettleFailureFallbackRow =
                (f64, f64, String, Option<i64>, Option<i64>, Option<i64>, i64);
            let log_data: Option<SettleFailureFallbackRow> =
                sqlx::query_as(&state.db.format_query(
                    "SELECT cost, pre_deduct_gift, user_id, token_id, channel_id, channel_config_id, COALESCE(team_id, 0) FROM logs WHERE id = ?",
                ))
                .bind(log_id)
                .fetch_optional(&state.db.pool)
                .await
                .unwrap_or(None);
            let (cost, gift, uid, tid, cid, cfg_id, team_id) =
                log_data.unwrap_or((0.0, 0.0, String::new(), None, None, None, 0));
            fallback_uid = uid;
            SettleFailureMeta {
                cost,
                pre_deduct_gift: gift,
                user_id: &fallback_uid,
                token_id: tid,
                channel_id: cid,
                channel_config_id: cfg_id,
                task_identity: None,
                team_id,
            }
        }
    };

    let detail = failure_refund_detail(failure_meta.cost, cascade_stage);

    let resolved_err: Option<String> = if poll_url.is_empty() {
        None
    } else {
        Some(crate::relay::proxy::extract_error_message(poll_url))
    };

    let policy = if forced_close {
        RefundPolicy::DirectOnly
    } else if poll_url == "stale_freeze_timeout" || poll_url.starts_with("auto_poll_fail:") {
        RefundPolicy::UnconfirmedPoll
    } else if cascade_stage == 2 {
        RefundPolicy::CascadeS2
    } else {
        RefundPolicy::Existing
    };
    let committed = execute_refund_tx_with_response(
        state,
        log_id,
        &failure_meta,
        detail,
        status_code,
        resolved_err.as_deref(),
        (None, policy, None, false),
    )
    .await;
    crate::relay_debug!(
        "[TaskPoller Failure] log_id={} 阶段={} 退款={:.6} err={} code={}",
        log_id,
        cascade_stage,
        failure_meta.cost,
        poll_url,
        status_code
    );
    committed
}

// ── 用户请求轮询共用的结算辅助函数 ──

/// 官方体预包裹用的终态计费特征 JSON：与 `settle_success` 同源（同一函数、同一输入），保证落库体与扣费时长一致。
/// 时长/参考时长仅取决于 `log.billing_features` 与上游终态 `resp_json`，不受包裹后的落库体影响。
pub(crate) fn official_wrap_features(
    log: &TaskRelayLogRow,
    resp_json: &serde_json::Value,
    body: &str,
) -> String {
    #[cfg(feature = "commercial_plugins")]
    let allow_default_duration = if log.merchant_id != 0 {
        serde_json::from_str::<serde_json::Value>(&log.billing_features).ok()
            .and_then(|stored| crate::relay::proxy::frozen_merchant_rule(&stored, &log.model_mid).ok())
            .is_some_and(|rule| rule.rule.billing_type != "duration")
    } else { true };
    #[cfg(not(feature = "commercial_plugins"))]
    let allow_default_duration = true;
    let (features, _) = build_poll_settlement_features(&log.billing_features, resp_json, body, &log.category, allow_default_duration);
    serde_json::to_string(&features).unwrap_or_default()
}

/// 构建异步任务终态结算所需的计费特征（同步返回是否由自适应 `-1` 触发了 5s 保底）
/// billing_features 快照为优先（POST 阶段保存），然后叠加终态响应中的实际数据
pub(crate) fn build_poll_settlement_features(
    billing_features_str: &str,
    resp_json: &serde_json::Value,
    store_body: &str,
    category: &str,
    allow_default_duration: bool,
) -> (crate::relay::usage_extractor::ExtractedFeatures, bool) {
    let mut features: crate::relay::usage_extractor::ExtractedFeatures =
        if billing_features_str.is_empty() {
            Default::default()
        } else {
            serde_json::from_str(billing_features_str).unwrap_or_default()
        };
    let had_res = features.resolution.is_some();
    let adaptive_fallback = features.merge_settlement_response(resp_json, store_body, category, allow_default_duration);
    // 升级前提交的旧快照（无全分辨率快照）：若提交时未带分辨率而终态响应补充了实际分辨率，清除旧缺省分辨率锁定的折扣，由 calculate_relay_cost 按实际分辨率重算。
    // 新快照不清除：calculate_relay_cost 从提交时刻的全分辨率快照中按单价命中档位取值，不随结算时刻与配置漂移。
    if !had_res
        && features.resolution.is_some()
        && features.locked_resolution_discounts.is_none()
    {
        features.locked_site_discount = None;
        features.locked_global_discount = None;
    }
    (features, adaptive_fallback)
}

#[cfg(feature = "commercial_plugins")]
fn resolution_family_rank(label: &str) -> Option<(u8, u32)> {
    let label = label.trim().to_ascii_lowercase();
    let (family, number) = if let Some(number) = label.strip_suffix('p') {
        (0u8, number)
    } else if let Some(number) = label.strip_suffix('k') {
        (1u8, number)
    } else {
        return None;
    };
    let number = number.parse::<u32>().ok().filter(|number| *number > 0)?;
    Some((family, number))
}

#[cfg(feature = "commercial_plugins")]
fn higher_same_family_resolution(current: Option<&str>, reported: &str) -> bool {
    let Some(current) = current else { return false };
    let Some((family, current_rank)) = resolution_family_rank(current) else { return false };
    let Some((reported_family, reported_rank)) = resolution_family_rank(reported) else { return false };
    family == reported_family && reported_rank > current_rank
}

#[cfg(feature = "commercial_plugins")]
pub(super) fn merchant_task_usage_sufficient(billing_type: &str, usage: &crate::relay::usage_extractor::UsageTokens) -> bool {
    matches!(billing_type, "requests" | "duration") || usage.prompt > 0 || usage.completion > 0
}

#[cfg(feature = "commercial_plugins")]
pub(super) fn merchant_fal_reference_consistent(frozen: &crate::relay::usage_extractor::ExtractedFeatures, actual: &crate::relay::usage_extractor::ExtractedFeatures) -> bool {
    !frozen.image_ref_count.is_some_and(|count| count < 0 || actual.image_ref_count.is_none_or(|value| value < count))
        && !frozen.video_ref_seconds.is_some_and(|seconds| !seconds.is_finite() || seconds < 0.0
            || actual.video_ref_seconds.is_none_or(|value| !value.is_finite() || value < seconds))
        && !frozen.audio_ref_seconds.is_some_and(|seconds| !seconds.is_finite() || seconds < 0.0
            || actual.audio_ref_seconds.is_none_or(|value| !value.is_finite() || value < seconds))
}

// ── 成功结算事务 ────────────────────────────────────────────────

/// 任务终态结算的产出结果（计算属性）
pub(crate) struct SettlementOutcome<'a> {
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
    pub cost: f64,
    pub original_cost: f64,
    pub pre_deduction: f64,
    pub pre_deduct_gift: f64,
    pub token_quota_mode: i64,
    pub channel_quota_mode: i64,
    pub config_quota_mode: i64,
    pub detail: &'a str,
    pub billing_features: Option<&'a str>,
    pub plugin_tag: Option<&'a str>,
    pub response_content: &'a str,
    #[cfg(feature = "commercial_plugins")]
    pub merchant_snapshot: Option<&'a crate::relay::usage_extractor::LockedMerchantPricing>,
    #[cfg(feature = "commercial_plugins")]
    pub merchant_price: Option<&'a crate::relay::usage_extractor::MerchantSettlementPrice>,
    #[cfg(feature = "commercial_plugins")]
    pub require_media_cost: bool,
    #[cfg(feature = "commercial_plugins")]
    pub s1_digest: Option<&'a str>,
    pub official_base_cost: f64,
}

/// 可灵官方 480p 样片终态提取视频 ID（`data[0].outputs[0].id`）写入 `plugin_tag.draft_id`，供二阶段 `/draft-to-video` 溯源
pub(crate) fn merge_kling_draft_id_tag(
    existing_tag: &str,
    log_task_id: &str,
    resp_json: &serde_json::Value,
    resolution: Option<&str>,
) -> Option<String> {
    let out0 = resp_json.pointer("/data/0/outputs/0")?;
    if !resolution.is_some_and(|r| r.eq_ignore_ascii_case("480p"))
        && out0.get("expires_at").is_none()
    {
        return None;
    }
    let oid = out0["id"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != log_task_id)?;
    let mut tag = serde_json::from_str::<serde_json::Value>(existing_tag)
        .ok()
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    tag["draft_id"] = serde_json::json!(oid);
    serde_json::to_string(&tag).ok()
}

/// 成功结算事务：更新日志计费、用户余额差额、令牌配额、渠道配额；
/// 与终态 `response_content` 同 CAS，防结算后被 pending 覆盖或进程中断留下过程态。
pub(crate) async fn execute_settlement_tx(
    state: &crate::AppState,
    log: &TaskRelayLogRow,
    outcome: SettlementOutcome<'_>,
) -> bool {
    state
        .download_signer
        .record_urls_from_text(&log.user_id, outcome.response_content);
    let (settled_cost, apply_balance) =
        crate::money::settlement_delta(outcome.cost, outcome.pre_deduction);
    let init_log_gift = crate::relay::proxy::team_wallet::settled_gift_amount(
        0.0,
        settled_cost,
        outcome.pre_deduct_gift,
        0.0,
        false,
    );
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let user_td =
        crate::api::date_helper::resolve_user_timedisplay_name(&state.db, &log.user_id).await;
    let payer_user_id = match crate::relay::proxy::team_wallet::resolve_payer_user_id(
        &state.db,
        &log.user_id,
        log.team_id,
    )
    .await
    {
        Ok(uid) => uid,
        Err(e) => {
            tracing::warn!("[Settlement] 解析付款人失败: {:?}", e);
            return false;
        }
    };
    let owner_td = if log.team_id > 0 {
        Some(
            crate::relay::relay_settings::get_cached_user_timedisplay(&state.db, &payer_user_id)
                .await,
        )
    } else {
        None
    };
    let _wallet_permit =
        crate::relay::proxy::team_wallet::acquire_user_wallet_permit(&payer_user_id, None)
            .await
            .ok()
            .flatten();

    // 仅当本次结算确实会触发渠道或预设配额退款（目标额 < 冻结额）时，才提前排空对应目标的内存待刷缓冲，避免非退款结算争抢全局刷盘锁
    let may_refund_channel = outcome.pre_deduction > 0.0
        && log.channel_id > 0
        && crate::models::channel_quota::select_quota_amount(
            outcome.channel_quota_mode,
            settled_cost,
            outcome.original_cost,
        ) < outcome.pre_deduction;
    let may_refund_config = outcome.pre_deduction > 0.0
        && log.channel_config_id.is_some_and(|id| id > 0)
        && crate::models::channel_quota::select_quota_amount(
            outcome.config_quota_mode,
            settled_cost,
            outcome.original_cost,
        ) < outcome.pre_deduction;
    let flushed_exhausted = if may_refund_channel || may_refund_config {
        crate::relay::channel_quota::flush_targets_if_pending(
            &state.db,
            may_refund_channel.then_some(log.channel_id),
            may_refund_config
                .then_some(log.channel_config_id.filter(|&id| id > 0))
                .flatten(),
        )
        .await
    } else {
        None
    };

    match state.db.pool.begin().await {
        Ok(mut tx) => {
            #[cfg(feature = "commercial_plugins")]
            if let Err(e) = sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await {
                tracing::warn!("[Settlement] 设置事务隔离级别失败: {:?}", e);
                return false;
            }
            #[cfg(feature = "commercial_plugins")]
            {
                if let Err(e) = crate::api::users::lock_user_lifecycle(&mut tx, &log.user_id, true).await {
                    tracing::warn!("[Settlement] 获取用户生命周期锁失败: {:?}", e);
                    return false;
                }
                let owner: Result<Option<String>, _> = sqlx::query_scalar("SELECT user_id FROM logs WHERE id = $1 FOR UPDATE")
                    .bind(log.id).fetch_optional(&mut *tx).await;
                if !matches!(owner, Ok(Some(ref user)) if user == &log.user_id) { return false; }
                let polling: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1)")
                    .bind(log.id).fetch_one(&mut *tx).await;
                if log.merchant_id > 0 && (matches!(polling, Ok(true)) || log.poll_evidence.is_some()) {
                    if let Err(error) = super::poll_evidence::consume_settlement_result(&mut tx, state, log, outcome.response_content).await {
                        tracing::warn!("[Settlement] log_id={} 商户轮询结果凭证无法消费: {:?}", log.id, error);
                        return false;
                    }
                } else if !matches!(polling, Ok(false)) {
                    tracing::warn!("[Settlement] log_id={} 商户轮询结果尚未核对，保留冻结", log.id);
                    return false;
                }
                if let Some(digest) = outcome.s1_digest {
                    if !crate::relay::task::merchant_skip_s2_observation_allows_settle_tx(&mut tx, log, digest).await {
                        tracing::warn!("[Settlement] log_id={} 级联 S1 转换前观察在行锁内冲突，保留冻结", log.id);
                        return false;
                    }
                }
                if log.merchant_id > 0 && log.poll_evidence.is_some()
                    && crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag) {
                    let identity = crate::relay::cascade::billing::CascadeCostIdentity {
                        log_id: log.id, merchant_id: log.merchant_id, user_id: &log.user_id, gateway_task_id: &log.task_id,
                    };
                    if let Err(error) = crate::relay::cascade::billing::validate_media_completion(
                        &mut tx, &identity, &log.plugin_tag, &log.post_response, &log.response_content,
                    ).await {
                        tracing::warn!("[Settlement] log_id={} 商户级联交付凭证未闭环: {:?}", log.id, error);
                        return false;
                    }
                }
            }
            // 轮询快照可能在退款或归属变化后过期；商户结算必须核对行锁内的冻结凭证。
            let merchant_locked = match lock_merchant_refund(&mut tx, log.id).await {
                Ok(row) => row,
                Err(e) => {
                    tracing::warn!("[Settlement] 锁定商户日志失败: {:?}", e);
                    let _ = tx.rollback().await;
                    return false;
                }
            };
            #[cfg(feature = "plugin_comfyui")]
            if merchant_locked.is_some() {
                let review: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id WHERE (q.log_id = $1 OR j.log_id = $1) AND q.mc_delivery_review <> 0)")
                    .bind(log.id).fetch_one(&mut *tx).await;
                if !matches!(review, Ok(false)) { return false; }
            }
            #[cfg(feature = "commercial_plugins")]
            let mut review_identity: Option<(String, String, String, String, i64)> = None;
            if let Some((user, cost, gift, token, channel, config, merchant_id)) = merchant_locked.as_ref() {
                #[cfg(feature = "commercial_plugins")]
                let valid = *merchant_id > 0 && *merchant_id == log.merchant_id && crate::relay::proxy::validate_merchant_prepayment(*cost, *gift).is_ok()
                    && user == &log.user_id && *cost == outcome.pre_deduction && *gift == outcome.pre_deduct_gift
                    && *token == log.token_id && channel.unwrap_or(0) == log.channel_id && *config == log.channel_config_id;
                #[cfg(not(feature = "commercial_plugins"))]
                let valid = { let _ = (user, cost, gift, token, channel, config, merchant_id); false };
                if !valid {
                    tracing::warn!("[Settlement] log_id={} 商户冻结凭证或归属不一致", log.id);
                    let _ = tx.rollback().await;
                    return false;
                }
                #[cfg(feature = "commercial_plugins")]
                {
                    let identity: Result<(String, String, String, String, String, i64, i64), _> = sqlx::query_as("SELECT COALESCE(task_id, ''), COALESCE(model, ''), COALESCE(model_mid, ''), COALESCE(billing_features, ''), COALESCE(error_message, ''), mc_image_ref_conflict, status_code FROM logs WHERE id = $1")
                        .bind(log.id).fetch_one(&mut *tx).await;
                    let Ok((task, model, mid, features, error, image_ref_conflict, status)) = identity else { return false; };
                    if task != log.task_id || model != log.model || mid != log.model_mid || features != log.billing_features {
                        tracing::warn!("[Settlement] log_id={} 商户任务身份或计费特征已变化", log.id);
                        let _ = tx.rollback().await;
                        return false;
                    }
                    if image_ref_conflict != 0 || error == crate::relay::proxy::MERCHANT_IMAGE_REF_REVIEW_REASON {
                        let frozen = serde_json::from_str::<crate::relay::usage_extractor::ExtractedFeatures>(&features).ok();
                        let actual = serde_json::from_str::<serde_json::Value>(outcome.response_content).ok()
                            .and_then(|value| crate::relay::usage_extractor::merchant_image_io_response_features(&value).image_ref_count);
                        if frozen.and_then(|value| value.image_ref_count).is_none_or(|expected| expected < 0 || actual.is_none_or(|count| count < expected)) {
                            tracing::warn!("[Settlement] log_id={} 商户参考图片核对缺少明确一致的用量", log.id);
                            return false;
                        }
                    }
                    review_identity = Some((task, model, mid, features, status));
                }
                if !outcome.cost.is_finite() || outcome.cost < 0.0 || outcome.cost != settled_cost {
                    tracing::warn!("[Settlement] log_id={} 商户结算金额无效", log.id);
                    let _ = tx.rollback().await;
                    return false;
                }
                #[cfg(feature = "commercial_plugins")]
                if outcome.require_media_cost {
                    let Some(price) = outcome.merchant_price else { return false; };
                    if let Err(e) = crate::api::plugins::merchant_center::media_costs::consume_for_settlement(&mut tx, log.id, *merchant_id, &log.plugin_tag, &log.post_response, price.base_cost).await {
                        tracing::warn!("[Settlement] log_id={} 级联媒体成本待核对: {:?}", log.id, e);
                        let _ = tx.rollback().await;
                        return false;
                    }
                }
            }
            #[cfg(feature = "commercial_plugins")]
            if log.merchant_id == 0 {
                let evidence: Result<Option<(Option<String>, bool)>, sqlx::Error> = sqlx::query_as(
                    "SELECT l.billing_features, (l.mc_quota_reservation_version <> 0 OR l.mc_image_ref_conflict <> 0) FROM logs l WHERE l.id = $1 AND l.merchant_id = 0 FOR UPDATE OF l",
                ).bind(log.id).fetch_optional(&mut *tx).await;
                let valid = match evidence {
                    Ok(Some((features, has_version))) => {
                        let associated: Result<bool, sqlx::Error> = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM mc_profit_events WHERE source_log_id = $1) OR EXISTS(SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1) OR EXISTS(SELECT 1 FROM mc_ark_settlements WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1))")
                            .bind(log.id).fetch_one(&mut *tx).await;
                        match associated {
                            Ok(has_evidence) => !has_version && !has_evidence
                                && !crate::relay::usage_extractor::has_merchant_snapshot_evidence(features.as_deref()),
                            Err(e) => { tracing::warn!("[Settlement] 日志ID={} 核对关联证据失败: {:?}", log.id, e); false }
                        }
                    }
                    Ok(None) => false,
                    Err(e) => { tracing::warn!("[Settlement] 日志ID={} 核对归属证据失败: {:?}", log.id, e); false }
                };
                if !valid {
                    let _ = tx.rollback().await;
                    return false;
                }
            }
            // 原子 CAS：未完成的冻结记录或商户系统失败退款记录允许结算；
            // 排除用户取消(499)，商户退款后重新成功时恢复 status_code 为 200。
            // COALESCE(?, billing_features)：None 则保留原特征快照
            let result: Result<Option<(f64, f64, i64, i64)>, sqlx::Error> =
                sqlx::query_as(&state.db.format_query(&format!(
                    "UPDATE logs SET status_code = 200, prompt_tokens = ?, completion_tokens = ?, cached_tokens = 0, \
                     cost = ?, pre_deduct_gift = ?, billing_detail = ?, billing_features = CASE WHEN merchant_id = 0 THEN COALESCE(?, billing_features) ELSE (COALESCE(?, '{{}}')::jsonb || jsonb_build_object('locked_merchant', billing_features::jsonb->'locked_merchant', 'locked_merchant_rule', billing_features::jsonb->'locked_merchant_rule', 'locked_cascade_pricing', billing_features::jsonb->'locked_cascade_pricing'))::text END, \
                     plugin_tag = COALESCE(?, plugin_tag), error_message = NULL, response_content = ?, {clear_req}, is_completed = 1, latency_ms = {latency} \
                     WHERE id = ? AND merchant_id = ? AND status_code != 499 AND ((is_completed = 0 AND billing_detail LIKE '%冻结%') OR (merchant_id > 0 AND is_completed = 1 AND status_code BETWEEN 400 AND 599 AND cost = 0 AND pre_deduct_gift = 0 AND billing_detail IN ('失败已退费', '失败（未预扣）', '生成失败', '异步生成失败，预扣费已退回', '异步生成失败（未预扣）'))) \
                     RETURNING COALESCE(pre_deduct_voucher, 0.0), COALESCE(coupon_deduct, 0.0), merchant_id, COALESCE(voucher_count_deduct, 0)",
                    clear_req = CLEAR_TEMP_REQ_SQL,
                    latency = LATENCY_MS_SQL
                )))
                .bind(outcome.prompt_tokens)
                .bind(outcome.completion_tokens)
                .bind(settled_cost)
                .bind(init_log_gift)
                .bind(outcome.detail)
                .bind(outcome.billing_features)
                .bind(outcome.billing_features)
                .bind(outcome.plugin_tag)
                .bind(crate::relay::proxy::sanitize_base64(outcome.response_content))
                .bind(log.id)
                .bind(log.merchant_id)
                .fetch_optional(&mut *tx)
                .await;

            let (pre_voucher, pre_coupon, merchant_id, pre_count) = match result {
                Ok(Some(cards)) => cards,
                Ok(None) => {
                    // 状态不匹配时回滚事务，避免重复结算。
                    let _ = tx.rollback().await;
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                    tracing::warn!("[Settlement] log_id={} 未结算：状态不匹配", log.id);
                    return false;
                }
                Err(e) => {
                    tracing::warn!("[Settlement] 更新日志错误，事务回滚: {:?}", e);
                    let _ = tx.rollback().await;
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                    return false;
                }
            };

            // 更新用户账户余额、令牌配额和渠道配额，任一步骤失败都会导致整个事务回滚，确保计费落地一致性
            let (token_delta, channel_delta, config_delta) = compute_async_quota_deltas(
                pre_count > 0, settled_cost, outcome.original_cost, outcome.pre_deduction,
                outcome.token_quota_mode, outcome.channel_quota_mode, outcome.config_quota_mode,
            );
            #[cfg(feature = "commercial_plugins")]
            let quota_changed = token_delta != 0.0 || channel_delta != 0.0 || config_delta != 0.0;
            let mut direct_durable_settled = false;
            let mut post_commit_config_refunded: Option<i64> = None;
            let mut post_commit_config_consumed: Option<(i64, f64)> = None;
            let res: Result<(), sqlx::Error> = async {
                #[cfg(feature = "commercial_plugins")]
                if merchant_id == 0 {
                    let owner: Option<i64> = sqlx::query_scalar("SELECT u.merchant_id FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1 FOR UPDATE OF u")
                        .bind(log.id).fetch_optional(&mut *tx).await?;
                    if owner.is_some_and(|id| id != 0) {
                        return Err(sqlx::Error::Protocol("merchant: zero-ownership log belongs to merchant user".into()));
                    }
                }
                #[cfg(feature = "commercial_plugins")]
                let mut merchant_gift_paid: Option<f64> = None;
                #[cfg(feature = "commercial_plugins")]
                if merchant_id != 0 {
                    if log.team_id != 0 || pre_count != 0 { return Err(sqlx::Error::Protocol("merchant: incompatible team or count voucher".into())); }
                    let owner: i64 = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
                        .bind(&log.user_id).fetch_one(&mut *tx).await?;
                    if owner != merchant_id {
                        return Err(sqlx::Error::Protocol("merchant: user ownership mismatch".into()));
                    }
                    let price = outcome.merchant_price.ok_or_else(|| sqlx::Error::Protocol("merchant: settlement price missing".into()))?;
                    let expected = outcome.merchant_snapshot.ok_or_else(|| sqlx::Error::Protocol("merchant: settlement snapshot missing".into()))?;
                    let stored: String = sqlx::query_scalar("SELECT billing_features FROM logs WHERE id = $1")
                        .bind(log.id).fetch_one(&mut *tx).await?;
                    let stored: serde_json::Value = serde_json::from_str(&stored).map_err(|e| sqlx::Error::Protocol(format!("merchant snapshot: {e}")))?;
                    let snapshot = crate::relay::proxy::frozen_merchant_snapshot(&stored, merchant_id)?
                        .ok_or_else(|| sqlx::Error::Protocol("merchant: settlement snapshot missing".into()))?;
                    crate::api::plugins::merchant_center::pricing::validate_settlement_price(&snapshot, expected, price, settled_cost, Some((pre_voucher, pre_coupon)), &stored)
                        .map_err(|e| sqlx::Error::Protocol(format!("merchant price: {e}")))?;
                    merchant_gift_paid = Some(crate::api::plugins::merchant_center::profits::accrue_log_profit(
                        &mut tx, log.id, price.charge, price.base_cost, outcome.pre_deduction, outcome.pre_deduct_gift,
                    ).await.map_err(|e| sqlx::Error::Protocol(format!("merchant profit: {e}")))?);
                }
                #[cfg(not(feature = "commercial_plugins"))]
                if merchant_id != 0 {
                    return Err(sqlx::Error::Protocol("merchant pricing unavailable".into()));
                }
                let caller_paid_for_supply = if pre_count > 0 {
                    if merchant_id != 0 { return Err(sqlx::Error::Protocol("count voucher: invalid wallet ownership".into())); }
                    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
                    let mut v_name = crate::relay::voucher::count_hold_voucher_name(
                        &state.db,
                        &mut tx,
                        log.id,
                    )
                    .await?;
                    #[cfg(feature = "commercial_plugins")]
                    if v_name.is_none() {
                        v_name = crate::api::plugins::marketing_membership::billing::count_hold_coupon_name(
                            state,
                            &mut tx,
                            log.id,
                        )
                        .await?;
                    }
                    let count_detail = crate::relay::proxy::format_count_voucher_detail(
                        v_name.as_deref(),
                        Some(outcome.detail),
                        false,
                    );
                    sqlx::query(&state.db.format_query(
                        "UPDATE logs SET cost = 0.0, pre_deduct_gift = 0.0, pre_deduct_voucher = 0.0, coupon_deduct = 0.0, \
                         voucher_count_deduct = 1, billing_detail = ? WHERE id = ?",
                    ))
                    .bind(&count_detail)
                    .bind(log.id)
                    .execute(&mut *tx)
                    .await?;
                    direct_durable_settled = crate::relay::proxy::settle_direct_durable_delta(
                        &state.db, &mut tx, log.id, log.token_id, log.channel_id, log.channel_config_id.unwrap_or(0),
                        [token_delta, channel_delta, config_delta], &user_td, &site_tz,
                    ).await?;
                    if !direct_durable_settled {
                        crate::relay::channel_quota::consume_channel_in_tx(&state.db, &mut tx, log.channel_id, channel_delta, &site_tz).await?;
                        if let Some(id) = log.channel_config_id.filter(|id| *id > 0) {
                            crate::relay::channel_quota::consume_config_in_tx(&state.db, &mut tx, id, config_delta, &site_tz).await?;
                        }
                    }
                    0.0
                } else {
                    // 直接复用内存中 log.model，消除事务持锁期间额外的 SELECT logs 查询与数据库往返
                    let bill_model = &log.model;
                    let (may_have_voucher, may_have_coupon) = if merchant_id == 0 {
                        crate::relay::relay_settings::get_cached_user_card_flags(&payer_user_id).unwrap_or((true, true))
                    } else { (false, false) };
                    let (voucher_final, voucher_held) = if pre_voucher > 0.0 || may_have_voucher {
                        crate::relay::voucher::retarget_for_log(
                            &state.db,
                            &mut tx,
                            &payer_user_id,
                            log.id,
                            bill_model,
                            settled_cost,
                        )
                        .await?
                    } else {
                        (0.0, 0.0)
                    };
                    let (settled_rest, pre_rest, _) = crate::money::wallet_leg(
                        settled_cost,
                        outcome.pre_deduction,
                        voucher_final,
                        voucher_held,
                    );
                    #[cfg(feature = "commercial_plugins")]
                    let (coupon_final, coupon_held) = if pre_coupon > 0.0 || may_have_coupon {
                        crate::api::plugins::marketing_membership::billing::retarget_for_log(
                            state,
                            &mut tx,
                            &payer_user_id,
                            log.id,
                            bill_model,
                            settled_rest,
                        )
                        .await?
                    } else {
                        (0.0, 0.0)
                    };
                    #[cfg(not(feature = "commercial_plugins"))]
                    let (coupon_final, coupon_held) = {
                        let _ = (pre_coupon, may_have_coupon);
                        (0.0, 0.0)
                    };
                    let (wallet_settled, pre_wallet_rest, wallet_apply) = crate::money::wallet_leg(
                        settled_rest,
                        pre_rest,
                        coupon_final,
                        coupon_held,
                    );
                    let prepared_commission = if log.team_id > 0
                        || log.hosting_mode == crate::models::channel::HOSTING_MODE_SELF
                    {
                        None
                    } else {
                        crate::services::affiliate::prepare_consumption_commission(
                            &state.db,
                            &mut tx,
                            &payer_user_id,
                            wallet_settled,
                            pre_wallet_rest,
                            outcome.pre_deduct_gift,
                            false,
                        )
                        .await
                        .map_err(|e| sqlx::Error::Protocol(format!("commission: {e}")))?
                    };
                    #[cfg(feature = "commercial_plugins")]
                    if let Some(gift_paid) = merchant_gift_paid {
                        crate::relay::proxy::settle_merchant_wallet(&mut tx, &log.user_id, pre_wallet_rest, outcome.pre_deduct_gift, wallet_settled, gift_paid, prepared_commission.as_ref()).await?;
                    } else {
                        crate::relay::proxy::team_wallet::apply_wallet_settlement(&mut tx, &payer_user_id, wallet_apply, wallet_settled, outcome.pre_deduct_gift, false, (log.id, init_log_gift), prepared_commission.as_ref()).await?;
                    }
                    #[cfg(not(feature = "commercial_plugins"))]
                    crate::relay::proxy::team_wallet::apply_wallet_settlement(&mut tx, &payer_user_id, wallet_apply, wallet_settled, outcome.pre_deduct_gift, false, (log.id, init_log_gift), prepared_commission.as_ref()).await?;

                    #[cfg(feature = "commercial_plugins")]
                    if let Some(gift_paid) = merchant_gift_paid {
                        sqlx::query("UPDATE logs SET pre_deduct_gift = $1 WHERE id = $2 AND merchant_id = $3")
                            .bind(gift_paid).bind(log.id).bind(merchant_id).execute(&mut *tx).await?;
                    }
                    #[cfg(feature = "commercial_plugins")]
                    let (site_tz, user_td) = if merchant_id > 0 && quota_changed
                        && (log.token_id.unwrap_or(0) > 0 || log.channel_id > 0 || log.channel_config_id.unwrap_or(0) > 0) {
                        merchant_current_quota_timezones(&mut tx, &log.user_id).await?
                    } else { (site_tz.to_string(), user_td.clone()) };
                    #[cfg(feature = "commercial_plugins")]
                    let zero_revisions = if merchant_id > 0 && (quota_changed || apply_balance > 0.0) && outcome.pre_deduction == 0.0 {
                        Some(crate::relay::proxy::verify_merchant_quota_timezones(&mut tx, &log.user_id, &user_td, &site_tz,
                            log.token_id.unwrap_or(0) > 0, log.channel_id > 0 || log.channel_config_id.unwrap_or(0) > 0).await?)
                    } else { None };
                    #[cfg(feature = "commercial_plugins")]
                    let quota_periods = if merchant_id > 0 && quota_changed && outcome.pre_deduction > 0.0
                        && (log.token_id.unwrap_or(0) > 0 || log.channel_id > 0 || log.channel_config_id.unwrap_or(0) > 0) {
                        Some(load_merchant_quota_periods(&mut tx, log.id, &log.user_id, log.token_id, Some(log.channel_id), log.channel_config_id, &user_td, &site_tz).await?)
                    } else { None };
                    let direct_durable = merchant_id == 0 && crate::relay::proxy::settle_direct_durable_delta(
                        &state.db, &mut tx, log.id, log.token_id, log.channel_id,
                        log.channel_config_id.unwrap_or(0), [token_delta, channel_delta, config_delta], &user_td, &site_tz,
                    ).await?;
                    direct_durable_settled = direct_durable;
                    if direct_durable {
                        if let Some(cfg_id) = log.channel_config_id.filter(|&id| id > 0) {
                            if config_delta > 0.0 {
                                post_commit_config_consumed = Some((cfg_id, config_delta));
                            } else if config_delta < 0.0 {
                                post_commit_config_refunded = Some(cfg_id);
                            }
                        }
                    }
                    if let Some(ref owner_td) = owner_td {
                        if apply_balance != 0.0 {
                            crate::relay::proxy::team_wallet::apply_member_delta_with_memory(
                                &mut tx,
                                log.team_id,
                                &log.user_id,
                                apply_balance,
                                owner_td,
                            )
                            .await?;
                        }
                    }
                    if !direct_durable {
                        if let Some(tid) = log.token_id.filter(|_| token_delta != 0.0) {
                            #[cfg(feature = "commercial_plugins")]
                            if merchant_id != 0 {
                                if token_delta > 0.0 {
                                    crate::relay::token_quota::consume_merchant_db_only(&mut tx, tid, token_delta, &user_td).await?;
                                } else {
                                    let original = if tid > 0 { quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?.token()? } else { ("", "", "") };
                                    let epochs = if tid > 0 { quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?.token_epochs()? } else { (0, 0, 0, 0) };
                                    crate::relay::token_quota::refund_merchant_db_only(&mut tx, tid, -token_delta, &user_td, original, epochs).await?;
                                }
                            } else {
                                crate::relay::token_quota::apply_delta_db_only(&state.db, &mut tx, tid, token_delta, &user_td).await?;
                            }
                            #[cfg(not(feature = "commercial_plugins"))]
                            crate::relay::token_quota::apply_delta_db_only(&state.db, &mut tx, tid, token_delta, &user_td).await?;
                        }
                        if log.channel_id > 0 && channel_delta != 0.0 {
                            if channel_delta > 0.0 {
                                #[cfg(feature = "commercial_plugins")]
                                if merchant_id != 0 {
                                    crate::relay::channel_quota::consume_channel_in_tx(&state.db, &mut tx, log.channel_id, channel_delta, site_tz.as_ref()).await?;
                                } else {
                                    crate::relay::channel_quota::consume_channel_in_tx(&state.db, &mut tx, log.channel_id, channel_delta, &site_tz).await?;
                                }
                                #[cfg(not(feature = "commercial_plugins"))]
                                crate::relay::channel_quota::consume_channel_in_tx(&state.db, &mut tx, log.channel_id, channel_delta, &site_tz).await?;
                            } else {
                                #[cfg(feature = "commercial_plugins")]
                                if merchant_id != 0 {
                                    let periods = quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?;
                                    crate::relay::channel_quota::refund_merchant_channel(&mut tx, log.channel_id, -channel_delta, &site_tz, periods.channel()?, periods.channel_epochs()?).await?;
                                } else {
                                    crate::relay::channel_quota::refund_channel(&state.db, &mut tx, log.channel_id, -channel_delta, &site_tz).await?;
                                }
                                #[cfg(not(feature = "commercial_plugins"))]
                                crate::relay::channel_quota::refund_channel(
                                    &state.db, &mut tx, log.channel_id, -channel_delta, &site_tz,
                                )
                                .await?;
                            }
                        }
                        // 复用内存传入的上游预设 ID，无需在事务内再次 SELECT logs
                        if let Some(cfg_id) = log.channel_config_id {
                            if cfg_id > 0 && config_delta != 0.0 {
                                if config_delta > 0.0 {
                                    #[cfg(feature = "commercial_plugins")]
                                    if merchant_id != 0 {
                                        crate::relay::channel_quota::consume_config_in_tx(&state.db, &mut tx, cfg_id, config_delta, site_tz.as_ref()).await?;
                                        if let Some(periods) = quota_periods.as_ref() {
                                            let reset: Option<(i64, i64, i64, i64)> = sqlx::query_as("SELECT daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes, mc_quota_reset_revision FROM channel_configs WHERE id = $1 FOR UPDATE")
                                                .bind(cfg_id).fetch_optional(&mut *tx).await?;
                                            if reset != Some(periods.config_reset()?) { return Err(sqlx::Error::Protocol("merchant: quota reset configuration changed".into())); }
                                        }
                                    } else {
                                        crate::relay::channel_quota::consume_config_in_tx(&state.db, &mut tx, cfg_id, config_delta, &site_tz).await?;
                                    }
                                    #[cfg(not(feature = "commercial_plugins"))]
                                    crate::relay::channel_quota::consume_config_in_tx(&state.db, &mut tx, cfg_id, config_delta, &site_tz).await?;
                                    post_commit_config_consumed = Some((cfg_id, config_delta));
                                } else {
                                    #[cfg(feature = "commercial_plugins")]
                                    if merchant_id != 0 {
                                        let periods = quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?;
                                        crate::relay::channel_quota::refund_merchant_config(&state.db, &mut tx, cfg_id, -config_delta, &site_tz, periods.config()?, periods.config_reset()?, periods.config_epochs()?).await?;
                                    } else {
                                        crate::relay::channel_quota::refund_config(&state.db, &mut tx, cfg_id, -config_delta, &site_tz).await?;
                                    }
                                    #[cfg(not(feature = "commercial_plugins"))]
                                    crate::relay::channel_quota::refund_config(
                                        &state.db, &mut tx, cfg_id, -config_delta, &site_tz,
                                    )
                                    .await?;
                                    post_commit_config_refunded = Some(cfg_id);
                                }
                            }
                        }
                    }
                    #[cfg(feature = "commercial_plugins")]
                    if merchant_id > 0 {
                        if let Some((token_revision, site_revision)) = zero_revisions {
                            sqlx::query("INSERT INTO mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch) \
                                SELECT $1, $2, $3, $4, t.last_reset_day, t.last_reset_week, t.last_reset_month, c.last_reset_day, c.last_reset_week, c.last_reset_month, p.last_reset_day, p.last_reset_week, p.last_reset_month, $5, $6, p.daily_reset_hour, p.daily_reset_minute, p.daily_reset_cooldown_minutes, $7, $8, p.mc_quota_reset_revision, 'async', t.mc_total_epoch, t.mc_daily_epoch, t.mc_weekly_epoch, t.mc_monthly_epoch, c.mc_total_epoch, c.mc_daily_epoch, c.mc_weekly_epoch, c.mc_monthly_epoch, p.mc_total_epoch, p.mc_daily_epoch, p.mc_weekly_epoch, p.mc_monthly_epoch \
                                FROM (SELECT 1) seed LEFT JOIN api_tokens t ON t.id = $2 AND $2 > 0 LEFT JOIN channels c ON c.id = $3 AND $3 > 0 LEFT JOIN channel_configs p ON p.id = $4 AND $4 > 0 \
                                WHERE ($2 = 0 OR (t.id IS NOT NULL AND t.last_reset_day IS NOT NULL AND t.last_reset_week IS NOT NULL AND t.last_reset_month IS NOT NULL)) \
                                AND ($3 = 0 OR (c.id IS NOT NULL AND c.last_reset_day IS NOT NULL AND c.last_reset_week IS NOT NULL AND c.last_reset_month IS NOT NULL)) \
                                AND ($4 = 0 OR (p.id IS NOT NULL AND p.last_reset_day IS NOT NULL AND p.last_reset_week IS NOT NULL AND p.last_reset_month IS NOT NULL)) ON CONFLICT (log_id) DO NOTHING")
                                .bind(log.id).bind(log.token_id.unwrap_or(0).max(0)).bind(log.channel_id.max(0)).bind(log.channel_config_id.unwrap_or(0).max(0))
                                .bind(&user_td).bind(&site_tz).bind(token_revision).bind(site_revision).execute(&mut *tx).await?;
                            let periods = load_merchant_quota_periods(&mut tx, log.id, &log.user_id, log.token_id, Some(log.channel_id), log.channel_config_id, &user_td, &site_tz).await?;
                            let origin: Option<String> = sqlx::query_scalar("SELECT settlement_origin FROM mc_task_quota_period_snapshots WHERE log_id = $1").bind(log.id).fetch_optional(&mut *tx).await?;
                            if origin.as_deref() != Some("async") { return Err(sqlx::Error::Protocol("merchant: quota settlement origin mismatch".into())); }
                            if let Some(id) = log.channel_config_id.filter(|id| *id > 0) {
                                let reset: Option<(i64, i64, i64, i64)> = sqlx::query_as("SELECT daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes, mc_quota_reset_revision FROM channel_configs WHERE id = $1 FOR UPDATE")
                                    .bind(id).fetch_optional(&mut *tx).await?;
                                if reset != Some(periods.config_reset()?) { return Err(sqlx::Error::Protocol("merchant: quota reset configuration changed".into())); }
                            }
                        }
                    }
                    if merchant_id > 0 && (token_delta != apply_balance || channel_delta != apply_balance || config_delta != apply_balance) {
                        let targets = [token_delta, channel_delta, config_delta].map(|delta| crate::money::round_money(outcome.pre_deduction + delta));
                        crate::relay::proxy::save_quota_split(&mut tx, log.id, targets, Some(outcome.pre_deduction)).await?;
                    }
                    if merchant_id > 0 || direct_durable {
                        // Evidence is replaced under the log lock when a refunded task succeeds again.
                        sqlx::query("DELETE FROM mc_async_final_quota_evidence WHERE log_id = $1").bind(log.id).execute(&mut *tx).await?;
                        let evidence = sqlx::query(
                            "INSERT INTO mc_async_final_quota_evidence (log_id, original_amount, supplemental_amount, token_id, channel_id, config_id, \
                             token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, \
                             token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, \
                             token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch) \
                             SELECT s.log_id, ($2::float8::text::numeric - $3::float8::text::numeric)::float8, $3, s.token_id, s.channel_id, s.config_id, \
                             t.last_reset_day, t.last_reset_week, t.last_reset_month, c.last_reset_day, c.last_reset_week, c.last_reset_month, \
                             p.last_reset_day, p.last_reset_week, p.last_reset_month, CASE WHEN $7 THEN $8::text ELSE s.token_timezone END, CASE WHEN $7 THEN $9::text ELSE s.site_timezone END, CASE WHEN $7 THEN p.daily_reset_hour ELSE s.config_reset_hour END, CASE WHEN $7 THEN p.daily_reset_minute ELSE s.config_reset_minute END, CASE WHEN $7 THEN p.daily_reset_cooldown_minutes ELSE s.config_reset_cooldown END, \
                             CASE WHEN $7 THEN (SELECT mc_quota_timezone_revision FROM users WHERE id = $10) ELSE s.token_timezone_revision END, CASE WHEN $7 THEN (SELECT mc_quota_site_revision FROM settings WHERE key = 'site_settings') ELSE s.site_timezone_revision END, CASE WHEN $7 THEN p.mc_quota_reset_revision ELSE s.config_reset_revision END, \
                             t.mc_total_epoch, t.mc_daily_epoch, t.mc_weekly_epoch, t.mc_monthly_epoch, c.mc_total_epoch, c.mc_daily_epoch, c.mc_weekly_epoch, c.mc_monthly_epoch, p.mc_total_epoch, p.mc_daily_epoch, p.mc_weekly_epoch, p.mc_monthly_epoch \
                             FROM mc_task_quota_period_snapshots s LEFT JOIN api_tokens t ON t.id = s.token_id AND s.token_id > 0 \
                             LEFT JOIN channels c ON c.id = s.channel_id AND s.channel_id > 0 LEFT JOIN channel_configs p ON p.id = s.config_id AND s.config_id > 0 \
                             WHERE s.log_id = $1 AND s.settlement_origin = 'async' AND s.token_id = $4 AND s.channel_id = $5 AND s.config_id = $6 \
                             AND (NOT $11 OR ((s.token_id = 0 OR (t.id IS NOT NULL AND t.last_reset_day IS NOT NULL AND t.last_reset_week IS NOT NULL AND t.last_reset_month IS NOT NULL)) \
                             AND (s.channel_id = 0 OR (c.id IS NOT NULL AND c.last_reset_day IS NOT NULL AND c.last_reset_week IS NOT NULL AND c.last_reset_month IS NOT NULL)) \
                             AND (s.config_id = 0 OR (p.id IS NOT NULL AND p.last_reset_day IS NOT NULL AND p.last_reset_week IS NOT NULL AND p.last_reset_month IS NOT NULL))))",
                        ).bind(log.id).bind(settled_cost).bind(apply_balance.max(0.0)).bind(log.token_id.unwrap_or(0).max(0))
                            .bind(log.channel_id.max(0)).bind(log.channel_config_id.unwrap_or(0).max(0))
                            .bind(direct_durable).bind(&user_td).bind(&*site_tz).bind(&log.user_id).bind(token_delta > 0.0 || channel_delta > 0.0 || config_delta > 0.0).execute(&mut *tx).await?;
                        if settled_cost > 0.0 && evidence.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant: final quota evidence missing".into())); }
                    }
                    if let Some(award) = prepared_commission.as_ref().and_then(|p| p.award.as_ref()) {
                        crate::services::affiliate::credit_consumption_commission(
                            &state.db,
                            &mut tx,
                            &log.user_id,
                            &format!("log:{}", log.id),
                            award,
                        )
                        .await
                        .map_err(|e| sqlx::Error::Protocol(format!("commission: {e}")))?;
                    }
                    settled_cost
                };

                // 异步任务成功终态（无论调用方使用钱包还是按次卡券）：若命中接口托管供站节点，按建单锁定折扣结算 1:1 托管积分
                #[cfg(feature = "commercial_plugins")]
                if log.hosting_mode == crate::models::channel::HOSTING_MODE_SUPPLY {
                    if let (Some(acc_id), Some(locked_disc)) =
                        (log.hosting_account_id, log.hosting_locked_discount)
                    {
                        if !log.hosting_provider_uid.is_empty() {
                            crate::api::plugins::api_hosting::settlement::settle_site_supply_in_tx(
                                state,
                                &mut tx,
                                crate::api::plugins::api_hosting::settlement::SupplySettleInput {
                                    log_id: log.id,
                                    account_id: acc_id,
                                    provider_user_id: &log.hosting_provider_uid,
                                    model_id: &log.model,
                                    category: &log.category,
                                    official_base_cost: outcome.official_base_cost,
                                    locked_discount: locked_disc,
                                    caller_paid_cost: caller_paid_for_supply,
                                    completion_tokens: outcome.completion_tokens,
                                    response_bytes: outcome.response_content.len(),
                                    site_tz: &site_tz,
                                },
                            )
                            .await?;
                        }
                    }
                }
                #[cfg(feature = "commercial_plugins")]
                if merchant_locked.is_some() {
                    clear_accepted_poll_routes(&mut tx, log.id).await?;
                }
                #[cfg(not(feature = "commercial_plugins"))]
                let _ = caller_paid_for_supply;
                Ok(())
            }
            .await;

            if let Err(e) = res {
                tracing::warn!("[Settlement] 更新余额或配额失败，事务回滚: {:?}", e);
                #[cfg(feature = "commercial_plugins")]
                let epoch_missing = matches!(&e, sqlx::Error::Protocol(message) if message == QUOTA_EPOCH_REVIEW_ERROR);
                let rolled_back = tx.rollback().await;
                #[cfg(feature = "commercial_plugins")]
                if rolled_back.is_ok() && epoch_missing {
                    if let (Some(expected), Some(identity)) = (merchant_locked.as_ref(), review_identity.as_ref()) {
                        if let Err(error) = record_quota_epoch_review(state, log.id, expected, identity, "settlement").await { tracing::warn!("[Settlement] log_id={} 代际缺证核对记录失败: {:?}", log.id, error); }
                    }
                }
                #[cfg(not(feature = "commercial_plugins"))]
                let _ = rolled_back;
                crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted).await;
                false
            } else {
                if let Err(e) = tx.commit().await {
                    tracing::warn!("[Settlement] 提交事务失败: {:?}", e);
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                    false
                } else {
                    if direct_durable_settled || token_delta != 0.0 {
                        if let Some(tid) = log.token_id { state.quota_memory.invalidate_token(tid); }
                    }
                    let sync_exhausted_cfg = post_commit_config_consumed
                        .filter(|&(cid, amt)| {
                            crate::relay::channel_quota::should_sync_config_after_consume(cid, amt)
                        })
                        .map(|(cid, _)| cid);
                    crate::relay::router::invalidate_channel_cache();
                    crate::relay::router::invalidate_channel_configs_cache();
                    if let Some(cfg_id) = post_commit_config_refunded {
                        crate::relay::channel_quota::sync_config_quota_bindings(state, cfg_id)
                            .await;
                    } else if let Some(cfg_id) = sync_exhausted_cfg {
                        crate::relay::channel_quota::sync_config_quota_bindings(state, cfg_id)
                            .await;
                    } else {
                        crate::relay::channel_quota::sync_flushed_exhausted(
                            state,
                            flushed_exhausted,
                        )
                        .await;
                    }
                    crate::relay_debug!(
                        "[Settlement] log_id={}, cost={:.6}, applied={:.6}",
                        log.id,
                        settled_cost,
                        apply_balance
                    );
                    // 异步任务结算成功：补记实时 TPM（该路径不经 record_and_bill_inner）
                    if let Some(tid) = log.token_id {
                        let live_total = (outcome.prompt_tokens.max(0) as u64)
                            .saturating_add(outcome.completion_tokens.max(0) as u64);
                        crate::middleware::live_metrics::record_tokens(&log.user_id, tid, live_total);
                    }
                    true
                }
            }
        }
        Err(e) => {
            tracing::warn!("[Settlement] 启动事务失败: {:?}", e);
            crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted).await;
            false
        }
    }
}

// ── 失败退款事务 ────────────────────────────────────────

#[cfg(all(feature = "commercial_plugins", feature = "plugin_comfyui"))]
async fn lock_unsubmitted_cancel_proof(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, queue_id: i64) -> Result<bool, sqlx::Error> {
    let row: Option<(String, i64)> = sqlx::query_as("SELECT user_id, merchant_id FROM logs WHERE id = $1")
        .bind(log_id).fetch_optional(&mut **tx).await?;
    let Some((user, merchant)) = row else { return Ok(false); };
    if merchant <= 0 { return Ok(false); }
    let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
        .bind(user).fetch_optional(&mut **tx).await?;
    if owner != Some(merchant) { return Ok(false); }
    let queue: Option<i64> = sqlx::query_scalar("SELECT id FROM comfyui_request_queue WHERE id = $1 AND log_id = $2 FOR UPDATE")
        .bind(queue_id).bind(log_id).fetch_optional(&mut **tx).await?;
    if queue.is_none() { return Ok(false); }
    let job: Option<i64> = sqlx::query_scalar("SELECT log_id FROM comfyui_jobs WHERE log_id = $1 AND queue_id = $2 FOR UPDATE")
        .bind(log_id).bind(queue_id).fetch_optional(&mut **tx).await?;
    if job.is_none() { return Ok(false); }
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM comfyui_request_queue q JOIN logs l ON l.id = q.log_id JOIN users u ON u.id = l.user_id \
        JOIN comfyui_jobs j ON j.queue_id = q.id AND j.log_id = l.id WHERE q.id = $1 AND l.id = $2 \
        AND q.status = 'cancelled' AND q.mc_cancel_recovery = 1 AND q.finished_at < CURRENT_TIMESTAMP - INTERVAL '1 minute' \
        AND q.server_id IS NULL AND q.prompt_id IS NULL AND q.mc_submit_guard_version = 1 AND q.mc_accept_guard_version = 1 AND q.mc_submit_started = 0 AND q.mc_delivery_review = 0 AND q.mc_audit_submit_started = 0 \
        AND l.merchant_id > 0 AND u.merchant_id = l.merchant_id AND COALESCE(l.task_id, '') <> '' AND j.task_id = l.task_id AND COALESCE(j.output_url, '') = '' AND COALESCE(j.content_audit_task_id, '') = '' \
        AND ((l.is_completed = 0 AND l.status_code = 200 AND COALESCE(l.billing_detail, '') ILIKE '%冻结%') OR (l.is_completed = 1 AND l.status_code = 499 AND l.cost = 0 AND l.pre_deduct_gift = 0)) \
        AND (SELECT COUNT(*) FROM comfyui_request_queue cq WHERE cq.log_id = l.id) = 1 AND (SELECT COUNT(*) FROM comfyui_jobs cj WHERE cj.log_id = l.id) = 1)")
        .bind(queue_id).bind(log_id).fetch_one(&mut **tx).await
}

#[cfg(feature = "commercial_plugins")]
async fn finish_or_confirm_unfrozen_cancel(state: &AppState, log_id: i64, body: Option<&str>, message: &str, recovery_queue: Option<i64>) -> Result<bool, sqlx::Error> {
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    let lifecycle_user: Option<String> = sqlx::query_scalar("SELECT user_id FROM logs WHERE id = $1").bind(log_id).fetch_optional(&mut *tx).await?;
    let Some(lifecycle_user) = lifecycle_user else { return Ok(false); };
    crate::api::users::lock_user_lifecycle(&mut tx, &lifecycle_user, true).await?;
    let row: Option<(String, i64, i64, i64, f64, f64, Option<String>)> = sqlx::query_as("SELECT user_id, merchant_id, status_code, is_completed, cost, pre_deduct_gift, billing_detail FROM logs WHERE id = $1 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut *tx).await?;
    let Some((user, merchant, status, completed, cost, gift, detail)) = row else { return Ok(false); };
    if user != lifecycle_user { return Ok(false); }
    #[cfg(feature = "plugin_comfyui")]
    if let Some(queue) = recovery_queue { if !lock_unsubmitted_cancel_proof(&mut tx, log_id, queue).await? { return Ok(false); } }
    #[cfg(not(feature = "plugin_comfyui"))]
    if recovery_queue.is_some() { return Ok(false); }
    if detail.as_deref().is_some_and(|d| d.contains("冻结")) { return Ok(false); }
    let hold: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1)")
        .bind(log_id).fetch_one(&mut *tx).await?;
    if hold { return Ok(false); }
    if merchant == 0 {
        let current: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR SHARE")
            .bind(user).fetch_optional(&mut *tx).await?;
        let evidence: bool = sqlx::query_scalar("SELECT (mc_quota_reservation_version <> 0 OR mc_image_ref_conflict <> 0) OR COALESCE(mc_has_merchant_snapshot_evidence(billing_features), FALSE) OR EXISTS (SELECT 1 FROM mc_profit_events WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_ark_settlements WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1)) FROM logs WHERE id = $1")
            .bind(log_id).fetch_one(&mut *tx).await?;
        if current.is_some_and(|id| id != 0) || evidence { return Ok(false); }
    } else if status != 499 || cost != 0.0 || gift != 0.0 {
        return Ok(false);
    }
    if status == 499 {
        if let Some(queue) = recovery_queue {
            let changed = sqlx::query("UPDATE comfyui_request_queue SET log_id = NULL WHERE id = $1 AND log_id = $2 AND status = 'cancelled' AND mc_cancel_recovery = 1")
                .bind(queue).bind(log_id).execute(&mut *tx).await?.rows_affected();
            if changed != 1 { return Ok(false); }
        }
        tx.commit().await?; return Ok(true);
    }
    if completed != 0 || body.is_none() { return Ok(false); }
    let updated = sqlx::query(&format!("UPDATE logs SET status_code = 499, {CLEAR_TEMP_REQ_SQL}, is_completed = 1, response_content = COALESCE($1, response_content), error_message = $2 WHERE id = $3 AND is_completed = 0"))
        .bind(body).bind(message).bind(log_id).execute(&mut *tx).await?.rows_affected() == 1;
    tx.commit().await?;
    Ok(updated)
}

/// 用户主动取消：退还冻结预扣，并把日志结成 499，避免后续轮询再结算成功
pub(crate) async fn settle_user_cancelled_log(
    state: &crate::AppState,
    log_id: i64,
    task_id: &str,
    message: &str,
) -> bool {
    settle_user_cancelled_log_inner(state, log_id, task_id, message, None).await
}

#[cfg(all(feature = "commercial_plugins", feature = "plugin_comfyui"))]
pub(crate) async fn recover_unsubmitted_cancel(state: &crate::AppState, log_id: i64, queue_id: i64, message: &str) -> bool {
    if !settle_user_cancelled_log_inner(state, log_id, "", message, Some(queue_id)).await { return false; }
    finish_or_confirm_unfrozen_cancel(state, log_id, None, message, Some(queue_id)).await.unwrap_or(false)
}

async fn settle_user_cancelled_log_inner(state: &crate::AppState, log_id: i64, task_id: &str, message: &str, recovery_queue: Option<i64>) -> bool {
    if log_id <= 0 {
        return false;
    }
    type CancelUserLogRow =
        (String, f64, f64, Option<i64>, Option<i64>, Option<i64>, Option<String>, i64, i64, i64);
    let row: Option<CancelUserLogRow> =
        match sqlx::query_as(&state.db.format_query(
            "SELECT user_id, cost, pre_deduct_gift, token_id, channel_id, channel_config_id, billing_detail, status_code, merchant_id, COALESCE(team_id, 0) \
             FROM logs WHERE id = ?",
        ))
        .bind(log_id)
        .fetch_optional(&state.db.pool)
        .await
        {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(
                    "[Task] 标记失败时读取日志遇到数据库异常 log_id={}: {:?}",
                    log_id,
                    e
                );
                return false;
            }
        };
    let Some((
        user_id,
        pre_deduction,
        pre_deduct_gift,
        token_id,
        channel_id,
        channel_config_id,
        billing_detail,
        status_code,
        merchant_id,
        team_id,
    )) = row
    else {
        return false;
    };
    if status_code == 499 {
        #[cfg(all(feature = "commercial_plugins", feature = "plugin_comfyui"))]
        if recovery_queue.is_some() { return true; }
        #[cfg(feature = "commercial_plugins")]
        return finish_or_confirm_unfrozen_cancel(state, log_id, None, message, recovery_queue).await.unwrap_or(false);
        #[cfg(not(feature = "commercial_plugins"))]
        return !billing_detail.as_deref().is_some_and(|d| d.contains("冻结"))
            && (merchant_id == 0 || (pre_deduction == 0.0 && pre_deduct_gift == 0.0));
    }
    if merchant_id != 0 && !billing_detail.as_deref().is_some_and(|d| d.contains("冻结")) {
        tracing::warn!("[Task] 商户取消任务缺少冻结凭证 log_id={}", log_id);
        return false;
    }
    let body = crate::relay::response_formatter::format_async_task_failed(
        "/v1/video/generations",
        "视频",
        task_id,
        message,
        Some(499),
    );
    let frozen = billing_detail
        .as_deref()
        .is_some_and(|d| d.contains("冻结"));
    if frozen {
        #[cfg(not(feature = "commercial_plugins"))]
        if merchant_id == 0 { persist_open_poll_fields(state, log_id, &body, Some(message), None).await; }
        let meta = SettleFailureMeta {
            cost: pre_deduction,
            pre_deduct_gift,
            user_id: &user_id,
            token_id,
            channel_id,
            channel_config_id,
            task_identity: None,
            team_id,
        };
        if execute_refund_tx_with_response(
            state,
            log_id,
            &meta,
            "用户主动取消任务，预扣费已退回",
            499,
            Some(message),
            ({
                #[cfg(feature = "commercial_plugins")]
                { Some(body.as_str()) }
                #[cfg(not(feature = "commercial_plugins"))]
                { (merchant_id != 0).then_some(body.as_str()) }
            }, RefundPolicy::Existing, recovery_queue, false),
        )
        .await {
            return true;
        }
        // A concurrent cancellation may have committed while this caller waited for the log lock.
        #[cfg(feature = "commercial_plugins")]
        {
            #[cfg(feature = "plugin_comfyui")]
            if recovery_queue.is_some() { return true; }
            if merchant_id == 0 { persist_open_poll_fields(state, log_id, &body, Some(message), None).await; }
            return finish_or_confirm_unfrozen_cancel(state, log_id, None, message, recovery_queue).await.unwrap_or(false);
        }
        #[cfg(not(feature = "commercial_plugins"))]
        sqlx::query_scalar::<_, bool>(&state.db.format_query(
            "SELECT status_code = 499 AND COALESCE(billing_detail, '') NOT ILIKE '%冻结%' AND (merchant_id = 0 OR (cost = 0 AND pre_deduct_gift = 0)) FROM logs WHERE id = ?",
        )).bind(log_id).fetch_optional(&state.db.pool).await.ok().flatten().unwrap_or(false)
    } else {
        #[cfg(feature = "commercial_plugins")]
        { finish_or_confirm_unfrozen_cancel(state, log_id, Some(&body), message, recovery_queue).await.unwrap_or(false) }
        #[cfg(not(feature = "commercial_plugins"))]
        {
        persist_open_poll_fields(state, log_id, &body, Some(message), None).await;
        let updated = sqlx::query(&state.db.format_query(&format!(
            "UPDATE logs SET status_code = 499, {CLEAR_TEMP_REQ_SQL}, is_completed = 1 WHERE id = ? AND is_completed = 0",
        )))
        .bind(log_id)
        .execute(&state.db.pool)
        .await;
        updated.is_ok_and(|result| result.rows_affected() == 1)
        }
    }
}

/// 失败退款事务：按预扣费钱包来源精准退还余额、令牌配额、渠道配额
pub(super) async fn lock_merchant_refund(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
) -> Result<Option<(String, f64, f64, Option<i64>, Option<i64>, Option<i64>, i64)>, sqlx::Error> {
    let row = sqlx::query_as("SELECT user_id, cost, pre_deduct_gift, token_id, channel_id, channel_config_id, merchant_id FROM logs WHERE id = $1 AND merchant_id != 0 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut **tx).await?;
    #[cfg(feature = "commercial_plugins")]
    if row.is_some() {
        let refunded: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM mc_manual_refunds WHERE log_id = $1)")
            .bind(log_id).fetch_one(&mut **tx).await?;
        if refunded { return Err(sqlx::Error::Protocol("merchant: manually refunded log cannot be settled again".into())); }
    }
    Ok(row)
}

#[cfg(feature = "commercial_plugins")]
const QUOTA_EPOCH_REVIEW_ERROR: &str = "merchant: quota reset epoch missing; review required";

#[cfg(feature = "commercial_plugins")]
pub(super) async fn record_quota_epoch_review(state: &AppState, log_id: i64, expected: &(String, f64, f64, Option<i64>, Option<i64>, Option<i64>, i64), identity: &(String, String, String, String, i64), source: &str) -> Result<(), sqlx::Error> {
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &expected.0, true).await?;
    if lock_merchant_refund(&mut tx, log_id).await?.as_ref() != Some(expected) { return Ok(()); }
    let current: Option<(String, String, String, String, i64)> = sqlx::query_as("SELECT COALESCE(task_id, ''), COALESCE(model, ''), COALESCE(model_mid, ''), COALESCE(billing_features, ''), status_code FROM logs WHERE id = $1")
        .bind(log_id).fetch_optional(&mut *tx).await?;
    if current.as_ref() != Some(identity) { return Ok(()); }
    let evidence: Option<(bool, bool)> = sqlx::query_as(
        "SELECT (s.token_id = $2 AND s.channel_id = $3 AND s.config_id = $4), \
         (s.token_id > 0 AND (num_nonnulls(s.token_total_epoch, s.token_daily_epoch, s.token_weekly_epoch, s.token_monthly_epoch) < 4 OR LEAST(s.token_total_epoch, s.token_daily_epoch, s.token_weekly_epoch, s.token_monthly_epoch) < 0)) \
         OR (s.channel_id > 0 AND (num_nonnulls(s.channel_total_epoch, s.channel_daily_epoch, s.channel_weekly_epoch, s.channel_monthly_epoch) < 4 OR LEAST(s.channel_total_epoch, s.channel_daily_epoch, s.channel_weekly_epoch, s.channel_monthly_epoch) < 0)) \
         OR (s.config_id > 0 AND (num_nonnulls(s.config_total_epoch, s.config_daily_epoch, s.config_weekly_epoch, s.config_monthly_epoch) < 4 OR LEAST(s.config_total_epoch, s.config_daily_epoch, s.config_weekly_epoch, s.config_monthly_epoch) < 0)) \
         FROM mc_task_quota_period_snapshots s WHERE s.log_id = $1 FOR SHARE",
    ).bind(log_id).bind(expected.3.unwrap_or(0).max(0)).bind(expected.4.unwrap_or(0).max(0)).bind(expected.5.unwrap_or(0).max(0)).fetch_optional(&mut *tx).await?;
    if !matches!(evidence, None | Some((true, true))) { return Ok(()); }
    sqlx::query("INSERT INTO mc_quota_epoch_reviews (log_id, merchant_id, user_id, source) SELECT id, merchant_id, user_id, $4 FROM logs WHERE id = $1 AND merchant_id = $2 AND user_id = $3 AND is_completed = 0 AND cost > 0 ON CONFLICT (log_id, merchant_id, user_id, source) DO NOTHING")
        .bind(log_id).bind(expected.6).bind(&expected.0).bind(source).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
#[derive(sqlx::FromRow)]
pub(crate) struct MerchantQuotaPeriods {
    token_id: i64, channel_id: i64, config_id: i64,
    token_day: Option<String>, token_week: Option<String>, token_month: Option<String>,
    channel_day: Option<String>, channel_week: Option<String>, channel_month: Option<String>,
    config_day: Option<String>, config_week: Option<String>, config_month: Option<String>,
    token_timezone: Option<String>, site_timezone: Option<String>,
    config_reset_hour: Option<i64>, config_reset_minute: Option<i64>, config_reset_cooldown: Option<i64>,
    token_timezone_revision: Option<i64>, site_timezone_revision: Option<i64>, config_reset_revision: Option<i64>,
    token_total_epoch: Option<i64>, token_daily_epoch: Option<i64>, token_weekly_epoch: Option<i64>, token_monthly_epoch: Option<i64>,
    channel_total_epoch: Option<i64>, channel_daily_epoch: Option<i64>, channel_weekly_epoch: Option<i64>, channel_monthly_epoch: Option<i64>,
    config_total_epoch: Option<i64>, config_daily_epoch: Option<i64>, config_weekly_epoch: Option<i64>, config_monthly_epoch: Option<i64>,
}

#[cfg(feature = "commercial_plugins")]
impl MerchantQuotaPeriods {
    fn period<'a>(day: &'a Option<String>, week: &'a Option<String>, month: &'a Option<String>) -> Result<(&'a str, &'a str, &'a str), sqlx::Error> {
        match (day.as_deref(), week.as_deref(), month.as_deref()) {
            (Some(d), Some(w), Some(m)) if !d.is_empty() && !w.is_empty() && !m.is_empty() => Ok((d, w, m)),
            _ => Err(sqlx::Error::Protocol("merchant: quota period snapshot incomplete".into())),
        }
    }
    pub(crate) fn token(&self) -> Result<(&str, &str, &str), sqlx::Error> { Self::period(&self.token_day, &self.token_week, &self.token_month) }
    pub(crate) fn channel(&self) -> Result<(&str, &str, &str), sqlx::Error> { Self::period(&self.channel_day, &self.channel_week, &self.channel_month) }
    pub(crate) fn config(&self) -> Result<(&str, &str, &str), sqlx::Error> { Self::period(&self.config_day, &self.config_week, &self.config_month) }
    fn epochs(total: Option<i64>, daily: Option<i64>, weekly: Option<i64>, monthly: Option<i64>) -> Result<(i64, i64, i64, i64), sqlx::Error> {
        match (total, daily, weekly, monthly) {
            (Some(t), Some(d), Some(w), Some(m)) if t >= 0 && d >= 0 && w >= 0 && m >= 0 => Ok((t, d, w, m)),
            _ => Err(sqlx::Error::Protocol(QUOTA_EPOCH_REVIEW_ERROR.into())),
        }
    }
    pub(crate) fn token_epochs(&self) -> Result<(i64, i64, i64, i64), sqlx::Error> { Self::epochs(self.token_total_epoch, self.token_daily_epoch, self.token_weekly_epoch, self.token_monthly_epoch) }
    pub(crate) fn channel_epochs(&self) -> Result<(i64, i64, i64, i64), sqlx::Error> { Self::epochs(self.channel_total_epoch, self.channel_daily_epoch, self.channel_weekly_epoch, self.channel_monthly_epoch) }
    pub(crate) fn config_epochs(&self) -> Result<(i64, i64, i64, i64), sqlx::Error> { Self::epochs(self.config_total_epoch, self.config_daily_epoch, self.config_weekly_epoch, self.config_monthly_epoch) }
    pub(crate) fn config_reset(&self) -> Result<(i64, i64, i64, i64), sqlx::Error> {
        match (self.config_reset_hour, self.config_reset_minute, self.config_reset_cooldown, self.config_reset_revision) {
            (Some(h), Some(m), Some(c), Some(revision)) => Ok((h, m, c, revision)),
            _ => Err(sqlx::Error::Protocol("merchant: quota period configuration missing".into())),
        }
    }
}

#[cfg(feature = "commercial_plugins")]
async fn merchant_current_quota_timezones(tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user_id: &str) -> Result<(String, String), sqlx::Error> {
    let timezone: Option<Option<String>> = sqlx::query_scalar("SELECT timezone FROM users WHERE id = $1 FOR UPDATE")
        .bind(user_id).fetch_optional(&mut **tx).await?;
    let Some(timezone) = timezone else { return Err(sqlx::Error::Protocol("merchant quota: user missing".into())); };
    let user = crate::time_system::resolve_user_end_timedisplay(None, timezone.as_deref()).name().to_owned();
    let site = crate::api::plugins::merchant_center::pricing::read_pricing_timezone(tx).await
        .map_err(|error| sqlx::Error::Protocol(format!("merchant quota: site timezone: {error}")))?;
    Ok((site, user))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn load_merchant_quota_periods(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, user_id: &str, token_id: Option<i64>, channel_id: Option<i64>, config_id: Option<i64>, token_tz: &str, site_tz: &str,
) -> Result<MerchantQuotaPeriods, sqlx::Error> {
    let periods: MerchantQuotaPeriods = sqlx::query_as(
        "SELECT token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, \
         config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, \
         token_timezone_revision, site_timezone_revision, config_reset_revision, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, \
         channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch \
         FROM mc_task_quota_period_snapshots WHERE log_id = $1 FOR SHARE",
    ).bind(log_id).fetch_optional(&mut **tx).await?
        .ok_or_else(|| sqlx::Error::Protocol(QUOTA_EPOCH_REVIEW_ERROR.into()))?;
    validate_merchant_quota_periods(tx, periods, user_id, token_id, channel_id, config_id, token_tz, site_tz).await
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn load_merchant_supplemental_quota_periods(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, user_id: &str, token_id: Option<i64>, channel_id: Option<i64>, config_id: Option<i64>, token_tz: &str, site_tz: &str,
) -> Result<MerchantQuotaPeriods, sqlx::Error> {
    let periods: MerchantQuotaPeriods = sqlx::query_as(
        "SELECT token_id, channel_id, config_id, token_day, token_week, token_month, channel_day, channel_week, channel_month, \
         config_day, config_week, config_month, token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, \
         token_timezone_revision, site_timezone_revision, config_reset_revision, token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, \
         channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch \
         FROM mc_async_final_quota_evidence WHERE log_id = $1 FOR SHARE",
    ).bind(log_id).fetch_optional(&mut **tx).await?
        .ok_or_else(|| sqlx::Error::Protocol("merchant: supplemental quota period missing".into()))?;
    validate_merchant_quota_periods(tx, periods, user_id, token_id, channel_id, config_id, token_tz, site_tz).await
}

#[cfg(feature = "commercial_plugins")]
async fn validate_merchant_quota_periods(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, periods: MerchantQuotaPeriods, user_id: &str, token_id: Option<i64>, channel_id: Option<i64>, config_id: Option<i64>, token_tz: &str, site_tz: &str,
) -> Result<MerchantQuotaPeriods, sqlx::Error> {
    if periods.token_id != token_id.unwrap_or(0).max(0) || periods.channel_id != channel_id.unwrap_or(0).max(0)
        || periods.config_id != config_id.unwrap_or(0).max(0) {
        return Err(sqlx::Error::Protocol("merchant: quota period target mismatch".into()));
    }
    if periods.token_id > 0 { periods.token()?; }
    if periods.channel_id > 0 { periods.channel()?; }
    if periods.config_id > 0 { periods.config()?; periods.config_reset()?; }
    if (periods.token_id > 0 && periods.token_timezone.as_deref() != Some(token_tz))
        || ((periods.channel_id > 0 || periods.config_id > 0) && periods.site_timezone.as_deref() != Some(site_tz)) {
        return Err(sqlx::Error::Protocol("merchant: quota period timezone changed or missing".into()));
    }
    let (token_revision, site_revision) = crate::relay::proxy::verify_merchant_quota_timezones(tx, user_id, token_tz, site_tz, periods.token_id > 0, periods.channel_id > 0 || periods.config_id > 0).await?;
    if (periods.token_id > 0 && (token_revision.is_none() || token_revision != periods.token_timezone_revision))
        || ((periods.channel_id > 0 || periods.config_id > 0) && (site_revision.is_none() || site_revision != periods.site_timezone_revision)) {
        return Err(sqlx::Error::Protocol("merchant: quota period context revision changed or missing".into()));
    }
    Ok(periods)
}

#[cfg(feature = "commercial_plugins")]
async fn clear_accepted_poll_routes(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "WITH cleared AS (
             UPDATE mc_billing_receipts SET accepted_poll_route=NULL WHERE log_id=$1 AND accepted_poll_route IS NOT NULL
         ) DELETE FROM mc_ark_intent_poll_routes r USING mc_ark_submission_intents i
           WHERE r.intent_id=i.id AND i.source_log_id=$1 AND i.state='accepted'",
    ).bind(log_id).execute(&mut **tx).await?;
    Ok(())
}

pub(super) async fn cas_task_refund(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
    status_code: u16, detail: &str, error_msg: Option<&str>, response_content: Option<&str>,
) -> Result<Option<(f64, f64, i64, String, String)>, sqlx::Error> {
    sqlx::query_as(&format!(
        "UPDATE logs SET status_code = $1, cost = 0.0, pre_deduct_gift = 0.0, billing_detail = $2, error_message = COALESCE($3, error_message), response_content = COALESCE($4, response_content), {CLEAR_TEMP_REQ_SQL}, is_completed = 1, latency_ms = {LATENCY_MS_SQL} WHERE id = $5 AND is_completed = 0 AND billing_detail ILIKE '%冻结%' AND status_code != 499 RETURNING COALESCE(pre_deduct_voucher, 0.0), COALESCE(coupon_deduct, 0.0), COALESCE(voucher_count_deduct, 0), COALESCE(model, ''), COALESCE(error_message, '')"
    )).bind(status_code as i64).bind(detail).bind(error_msg).bind(response_content).bind(log_id).fetch_optional(&mut **tx).await
}

pub(crate) async fn execute_refund_tx(
    state: &crate::AppState,
    log_id: i64,
    meta: &SettleFailureMeta<'_>,
    detail: &str,
    status_code: u16,
    error_msg: Option<&str>,
) -> bool {
    execute_refund_tx_with_response(state, log_id, meta, detail, status_code, error_msg, (None, RefundPolicy::Existing, None, false)).await
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn execute_volc_cancel_refund(
    state: &crate::AppState, log_id: i64, meta: &SettleFailureMeta<'_>,
) -> bool {
    execute_refund_tx_with_response(state, log_id, meta, "用户主动取消任务，预扣费已退回", 499, Some("用户主动取消任务"), (None, RefundPolicy::Existing, None, true)).await
}

#[cfg(feature = "commercial_plugins")]
pub(super) async fn expire_merchant_task(state: &AppState, log_id: i64, meta: &SettleFailureMeta<'_>, hours: u64) -> bool {
    const MESSAGE: &str = "异步任务超时未完成，冻结款已原路退回";
    let Some((task_id, _, _)) = meta.task_identity else { return false; };
    let body = crate::relay::response_formatter::async_task_failed_body(task_id, MESSAGE, Some(408));
    // A local timeout is final. The late-success path only reopens provider-failure details.
    execute_refund_tx_with_response(
        state, log_id, meta, "异步任务超时关闭", 408, Some(MESSAGE),
        (Some(&body), RefundPolicy::MerchantTimeout(hours.clamp(4, 72) as i64), None, false),
    ).await
}

#[cfg(feature = "commercial_plugins")]
async fn try_lock_merchant_timeout(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
) -> Result<bool, sqlx::Error> {
    // Match the advisory lock order of registered polling and cancellation.
    for lane in ["merchant_cancel_lane:", "merchant_poll:"] {
        let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(hashtextextended($1 || $2::bigint::text, 0))")
            .bind(lane).bind(log_id).fetch_one(&mut **tx).await?;
        if !acquired { return Ok(false); }
    }
    Ok(true)
}

#[cfg(feature = "commercial_plugins")]
async fn clear_expired_poll_claim(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, hours: i64,
) -> Result<bool, sqlx::Error> {
    // The caller holds the source log lock. Saved terminal results take priority
    // over the local deadline. Only a read-only, nonterminal claim can be retired.
    let eligible: bool = sqlx::query_scalar(
        r#"SELECT EXISTS (
            SELECT 1 FROM logs l JOIN users u ON u.id=l.user_id AND u.merchant_id=l.merchant_id
            JOIN mc_billing_receipts b ON b.log_id=l.id AND b.merchant_id=l.merchant_id
            WHERE l.id=$1 AND l.merchant_id>0 AND l.status_code=200 AND l.is_completed=0
              AND l.task_id <> '' AND l.billing_detail ILIKE '%冻结%'
              AND l.created_at <= CURRENT_TIMESTAMP - $2::bigint * INTERVAL '1 hour'
              AND strpos(COALESCE(l.plugin_tag,''), '"cascade"')=0
              AND b.state=1 AND b.accepted_poll_route IS NOT NULL
              AND NOT EXISTS (SELECT 1 FROM logs_archive ar WHERE ar.id=l.id)
              AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_claims c WHERE c.log_id=l.id)
              AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts c WHERE c.log_id=l.id)
              AND NOT EXISTS (
                  SELECT 1 FROM mc_task_poll_attempts a JOIN mc_task_poll_results r USING (attempt_id)
                  WHERE a.log_id=l.id AND r.status='succeeded'
              )
              AND NOT EXISTS (
                  SELECT 1 FROM mc_task_poll_claims c
                  JOIN mc_task_poll_attempts a ON a.log_id=c.log_id AND a.attempt_id=c.attempt_id
                  LEFT JOIN mc_task_poll_results r ON r.attempt_id=a.attempt_id
                  WHERE c.log_id=l.id AND (a.stage<>0 OR a.user_id<>l.user_id OR a.merchant_id<>l.merchant_id
                    OR a.gateway_task_id<>l.task_id OR a.source NOT IN ('task_status','task_sync','image_sync')
                    OR a.encrypted_plan IS NULL OR (r.status IS NOT NULL AND r.status NOT IN ('pending','in_progress')))
              )
         )"#,
    ).bind(log_id).bind(hours).fetch_one(&mut **tx).await?;
    if !eligible { return Ok(false); }
    sqlx::query("DELETE FROM mc_task_poll_claims WHERE log_id=$1")
        .bind(log_id).execute(&mut **tx).await?;
    Ok(true)
}

enum RefundPolicy {
    Existing,
    CascadeS2,
    #[cfg(feature = "commercial_plugins")]
    BoundCascadeS2(uuid::Uuid),
    #[cfg(feature = "commercial_plugins")]
    BoundFailurePoll(uuid::Uuid, i64),
    UnconfirmedPoll,
    #[cfg(feature = "commercial_plugins")]
    MerchantTimeout(i64),
    DirectOnly,
}

/// SQL_BILLING_SETTLE_FLAGS 和前端用中文「失败/退回」识别退款。
fn failure_refund_detail(cost: f64, stage: u8) -> &'static str {
    if cost > 0.0 {
        "异步生成失败，预扣费已退回"
    } else if stage == 2 {
        "生成失败"
    } else {
        "异步生成失败（未预扣）"
    }
}

#[cfg(feature = "commercial_plugins")]
pub(super) const S2_REFUND_DETAIL: &str = "级联成片未交付，预扣费已原路退回";

/// A saved failure can settle without network I/O. Do not hydrate any
/// current route before attempting the normal wallet and quota transaction.
#[cfg(feature = "commercial_plugins")]
pub(super) async fn settle_saved_poll_failure(
    state: &AppState, log: &super::TaskRelayLogRow, raw_path: &str, scheduled: Option<(uuid::Uuid, i64)>,
) -> crate::error::AppResult<Option<String>> {
    if log.merchant_id <= 0 || log.is_completed != 0 || log.status_code != 200
        || !log.billing_detail.as_deref().is_some_and(|detail| detail.contains("冻结"))
    {
        return Ok(None);
    }
    let pending = || crate::error::AppError::Conflict("商户任务失败退款凭证待核对".into());
    let post = if crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag) {
        let post = log.post_response.trim();
        Some(if post.is_empty() { serde_json::json!({}) } else {
            let Ok(post) = serde_json::from_str(post) else { return Ok(None); };
            post
        })
    } else { None };
    let stage2 = post.as_ref().and_then(|post| post.get("stage2"));
    let stage = if stage2.is_some() { 2 } else { i64::from(post.is_some()) };
    if scheduled.is_some_and(|(_, scheduled_stage)| scheduled_stage != stage) { return Ok(None); }
    let (message, status, policy) = if let Some((post, stage2)) = post.as_ref().zip(stage2)
        .filter(|(post, _)| scheduled.is_none() && post.get("s2_terminal_unaccepted").is_some())
    {
        let operation = crate::relay::cascade::billing::s2_unaccepted_operation(post).ok_or_else(pending)?;
        let (message, status) = crate::relay::cascade::cascade_stage2_failure(stage2);
        (message, status, RefundPolicy::BoundCascadeS2(operation))
    } else {
        let Some((attempt, result)) = super::poll_evidence::recover_failed_poll(state, log, stage, scheduled.map(|(attempt, _)| attempt)).await
            .map_err(|_| pending())? else { return Ok(None); };
        let message = crate::relay::proxy::extract_error_message(&result.body);
        let status = crate::relay::proxy::infer_error_status_code_from_str(&result.body);
        (message, status, RefundPolicy::BoundFailurePoll(attempt, stage))
    };
    let notify_s2 = matches!(policy, RefundPolicy::BoundFailurePoll(_, 2));
    let persisted_message = crate::relay::proxy::extract_error_message(&message);
    if !execute_refund_tx_with_response(
        state, log.id, &log.to_failure_meta(), failure_refund_detail(log.cost, stage as u8), status, Some(&persisted_message),
        (None, policy, None, false),
    ).await {
        return Err(pending());
    }
    let body = crate::relay::response_formatter::format_async_task_failed(
        raw_path, &log.category, &log.task_id, &persisted_message, Some(status),
    );
    if notify_s2 {
        crate::relay::vendor_callback::forward_official_to_client(&log.plugin_tag, &body).await;
    }
    Ok(Some(body))
}

async fn execute_refund_tx_with_response(
    state: &crate::AppState, log_id: i64, meta: &SettleFailureMeta<'_>, detail: &str,
    status_code: u16, error_msg: Option<&str>, (response_content, policy, recovery_queue, cancel_receipt): (Option<&str>, RefundPolicy, Option<i64>, bool),
) -> bool {
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = meta.task_identity;
    // 事务外提前解析时区、令牌时间窗口、付款人与团队创建者时区，并获取单户钱包闸门许可
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let user_td =
        crate::api::date_helper::resolve_user_timedisplay_name(&state.db, meta.user_id).await;
    let payer_user_id = match crate::relay::proxy::team_wallet::resolve_payer_user_id(
        &state.db,
        meta.user_id,
        meta.team_id,
    )
    .await
    {
        Ok(uid) => uid,
        Err(e) => {
            tracing::warn!("[Refund] 解析付款人失败: {:?}", e);
            return false;
        }
    };
    let owner_td = if meta.team_id > 0 {
        Some(
            crate::relay::relay_settings::get_cached_user_timedisplay(&state.db, &payer_user_id)
                .await,
        )
    } else {
        None
    };
    // 退款前先排空待刷缓冲，避免冻结后 2 秒内取消/失败退款撞上 DB 0 值导致配额虚增
    let flushed_exhausted = if meta.cost > 0.0 {
        crate::relay::channel_quota::flush_targets_if_pending(
            &state.db,
            meta.channel_id.filter(|&id| id > 0),
            meta.channel_config_id.filter(|&id| id > 0),
        )
        .await
    } else {
        None
    };
    let _wallet_permit =
        crate::relay::proxy::team_wallet::acquire_user_wallet_permit(&payer_user_id, None)
            .await
            .ok()
            .flatten();

    match state.db.pool.begin().await {
        Ok(mut tx) => {
            #[cfg(feature = "commercial_plugins")]
            if let Err(e) = sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await {
                tracing::warn!("[Refund] 设置事务隔离级别失败: {:?}", e);
                return false;
            }
            #[cfg(feature = "commercial_plugins")]
            if matches!(policy, RefundPolicy::MerchantTimeout(_)) {
                match try_lock_merchant_timeout(&mut tx, log_id).await {
                    Ok(true) => {}
                    Ok(false) => return false,
                    Err(error) => {
                        tracing::warn!(%error, log_id, "[Refund] 商户超时退款无法获取任务锁");
                        return false;
                    }
                }
            }
            #[cfg(feature = "commercial_plugins")]
            {
                if let Err(e) = crate::api::users::lock_user_lifecycle(&mut tx, meta.user_id, true).await {
                    tracing::warn!("[Refund] 获取用户生命周期锁失败: {:?}", e);
                    return false;
                }
                let owner: Result<Option<String>, _> = sqlx::query_scalar("SELECT user_id FROM logs WHERE id = $1 FOR UPDATE")
                    .bind(log_id).fetch_optional(&mut *tx).await;
                if !matches!(owner, Ok(Some(ref user)) if user.as_str() == meta.user_id) { return false; }
            }
            #[cfg(feature = "plugin_comfyui")]
            if matches!(policy, RefundPolicy::UnconfirmedPoll) {
                let locked: Result<Option<i64>, _> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 FOR UPDATE")
                    .bind(log_id).fetch_optional(&mut *tx).await;
                if !matches!(locked, Ok(Some(_))) { return false; }
                let started: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id JOIN logs l ON l.id = $1 WHERE (q.log_id = $1 OR j.log_id = $1) AND (q.mc_submit_started <> 0 OR l.merchant_id <> 0))")
                    .bind(log_id).fetch_one(&mut *tx).await;
                if !matches!(started, Ok(false)) { return false; }
            }
            // 商户退款使用受日志行锁保护的冻结金额，不能使用事务外可能过期的轮询快照。
            let merchant_refund = match lock_merchant_refund(&mut tx, log_id).await {
                Ok(row) => row,
                Err(e) => {
                    tracing::warn!("[Refund] 锁定商户退款日志失败: {:?}", e);
                    let _ = tx.rollback().await;
                    return false;
                }
            };
            #[cfg(feature = "commercial_plugins")]
            if let RefundPolicy::MerchantTimeout(hours) = policy {
                if merchant_refund.is_none() { return false; }
                match clear_expired_poll_claim(&mut tx, log_id, hours).await {
                    Ok(true) => {}
                    Ok(false) => return false,
                    Err(error) => {
                        tracing::warn!(%error, log_id, "[Refund] 商户超时退款无法核对轮询记录");
                        return false;
                    }
                }
            }
            #[cfg(feature = "commercial_plugins")]
            let (bound_s2_operation, bound_failure_poll) = match policy {
                RefundPolicy::BoundCascadeS2(operation) => (Some(operation), None),
                RefundPolicy::BoundFailurePoll(attempt, stage) => (None, Some((attempt, stage))),
                _ => (None, None),
            };
            #[cfg(feature = "commercial_plugins")]
            if (bound_s2_operation.is_some() || bound_failure_poll.is_some()) && merchant_refund.is_none() { return false; }
            if matches!(policy, RefundPolicy::DirectOnly | RefundPolicy::UnconfirmedPoll) && merchant_refund.is_some() {
                tracing::warn!("[Refund] log_id={} 商户任务缺少上游失败凭证，保留冻结", log_id);
                return false;
            }
            #[cfg(all(feature = "commercial_plugins", feature = "plugin_comfyui"))]
            if let Some(queue) = recovery_queue {
                if !matches!(lock_unsubmitted_cancel_proof(&mut tx, log_id, queue).await, Ok(true)) { return false; }
            }
            #[cfg(not(all(feature = "commercial_plugins", feature = "plugin_comfyui")))]
            if recovery_queue.is_some() { return false; }
            #[cfg(feature = "commercial_plugins")]
            let mut review_identity: Option<(String, String, String, String, i64)> = None;
            #[cfg(feature = "commercial_plugins")]
            let mut failure_receipt_body = {
                let polling: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1)")
                    .bind(log_id).fetch_one(&mut *tx).await;
                match polling {
                    Ok(true) if bound_s2_operation.is_some() => return false,
                    Ok(true) => {
                        let Some((user, _, _, _, _, _, merchant)) = merchant_refund.as_ref() else { return false; };
                        match super::poll_evidence::consume_failure_result(&mut tx, state, log_id, user, *merchant, bound_failure_poll).await {
                            Ok((body, stage)) => Some((crate::relay::proxy::sanitize_base64(&body), stage)),
                            Err(error) => {
                                tracing::warn!("[Refund] log_id={} 商户失败结果凭证无法消费: {:?}", log_id, error);
                                return false;
                            }
                        }
                    }
                    Ok(false) if bound_failure_poll.is_some() => return false,
                    Ok(false) => None,
                    Err(error) => {
                        tracing::warn!("[Refund] log_id={} 商户轮询结果尚未核对: {:?}", log_id, error);
                        return false;
                    }
                }
            };
            #[cfg(feature = "commercial_plugins")]
            if merchant_refund.is_some() {
                let source: Result<(String, i64, String, String, String, String, i64), _> = sqlx::query_as("SELECT COALESCE(plugin_tag, ''), status_code, COALESCE(task_id, ''), COALESCE(model, ''), COALESCE(model_mid, ''), COALESCE(billing_features, ''), mc_image_ref_conflict FROM logs WHERE id = $1")
                    .bind(log_id).fetch_one(&mut *tx).await;
                let Ok((tag, status, task, model, mid, features, image_ref_conflict)) = source else { tracing::warn!("[Refund] log_id={} 商户级联任务或证据不可读取，保留冻结", log_id); return false; };
                if image_ref_conflict != 0 {
                    tracing::warn!("[Refund] log_id={} 商户参考图片用量存在冲突，保留冻结", log_id);
                    return false;
                }
                if failure_receipt_body.is_none() && (bound_s2_operation.is_some()
                    || crate::relay::cascade::merchant_cascade_refund_requires_review(&tag, status))
                {
                    if !matches!(policy, RefundPolicy::CascadeS2 | RefundPolicy::BoundCascadeS2(_)) { return false; }
                    let locked = sqlx::query_as::<_, super::TaskRelayLogRow>(&super::format_task_relay_sql(state, "id = ?"))
                        .bind(log_id).fetch_one(&mut *tx).await;
                    let Ok(locked) = locked else { return false; };
                    match crate::relay::cascade::billing::s2_unaccepted_refund_allowed(&mut tx, &locked, bound_s2_operation).await {
                        Ok(true) => failure_receipt_body = Some((serde_json::json!({"id":task, "status":"failed"}).to_string(), 2)),
                        Ok(false) => return false,
                        Err(error) => {
                            tracing::warn!("[Refund] log_id={} 商户 S2 未发包回执不可用: {:?}", log_id, error);
                            return false;
                        }
                    }
                }
                if !failure_receipt_body.as_ref().is_some_and(|(_, stage)| *stage == 2) {
                    let observed: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1))")
                        .bind(log_id).fetch_one(&mut *tx).await;
                    if !matches!(observed, Ok(false)) {
                        tracing::warn!("[Refund] log_id={} 已有级联 S1 转换前观察，保留冻结", log_id);
                        return false;
                    }
                }
                if let Some((expected_task, expected_model, expected_mid)) = meta.task_identity {
                    if task != expected_task || model != expected_model || mid != expected_mid {
                        tracing::warn!("[Refund] log_id={} 商户任务身份已变化", log_id);
                        return false;
                    }
                }
                if let Some((body, _)) = failure_receipt_body.as_mut() {
                    crate::relay::response_formatter::force_json_task_id(body, &task);
                }
                review_identity = Some((task, model, mid, features, status));
            }
            #[cfg(feature = "commercial_plugins")]
            if cancel_receipt {
                let Some((user, _, _, _, _, _, merchant_id)) = merchant_refund.as_ref() else { return false; };
                let owner: Result<Option<i64>, _> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
                    .bind(user).fetch_optional(&mut *tx).await;
                if !matches!(owner, Ok(Some(id)) if id == *merchant_id && id > 0) { return false; }
                let matches: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts p JOIN logs l ON l.id = p.log_id WHERE l.id = $1 AND l.is_completed = 0 AND l.status_code = 200 AND l.merchant_id = p.merchant_id AND l.user_id = p.user_id AND COALESCE(l.task_id, '') = p.task_id AND COALESCE(l.model, '') = p.model AND COALESCE(l.model_mid, '') = p.model_mid AND l.channel_id = p.channel_id AND l.channel_config_id IS NOT DISTINCT FROM p.channel_config_id AND l.token_id IS NOT DISTINCT FROM p.token_id AND l.cost = p.cost AND l.pre_deduct_gift = p.pre_deduct_gift AND COALESCE(l.billing_features, '') = p.billing_features)")
                    .bind(log_id).fetch_one(&mut *tx).await;
                if !matches!(matches, Ok(true)) { return false; }
            }
            #[cfg(not(feature = "commercial_plugins"))]
            if cancel_receipt { return false; }
            #[cfg(feature = "plugin_comfyui")]
            if merchant_refund.is_some() {
                let review: Result<bool, _> = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id WHERE (q.log_id = $1 OR j.log_id = $1) AND q.mc_delivery_review <> 0) OR EXISTS (SELECT 1 FROM comfyui_jobs j WHERE j.log_id = $1 AND COALESCE(j.output_url, '') <> '')")
                    .bind(log_id).fetch_one(&mut *tx).await;
                if !matches!(review, Ok(false)) { return false; }
            }
            // A reservation still awaiting upstream acceptance cannot use
            // the terminal refund transaction for accepted tasks.
            match crate::relay::proxy::durable_channel_request(&mut tx, log_id).await {
                Ok(Some(_)) => {
                    let converted: Result<bool, _> = sqlx::query_scalar("SELECT state = 2 FROM channel_quota_reservation_attempts WHERE log_id = $1 ORDER BY attempt_no DESC LIMIT 1")
                        .bind(log_id).fetch_one(&mut *tx).await;
                    if !matches!(converted, Ok(true)) {
                        tracing::warn!("[Refund] unresolved durable upstream evidence log_id={}", log_id);
                        return false;
                    }
                }
                Ok(None) => {}
                Err(_) => return false,
            }
            // 原子 CAS：仅当 billing_detail 仍含"冻结"且未被用户取消(499)时才更新，防止并发双重退款
            // 顺带 RETURNING 预扣优惠券与折扣券快照，按需触发卡包退还
            #[cfg(feature = "commercial_plugins")]
            let s2_failure = failure_receipt_body.as_ref().is_some_and(|(_, stage)| *stage == 2);
            #[cfg(feature = "commercial_plugins")]
            if s2_failure || bound_failure_poll.is_some() {
                let conflicting: Result<bool, _> = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM logs_archive WHERE id=$1)
                         OR EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id=$1)
                         OR EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id=$1)",
                ).bind(log_id).fetch_one(&mut *tx).await;
                if !matches!(conflicting, Ok(false)) { return false; }
            }
            #[cfg(feature = "commercial_plugins")]
            let detail = if s2_failure { S2_REFUND_DETAIL } else { detail };
            #[cfg(feature = "commercial_plugins")]
            let response_content = failure_receipt_body.as_ref().map(|(body, _)| body.as_str()).or(response_content);
            let cas_row = cas_task_refund(&mut tx, log_id, status_code, detail, error_msg, response_content).await;

            let (pre_voucher, pre_coupon, pre_count, _log_model, _final_err_msg) = match cas_row {
                Ok(Some(pair)) => pair,
                Ok(None) => {
                    let _ = tx.rollback().await;
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                    crate::relay_debug!("[Refund] log_id={} 已处理，跳过", log_id);
                    return false;
                }
                Err(e) => {
                    tracing::warn!("[Refund] 更新日志错误，事务回滚: {:?}", e);
                    let _ = tx.rollback().await;
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                    return false;
                }
            };

            #[cfg(feature = "commercial_plugins")]
            if merchant_refund.is_none() {
                let evidence: Result<bool, _> = sqlx::query_scalar("SELECT (mc_quota_reservation_version <> 0 OR mc_image_ref_conflict <> 0) OR EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1) OR EXISTS (SELECT 1 FROM mc_ark_settlements WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1)) FROM logs WHERE id = $1")
                    .bind(log_id).fetch_one(&mut *tx).await;
                if !matches!(evidence, Ok(false)) {
                    tracing::warn!("[Refund] 商户额度预留证据异常，保留日志ID={}", log_id);
                    let _ = tx.rollback().await;
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                    return false;
                }
            }
            if let Some((_, cost, gift, _, _, _, merchant_id)) = merchant_refund.as_ref() {
                #[cfg(feature = "commercial_plugins")]
                let valid = *merchant_id > 0 && pre_voucher == 0.0 && pre_coupon == 0.0
                    && crate::relay::proxy::validate_merchant_prepayment(*cost, *gift).is_ok();
                #[cfg(not(feature = "commercial_plugins"))]
                let valid = { let _ = (cost, gift, merchant_id); false };
                if !valid {
                    tracing::warn!("[Refund] 日志ID={} 商户退款凭证无效", log_id);
                    let _ = tx.rollback().await;
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                    return false;
                }
            }

            // 更新用户退款余额、令牌配额和渠道已用额度，任何异常都会触发事务安全回滚
            let mut post_commit_config_refunded: Option<i64> = None;
            let res: Result<(), sqlx::Error> =
                async {
                    #[cfg(feature = "commercial_plugins")]
                    crate::api::plugins::merchant_center::profits::reverse_log_profit(&mut tx, log_id)
                        .await.map_err(|e| sqlx::Error::Protocol(format!("merchant profit refund: {e}")))?;
                    let (user_id, pre_deduction, pre_deduct_gift, token_id, channel_id, channel_config_id) =
                        if let Some((user, cost, gift, token, channel, config, _)) = merchant_refund.as_ref() {
                            if user != meta.user_id {
                                return Err(sqlx::Error::Protocol("merchant refund: user mismatch".into()));
                            }
                            #[cfg(feature = "commercial_plugins")]
                            crate::relay::proxy::validate_merchant_prepayment(*cost, *gift)?;
                            (user.as_str(), *cost, *gift, *token, *channel, *config)
                        } else {
                            (meta.user_id, meta.cost, meta.pre_deduct_gift, meta.token_id, meta.channel_id, meta.channel_config_id)
                        };
                    let direct_durable_refund = if merchant_refund.is_none() {
                        crate::relay::proxy::refund_direct_durable_quota(&mut tx, log_id, pre_deduction, true).await?
                    } else { false };
                    #[cfg(feature = "commercial_plugins")]
                    let (site_tz, user_td) = if merchant_refund.is_some() && pre_deduction > 0.0
                        && (token_id.unwrap_or(0) > 0 || channel_id.unwrap_or(0) > 0 || channel_config_id.unwrap_or(0) > 0) {
                        merchant_current_quota_timezones(&mut tx, user_id).await?
                    } else { (site_tz.to_string(), user_td.clone()) };
                    #[cfg(feature = "commercial_plugins")]
                    let quota_periods = if merchant_refund.is_some() && pre_deduction > 0.0
                        && (token_id.unwrap_or(0) > 0 || channel_id.unwrap_or(0) > 0 || channel_config_id.unwrap_or(0) > 0) {
                        Some(load_merchant_quota_periods(&mut tx, log_id, user_id, token_id, channel_id, channel_config_id, &user_td, &site_tz).await?)
                    } else { None };
                    #[cfg(feature = "commercial_plugins")]
                    if merchant_refund.is_some() {
                        if let Some(tid) = token_id.filter(|id| *id > 0) {
                            // Never reconstruct a historical NULL from today's epoch.
                            // Missing evidence fails the same terminal CAS transaction.
                            let original_epoch: Option<i64> = sqlx::query_scalar("SELECT token_usage_epoch FROM mc_task_quota_period_snapshots WHERE log_id = $1 AND token_id = $2 AND settlement_origin = 'async' FOR SHARE")
                                .bind(log_id).bind(tid).fetch_optional(&mut *tx).await?.flatten();
                            crate::relay::token_quota::refund_merchant_count_db_only(&mut tx, tid, 1, original_epoch).await?;
                        }
                    }
                    if pre_count > 0 {
                        if merchant_refund.is_some() { return Err(sqlx::Error::Protocol("merchant refund: unexpected count voucher".into())); }
                        crate::relay::voucher::release_holds(
                            &state.db, &mut tx, &payer_user_id, log_id,
                        )
                        .await?;
                        #[cfg(feature = "commercial_plugins")]
                        crate::api::plugins::marketing_membership::billing::refund_coupon_prepay(
                            state, &mut tx, &payer_user_id, log_id,
                        )
                        .await?;
                        let refund_note = if status_code == 499 {
                            "用户主动取消任务，模型按次卡券已退回: 1次"
                        } else {
                            "失败，模型按次卡券已退回: 1次"
                        };
                        sqlx::query(&state.db.format_query(
                            "UPDATE logs SET billing_detail = ?, voucher_count_deduct = 0 WHERE id = ?",
                        ))
                        .bind(refund_note)
                        .bind(log_id)
                        .execute(&mut *tx)
                        .await?;
                        if !direct_durable_refund {
                        if let Some(tid) = token_id {
                            crate::relay::token_quota::refund_with_count(
                                &state.db, &mut tx, tid, 0.0, 1, &user_td,
                            )
                            .await?;

                        }
                        }
                    } else if pre_deduction > 0.0 {
                        let voucher_back = if pre_voucher > 0.0 {
                            crate::relay::voucher::release_holds(
                                &state.db, &mut tx, &payer_user_id, log_id,
                            )
                            .await?
                        } else {
                            0.0
                        };
                        #[cfg(feature = "commercial_plugins")]
                        let coupon_back = if pre_coupon > 0.0 {
                            crate::api::plugins::marketing_membership::billing::refund_coupon_prepay(
                                state, &mut tx, &payer_user_id, log_id,
                            )
                            .await?
                        } else {
                            0.0
                        };
                        #[cfg(not(feature = "commercial_plugins"))]
                        let coupon_back = {
                            let _ = pre_coupon;
                            0.0
                        };
                        if merchant_refund.is_some() {
                            #[cfg(feature = "commercial_plugins")]
                            {
                                if meta.team_id != 0 { return Err(sqlx::Error::Protocol("merchant refund: unexpected team".into())); }
                                let (balance_refund, gift_refund) = crate::api::plugins::merchant_center::pricing::merchant_refund_parts(pre_deduction, pre_deduct_gift)
                                    .map_err(|e| sqlx::Error::Protocol(format!("商户退款份额无效: {e:?}")))?;
                                crate::relay::proxy::refund_merchant_wallet(&mut tx, user_id, balance_refund, gift_refund).await?;
                            }
                            #[cfg(not(feature = "commercial_plugins"))]
                            return Err(sqlx::Error::Protocol("merchant refund unavailable".into()));
                        } else {
                        crate::relay::proxy::refund_wallet_sql(
                            &mut *tx,
                            &payer_user_id,
                            pre_deduction,
                            pre_deduct_gift,
                            voucher_back + coupon_back,
                        )
                        .await?;

                        if let Some(ref owner_td) = owner_td {
                            crate::relay::proxy::team_wallet::refund_member_with_memory(
                                &mut tx,
                                meta.team_id,
                                user_id,
                                pre_deduction,
                                owner_td,
                            )
                            .await?;
                        }
                        }
                        if !direct_durable_refund {
                        if let Some(tid) = token_id {
                            #[cfg(feature = "commercial_plugins")]
                            if merchant_refund.is_some() {
                                let original = if tid > 0 { quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?.token()? } else { ("", "", "") };
                                let epochs = if tid > 0 { quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?.token_epochs()? } else { (0, 0, 0, 0) };
                                crate::relay::token_quota::refund_merchant_db_only(&mut tx, tid, pre_deduction, &user_td, original, epochs).await?;
                            } else {
                                crate::relay::token_quota::refund_with_count(&state.db, &mut tx, tid, pre_deduction, 1, &user_td).await?;

                            }
                            #[cfg(not(feature = "commercial_plugins"))]
                            {
                                crate::relay::token_quota::refund_with_count(&state.db, &mut tx, tid, pre_deduction, 1, &user_td).await?;

                            }
                        }
                        if let Some(cid) = channel_id {
                            #[cfg(feature = "commercial_plugins")]
                            if merchant_refund.is_some() {
                                let original = if cid > 0 { quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?.channel()? } else { ("", "", "") };
                                let epochs = if cid > 0 { quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?.channel_epochs()? } else { (0, 0, 0, 0) };
                                crate::relay::channel_quota::refund_merchant_channel(&mut tx, cid, pre_deduction, &site_tz, original, epochs).await?;
                            } else {
                                crate::relay::channel_quota::refund_channel(&state.db, &mut tx, cid, pre_deduction, &site_tz).await?;
                            }
                            #[cfg(not(feature = "commercial_plugins"))]
                            crate::relay::channel_quota::refund_channel(
                                &state.db,
                                &mut tx,
                                cid,
                                pre_deduction,
                                &site_tz,
                            )
                            .await?;
                        }
                        // 复用内存传入的上游预设 ID，无需在事务内再次 SELECT logs
                        if let Some(cfg_id) = channel_config_id {
                            if cfg_id > 0 {
                                #[cfg(feature = "commercial_plugins")]
                                if merchant_refund.is_some() {
                                    let periods = quota_periods.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: quota period snapshot missing".into()))?;
                                    crate::relay::channel_quota::refund_merchant_config(&state.db, &mut tx, cfg_id, pre_deduction, &site_tz, periods.config()?, periods.config_reset()?, periods.config_epochs()?).await?;
                                } else {
                                    crate::relay::channel_quota::refund_config(&state.db, &mut tx, cfg_id, pre_deduction, &site_tz).await?;
                                }
                                #[cfg(not(feature = "commercial_plugins"))]
                                crate::relay::channel_quota::refund_config(
                                    &state.db,
                                    &mut tx,
                                    cfg_id,
                                    pre_deduction,
                                    &site_tz,
                                )
                                .await?;
                                post_commit_config_refunded = Some(cfg_id);
                            }
                        }
                        } else if let Some(cfg_id) = channel_config_id.filter(|&id| id > 0) {
                            post_commit_config_refunded = Some(cfg_id);
                        }
                    } else if merchant_refund.is_none() && !direct_durable_refund {
                        if let Some(tid) = token_id {
                            crate::relay::token_quota::refund_with_count(
                                &state.db, &mut tx, tid, 0.0, 1, &user_td,
                            )
                            .await?;
                        }
                    }
                    #[cfg(feature = "commercial_plugins")]
                    if merchant_refund.is_some() {
                        clear_accepted_poll_routes(&mut tx, log_id).await?;
                    }
                    Ok(())
                }
                .await;

            if let Err(e) = res {
                tracing::warn!("[Refund] 更新退款余额或配额失败，事务回滚: {:?}", e);
                let rolled_back = tx.rollback().await;
                #[cfg(feature = "commercial_plugins")]
                if rolled_back.is_ok() {
                    if let (Some(expected), Some(identity)) = (merchant_refund.as_ref(), review_identity.as_ref()) {
                        if [expected.3, expected.4, expected.5].into_iter().flatten().any(|id| id > 0) {
                            if let Err(error) = record_quota_epoch_review(state, log_id, expected, identity, "refund").await { tracing::warn!("[Refund] log_id={} 代际缺证核对记录失败: {:?}", log_id, error); }
                        }
                    }
                }
                #[cfg(not(feature = "commercial_plugins"))]
                let _ = rolled_back;
                crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted).await;
            } else {
                if let Err(e) = tx.commit().await {
                    tracing::warn!("[Refund] 提交事务失败: {:?}", e);
                    crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted)
                        .await;
                } else {
                    drop(_wallet_permit);
                    if let Some((_, _, _, Some(tid), _, _, _)) = merchant_refund.as_ref() {
                        state.quota_memory.invalidate_token(*tid);
                    }
                    if merchant_refund.is_none() {
                        if let Some(tid) = meta.token_id { state.quota_memory.invalidate_token(tid); }
                    }
                    if merchant_refund.is_some() || post_commit_config_refunded.is_some() {
                        crate::relay::router::invalidate_channel_cache();
                        crate::relay::router::invalidate_channel_configs_cache();
                    }
                    if let Some(cfg_id) = post_commit_config_refunded {
                        crate::relay::channel_quota::sync_config_quota_bindings(state, cfg_id)
                            .await;
                    } else {
                        crate::relay::channel_quota::sync_flushed_exhausted(
                            state,
                            flushed_exhausted,
                        )
                        .await;
                    }
                    crate::relay_debug!("[Refund] 日志ID={}, 退款={:.6}", log_id, meta.cost);
                    #[cfg(feature = "commercial_plugins")]
                    if status_code != 499 && !_final_err_msg.trim().is_empty() {
                        crate::api::plugins::error_mapping::record_relay_error(
                            &_final_err_msg,
                            status_code,
                            &_log_model,
                        );
                    }
                    // 超时/取消/自动失败等非轮询终态同样擦除级联 S2 渠道凭证（非级联直接短路）
                    if let Ok(Some(tag)) = sqlx::query_scalar::<_, String>(&state.db.format_query(
                        "SELECT COALESCE(plugin_tag, '') FROM logs WHERE id = ?",
                    ))
                    .bind(log_id)
                    .fetch_optional(&state.db.pool)
                    .await
                    {
                        crate::relay::cascade::cascade_scrub_and_update_log_tag(state, log_id, &tag).await;
                    }
                    return true;
                }
            }
        }
        Err(e) => {
            tracing::warn!("[Refund] 启动事务失败: {:?}", e);
            crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted).await;
        }
    }
    false
}

/// 轮询业务终态：写 error_message + failed 响应体并退费。GET / 后台共用。
pub(crate) async fn refund_poll_terminal(
    state: &AppState,
    log: &TaskRelayLogRow,
    cascade_stage: u8,
    err: &str,
    status: u16,
) -> bool {
    let body =
        crate::relay::response_formatter::async_task_failed_body(&log.task_id, err, Some(status));
    persist_terminal_failure(state, log.id, err, &body).await;
    settle_failure(
        state,
        log.id,
        err,
        status,
        cascade_stage,
        Some(log.to_failure_meta()),
    )
    .await
}

/// 轮询 HTTP 已成功：清掉 POLL_FAIL 累计，避免恢复后仍被旧计数退费。
pub(crate) async fn clear_poll_fail(state: &AppState, log_id: i64, expected: &str) {
    let _ = sqlx::query(&state.db.format_query(
        "UPDATE logs SET error_message = NULL WHERE id = ? AND error_message LIKE '[POLL_FAIL:%' AND (merchant_id = 0 OR (is_completed = 0 AND status_code = 200 AND error_message = ?))",
    ))
    .bind(log_id)
    .bind(expected)
    .execute(&state.db.pool)
    .await;
}
