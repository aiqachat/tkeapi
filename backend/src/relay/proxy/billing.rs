/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::relay::url_utils::join_url;
use std::{borrow::Cow, sync::Arc};

/// 最终记账参数：`ctx` 复用 HA 记账上下文，`usage` 替代 prompt/completion/cached 三字段
pub struct BillRecord<'a> {
    pub ctx: crate::relay::ha::HaBillCtx<'a>,
    pub channel: &'a crate::models::Channel,
    pub log_id: Option<i64>,
    pub usage: crate::relay::usage_extractor::UsageTokens,
    pub cost: f64,
    pub pre_deducted: f64,
    pub pre_deduct_gift: f64,
    pub latency_ms: u32,
    pub is_stream: i64,
    pub status_code: u16,
    pub error_msg: Option<&'a str>,
    pub request: Option<String>,
    pub response: Option<String>,
    pub upstream_req: Option<String>,
    pub detail: Option<String>,
    pub features: Option<crate::relay::usage_extractor::ExtractedFeatures>,
    pub time_multiplier: Option<f64>,
    /// 调用方已加载并锁定峰谷的计费规则（用于零查库核算模型原价与供站基准价；异步冻结/失败路径传 `None`）
    pub db_rule: Option<&'a crate::models::BillingRule>,
    pub plugin_tag: Option<&'a str>,
    pub upstream_request_id: Option<String>,
}

/// 解析同步/流式结算时令牌、渠道分组与上游配置各自应计入的额度金额：
/// - 冻结 / 失败 / 自用托管（BYOK）：三者均沿用 `effective_cost`；
/// - 按次卡券抵扣：仅豁免用户令牌金额配额（`0.0`），渠道分组与上游配置仍按各自 `quota_billing_mode` 统计真实产生的折后价 (`discounted_cost`) 或模型原价 (`original_cost`)；
/// - 常规/金额卡券成功：三者独立按各自 `quota_billing_mode` 取折后实付价或模型调用原价。
#[inline]
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_billing_quota_amounts(
    is_freeze: bool,
    is_failed_call: bool,
    is_self_hosting: bool,
    used_count_voucher: bool,
    effective_cost: f64,
    discounted_cost: f64,
    original_cost: f64,
    token_mode: i64,
    channel_mode: i64,
    config_mode: i64,
) -> (f64, f64, f64) {
    if is_freeze || is_failed_call || is_self_hosting {
        let amt = effective_cost.max(0.0);
        return (amt, amt, amt);
    }
    let token_amt = if used_count_voucher {
        0.0
    } else {
        crate::models::channel_quota::select_quota_amount(token_mode, effective_cost, original_cost)
    };
    let upstream_disc = if used_count_voucher {
        discounted_cost
    } else {
        effective_cost
    };
    let channel_amt = crate::models::channel_quota::select_quota_amount(
        channel_mode,
        upstream_disc,
        original_cost,
    );
    let config_amt = crate::models::channel_quota::select_quota_amount(
        config_mode,
        upstream_disc,
        original_cost,
    );
    (token_amt, channel_amt, config_amt)
}

/// 计费记录统一入口；log_id 有值 UPDATE 预记录行，无值 INSERT
pub async fn record_and_bill_inner(p: BillRecord<'_>) -> bool {
    prepare_bill(p, crate::relay::ha::DispatchEvidence::Unknown, 0, None).await
}

pub(crate) async fn record_stream_failure(p: BillRecord<'_>, merchant_id: i64) -> bool {
    use crate::relay::ha::DispatchEvidence;

    // The shared stream policy only sends errors that close at zero cost here.
    let dispatch_evidence = if merchant_id > 0 {
        DispatchEvidence::ConfirmedFailure
    } else {
        DispatchEvidence::Unknown
    };
    #[cfg(feature = "commercial_plugins")]
    let dispatch_evidence = if merchant_id > 0 && p.status_code >= 400 {
        match persist_stream_failure(&p, merchant_id).await {
            Ok(true) => DispatchEvidence::Unknown,
            Ok(false) => dispatch_evidence,
            Err(error) => {
                tracing::warn!(log_id = ?p.log_id, %error, "[RelayUsage] 商户流失败凭证未持久化");
                dispatch_evidence
            }
        }
    } else { dispatch_evidence };
    prepare_bill(p, dispatch_evidence, 0, None).await
}

/// Persist the terminal failure with the quota release before the wallet transaction.
/// The existing released-attempt recovery can finish even if billing rolls back.
#[cfg(feature = "commercial_plugins")]
async fn persist_stream_failure(p: &BillRecord<'_>, merchant_id: i64) -> Result<bool, sqlx::Error> {
    let Some(log_id) = p.log_id else { return Ok(false); };
    let state = p.ctx.state;
    let token = p.ctx.token;
    let config = crate::relay::ha::resolve_log_config_id(state, p.channel).await.unwrap_or(0);
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    crate::api::users::lock_user_lifecycle(&mut tx, &token.user_id, true).await?;
    let source: Option<i64> = sqlx::query_scalar(
        "SELECT l.id FROM logs l JOIN users u ON u.id=l.user_id AND u.merchant_id=l.merchant_id
         WHERE l.id=$1 AND l.user_id=$2 AND l.merchant_id=$3 AND l.token_id=$4 AND l.channel_id=$5
           AND COALESCE(l.channel_config_id,0)=$6 AND l.cost=$7 AND l.pre_deduct_gift=$8
           AND l.status_code=0 AND l.is_completed=0
           AND NOT EXISTS (SELECT 1 FROM logs_archive WHERE id=l.id) FOR UPDATE OF l",
    ).bind(log_id).bind(&token.user_id).bind(merchant_id).bind(token.id).bind(p.channel.id).bind(config)
        .bind(p.pre_deducted).bind(p.pre_deduct_gift).fetch_optional(&mut *tx).await?;
    if source.is_none() || !super::log::release_durable_channel(&mut tx, log_id).await? {
        return Ok(false);
    }
    super::log::record_released_merchant_failure(&mut tx, log_id, p.status_code).await?;
    tx.commit().await?;
    Ok(true)
}

pub(crate) async fn record_recoverable_bill(p: BillRecord<'_>, merchant_id: i64) -> bool {
    prepare_bill(p, crate::relay::ha::DispatchEvidence::Unknown, merchant_id, None).await
}

pub(crate) async fn record_recoverable_async_bill(
    p: BillRecord<'_>, merchant_id: i64, resolved: &crate::relay::forward::ResolvedForward, model: &str,
) -> bool {
    prepare_bill(p, crate::relay::ha::DispatchEvidence::Unknown, merchant_id, Some((resolved, model))).await
}

async fn prepare_bill(
    p: BillRecord<'_>, dispatch_evidence: crate::relay::ha::DispatchEvidence, receipt_merchant: i64,
    accepted_route: Option<(&crate::relay::forward::ResolvedForward, &str)>,
) -> bool {
    let BillRecord {
        ctx,
        channel,
        log_id: pending_log_id,
        usage,
        cost,
        pre_deducted,
        pre_deduct_gift,
        latency_ms,
        is_stream,
        status_code,
        error_msg,
        request: request_content,
        response: response_content,
        upstream_req: upstream_req_content,
        detail: mut billing_detail,
        features: billed_features,
        time_multiplier: bill_time_multiplier,
        db_rule: passed_db_rule,
        plugin_tag,
        upstream_request_id,
    } = p;
    if pending_log_id.is_none() && billed_features.as_ref().is_some_and(|features| features.locked_merchant.is_some() || features.merchant_settlement_price.is_some()) {
        tracing::warn!("[RelayUsage] 商户计费缺少待处理日志，保留资金等待核对");
        return false;
    }
    let state = ctx.state;
    let token = ctx.token;
    let model_name = ctx.model;
    let hint_category = ctx.hint_category;
    let db_model = ctx.db_model;
    let endpoint = ctx.ep;
    let original_prepayment = (pre_deducted, pre_deduct_gift);
    let pre_deducted = crate::money::round_money(pre_deducted);
    let pre_deduct_gift = crate::money::round_money(pre_deduct_gift);

    crate::middleware::live_metrics::record_tokens(
        &token.user_id,
        token.id,
        (usage.context_input_tokens().max(0) as u64)
            .saturating_add(usage.completion.max(0) as u64),
    );

    let extracted_error_msg = error_msg.map(extract_error_message);
    let db_error_msg = extracted_error_msg.as_deref();
    let channel_id = channel.id;

    let (category, billing_pid, enable_log) = match (
        pending_log_id,
        db_model,
        hint_category.map(str::trim).filter(|c| !c.is_empty()),
    ) {
        (Some(_), Some(m), Some(cat)) => (cat.to_string(), None, m.enable_log_content),
        _ => resolve_model_meta(state, model_name, hint_category, Some(channel), db_model).await,
    };

    // HA: group_aid；物理: preset_id；内存 yid 补全 config_id
    let channel_config_id = crate::relay::ha::resolve_log_config_id(state, channel).await;
    let is_ha = crate::relay::ha::channel_is_ha_flag(channel);

    // ── 计费特征快照（与扣费同源；已传入则复用）──
    let mut feat = crate::relay::usage_extractor::build_billing_features(
        request_content.as_deref(),
        upstream_req_content.as_deref(),
        response_content.as_deref(),
        billed_features,
        bill_time_multiplier,
    );
    // 级联：从 plugin_tag.cascade 补 version/resolution（不改用户入参）
    if let Some(tag) = plugin_tag {
        if feat.version.is_none() {
            if let Some(ver) = crate::relay::cascade::cascade_json_str(tag, "/cascade/version") {
                feat.version = Some(ver);
            }
        }
        if feat.resolution.is_none() {
            if let Some(res) = crate::relay::cascade::cascade_json_str(tag, "/cascade/resolution") {
                feat.resolution = Some(res);
            }
        }
    }
    // 异步任务等未先行调用 calculate_relay_cost 的路径：提交时刻锁定模型的时段折扣快照，防跨时段结算漂移
    // 此处无计费规则：按单值口径锁定，同时写入 Seedance 2 全分辨率快照，由结算时 calculate_relay_cost 按单价命中档位取值
    if feat.locked_site_discount.is_none() || feat.locked_global_discount.is_none() {
        if let Some(m) = db_model.filter(|m| crate::models::discount_schedule_enabled(&m.discount_schedule)) {
            let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
            let ((site, global), snap) = m.billing_discounts_now(site_tz.as_ref(), None);
            feat.locked_site_discount = Some(site);
            feat.locked_global_discount = Some(global);
            feat.locked_resolution_discounts = Some(snap);
        }
    }
    let has_video_val: i64 = if feat.has_video { 1 } else { 0 };
    let billing_features_json: Option<String> = serde_json::to_string(&feat).ok();
    let prompt_for_log = usage.context_input_tokens();

    // 发往真实渠道且发生模型/渠道映射时，把实际发往上游的模型 ID 永久落地 plugin_tag.upstream_model（不受上下文开关影响）：
    // 优先取本跳上游请求体，关闭上下文或 URL 路径型模型时回落与发送同源的 router 映射（HA 切渠按本跳渠道重算）
    let mapped_upstream = (channel_id > 0)
        .then(|| {
            upstream_req_content
                .as_deref()
                .and_then(extract_upstream_model_from_req)
                .unwrap_or_else(|| {
                    crate::relay::router::resolve_model_with_features(channel, model_name, db_model, &feat).0
                })
        })
        .filter(|m| !m.is_empty() && m != model_name);

    // request_content 与 upstream_req_content 已在各中继入口源头完成 sanitize_base64 脱敏；
    // req_content 延后至确定 is_freeze 后再决策（HA 异步任务关闭上下文时在途暂存，终态原子清空），upstream_req_content 保持原开关
    let upstream_req = (enable_log > 0).then_some(upstream_req_content).flatten();

    let resp_content = if enable_log == 0 && category == "聊天" {
        // 关闭上下文记录的聊天类型：仅保留 usage 统计；失败时保留响应体以便排错
        if let Some(ref text) = response_content {
            crate::relay::usage_extractor::extract_usage_json_string(text).or_else(|| {
                if status_code != 200 {
                    Some(sanitize_base64(text))
                } else {
                    Some("[]".to_string())
                }
            })
        } else {
            None
        }
    } else {
        // 视频/图片/其他类别，或已开启上下文记录：完整保留响应体
        response_content.map(|t| sanitize_base64(&t))
    };
    if status_code == 200 {
        if let Some(ref text) = resp_content {
            state
                .download_signer
                .record_urls_from_text(&token.user_id, text);
        }
    }

    // 直接复用已水合 Channel 的 base_url/api_key（含 HA 子配 / preset / volc 覆盖）
    let (system_endpoint, upstream_ep) = if endpoint.contains('|') {
        let parts: Vec<&str> = endpoint.splitn(2, '|').collect();
        (parts[0], parts[1])
    } else {
        (endpoint, endpoint)
    };

    let mut final_endpoint = upstream_ep.to_string();
    if !final_endpoint.starts_with("http") && !channel.base_url.is_empty() {
        final_endpoint = join_url(&channel.base_url, &final_endpoint);
    }
    if !channel.api_key.is_empty() {
        final_endpoint = crate::relay::forward::mask_key_in_string(&final_endpoint, &channel.api_key);
    }
    if !final_endpoint.starts_with("http") {
        if let Some(log_id) = pending_log_id {
            if let Ok(Some(prev)) = sqlx::query_scalar::<_, String>(
                &state
                    .db
                    .format_query("SELECT COALESCE(upstream_url, '') FROM logs WHERE id = ?"),
            )
            .bind(log_id)
            .fetch_optional(&state.db.pool)
            .await
            {
                if prev.starts_with("http") {
                    final_endpoint = prev;
                }
            }
        }
    }

    // 从响应体自动提取异步任务 ID（复用 response_formatter::extract_async_task_id 统一逻辑）
    // 提前解析提取，用于判断当前是否为异步任务预扣冻结阶段
    let task_id = resp_content
        .as_deref()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
        .map(|v| crate::relay::response_formatter::extract_async_task_id(&v))
        .unwrap_or_default();

    // 异步任务预扣冻结判定：任务 ID 非空且计费详情中包含“冻结”
    let is_freeze = !task_id.is_empty() && billing_detail.as_deref().is_some_and(|d| d.contains("冻结"));
    // 关闭上下文的 HA 异步冻结任务：在途暂存 request_content 并打 "rc_tmp" 标记（终态结案时清空），upstream_req_content 仍不存
    let temp_req_ctx = enable_log == 0 && is_freeze && is_ha == 1 && request_content.is_some();
    let requested_image_refs = if receipt_merchant > 0 {
        request_image_refs(request_content.as_deref())
    } else { None };
    let req_content = (enable_log > 0 || temp_req_ctx).then_some(request_content.as_deref()).flatten().map(Cow::Borrowed);
    let owned_plugin_tag =
        super::log::attach_plugin_tag_fields(plugin_tag, temp_req_ctx, mapped_upstream.as_deref());
    let effective_plugin_tag = owned_plugin_tag.as_deref().or(plugin_tag);

    let (settled_cost, _apply_balance) = crate::money::settlement_delta(cost, pre_deducted);
    let payer_user_id = match super::team_wallet::resolve_payer_user_id(
        &state.db,
        &token.user_id,
        token.team_id,
    )
    .await {
        Ok(payer) => payer,
        Err(error) => {
            tracing::warn!("[RelayUsage] 无法定位付款人，结算保留待处理: {}", error);
            return false;
        }
    };
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let tz = crate::api::date_helper::resolve_user_timedisplay_name(&state.db, &token.user_id).await;

    if !is_freeze && (200..400).contains(&status_code) {
        crate::money::append_settlement_note(state, &mut billing_detail, settled_cost, pre_deducted).await;
    }

    let db_post_response = if is_freeze {
        resp_content.clone()
    } else {
        None
    };

    let final_action_type = super::log::log_action_type(
        db_model,
        hint_category
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .or_else(|| (!category.is_empty()).then_some(category.as_str()))
            .unwrap_or_else(|| action_type_from_path(system_endpoint).unwrap_or("其它")),
    )
    .to_string();

    let is_zero_output_intercepted = !is_freeze
        && settled_cost <= 0.0
        && billing_detail
            .as_deref()
            .is_some_and(|d| d.starts_with("[安全拦截("));
    let is_failed_call = !(200..400).contains(&status_code)
        || db_error_msg.is_some()
        || is_zero_output_intercepted;

    // 事务外预先读取上游配置额度统计口径，并按需零查库计算模型调用原价与供站官方基准价，
    // 避免在持有 logs + users 行锁的 tx 内发起 SELECT billing_rules；默认全折后价且非供站时 0 开销。
    let config_quota_mode = if !is_failed_call && !is_freeze && !channel.is_self_hosting() {
        match channel_config_id.filter(|&id| id > 0) {
            Some(cid) => crate::relay::router::get_config_quota_billing_mode(&state.db, cid).await,
            None => crate::models::channel_quota::QUOTA_BILLING_MODE_DISCOUNTED,
        }
    } else {
        crate::models::channel_quota::QUOTA_BILLING_MODE_DISCOUNTED
    };
    let need_quota_original = !is_failed_call
        && !is_freeze
        && !channel.is_self_hosting()
        && (token.quota_billing_mode == crate::models::channel_quota::QUOTA_BILLING_MODE_ORIGINAL
            || (channel_id > 0
                && channel.quota_billing_mode
                    == crate::models::channel_quota::QUOTA_BILLING_MODE_ORIGINAL)
            || config_quota_mode == crate::models::channel_quota::QUOTA_BILLING_MODE_ORIGINAL);
    let need_supply_base = !is_failed_call && !is_freeze && channel.is_site_supply_hosting();
    let (quota_original_cost, supply_official_base_cost) = if need_quota_original || need_supply_base
    {
        let mut rule_cache = None;
        let resolved_rule = match passed_db_rule {
            Some(r) => Some(r),
            None => super::get_model_billing_rule(state, db_model, &mut rule_cache).await,
        };
        let orig = if need_quota_original {
            crate::relay::pricing::compute_cost(db_model, resolved_rule, &usage, 1.0, &feat).0
        } else {
            0.0
        };
        // 若触发聊天缓存命中改写，供站成本仍按上游真实用量核算
        let supply_base = if need_supply_base {
            match feat.real_usage.as_ref() {
                Some(real_u) => {
                    crate::relay::pricing::compute_cost(db_model, resolved_rule, real_u, 1.0, &feat)
                        .0
                }
                None if need_quota_original => orig,
                None => {
                    crate::relay::pricing::compute_cost(db_model, resolved_rule, &usage, 1.0, &feat)
                        .0
                }
            }
        } else {
            0.0
        };
        (orig, supply_base)
    } else {
        (0.0, 0.0)
    };

    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
    let mut prepared = PreparedBill {
        user_id: Cow::Borrowed(&token.user_id), token_id: token.id, team_id: token.team_id,
        model_name: Cow::Borrowed(model_name), pending_log_id, original_prepayment,
        pre_deducted, pre_deduct_gift, prompt_for_log, completion: usage.completion, cached: usage.cached,
        cost, settled_cost, status_code, latency_ms, is_stream, is_freeze, channel_id, channel_config_id, is_ha,
        system_endpoint: Cow::Borrowed(system_endpoint), final_endpoint, final_action_type, billing_pid,
        db_error_msg: db_error_msg.map(Cow::Borrowed), req_content, resp_content, db_post_response, upstream_req,
        billing_detail, task_id, billing_features_json, plugin_tag: effective_plugin_tag.map(Cow::Borrowed),
        cascade_key_elided: false,
        accepted_poll_route: None,
        upstream_request_id, has_video_val, requested_image_refs, image_ref_count: feat.image_ref_count,
        hosting_mode: Cow::Borrowed(&channel.hosting_mode),
        hosting_account_id: channel.hosting_account_id,
        hosting_provider_uid: channel.hosting_owner_uid.as_deref().map(Cow::Borrowed),
        hosting_locked_rate: channel.effective_hosting_locked_rate(),
        supply_official_base_cost, quota_original_cost,
        quota_modes: (token.quota_billing_mode, channel.quota_billing_mode, config_quota_mode),
        forward_eid: ctx.forward_eid.map(str::to_owned),
        locked_merchant: feat.locked_merchant, settlement_price: feat.merchant_settlement_price,
        payer_user_id, tz, site_tz: Cow::Borrowed(site_tz.as_ref()),
    };
    #[cfg(feature = "commercial_plugins")]
    let receipt = if receipt_merchant > 0 && status_code == 200 && db_error_msg.is_none()
        && cost.is_finite() && cost >= 0.0 && cost == settled_cost
        && (is_freeze || (prepared.locked_merchant.is_some() && prepared.settlement_price.is_some()))
    {
        let original_tag = prepared.plugin_tag.take();
        let result = async {
            let log_id = pending_log_id.ok_or_else(|| sqlx::Error::Protocol("merchant billing receipt missing source log".into()))?;
            let (receipt_tag, cascade_key) = super::billing_receipt::redact_cascade_key(original_tag.as_deref())?;
            prepared.plugin_tag = receipt_tag.map(Cow::Owned);
            prepared.cascade_key_elided = cascade_key.is_some();
            if let Some((route, model)) = accepted_route.filter(|_| is_freeze) {
                prepared.accepted_poll_route = Some(crate::relay::task::seal_accepted_poll_route(
                    state, log_id, receipt_merchant, &token.user_id, token.id, channel,
                    channel_config_id, route, model, &prepared.task_id, original_tag.as_deref(),
                )?);
            }
            let serialized = serde_json::to_string(&prepared).map_err(|_| sqlx::Error::Protocol("merchant billing receipt serialization failed".into()))?;
            let check = super::billing_receipt::ReceiptChecks {
                cascade_key: cascade_key.as_deref(),
                requested_image_refs,
                image_ref_count: prepared.image_ref_count,
            };
            super::billing_receipt::publish(state, log_id, receipt_merchant, &token.user_id, token.id,
                channel_id, channel_config_id.unwrap_or(0), original_prepayment.0, original_prepayment.1, &serialized, check).await
        }.await;
        prepared.plugin_tag = original_tag;
        prepared.cascade_key_elided = false;
        match result {
            Ok(receipt) => Some(receipt),
            Err(error) => {
                tracing::warn!(?pending_log_id, %error, "[RelayUsage] 商户结果回执未保存，保留预扣待核对");
                crate::relay::save_merchant_upstream_request_id(state, pending_log_id, receipt_merchant, prepared.upstream_request_id.as_deref()).await;
                crate::relay::mark_merchant_submission_uncertain(state, pending_log_id, receipt_merchant, MERCHANT_SETTLEMENT_REVIEW_REASON).await;
                if let Some(log_id) = pending_log_id { state.in_flight_logs.remove(&log_id); }
                return false;
            }
        }
    } else { None };
    #[cfg(not(feature = "commercial_plugins"))]
    let receipt = { let _ = accepted_route; None };
    let committed = apply_prepared_bill(state, Some(token), prepared, dispatch_evidence, receipt, request_content.as_deref()).await;
    if let Some(m) = db_model.filter(|_| committed) {
        crate::relay::model_last_used::record_model_used(m.id);
    }
    if receipt.is_some() && !committed {
        crate::relay::mark_merchant_submission_uncertain(
            state, pending_log_id, receipt_merchant, "商户结算待核对：结果回执已保存，等待恢复记账",
        ).await;
    }
    committed
}

fn request_image_refs(request: Option<&str>) -> Option<i32> {
    let body = serde_json::from_str::<serde_json::Value>(request?).ok()?;
    crate::relay::usage_extractor::extract_request_features(&body).image_ref_count
}

#[cfg(feature = "commercial_plugins")]
pub(super) fn verify_merchant_image_refs(
    stored: &serde_json::Value, model_mid: &str, requested: Option<i32>, actual: Option<i32>,
) -> Result<(), sqlx::Error> {
    if requested.is_some_and(|count| actual.is_none_or(|actual| actual < count)) {
        let rule = super::prepay::frozen_merchant_rule(stored, model_mid)?;
        if rule.rule.billing_type == "requests" && rule.rule.billing_rule == "image_resolution_io" {
            return Err(sqlx::Error::Protocol("merchant: reference image count below request".into()));
        }
    }
    Ok(())
}

/// Fully prepared billing input, after response validation, pricing and the
/// normal log-content policy. A replay starts here without re-routing or pricing.
#[cfg_attr(feature = "commercial_plugins", derive(serde::Serialize, serde::Deserialize))]
struct PreparedBill<'a> {
    user_id: Cow<'a, str>,
    token_id: i64,
    team_id: i64,
    model_name: Cow<'a, str>,
    pending_log_id: Option<i64>,
    original_prepayment: (f64, f64),
    pre_deducted: f64,
    pre_deduct_gift: f64,
    prompt_for_log: i32,
    completion: i32,
    cached: i32,
    cost: f64,
    settled_cost: f64,
    status_code: u16,
    latency_ms: u32,
    is_stream: i64,
    is_freeze: bool,
    channel_id: i64,
    channel_config_id: Option<i64>,
    is_ha: i64,
    system_endpoint: Cow<'a, str>,
    final_endpoint: String,
    final_action_type: String,
    billing_pid: Option<String>,
    db_error_msg: Option<Cow<'a, str>>,
    req_content: Option<Cow<'a, str>>,
    resp_content: Option<String>,
    db_post_response: Option<String>,
    upstream_req: Option<String>,
    billing_detail: Option<String>,
    task_id: String,
    billing_features_json: Option<String>,
    plugin_tag: Option<Cow<'a, str>>,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    cascade_key_elided: bool,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    accepted_poll_route: Option<String>,
    // Keep the selected hosting route on the receipt for transaction replay.
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    hosting_mode: Cow<'a, str>,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    hosting_account_id: Option<i64>,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    hosting_provider_uid: Option<Cow<'a, str>>,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    hosting_locked_rate: Option<f64>,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    supply_official_base_cost: f64,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    quota_original_cost: f64,
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    quota_modes: (i64, i64, i64),
    #[cfg_attr(feature = "commercial_plugins", serde(default))]
    forward_eid: Option<String>,
    upstream_request_id: Option<String>,
    has_video_val: i64,
    requested_image_refs: Option<i32>,
    image_ref_count: Option<i32>,
    locked_merchant: Option<crate::relay::usage_extractor::LockedMerchantPricing>,
    settlement_price: Option<crate::relay::usage_extractor::MerchantSettlementPrice>,
    payer_user_id: String,
    tz: String,
    site_tz: Cow<'a, str>,
}

async fn apply_prepared_bill(
    state: &Arc<crate::AppState>, live_token: Option<&crate::models::ApiToken>, prepared: PreparedBill<'_>,
    dispatch_evidence: crate::relay::ha::DispatchEvidence, receipt: Option<uuid::Uuid>, original_request: Option<&str>,
) -> bool {
    let PreparedBill {
        user_id, token_id, team_id, model_name, pending_log_id, original_prepayment,
        pre_deducted, pre_deduct_gift, prompt_for_log, completion, cached, cost, settled_cost,
        status_code, latency_ms, is_stream, is_freeze, channel_id, channel_config_id, is_ha,
        system_endpoint, final_endpoint, final_action_type, billing_pid, db_error_msg, req_content,
        resp_content, db_post_response, upstream_req, billing_detail, task_id,
        billing_features_json, plugin_tag, cascade_key_elided, accepted_poll_route, upstream_request_id, has_video_val, requested_image_refs,
        image_ref_count, locked_merchant, settlement_price, payer_user_id, tz, site_tz,
        hosting_mode, hosting_account_id, hosting_provider_uid, hosting_locked_rate, supply_official_base_cost, quota_original_cost, quota_modes, forward_eid,
    } = prepared;
    let user_id = user_id.as_ref();
    let model_name = model_name.as_ref();
    let system_endpoint = system_endpoint.as_ref();
    let db_error_msg = db_error_msg.as_deref();
    let plugin_tag = plugin_tag.as_deref();
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = (receipt, original_request, requested_image_refs, image_ref_count, settlement_price, cascade_key_elided, accepted_poll_route);

    let mut observed_merchant_id: Option<i64> = None;
    let init_log_gift = super::team_wallet::settled_gift_amount(
        0.0,
        settled_cost,
        pre_deduct_gift,
        0.0,
        is_freeze,
    );

    use crate::models::channel::HOSTING_MODE_SELF;
    #[cfg(feature = "commercial_plugins")]
    use crate::models::channel::HOSTING_MODE_SUPPLY;

    let owner_tz = if team_id > 0 {
        Some(
            crate::relay::relay_settings::get_cached_user_timedisplay(&state.db, &payer_user_id)
                .await,
        )
    } else {
        None
    };

    let res: Result<(), sqlx::Error> = async {
        let _wallet_permit =
            super::team_wallet::acquire_user_wallet_permit(&payer_user_id, None).await?;
        // 【高并发防误退重试】针对瞬时连接池排队或网络抖动，对无内存副作用的第一阶段（开启事务 + logs CAS 落库）
        // 做最多 3 次阶梯退避重试（100ms -> 300ms -> 800ms），避免流式/同步响应已交付客户端后因瞬时 DB 抖动误触发预扣退款。
        let mut backoffs = [100u64, 300, 800].into_iter();
        let (mut tx, commission_log_id, pre_card_held, merchant_id) = loop {
            let step: Result<_, sqlx::Error> = async {
                let mut tx = state.db.pool.begin().await?;
                #[cfg(feature = "commercial_plugins")]
                sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
                #[cfg(feature = "commercial_plugins")]
                if live_token.is_none() && receipt.is_some() {
                    sqlx::query("SET LOCAL lock_timeout = '2s'").execute(&mut *tx).await?;
                    sqlx::query("SET LOCAL statement_timeout = '10s'").execute(&mut *tx).await?;
                }
                #[cfg(feature = "commercial_plugins")]
                crate::api::users::lock_user_lifecycle(&mut tx, user_id, true).await.map_err(|error| {
                    tracing::warn!("[RelayUsage] 获取用户生命周期锁失败，保留资金等待核对: {:?}", error);
                    sqlx::Error::Protocol("user_lifecycle_lock_failed".into())
                })?;

                #[cfg(feature = "commercial_plugins")]
                let mut restored_tag = None;
                if let Some(log_id) = pending_log_id {
                    #[cfg(feature = "commercial_plugins")]
                    {
                        let row: Option<(String, f64, f64, i64, Option<i64>, Option<String>, bool, String, Option<String>)> = sqlx::query_as(
                            "SELECT l.user_id, l.cost, l.pre_deduct_gift, l.merchant_id, l.token_id, \
                             l.billing_features, (l.mc_quota_reservation_version <> 0 OR l.mc_image_ref_conflict <> 0), COALESCE(l.model_mid, ''), l.plugin_tag \
                             FROM logs l WHERE l.id = $1 AND l.status_code = 0 AND l.is_completed = 0 FOR UPDATE OF l",
                        ).bind(log_id).fetch_optional(&mut *tx).await?;
                        let Some((source_user, frozen_cost, frozen_gift, merchant_id, stored_token_id, features, has_version, model_mid, frozen_tag)) = row else {
                            return Err(sqlx::Error::Protocol("pending_cas_miss".into()));
                        };
                        let polling: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1)")
                            .bind(log_id).fetch_one(&mut *tx).await.map_err(|_| sqlx::Error::Protocol("pending_cas_miss".into()))?;
                        if polling { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); }
                        if merchant_id != 0 || receipt.is_some() {
                            super::billing_receipt::validate(&mut tx, log_id, receipt).await?;
                            if cascade_key_elided {
                                restored_tag = Some(super::billing_receipt::restore_cascade_key(frozen_tag.as_deref(), plugin_tag)?);
                            }
                        }
                        if merchant_id != 0 {
                            let valid = merchant_id > 0 && super::prepay::validate_merchant_prepayment(frozen_cost, frozen_gift).is_ok()
                                && source_user == user_id && frozen_cost == original_prepayment.0 && frozen_gift == original_prepayment.1
                                && stored_token_id.unwrap_or(0) == token_id;
                            if !valid { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); }
                            if (200..400).contains(&status_code) {
                                let stored: serde_json::Value = serde_json::from_str(features.as_deref().unwrap_or(""))
                                    .map_err(|e| sqlx::Error::Protocol(format!("merchant snapshot: {e}")))?;
                                let applicable_tag = restored_tag.as_deref().or(plugin_tag).unwrap_or("");
                                let cascade_pricing = crate::relay::cascade::merchant_cascade_pricing_from_tag(applicable_tag)?;
                                if stored.get("locked_cascade_pricing").filter(|value| !value.is_null()) != cascade_pricing.as_ref() {
                                    return Err(sqlx::Error::Protocol("merchant cascade: pricing snapshot mismatch".into()));
                                }
                                let requested_image_refs = if receipt.is_some() { requested_image_refs } else { request_image_refs(original_request) };
                                verify_merchant_image_refs(&stored, &model_mid, requested_image_refs, image_ref_count)?;
                            }
                            let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
                                .bind(user_id).fetch_optional(&mut *tx).await?;
                            if owner != Some(merchant_id) { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); }
                        } else {
                            if source_user != user_id { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); }
                            if status_code >= 400 && (frozen_cost != original_prepayment.0 || frozen_gift != original_prepayment.1) {
                                return Err(sqlx::Error::Protocol("pending_cas_miss".into()));
                            }
                            let has_evidence: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM mc_profit_events WHERE source_log_id = $1) OR EXISTS(SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1) OR EXISTS(SELECT 1 FROM mc_ark_settlements WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1))")
                                .bind(log_id).fetch_one(&mut *tx).await?;
                            let has_snapshot = crate::relay::usage_extractor::has_merchant_snapshot_evidence(features.as_deref());
                            if has_evidence || has_version || has_snapshot { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); }
                        }
                    }
                    #[cfg(not(feature = "commercial_plugins"))]
                    {
                        let row: Option<(i64, f64, f64)> = sqlx::query_as("SELECT merchant_id, cost, pre_deduct_gift FROM logs WHERE id = $1 FOR UPDATE")
                            .bind(log_id).fetch_optional(&mut *tx).await?;
                        let Some((merchant, frozen_cost, frozen_gift)) = row else { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); };
                        if merchant != 0 || (status_code >= 400 && (frozen_cost != original_prepayment.0 || frozen_gift != original_prepayment.1)) { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); }
                    }
                }

                #[cfg(feature = "commercial_plugins")]
                let plugin_tag = restored_tag.as_deref().or(plugin_tag);

                // 【倒序写入第一阶段：大日志落库与 CAS 防重校验】
                // 在持有 users 行锁之前，先完成耗时的大文本 UPDATE logs（PostgreSQL TOAST 耗时 20ms）。
                // 此时锁定的仅是 logs 表当前行主键，完全不占 users 表行锁，并发请求互不阻塞！
                // CAS status_code=0：避免孤儿清理/启动恢复已关单后退款后又被结算扣费覆盖
                let (commission_log_id, pre_card_held, merchant_id): (i64, Option<(f64, f64, i64)>, i64) =
                    if let Some(log_id) = pending_log_id {
                        let (voucher, coupon, count, merchant_id): (f64, f64, i64, i64) = sqlx::query_as(&state.db.format_query(
                            "UPDATE logs SET channel_id = ?, model = ?, \
                             prompt_tokens = ?, completion_tokens = ?, cached_tokens = ?, \
                             cost = ?, status_code = ?, endpoint = ?, error_message = ?, latency_ms = ?, \
                             request_content = ?, response_content = ?, post_response = ?, upstream_url = ?, \
                             upstream_req_content = ?, billing_detail = ?, \
                             task_id = CASE WHEN COALESCE(task_id, '') <> '' THEN task_id WHEN ? = '' OR ? IS NULL THEN task_id ELSE ? END, \
                             action_type = ?, billing_pid = COALESCE(?, billing_pid), forward_eid = COALESCE(?, forward_eid), \
                             billing_features = CASE WHEN merchant_id > 0 THEN (COALESCE(?, '{}')::jsonb || jsonb_build_object('locked_merchant', billing_features::jsonb->'locked_merchant', 'locked_merchant_rule', billing_features::jsonb->'locked_merchant_rule', 'locked_cascade_pricing', billing_features::jsonb->'locked_cascade_pricing'))::text ELSE ? END, pre_deduct_gift = ?, is_completed = ?, \
                             channel_config_id = ?, is_ha = ?, \
                             plugin_tag = CASE WHEN ? = '' THEN plugin_tag ELSE ? END, \
                             upstream_request_id = CASE WHEN ? = '' OR ? IS NULL THEN upstream_request_id ELSE ? END, \
                             has_video = ?, \
                             hosting_mode = ?, hosting_account_id = ?, hosting_provider_uid = ?, hosting_locked_discount = ? \
                             WHERE id = ? AND status_code = 0 AND CASE WHEN merchant_id = 0 THEN TRUE ELSE jsonb_typeof(billing_features::jsonb->'locked_merchant') = 'object' END \
                             RETURNING COALESCE(pre_deduct_voucher, 0), COALESCE(coupon_deduct, 0), COALESCE(voucher_count_deduct, 0), merchant_id",
                        ))
                        .bind(channel_id)
                        .bind(model_name)
                        .bind(prompt_for_log)
                        .bind(completion)
                        .bind(cached)
                        .bind(settled_cost)
                        .bind(status_code as i32)
                        .bind(system_endpoint)
                        .bind(db_error_msg)
                        .bind(latency_ms as i32)
                        .bind(&req_content)
                        .bind(&resp_content)
                        .bind(&db_post_response)
                        .bind(&final_endpoint)
                        .bind(&upstream_req)
                        .bind(&billing_detail)
                        .bind(&task_id).bind(&task_id).bind(&task_id)
                        .bind(&final_action_type)
                        .bind(&billing_pid)
                        .bind(forward_eid.as_deref())
                        .bind(&billing_features_json)
                        .bind(&billing_features_json)
                        .bind(init_log_gift)
                        .bind(if is_freeze { 0i64 } else { 1i64 })  // is_completed: 冻结任务=0(待结算), 同步请求=1(已完成)
                        .bind(channel_config_id)
                        .bind(is_ha)
                        .bind(plugin_tag.unwrap_or(""))
                        .bind(plugin_tag.unwrap_or(""))
                        .bind(&upstream_request_id).bind(&upstream_request_id).bind(&upstream_request_id)
                        .bind(has_video_val)
                        .bind(hosting_mode.as_ref())
                        .bind(hosting_account_id)
                        .bind(hosting_provider_uid.as_deref().unwrap_or(""))
                        .bind(hosting_locked_rate)
                        .bind(log_id)
                        .fetch_optional(&mut *tx)
                        .await?
                        .ok_or_else(|| sqlx::Error::Protocol("pending_cas_miss".into()))?;
                        (log_id, Some((voucher, coupon, count)), merchant_id)
                    } else {
                        let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1")
                            .bind(user_id).fetch_optional(&mut *tx).await?;
                        if owner.is_some_and(|merchant_id| merchant_id != 0) || (cfg!(feature = "commercial_plugins") && owner.is_none()) {
                            return Err(sqlx::Error::Protocol("pending_cas_miss".into()));
                        }
                        let fb_prefix = if !final_action_type.is_empty() && final_action_type != "聊天" { "tsk_" } else { "log_" };
                        let fallback_log_id = format!("{}{}", fb_prefix, ulid::Ulid::new().to_string().to_lowercase());
                        let log_id = sqlx::query_scalar::<_, i64>(&state.db.format_query(
                            "INSERT INTO logs (log_id, user_id, channel_id, token_id, team_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, status_code, endpoint, error_message, latency_ms, request_content, response_content, post_response, is_stream, upstream_url, upstream_req_content, billing_detail, task_id, action_type, billing_pid, forward_eid, billing_features, pre_deduct_gift, plugin_tag, is_completed, channel_config_id, is_ha, upstream_request_id, has_video, hosting_mode, hosting_account_id, hosting_provider_uid, hosting_locked_discount) \
                             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
                        ))
                        .bind(&fallback_log_id)
                        .bind(user_id)
                        .bind(channel_id)
                        .bind(token_id)
                        .bind(team_id.max(0))
                        .bind(model_name)
                        .bind(prompt_for_log)
                        .bind(completion)
                        .bind(cached)
                        .bind(settled_cost)
                        .bind(status_code as i32)
                        .bind(system_endpoint)
                        .bind(db_error_msg)
                        .bind(latency_ms as i32)
                        .bind(&req_content)
                        .bind(&resp_content)
                        .bind(&db_post_response)
                        .bind(is_stream)
                        .bind(&final_endpoint)
                        .bind(&upstream_req)
                        .bind(&billing_detail)
                        .bind(&task_id)
                        .bind(&final_action_type)
                        .bind(&billing_pid)
                        .bind(forward_eid.as_deref())
                        .bind(&billing_features_json)
                        .bind(init_log_gift)
                        .bind(plugin_tag.unwrap_or(""))
                        .bind(if is_freeze { 0i64 } else { 1i64 })  // is_completed: 冻结任务=0(待结算), 同步请求=1(已完成)
                        .bind(channel_config_id)
                        .bind(is_ha)
                        .bind(&upstream_request_id)
                        .bind(has_video_val)
                        .bind(hosting_mode.as_ref())
                        .bind(hosting_account_id)
                        .bind(hosting_provider_uid.as_deref().unwrap_or(""))
                        .bind(hosting_locked_rate)
                        .fetch_one(&mut *tx)
                        .await?;
                        (log_id, None, 0)
                    };
                #[cfg(feature = "commercial_plugins")]
                if pending_log_id.is_some() && merchant_id == 0 {
                    let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
                        .bind(user_id).fetch_optional(&mut *tx).await?;
                    if owner != Some(0) { return Err(sqlx::Error::Protocol("pending_cas_miss".into())); }
                }
                Ok((tx, commission_log_id, pre_card_held, merchant_id))
            }
            .await;

            match step {
                Ok(v) => break v,
                Err(e) => {
                    let no_compensation = matches!(&e, sqlx::Error::Protocol(m) if m == "pending_cas_miss" || m == "user_lifecycle_lock_failed");
                    let Some(ms) = (!no_compensation).then(|| backoffs.next()).flatten() else {
                        return Err(e);
                    };
                    crate::relay_debug!("[RelayUsage] 结算第一阶段瞬时失败，{}ms 后重试: {:?}", ms, e);
                    tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                }
            }
        };

        observed_merchant_id = Some(merchant_id);
        #[cfg(feature = "commercial_plugins")]
        if is_freeze {
            // Claim only from prepared raw acceptance evidence; the persisted
            // client-facing task ID is not upstream ownership evidence. Keep
            // claim, accepted log and funds atomic in this transaction.
            crate::relay::ark_task_ownership::commit_recorded_acceptance(&mut tx, commission_log_id).await
                .map_err(|error| sqlx::Error::Protocol(format!("Ark acceptance claim: {error}")))?;
        }
        // Async acceptance converts the estimate in this transaction. Terminal
        // settlement retains the existing amount-delta/refund contract. A failure
        // without acceptance evidence keeps the prepayment for review.
        let durable_channel = super::log::durable_channel_request(&mut tx, commission_log_id).await?.is_some();
        if durable_channel && !is_freeze && !(200..400).contains(&status_code) {
            if merchant_id == 0 || dispatch_evidence.proves_failure() {
                // Direct failure paths outside HaAttempt retain the same full
                // refund contract as direct HA; merchant release needs evidence.
                super::log::release_durable_channel(&mut tx, commission_log_id).await?;
            }
            let released: bool = sqlx::query_scalar("SELECT state = 3 FROM channel_quota_reservation_attempts WHERE log_id = $1 ORDER BY attempt_no DESC LIMIT 1")
                .bind(commission_log_id).fetch_one(&mut *tx).await?;
            if !released { return Err(sqlx::Error::Protocol("durable channel failure requires acceptance evidence".into())); }
        }

        if merchant_id != 0 && (!cost.is_finite() || cost < 0.0 || cost != settled_cost) {
            return Err(sqlx::Error::Protocol("pending_cas_miss".into()));
        }
        if merchant_id != 0 && (team_id != 0 || pre_card_held != Some((0.0, 0.0, 0)) || (is_freeze && settled_cost != pre_deducted)) {
            return Err(sqlx::Error::Protocol("merchant: invalid card holds or frozen amount".into()));
        }
        #[cfg(feature = "plugin_comfyui")]
        if merchant_id != 0 && !is_freeze && !(200..400).contains(&status_code) {
            let linked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM comfyui_request_queue q LEFT JOIN comfyui_jobs j ON j.queue_id = q.id WHERE q.log_id = $1 OR j.log_id = $1) OR EXISTS (SELECT 1 FROM comfyui_jobs j WHERE j.log_id = $1)")
                .bind(commission_log_id).fetch_one(&mut *tx).await?;
            if linked { return Err(sqlx::Error::Protocol("merchant: comfyui task may have been accepted".into())); }
        }
        let is_zero_output_intercepted = !is_freeze
            && settled_cost <= 0.0
            && billing_detail.as_deref().is_some_and(|d| d.starts_with("[安全拦截("));
        let is_failed_call = !(200..400).contains(&status_code)
            || db_error_msg.is_some() || is_zero_output_intercepted;
        let usage_count_inc = i64::from(!is_failed_call);
        #[cfg(feature = "commercial_plugins")]
        let quota_revisions = if merchant_id > 0 && usage_count_inc > 0 {
            Some(super::log::verify_merchant_quota_timezones(&mut tx, user_id, &tz, site_tz.as_ref(), token_id > 0, channel_id > 0 || channel_config_id.unwrap_or(0) > 0).await?)
        } else { None };
        #[cfg(not(feature = "commercial_plugins"))]
        let quota_revisions: Option<(Option<i64>, Option<i64>)> = None;
        #[cfg(feature = "commercial_plugins")]
        if merchant_id != 0 {
            // 商户不使用按次卡券；预扣与失败沿用原冻结额。
            let (token_amount, _, _) = resolve_billing_quota_amounts(
                is_freeze, is_failed_call, hosting_mode == HOSTING_MODE_SELF, false,
                settled_cost, settled_cost, quota_original_cost, quota_modes.0, quota_modes.1, quota_modes.2,
            );
            crate::relay::merchant_reservation::convert_with_count(&mut tx, commission_log_id, user_id, merchant_id, token_id, pre_deducted, token_amount, &tz, usage_count_inc).await
                .map_err(|e| sqlx::Error::Protocol(format!("merchant reservation conversion: {e}")))?;
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_gift_paid: Option<f64> = None;
        #[cfg(feature = "commercial_plugins")]
        if merchant_id != 0 && !is_freeze && (200..400).contains(&status_code) {
            let price = settlement_price.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: settlement price missing".into()))?;
            let expected = locked_merchant.as_ref().ok_or_else(|| sqlx::Error::Protocol("merchant: settlement snapshot missing".into()))?;
            let stored: String = sqlx::query_scalar("SELECT billing_features FROM logs WHERE id = $1")
                .bind(commission_log_id).fetch_one(&mut *tx).await?;
            let stored: serde_json::Value = serde_json::from_str(&stored).map_err(|e| sqlx::Error::Protocol(format!("merchant snapshot: {e}")))?;
            let snapshot = super::prepay::frozen_merchant_snapshot(&stored, merchant_id)?
                .ok_or_else(|| sqlx::Error::Protocol("merchant: settlement snapshot missing".into()))?;
            crate::api::plugins::merchant_center::pricing::validate_settlement_price(&snapshot, expected, price, settled_cost, pre_card_held.map(|(v, c, _)| (v, c)), &stored)
                .map_err(|e| sqlx::Error::Protocol(format!("merchant price: {e}")))?;
            merchant_gift_paid = Some(crate::api::plugins::merchant_center::profits::accrue_log_profit(
                &mut tx, commission_log_id, price.charge, price.base_cost, pre_deducted, pre_deduct_gift,
            ).await.map_err(|e| sqlx::Error::Protocol(format!("merchant profit: {e}")))?);
        }
        #[cfg(feature = "commercial_plugins")]
        if merchant_id != 0 && !is_freeze && !(200..400).contains(&status_code) {
            if settled_cost != 0.0 { return Err(sqlx::Error::Protocol("merchant: failed request has nonzero charge".into())); }
            merchant_gift_paid = Some(0.0);
        }
        #[cfg(not(feature = "commercial_plugins"))]
        if merchant_id != 0 {
            return Err(sqlx::Error::Protocol("merchant pricing unavailable".into()));
        }

        if durable_channel && is_freeze {
            super::log::finish_durable_channel(&mut tx, commission_log_id, channel_id, channel_config_id.unwrap_or(0), settled_cost).await?;
        }
        let (may_have_voucher, may_have_coupon) = if merchant_id != 0 {
            (false, false)
        } else {
            crate::relay::relay_settings::get_cached_user_card_flags(&payer_user_id)
                .unwrap_or((true, true))
        };
        let (pre_voucher, pre_coupon, pre_count) = pre_card_held.unwrap_or((0.0, 0.0, 0));

        // ── 按次模型卡券结算/退还分支（最高优先级，按次抵扣不计模型定价与金额配额；任何失败/报错/0产出安全拦截均退回次数）──
        let mut effective_cost = settled_cost;
        let mut used_count_voucher = false;
        let mut need_wallet_settle = false;
        if is_failed_call && pre_count > 0 {
            effective_cost = 0.0;
            crate::relay::voucher::release_holds(
                &state.db,
                &mut tx,
                &payer_user_id,
                commission_log_id,
            )
            .await?;
            #[cfg(feature = "commercial_plugins")]
            crate::api::plugins::marketing_membership::billing::refund_coupon_prepay(
                state,
                &mut tx,
                &payer_user_id,
                commission_log_id,
            )
            .await?;
            let fail_detail = match billing_detail.as_deref().filter(|_| is_zero_output_intercepted)
            {
                Some(d) => format!("{} | 失败，模型按次卡券已退回: 1次", d),
                None => "失败，模型按次卡券已退回: 1次".to_string(),
            };
            sqlx::query(&state.db.format_query(
                "UPDATE logs SET cost = 0.0, voucher_count_deduct = 0, billing_detail = ? WHERE id = ?",
            ))
            .bind(&fail_detail)
            .bind(commission_log_id)
            .execute(&mut *tx)
            .await?;
        } else if let Some(v_name) = if !is_failed_call && hosting_mode != HOSTING_MODE_SELF {
            if pre_count > 0 {
                #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
                let mut name = crate::relay::voucher::count_hold_voucher_name(
                    &state.db,
                    &mut tx,
                    commission_log_id,
                )
                .await?;
                #[cfg(feature = "commercial_plugins")]
                if name.is_none() {
                    name =
                        crate::api::plugins::marketing_membership::billing::count_hold_coupon_name(
                            state,
                            &mut tx,
                            commission_log_id,
                        )
                        .await?;
                }
                Some(name.unwrap_or_default())
            } else if commission_log_id > 0
                && pre_deducted <= 0.0
                && pre_voucher <= 0.0
                && pre_coupon <= 0.0
            {
                #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
                let mut held = if may_have_voucher {
                    crate::relay::voucher::try_hold_count_for_log(
                        &state.db,
                        &mut tx,
                        &payer_user_id,
                        commission_log_id,
                        model_name,
                    )
                    .await?
                } else {
                    None
                };
                #[cfg(feature = "commercial_plugins")]
                if held.is_none() && may_have_coupon {
                    held = crate::api::plugins::marketing_membership::billing::try_hold_count_coupon_for_log(
                        state,
                        &mut tx,
                        &payer_user_id,
                        commission_log_id,
                        model_name,
                    )
                    .await?;
                }
                held
            } else {
                None
            }
        } else {
            None
        } {
            effective_cost = 0.0;
            used_count_voucher = true;
            let count_detail = format_count_voucher_detail(
                Some(v_name.as_str()),
                billing_detail.as_deref(),
                is_freeze,
            );
            sqlx::query(&state.db.format_query(
                "UPDATE logs SET cost = 0.0, pre_deduct_gift = 0.0, pre_deduct_voucher = 0.0, coupon_deduct = 0.0, \
                 voucher_count_deduct = 1, billing_detail = ? WHERE id = ?",
            ))
            .bind(&count_detail)
            .bind(commission_log_id)
            .execute(&mut *tx)
            .await?;
        } else {
            need_wallet_settle = settled_cost > 0.0 || pre_deducted > 0.0;
        }

        if need_wallet_settle {
            // 【倒序写入第三阶段：付款人钱包扣减/退补（锁持有时间压缩至 0.3ms 极速放锁）】
            // 卡券在预扣时已优先占用。冻结（异步受理）原样沿用预扣持仓，终态结算再调到实付；
            // 其余结清（成功或失败 0 元）在这里把卡券调到应付：多占的退回卡券，不足的继续占用，钱包只结卡券之外的部分。
            let (voucher_final, voucher_held) = if is_freeze {
                (pre_voucher, pre_voucher)
            } else if commission_log_id > 0 && (pre_voucher > 0.0 || may_have_voucher) {
                crate::relay::voucher::retarget_for_log(
                    &state.db,
                    &mut tx,
                    &payer_user_id,
                    commission_log_id,
                    model_name,
                    settled_cost,
                )
                .await?
            } else {
                (0.0, 0.0)
            };
            let (settled_rest, pre_rest, _) = crate::money::wallet_leg(
                settled_cost,
                pre_deducted,
                voucher_final,
                voucher_held,
            );
            #[cfg(feature = "commercial_plugins")]
            let (coupon_final, coupon_held) = if is_freeze {
                (pre_coupon, pre_coupon)
            } else if commission_log_id > 0 && (pre_coupon > 0.0 || may_have_coupon) {
                crate::api::plugins::marketing_membership::billing::retarget_for_log(
                    state,
                    &mut tx,
                    &payer_user_id,
                    commission_log_id,
                    model_name,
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
            let prepared_commission = if team_id > 0 || hosting_mode == HOSTING_MODE_SELF {
                None
            } else {
                crate::services::affiliate::prepare_consumption_commission(
                    &state.db,
                    &mut tx,
                    &payer_user_id,
                    wallet_settled,
                    pre_wallet_rest,
                    pre_deduct_gift,
                    is_freeze,
                )
                .await
                .map_err(|e| sqlx::Error::Protocol(format!("commission: {e}")))?
            };
            #[cfg(feature = "commercial_plugins")]
            if let Some(gift_paid) = merchant_gift_paid {
                super::log::settle_merchant_wallet(&mut tx, user_id, pre_deducted, pre_deduct_gift, wallet_settled, gift_paid, prepared_commission.as_ref()).await?;
            } else {
                super::team_wallet::apply_wallet_settlement(&mut tx, &payer_user_id, wallet_apply, wallet_settled, pre_deduct_gift, is_freeze, (commission_log_id, init_log_gift), prepared_commission.as_ref()).await?;
            }
            #[cfg(not(feature = "commercial_plugins"))]
            super::team_wallet::apply_wallet_settlement(&mut tx, &payer_user_id, wallet_apply, wallet_settled, pre_deduct_gift, is_freeze, (commission_log_id, init_log_gift), prepared_commission.as_ref()).await?;
            if let Some(award) = prepared_commission.as_ref().and_then(|p| p.award.as_ref()) {
                crate::services::affiliate::credit_consumption_commission(
                    &state.db,
                    &mut tx,
                    &payer_user_id,
                    &format!("log:{commission_log_id}"),
                    award,
                )
                .await
                .map_err(|e| sqlx::Error::Protocol(format!("commission: {e}")))?;
            }
        }

        #[cfg(feature = "commercial_plugins")]
        if let Some(gift_paid) = merchant_gift_paid {
            sqlx::query("UPDATE logs SET pre_deduct_gift = $1 WHERE id = $2 AND merchant_id = $3")
                .bind(gift_paid).bind(commission_log_id).bind(merchant_id).execute(&mut *tx).await?;
        }
        let (token_quota_cost, channel_quota_cost, config_quota_cost) = resolve_billing_quota_amounts(
            is_freeze, is_failed_call, hosting_mode == HOSTING_MODE_SELF, used_count_voucher,
            effective_cost, settled_cost, quota_original_cost, quota_modes.0, quota_modes.1, quota_modes.2,
        );
        if merchant_id > 0 && !is_freeze && [token_quota_cost, channel_quota_cost, config_quota_cost].iter().any(|cost| *cost != effective_cost) {
            save_quota_split(&mut tx, commission_log_id, [token_quota_cost, channel_quota_cost, config_quota_cost], None).await?;
        }
        if durable_channel && !is_freeze && (200..400).contains(&status_code) {
            super::log::finish_durable_channel_amounts(&mut tx, commission_log_id, channel_id, channel_config_id.unwrap_or(0), channel_quota_cost, config_quota_cost).await?;
        }
        if !durable_channel {
            crate::relay::channel_quota::consume_channel_in_tx(&state.db, &mut tx, channel_id, channel_quota_cost, site_tz.as_ref()).await?;
            if let Some(id) = channel_config_id {
                crate::relay::channel_quota::consume_config_in_tx(&state.db, &mut tx, id, config_quota_cost, site_tz.as_ref()).await?;
            }
        }
        let direct_durable_acceptance = merchant_id == 0 && durable_channel && is_freeze;
        if direct_durable_acceptance && token_id > 0 {
            // Persist before publishing the task; delayed token pipeline events
            // could otherwise arrive after a cross-period terminal refund.
            if effective_cost > 0.0 {
                crate::relay::token_quota::consume_db_only(&state.db, &mut tx, token_id, effective_cost, usage_count_inc, &tz).await?;
            } else {
                sqlx::query("UPDATE api_tokens SET usage_used = usage_used + $2 WHERE id = $1")
                    .bind(token_id).bind(usage_count_inc).execute(&mut *tx).await?;
            }
        }
            if (merchant_id > 0 || (durable_channel && is_freeze)) && usage_count_inc > 0 {
                capture_acceptance_quota_snapshot(
                    &mut tx, commission_log_id, token_id, channel_id, channel_config_id.unwrap_or(0),
                    &tz, site_tz.as_ref(), quota_revisions.unwrap_or((None,None)), if is_freeze { "async" } else { "sync" },
                ).await?;
            }

        #[cfg(feature = "commercial_plugins")]
        if let Some(receipt) = receipt {
            super::billing_receipt::acknowledge(&mut tx, commission_log_id, receipt, accepted_poll_route.as_deref()).await?;
        }
        // 【接口托管供站 1:1 积分双轨结算】仅同步/流式成功终态触发（异步任务在 task/settle.rs 终态触发）；
        // 严格排在 logs → users 锁之后，保持全局加锁有序杜绝死锁；按 log_id 唯一约束幂等防重。
        #[cfg(feature = "commercial_plugins")]
        if !is_failed_call && !is_freeze && hosting_mode == HOSTING_MODE_SUPPLY {
            if let (Some(acc_id), Some(provider_uid), Some(locked_disc)) = (
                hosting_account_id,
                hosting_provider_uid.as_deref(),
                hosting_locked_rate,
            ) {
                let resp_bytes = resp_content.as_deref().map(str::len).unwrap_or(0);
                crate::api::plugins::api_hosting::settlement::settle_site_supply_in_tx(
                    state,
                    &mut tx,
                    crate::api::plugins::api_hosting::settlement::SupplySettleInput {
                        log_id: commission_log_id,
                        account_id: acc_id,
                        provider_user_id: provider_uid,
                        model_id: model_name,
                        category: &final_action_type,
                        official_base_cost: supply_official_base_cost,
                        locked_discount: locked_disc,
                        caller_paid_cost: effective_cost,
                        completion_tokens: i64::from(completion),
                        response_bytes: resp_bytes,
                        site_tz: &site_tz,
                    },
                )
                .await?;
            }
        }
        #[cfg(not(feature = "commercial_plugins"))]
        let _ = supply_official_base_cost;

        let quota_ev = if merchant_id == 0 && !direct_durable_acceptance {
            let token = live_token.ok_or_else(|| sqlx::Error::Protocol("direct billing requires live token".into()))?;
            Some(crate::relay::token_quota::consume_mem(state, token, token_quota_cost, usage_count_inc, &tz, pending_log_id))
        } else { None };
        let member_ev = if let Some(ref owner_tz) = owner_tz {
            super::team_wallet::settle_member_mem(
                team_id,
                user_id,
                effective_cost,
                owner_tz,
                pending_log_id,
            )
        } else {
            None
        };
        if let Err(e) = tx.commit().await {
            if let Some(ev) = quota_ev {
                state.quota_memory.apply_refund_with_count(token_id, ev.amount, ev.usage_count);
            }
            if let Some(ref ev) = member_ev {
                super::team_wallet::apply_member_refund_mem(ev.team_id, &ev.user_id, ev.amount);
            }
            return Err(e);
        }
        drop(_wallet_permit);
        super::team_wallet::consume_member_flush(&state.db, member_ev).await;
        if let Some(ev) = quota_ev {
            crate::relay::token_quota::consume_flush(state, ev).await;
        } else if merchant_id > 0 || direct_durable_acceptance {
            // Durable conversion already persisted amount/count. A concurrent
            // reset can evict and rehydrate a slot containing this conversion;
            // adding again would double-count it. Drop this log's hold before
            // evicting, so subsequent DB-based checks do not also see our hold.
            state.quota_memory.release_for_log(pending_log_id);
            state.quota_memory.invalidate_token(token_id);
        }
        let sync_exhausted_cfg = (config_quota_cost > 0.0
            && (!durable_channel || (!is_freeze && (200..400).contains(&status_code))))
            .then(|| channel_config_id.filter(|&id| id > 0))
            .flatten()
            .filter(|&cid| {
                crate::relay::channel_quota::should_sync_config_after_consume(
                    cid,
                    config_quota_cost,
                )
            });
        crate::relay::router::invalidate_channel_cache();
        crate::relay::router::invalidate_channel_configs_cache();
        crate::relay::channel_quota::release_for_log(pending_log_id);
        if let Some(cid) = sync_exhausted_cfg {
            crate::relay::channel_quota::sync_config_quota_bindings(state, cid).await;
        }
        Ok(())
    }
    .await;
    let committed = match (&res, pending_log_id, receipt) {
        #[cfg(feature = "commercial_plugins")]
        (Err(_), Some(log_id), Some(receipt)) => {
            // A different worker may have applied the same receipt or the
            // database may have committed before its acknowledgement was lost.
            let applied = matches!(super::billing_receipt::applied(state, log_id, receipt).await, Ok(true));
            if applied {
                state.quota_memory.invalidate_token(token_id);
                crate::relay::router::invalidate_channel_cache();
                crate::relay::router::invalidate_channel_configs_cache();
            }
            applied
        }
        (result, _, _) => result.is_ok(),
    };
    if let Err(e) = res {
        if !committed { tracing::warn!("[RelayUsage] 记录使用日志失败: {:?}", e); }
        // 上游成功但商户结算失败时保留预扣，避免上游已产生费用后自动退款。
        // CAS 未命中说明他处已关单/退款，禁止再补偿
        let no_compensation = receipt.is_some() || matches!(&e, sqlx::Error::Protocol(m) if m == "pending_cas_miss" || m == "user_lifecycle_lock_failed");
        // The request ID in a failed transaction rolls back. A frozen merchant
        // snapshot also supplies the owner when the transaction could not begin.
        if let Some(merchant_id) = observed_merchant_id.or_else(|| locked_merchant.as_ref().map(|pricing| pricing.merchant_id)).filter(|id| *id > 0) {
            crate::relay::save_merchant_upstream_request_id(
                state, pending_log_id, merchant_id, upstream_request_id.as_deref(),
            ).await;
        }
        if !no_compensation {
            const DETAIL: &str = "计费落库失败，预扣费已退回";
            if let Some(log_id) = pending_log_id {
                let protect = observed_merchant_id.is_none() || (200..400).contains(&status_code);
                let _ = super::log::close_pending_preserving_reservations(state, log_id, 500, DETAIL, DETAIL, protect, super::log::PendingCloseProof::Unknown).await;
            } else if pre_deducted > 0.0 {
                if let Err(e) = refund_wallet_sql(
                    &state.db.pool,
                    &payer_user_id,
                    pre_deducted,
                    pre_deduct_gift,
                    0.0,
                )
                .await
                {
                    tracing::warn!(
                        "[BillCompensate] 无 pending 日志钱包退款失败 payer={} amount={:.6}: {:?}",
                        payer_user_id,
                        pre_deducted,
                        e
                    );
                }
            }
        }
    } else if crate::money::round_money(cost) > 0.0 {
        crate::services::notification::spawn_low_balance_check_throttled(state, &payer_user_id);
    }
    if let Some(log_id) = pending_log_id {
        state.in_flight_logs.remove(&log_id);
        if committed {
            state.quota_memory.release_for_log(Some(log_id));
            super::team_wallet::release_member_for_log(Some(log_id));
            crate::relay::channel_quota::release_for_log(Some(log_id));
        }
    }
    committed
}

/// Process one persisted result without invoking an upstream API or running pricing again.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn recover_billing_receipt(state: &Arc<crate::AppState>) -> Result<bool, sqlx::Error> {
    let Some(claimed) = super::billing_receipt::claim(state).await? else {
        return Ok(false);
    };
    let log_id = claimed.log_id();
    let (receipt, payload) = match claimed.open(&state.config.encryption_key) {
        Ok(data) => data,
        Err(error) => {
            tracing::warn!(log_id, %error, "[RelayUsage] 商户结果回执无法认证，保留待核对");
            return Ok(true);
        }
    };
    let Ok(prepared) = serde_json::from_str::<PreparedBill<'_>>(&payload) else {
        tracing::warn!(log_id, "[RelayUsage] 商户结果回执格式无效，保留待核对");
        return Ok(true);
    };
    if prepared.pending_log_id != Some(log_id) || prepared.team_id != 0
        || prepared.user_id.as_ref() != prepared.payer_user_id.as_str()
        || prepared.status_code != 200 || prepared.db_error_msg.is_some()
    {
        tracing::warn!(log_id, "[RelayUsage] 商户结果回执身份无效，保留待核对");
        return Ok(true);
    }
    let _ = apply_prepared_bill(
        state, None, prepared, crate::relay::ha::DispatchEvidence::Unknown, Some(receipt), None,
    ).await;
    Ok(true)
}

/// 组装模型按次卡券计费明细文案（保留渠道映射或素材转换后缀，冻结态含“冻结”关键字供异步轮询识别）
pub fn format_count_voucher_detail(
    voucher_name: Option<&str>,
    orig_detail: Option<&str>,
    is_freeze: bool,
) -> String {
    let name_tag = match voucher_name.map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => format!(" [{}]", n),
        None => String::new(),
    };
    let mut out = if is_freeze {
        format!("异步任务处理中(模型按次卡券预扣冻结: 1次{})", name_tag)
    } else {
        format!("模型按次卡券抵扣: 1次{} (按次使用，不计模型定价)", name_tag)
    };
    if let Some(orig) = orig_detail {
        for part in orig.split(" | ").skip(1) {
            if part.starts_with("渠道映射")
                || part.starts_with("模型映射")
                || part.starts_with("分辨率映射")
                || part.starts_with("素材转换")
                || part.starts_with("上游素材转换")
            {
                out.push_str(" | ");
                out.push_str(part);
            }
        }
    }
    out
}

/// One snapshot writer for normal acceptance and crash recovery. The caller
/// already converted quota under token/target locks in the same transaction.
async fn capture_acceptance_quota_snapshot(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, token: i64, channel: i64, config: i64,
    user_tz: &str, site_tz: &str, revisions: (Option<i64>,Option<i64>), origin: &str,
) -> Result<(),sqlx::Error> {
    let (day,week,month)=crate::models::quota_period_keys(user_tz);
    let captured: Option<i64> = sqlx::query_scalar(
        "INSERT INTO mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id, \
                     token_day, token_week, token_month, channel_day, channel_week, channel_month, config_day, config_week, config_month, \
                     token_timezone, site_timezone, config_reset_hour, config_reset_minute, config_reset_cooldown, token_timezone_revision, site_timezone_revision, config_reset_revision, settlement_origin, \
                     token_total_epoch, token_daily_epoch, token_weekly_epoch, token_monthly_epoch, channel_total_epoch, channel_daily_epoch, channel_weekly_epoch, channel_monthly_epoch, config_total_epoch, config_daily_epoch, config_weekly_epoch, config_monthly_epoch, token_usage_epoch) \
                     SELECT $1, $2, $3, $4, $10::text, $11::text, $12::text, \
                     c.last_reset_day, c.last_reset_week, c.last_reset_month, p.last_reset_day, p.last_reset_week, p.last_reset_month, \
                     $5, $6, p.daily_reset_hour, p.daily_reset_minute, p.daily_reset_cooldown_minutes, $7, $8, p.mc_quota_reset_revision, $9, \
                     t.mc_total_epoch, t.mc_daily_epoch, t.mc_weekly_epoch, t.mc_monthly_epoch, c.mc_total_epoch, c.mc_daily_epoch, c.mc_weekly_epoch, c.mc_monthly_epoch, p.mc_total_epoch, p.mc_daily_epoch, p.mc_weekly_epoch, p.mc_monthly_epoch, t.mc_usage_epoch \
                     FROM (SELECT 1) seed LEFT JOIN api_tokens t ON t.id = $2 AND $2 > 0 \
                     LEFT JOIN channels c ON c.id = $3 AND $3 > 0 LEFT JOIN channel_configs p ON p.id = $4 AND $4 > 0 \
                     WHERE ($2 = 0 OR (t.id IS NOT NULL AND t.last_reset_day IS NOT NULL AND t.last_reset_week IS NOT NULL AND t.last_reset_month IS NOT NULL)) \
                     AND ($3 = 0 OR (c.id IS NOT NULL AND c.last_reset_day IS NOT NULL AND c.last_reset_week IS NOT NULL AND c.last_reset_month IS NOT NULL)) \
                     AND ($4 = 0 OR (p.id IS NOT NULL AND p.last_reset_day IS NOT NULL AND p.last_reset_week IS NOT NULL AND p.last_reset_month IS NOT NULL)) \
                     ON CONFLICT (log_id) DO NOTHING RETURNING log_id"
    ).bind(log_id).bind(token.max(0)).bind(channel.max(0)).bind(config.max(0)).bind(user_tz).bind(site_tz)
        .bind(revisions.0).bind(revisions.1).bind(origin).bind(day).bind(week).bind(month)
        .fetch_optional(&mut **tx).await?;
    if captured.is_none() { return Err(sqlx::Error::Protocol("quota acceptance snapshot already exists or targets missing".into())); }
    Ok(())
}

/// Copernicus supplies the dedicated acceptance tag and ORIGINAL response from
/// bound persistent acceptance evidence (decrypt before calling). Never replay a
/// BillRecord/Model/Features: original pending money and pricing are the SSOT.
/// Caller must rollback on error, commit on success, then invalidate token and
/// routing caches. This function never sends upstream or changes wallet money.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn recover_ark_frozen_acceptance(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, intent_id: i64,
    acceptance_tag: &str, raw_response: &str,
) -> Result<i64,sqlx::Error> {
    let fail=|message:&str| sqlx::Error::Protocol(format!("Ark frozen acceptance: {message}"));
    let isolation:String=sqlx::query_scalar("SELECT current_setting('transaction_isolation')").fetch_one(&mut **tx).await?;
    if isolation!="read committed" { return Err(fail("READ COMMITTED required")); }
    let (log_id,config,task):(i64,i64,String)=sqlx::query_as("SELECT i.source_log_id,i.channel_config_id,e.task_id FROM mc_ark_submission_intents i JOIN mc_ark_acceptance_evidence e ON e.intent_id=i.id WHERE i.id=$1 AND i.state IN ('prepared','accepted')")
        .bind(intent_id).fetch_one(&mut **tx).await?;
    #[derive(sqlx::FromRow)]
    struct Frozen {
        user_id:String, merchant_id:i64, token_id:Option<i64>, channel_id:i64, channel_config_id:Option<i64>,
        cost:f64, pre_deduct_gift:f64, billing_features:Option<String>, model_mid:String,
        billing_detail:Option<String>, plugin_tag:Option<String>, task_id:String, status_code:i64, is_completed:i64,
        team_id:i64, pre_deduct_voucher:f64, coupon_deduct:f64, voucher_count_deduct:i64,
    }
    let l:Frozen=sqlx::query_as("SELECT user_id,merchant_id,token_id,channel_id,channel_config_id,cost,pre_deduct_gift,billing_features,COALESCE(model_mid,'') model_mid,billing_detail,plugin_tag,COALESCE(task_id,'') task_id,status_code,is_completed,COALESCE(team_id,0) team_id,COALESCE(pre_deduct_voucher,0) pre_deduct_voucher,COALESCE(coupon_deduct,0) coupon_deduct,COALESCE(voucher_count_deduct,0) voucher_count_deduct FROM logs WHERE id=$1 FOR UPDATE")
        .bind(log_id).fetch_one(&mut **tx).await?;
    let tag:serde_json::Value=serde_json::from_str(acceptance_tag).map_err(|_|fail("invalid bound tag"))?;
    let response:serde_json::Value=serde_json::from_str(raw_response).map_err(|_|fail("invalid original response"))?;
    if task.is_empty() || crate::relay::response_formatter::extract_async_task_id(&response)!=task
        || tag.get("upstream_task").and_then(|v|v.as_str())!=Some(task.as_str())
        || l.channel_config_id!=Some(config) || l.is_completed!=0 {
        return Err(fail("acceptance identity mismatch"));
    }
    let expected = expected_ark_acceptance_tag(l.plugin_tag.as_deref(), &task)?;
    if tag != expected { return Err(fail("acceptance tag differs from frozen association")); }
    // Both normal billing and task settlement recognize an async freeze by a
    // gateway task ID plus the freeze marker; recovery preserves both verbatim.
    if !l.billing_detail.as_deref().is_some_and(|v|v.contains("冻结")) {
        return Err(fail("frozen detail required"));
    }
    // video PendingLog stores a gateway ID only for fast-response/cascade.
    // Ordinary acceptance legitimately has no pending task_id and uses the real
    // upstream ID. Never manufacture a gateway for a frozen cascade association.
    let original:serde_json::Value=serde_json::from_str(l.plugin_tag.as_deref().filter(|v|!v.is_empty()).unwrap_or("{}")).map_err(|_|fail("original tag invalid"))?;
    if l.task_id.trim().is_empty() && original.get("cascade").is_some() { return Err(fail("cascade gateway task missing")); }
    let accepted_task = if l.task_id.trim().is_empty() { task.as_str() } else { l.task_id.as_str() };
    if l.status_code==200 {
        let existing:serde_json::Value=serde_json::from_str(l.plugin_tag.as_deref().unwrap_or("")).map_err(|_|fail("accepted tag missing"))?;
        if existing.get("upstream_task").and_then(|v|v.as_str())!=Some(task.as_str()) { return Err(fail("accepted task differs")); }
        crate::relay::ark_task_ownership::commit_recorded_acceptance(tx,log_id).await.map_err(|e|fail(&e.to_string()))?;
        return Ok(log_id);
    }
    if l.status_code!=0 || l.team_id!=0 || l.pre_deduct_voucher!=0.0 || l.coupon_deduct!=0.0 || l.voucher_count_deduct!=0
        || !l.billing_detail.as_deref().is_some_and(|v|v.contains("冻结")) {
        return Err(fail("original frozen prepayment required"));
    }
    super::prepay::validate_merchant_prepayment(l.cost,l.pre_deduct_gift)?;
    let owner:Option<(i64,Option<String>,i64)>=sqlx::query_as("SELECT merchant_id,timezone,mc_quota_timezone_revision FROM users WHERE id=$1 FOR UPDATE")
        .bind(&l.user_id).fetch_optional(&mut **tx).await?;
    let Some((merchant,zone,user_revision))=owner else { return Err(fail("user missing")); };
    if merchant!=l.merchant_id { return Err(fail("owner changed")); }
    let user_tz=crate::time_system::resolve_user_end_timedisplay(None,zone.as_deref());
    let (settings,site_revision):(String,i64)=sqlx::query_as("SELECT value,mc_quota_site_revision FROM settings WHERE key='site_settings' FOR SHARE").fetch_one(&mut **tx).await?;
    let settings:crate::models::SiteSettings=serde_json::from_str(&settings).map_err(|_|fail("site settings invalid"))?;
    let site_tz=crate::time_system::try_iana_timezone_name(&settings.default_timezone).ok_or_else(||fail("site timezone invalid"))?;
    let token=l.token_id.unwrap_or(0);
    if merchant>0 {
        let features:serde_json::Value=serde_json::from_str(l.billing_features.as_deref().unwrap_or("")).map_err(|_|fail("frozen features missing"))?;
        super::prepay::frozen_merchant_snapshot(&features,merchant)?.ok_or_else(||fail("frozen merchant pricing missing"))?;
        super::prepay::frozen_merchant_rule(&features,&l.model_mid)?;
        crate::relay::merchant_reservation::convert_with_count(tx,log_id,&l.user_id,merchant,token,l.cost,l.cost,user_tz.name(),1).await.map_err(|e|fail(&e.to_string()))?;
    } else {
        crate::relay::token_quota::consume_merchant_with_count_db_only(tx,token,l.cost,1,user_tz.name()).await?;
    }
    if !super::log::finish_durable_channel(tx,log_id,l.channel_id,config,l.cost).await? { return Err(fail("original channel reservation missing")); }
    capture_acceptance_quota_snapshot(tx,log_id,token,l.channel_id,config,user_tz.name(),&site_tz,(Some(user_revision),Some(site_revision)),"async").await?;
    sqlx::query("UPDATE logs SET status_code=200,is_completed=0,plugin_tag=$2,post_response=$3,response_content=$3,task_id=$4,error_message=NULL WHERE id=$1 AND status_code=0 AND is_completed=0")
        .bind(log_id).bind(acceptance_tag).bind(raw_response).bind(accepted_task).execute(&mut **tx).await?;
    crate::relay::ark_task_ownership::commit_recorded_acceptance(tx,log_id).await.map_err(|e|fail(&e.to_string()))?;
    Ok(log_id)
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn expected_ark_acceptance_tag(original: Option<&str>, task: &str) -> Result<serde_json::Value,sqlx::Error> {
    let fail=||sqlx::Error::Protocol("Ark frozen association invalid".into());
    let original:serde_json::Value=serde_json::from_str(original.filter(|v|!v.is_empty()).unwrap_or("{}")).map_err(|_|fail())?;
    if !original.is_object() || task.trim().is_empty() { return Err(fail()); }
    // Existing acceptance IDs cannot be rebound, but cascade's other frozen
    // fields remain untouched when its known s1_task_id association is added.
    for existing in [original.get("upstream_task"),original.pointer("/cascade/s1_task_id")].into_iter().flatten() {
        if existing.as_str()!=Some(task) { return Err(fail()); }
    }
    let cascade=original.get("cascade").is_some();
    let mut tag=Some(original.to_string());
    crate::relay::forward::remember_upstream_task(&mut tag,task);
    if cascade { crate::relay::cascade::cascade_remember_s1(&mut tag,task); }
    serde_json::from_str(tag.as_deref().ok_or_else(fail)?).map_err(|_|fail())
}

/// Persist only independently priced quota targets; historical logs share the wallet charge.
pub(crate) async fn save_quota_split(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64, targets: [f64; 3], held: Option<f64>,
) -> Result<(), sqlx::Error> {
    let (original, supplemental) = match held {
        Some(amount) => (targets.map(|target| target.min(amount)), targets.map(|target| crate::money::round_money((target - amount).max(0.0)))),
        None => (targets, [0.0; 3]),
    };
    sqlx::query("UPDATE logs SET billing_features = jsonb_set(billing_features::jsonb, '{settled_quota_split}', $2)::text WHERE id = $1")
        .bind(log_id).bind(serde_json::json!([original, supplemental])).execute(&mut **tx).await?;
    Ok(())
}
