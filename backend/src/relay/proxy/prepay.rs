/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::error::{AppError, AppResult};
use crate::models::{ApiToken, Channel};
use crate::AppState;
use std::sync::Arc;

#[derive(Clone, Copy)]
pub(crate) struct AuthorizedTokenScope<'a> {
    #[cfg(feature = "commercial_plugins")]
    pub ips: &'a str,
    #[cfg(feature = "commercial_plugins")]
    pub only_playground: i64,
    #[cfg(feature = "commercial_plugins")]
    pub only_playground_2026: i64,
    #[cfg(feature = "commercial_plugins")]
    pub mcp: bool,
    #[cfg(feature = "commercial_plugins")]
    pub mobile: bool,
    #[cfg(not(feature = "commercial_plugins"))]
    marker: std::marker::PhantomData<&'a ()>,
}

impl<'a> From<&'a ApiToken> for AuthorizedTokenScope<'a> {
    fn from(token: &'a ApiToken) -> Self {
        #[cfg(feature = "commercial_plugins")]
        { Self { ips: &token.allowed_ips, only_playground: token.only_playground, only_playground_2026: token.only_playground_2026,
            mcp: crate::api::tokens::is_mcp_token(&token.name), mobile: crate::api::tokens::is_mobile_app_token(&token.name, token.only_playground_2026) } }
        #[cfg(not(feature = "commercial_plugins"))]
        { let _ = token; Self { marker: std::marker::PhantomData } }
    }
}

#[cfg(test)]
pub(crate) fn unrestricted_test_scope() -> AuthorizedTokenScope<'static> {
    #[cfg(feature = "commercial_plugins")]
    { AuthorizedTokenScope { ips: "", only_playground: 0, only_playground_2026: 0, mcp: false, mobile: false } }
    #[cfg(not(feature = "commercial_plugins"))]
    { AuthorizedTokenScope { marker: std::marker::PhantomData } }
}

#[cfg(feature = "commercial_plugins")]
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct LockedMerchantRule {
    pub model_mid: String,
    pub rule: crate::models::BillingRule,
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn frozen_merchant_rule(value: &serde_json::Value, model_mid: &str) -> Result<LockedMerchantRule, sqlx::Error> {
    let value = value.get("locked_merchant_rule").filter(|v| !v.is_null())
        .ok_or_else(|| sqlx::Error::Protocol("merchant rule snapshot: missing".into()))?;
    let snapshot: LockedMerchantRule = serde_json::from_value(value.clone())
        .map_err(|e| sqlx::Error::Protocol(format!("merchant rule snapshot: {e}")))?;
    if model_mid.is_empty() || snapshot.model_mid != model_mid || snapshot.rule.id <= 0 || snapshot.rule.is_active != 1
        || !crate::api::plugins::merchant_center::pricing::merchant_rule_supported(&snapshot.rule.billing_type, &snapshot.rule.billing_rule)
        || crate::api::plugins::merchant_center::pricing::validate_merchant_rule_config(&snapshot.rule).is_err()
        || !snapshot.rule.applied_multiplier.is_finite() || snapshot.rule.applied_multiplier <= 0.0 {
        return Err(sqlx::Error::Protocol("merchant rule snapshot: invalid".into()));
    }
    Ok(snapshot)
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn frozen_merchant_snapshot(value: &serde_json::Value, merchant_id: i64) -> Result<Option<crate::relay::usage_extractor::LockedMerchantPricing>, sqlx::Error> {
    let Some(value) = value.get("locked_merchant").filter(|v| !v.is_null()) else { return Ok(None) };
    let snapshot: crate::relay::usage_extractor::LockedMerchantPricing = serde_json::from_value(value.clone())
        .map_err(|e| sqlx::Error::Protocol(format!("merchant snapshot: {e}")))?;
    if merchant_id <= 0 || snapshot.merchant_id != merchant_id || !snapshot.ratio.is_finite() || snapshot.ratio <= 0.0 || !snapshot.cost_discount.is_finite()
        || snapshot.cost_discount < 0.0 || snapshot.ratio < snapshot.cost_discount {
        return Err(sqlx::Error::Protocol("merchant snapshot: invalid pricing".into()));
    }
    Ok(Some(snapshot))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn validate_merchant_prepayment(cost: f64, gift: f64) -> Result<(), sqlx::Error> {
    if !cost.is_finite() || !gift.is_finite() || cost < 0.0 || gift < 0.0 || gift > cost
        || !crate::money::round_money(cost).is_finite() || !crate::money::round_money(gift).is_finite()
        || crate::money::round_money(cost) != cost || crate::money::round_money(gift) != gift {
        return Err(sqlx::Error::Protocol("merchant snapshot: invalid prepayment".into()));
    }
    Ok(())
}

async fn close_unfunded_merchant_prelog(state: &Arc<AppState>, user_id: &str, merchant_id: i64, log_id: Option<i64>, status_code: i64, error: &str) {
    let Some(log_id) = log_id else { return };
    let closed: Result<Option<i64>, _> = sqlx::query_scalar(
        "UPDATE logs SET status_code = $5, error_message = $1, billing_detail = '预扣失败，未冻结', is_completed = 1 \
         WHERE id = $2 AND user_id = $3 AND merchant_id = $4 AND status_code = 0 AND is_completed = 0 \
         AND cost = 0 AND pre_deduct_gift = 0 AND COALESCE(pre_deduct_voucher, 0) = 0 AND COALESCE(coupon_deduct, 0) = 0 AND COALESCE(voucher_count_deduct, 0) = 0 \
         AND COALESCE(billing_features, '') = '' RETURNING id",
    ).bind(error).bind(log_id).bind(user_id).bind(merchant_id).bind(status_code).fetch_optional(&state.db.pool).await;
    if matches!(closed, Ok(Some(_))) {
        state.in_flight_logs.remove(&log_id);
        state.quota_memory.release_for_log(Some(log_id));
        crate::relay::channel_quota::release_for_log(Some(log_id));
    }
    else { tracing::warn!("[PreDeduct] 商户未冻结日志无法安全关闭 日志ID={}", log_id); }
}

/// 事务化预扣费：全局对齐加锁顺序（先 logs 后 users，再模型卡券、会员面值），彻底杜绝与结算/退款事务死锁；
/// 持有 users 锁后极速完成扣除并立即 commit（无卡券用户锁持有时间 < 0.3ms）。
/// 保证崩溃后孤儿清理/启动恢复可按日志退款（避免「钱包已扣、日志 cost=0」）。
/// 预扣先由本模型可用卡券承担（模型卡券 → 会员面值，占用落 holds 表），账户只冻卡券盖不住的部分；
/// 日志 `cost` 记整笔预扣，`pre_deduct_voucher` / `coupon_deduct` 记卡券承担部分，结算与退款按持仓归还卡券。
/// 返回赠送钱包实扣金额（供 `pre_deduct_gift` 落库）。
#[cfg(test)]
pub(crate) async fn pre_deduct(
    state: &Arc<AppState>, user_id: &str, model: &str, amount: f64, pending_log_id: Option<i64>,
    has_voucher: bool, has_coupon: bool, merchant_id: i64, db_model: Option<&crate::models::Model>,
) -> Result<(f64, f64), sqlx::Error> {
    pre_deduct_with_body(state, user_id, user_id, None, model, db_model, amount, pending_log_id, false, has_voucher, has_coupon, merchant_id, None, None, unrestricted_test_scope(), None).await
}

#[cfg(feature = "commercial_plugins")]
fn merchant_request_image_count_overflows(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    value.get("input_images").or_else(|| value.get("input_image_count")).or_else(|| value.get("parameters").and_then(|p| p.get("input_images")))
        .and_then(serde_json::Value::as_i64).is_some_and(|count| count > i64::from(i32::MAX))
}

#[cfg(feature = "commercial_plugins")]
fn kling_series_amount(value: &serde_json::Value) -> Option<i32> {
    if value.as_str().is_some_and(|text| text.trim().eq_ignore_ascii_case("auto")) { return None; }
    let count = value.as_i64().or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok())).or_else(|| {
        let number = value.as_f64()?;
        (number.is_finite() && number.fract() == 0.0 && number > 0.0 && number <= i32::MAX as f64).then_some(number as i64)
    })?;
    i32::try_from(count).ok().filter(|count| *count > 0)
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_kling_series_output_count(body: &serde_json::Value) -> Option<i32> {
    let kind = body.get("result_type").and_then(|value| value.as_str())?;
    if !kind.eq_ignore_ascii_case("series") { return None; }
    match body.get("series_amount") {
        None => Some(4),
        Some(value) => kling_series_amount(value),
    }
}

#[cfg(feature = "commercial_plugins")]
fn merchant_kling_series_unbillable(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    let Some(kind) = value.get("result_type").and_then(|value| value.as_str()) else { return false };
    kind.eq_ignore_ascii_case("series") && value.get("series_amount").is_some_and(|amount| kling_series_amount(amount).is_none())
}

#[cfg(feature = "commercial_plugins")]
fn merchant_request_output_count_unbillable(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    let unbillable = |count: &serde_json::Value| count.as_i64().is_none_or(|count| !(1..=100).contains(&count));
    let checks_n = value.get("messages").is_none() || value.get("size").is_some() || value.get("OutputConfig").is_some();
    value.pointer("/OutputConfig/OutputImageCount").is_some_and(unbillable)
        || checks_n && value.get("n").is_some_and(unbillable)
}

#[cfg(feature = "commercial_plugins")]
fn merchant_image_candidate_count_unbillable(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    let candidate = value.pointer("/generationConfig/candidateCount")
        .or_else(|| value.pointer("/generationConfig/candidate_count"))
        .or_else(|| value.pointer("/generation_config/candidateCount"))
        .or_else(|| value.pointer("/generation_config/candidate_count"));
    let Some(candidate) = candidate else { return false };
    let image_like = value.get("prompt").is_some() || value.get("size").is_some()
        || value.pointer("/generationConfig/responseModalities").or_else(|| value.pointer("/generation_config/responseModalities"))
            .and_then(|items| items.as_array()).is_some_and(|items| items.iter().any(|item| item.as_str().is_some_and(|text| text.eq_ignore_ascii_case("IMAGE"))));
    if !image_like { return false; }
    let Some(count) = candidate.as_i64() else { return true; };
    if !(1..=100).contains(&count) { return true; }
    match value.get("n").and_then(|count| count.as_i64()) {
        Some(n) => n != count,
        None => count != 1,
    }
}

#[cfg(feature = "commercial_plugins")]
fn merchant_sequential_image_count_unbillable(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    let n = value.get("n").and_then(|count| count.as_i64().or_else(|| count.as_str().and_then(|text| text.trim().parse().ok())));
    if n.is_some_and(|count| count > 1) { return false; }
    let max_images = value.pointer("/sequential_image_generation_options/max_images");
    if max_images.is_some_and(|count| count.as_i64() != Some(1)) { return true; }
    value.get("sequential_image_generation").and_then(|mode| mode.as_str()).is_some_and(|mode| mode.eq_ignore_ascii_case("auto"))
}

#[cfg(feature = "commercial_plugins")]
fn merchant_request_text_overflows(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false };
    value.get("input").or_else(|| value.pointer("/req_params/text")).or_else(|| value.pointer("/request/text"))
        .and_then(serde_json::Value::as_str).is_some_and(|text| text.chars().count() > i32::MAX as usize)
}

#[cfg(feature = "commercial_plugins")]
fn validate_merchant_fal_body(rule: &crate::models::BillingRule, body: Option<&str>) -> Result<(), sqlx::Error> {
    if rule.billing_type != "duration" || rule.billing_rule != "fal_ref_video" { return Ok(()); }
    let Some(body) = body else { return Ok(()); };
    let body: serde_json::Value = serde_json::from_str(body).map_err(|_| sqlx::Error::Protocol("MERCHANT_FAL_BODY_INVALID".into()))?;
    let features = crate::relay::usage_extractor::extract_request_features(&body);
    crate::api::plugins::merchant_center::pricing::merchant_fal_output_rate(rule, features.resolution.as_deref())
        .map_err(|_| sqlx::Error::Protocol("MERCHANT_FAL_RATE_UNAVAILABLE".into()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn pre_deduct_with_body(
    state: &Arc<AppState>, user_id: &str, payer_user_id: &str, token: Option<&ApiToken>, model: &str, db_model: Option<&crate::models::Model>,
    amount: f64, pending_log_id: Option<i64>, has_count_voucher: bool, has_voucher: bool, has_coupon: bool,
    merchant_id: i64, upstream_body: Option<&str>, request_content: Option<&str>, authorized_scope: AuthorizedTokenScope<'_>, selected_channel: Option<&Channel>,
) -> Result<(f64, f64), sqlx::Error> {
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = (upstream_body, request_content, authorized_scope);
    if merchant_id != 0 && token.is_some_and(|t| t.team_id > 0) {
        return Err(sqlx::Error::Protocol("merchant: team wallet unsupported".into()));
    }
    let has_card = merchant_id == 0 && (has_voucher || has_coupon);
    if merchant_id != 0 && pending_log_id.is_none() {
        return Err(sqlx::Error::Protocol("merchant: pending log required".into()));
    }
    #[cfg(feature = "commercial_plugins")]
    if merchant_id != 0 && [upstream_body, request_content].into_iter().flatten().any(merchant_request_image_count_overflows) {
        return Err(sqlx::Error::Protocol("MERCHANT_IMAGE_COUNT_UNREPRESENTABLE".into()));
    }
    #[cfg(feature = "commercial_plugins")]
    if merchant_id != 0 && [upstream_body, request_content].into_iter().flatten().any(|body| merchant_request_output_count_unbillable(body) || merchant_image_candidate_count_unbillable(body) || merchant_sequential_image_count_unbillable(body)) {
        return Err(sqlx::Error::Protocol("MERCHANT_OUTPUT_COUNT_UNBILLABLE".into()));
    }
    #[cfg(feature = "commercial_plugins")]
    if merchant_id != 0 && [upstream_body, request_content].into_iter().flatten().any(merchant_kling_series_unbillable) {
        return Err(sqlx::Error::Protocol("MERCHANT_KLING_SERIES_UNBILLABLE".into()));
    }
    #[cfg(feature = "commercial_plugins")]
    if merchant_id != 0 && [upstream_body, request_content].into_iter().flatten().any(merchant_request_text_overflows) {
        return Err(sqlx::Error::Protocol("MERCHANT_TEXT_LENGTH_UNREPRESENTABLE".into()));
    }
    let currency = if merchant_id != 0 {
        Some(crate::api::settings::get_currency_settings(state).await.currency_unit)
    } else { None };
    let freeze_detail = if pending_log_id.is_some() && (amount > 0.0 || merchant_id != 0) {
        Some(crate::money::format_freeze_note(state, amount).await)
    } else {
        None
    };
    let _wallet_permit = super::team_wallet::acquire_user_wallet_permit(
        payer_user_id,
        Some(super::team_wallet::USER_WALLET_TX_WAIT),
    )
    .await?;
    // 仅有 yid 的渠道需查库定位配置，在事务外解析，避免持锁时再次借用连接。
    let selected_channel = match selected_channel {
        Some(channel) => Some((channel.id, crate::relay::ha::resolve_log_config_id(state, channel).await.unwrap_or(0))),
        None => None,
    };
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
    #[cfg(feature = "commercial_plugins")]
    crate::api::users::lock_user_lifecycle(&mut tx, user_id, true).await?;
    #[cfg(feature = "commercial_plugins")]
    let mut amount = amount;
    #[cfg(feature = "commercial_plugins")]
    let mut merchant_features: Option<String> = None;
    #[cfg(not(feature = "commercial_plugins"))]
    let merchant_features: Option<String> = None;

    // 1. 若存在 pending 日志，先锁 logs 行（对齐全局锁顺序：先 logs 后 users，消除死锁）
    //    已冻结请求：旧测试接口可复用；生产接口拒绝重放，避免返回成功后重复下发上游。
    if let Some(log_id) = pending_log_id {
        let (existing_cost, existing_gift, stored_features, stored_merchant, stored_model, voucher_held, coupon_held, completed, stored_tag, existing_count, stored_team): (f64, f64, Option<String>, i64, String, f64, f64, i64, Option<String>, i64, i64) = sqlx::query_as(&state.db.format_query(
            "SELECT cost, pre_deduct_gift, billing_features, merchant_id, COALESCE(model_mid, ''), COALESCE(pre_deduct_voucher, 0), COALESCE(coupon_deduct, 0), is_completed, to_jsonb(logs)->>'plugin_tag', COALESCE((to_jsonb(logs)->>'voucher_count_deduct')::bigint, 0), COALESCE((to_jsonb(logs)->>'team_id')::bigint, 0) FROM logs WHERE id = ? AND user_id = ? AND status_code = 0 FOR UPDATE",
        ))
        .bind(log_id)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|_| sqlx::Error::Protocol("pre_deduct: pending log missing".into()))?;
        if stored_team != token.map_or(0, |t| t.team_id.max(0)) {
            return Err(sqlx::Error::Protocol("pre_deduct: pending team mismatch".into()));
        }
        if merchant_id != 0 {
            if existing_count != 0 { return Err(sqlx::Error::Protocol("merchant: pending log has card holds".into())); }
            if completed != 0 { return Err(sqlx::Error::Protocol("merchant: pending log already completed".into())); }
            if voucher_held != 0.0 || coupon_held != 0.0 {
                return Err(sqlx::Error::Protocol("merchant: pending log has card holds".into()));
            }
            #[cfg(feature = "commercial_plugins")]
            {
                let requested_model = model;
                let model = db_model.ok_or_else(|| sqlx::Error::Protocol("merchant: model required".into()))?;
                if stored_model != model.mid {
                    return Err(sqlx::Error::Protocol("merchant: pending model mismatch".into()));
                }
                let mut features: serde_json::Value = match stored_features.as_deref().filter(|s| !s.is_empty()) {
                    Some(s) => serde_json::from_str(s).map_err(|e| sqlx::Error::Protocol(format!("merchant snapshot: {e}")))?,
                    None => serde_json::json!({}),
                };
                if !features.is_object() {
                    return Err(sqlx::Error::Protocol("merchant snapshot: invalid features".into()));
                }
                let cascade_pricing = crate::relay::cascade::merchant_cascade_pricing_from_tag(stored_tag.as_deref().unwrap_or(""))?;
                if frozen_merchant_snapshot(&features, merchant_id)?.is_some() {
                    if features.get("locked_cascade_pricing").filter(|value| !value.is_null()) != cascade_pricing.as_ref() {
                        return Err(sqlx::Error::Protocol("merchant cascade: pricing snapshot mismatch".into()));
                    }
                    if stored_merchant != merchant_id {
                        return Err(sqlx::Error::Protocol("merchant snapshot: log owner mismatch".into()));
                    }
                    validate_merchant_prepayment(existing_cost, existing_gift)?;
                    let rule = frozen_merchant_rule(&features, &stored_model)?;
                    validate_merchant_fal_body(&rule.rule, upstream_body)?;
                    let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
                        .bind(user_id).fetch_optional(&mut *tx).await?;
                    if owner != Some(merchant_id) {
                        return Err(sqlx::Error::Protocol("merchant: user ownership changed".into()));
                    }
                    let version: i64 = sqlx::query_scalar("SELECT mc_quota_reservation_version FROM logs WHERE id = $1").bind(log_id).fetch_one(&mut *tx).await?;
                    if version == 0 {
                        let conflict: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1)").bind(log_id).fetch_one(&mut *tx).await?;
                        if conflict { return Err(sqlx::Error::Protocol("merchant: legacy reservation conflict".into())); }
                        if let Some(channel) = selected_channel {
                            reserve_durable_channel(&mut tx, log_id, channel, existing_cost).await?;
                            tx.commit().await?;
                        }
                        return Ok((crate::money::round_money(existing_gift), existing_cost));
                    }
                    let held = crate::relay::merchant_reservation::reserve(&mut tx, log_id, user_id, merchant_id, existing_cost, requested_model, authorized_scope).await
                        .map_err(|e| sqlx::Error::Protocol(format!("merchant reservation: {e}")))?;
                    if held != crate::relay::merchant_reservation::Reserve::Existing {
                        return Err(sqlx::Error::Protocol("merchant: frozen quota reservation missing".into()));
                    }
                    if let Some(channel) = selected_channel {
                        reserve_durable_channel(&mut tx, log_id, channel, existing_cost).await?;
                        tx.commit().await?;
                    }
                    return Ok((crate::money::round_money(existing_gift), existing_cost));
                }
                if existing_cost != 0.0 || existing_gift != 0.0 || (stored_merchant != 0 && stored_merchant != merchant_id) {
                    return Err(sqlx::Error::Protocol("merchant snapshot: missing for existing prepayment".into()));
                }
                let (snapshot, rule) = crate::api::plugins::merchant_center::pricing::load_for_prepayment(&mut tx, merchant_id, model).await
                    .map_err(|e| match e { AppError::Forbidden(_) => sqlx::Error::Protocol("MERCHANT_MODEL_FORBIDDEN".into()), _ => sqlx::Error::Protocol(format!("merchant pricing: {e}")) })?;
                validate_merchant_fal_body(&rule, upstream_body)?;
                amount = snapshot.pre_deduction(amount).map_err(|e| sqlx::Error::Protocol(format!("merchant prepayment: {e}")))?;
                features.as_object_mut().unwrap().insert("locked_merchant".into(), serde_json::to_value(snapshot).map_err(|e| sqlx::Error::Protocol(format!("merchant snapshot: {e}")))?);
                features.as_object_mut().unwrap().insert("locked_merchant_rule".into(), serde_json::to_value(LockedMerchantRule { model_mid: model.mid.clone(), rule }).map_err(|e| sqlx::Error::Protocol(format!("merchant rule snapshot: {e}")))?);
                if let Some(pricing) = cascade_pricing { features.as_object_mut().unwrap().insert("locked_cascade_pricing".into(), pricing); }
                frozen_merchant_rule(&features, &model.mid)?;
                merchant_features = Some(features.to_string());
            }
            #[cfg(not(feature = "commercial_plugins"))]
            {
                let _ = (stored_features, stored_merchant, stored_model, db_model, stored_tag);
                return Err(sqlx::Error::Protocol("merchant pricing unavailable".into()));
            }
        } else {
            if stored_merchant != 0 {
                return Err(sqlx::Error::Protocol("merchant: pending log ownership mismatch".into()));
            }
            #[cfg(feature = "commercial_plugins")]
            {
                let evidence: bool = sqlx::query_scalar("SELECT (mc_quota_reservation_version <> 0 OR mc_image_ref_conflict <> 0) OR COALESCE(mc_has_merchant_snapshot_evidence(billing_features), FALSE) OR EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1) OR EXISTS (SELECT 1 FROM mc_profit_events WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_ark_settlements WHERE source_log_id = $1) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = $1 AND o.user_id = (SELECT user_id FROM logs WHERE id = $1)) FROM logs WHERE id = $1")
                    .bind(log_id).fetch_one(&mut *tx).await?;
                if evidence { return Err(sqlx::Error::Protocol("merchant: pending log has merchant evidence".into())); }
            }
            if existing_cost > 0.0 || existing_count > 0 {
                let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE")
                    .bind(user_id).fetch_optional(&mut *tx).await?;
                if owner != Some(0) { return Err(sqlx::Error::Protocol("merchant: user ownership changed".into())); }
                if let Some(channel) = selected_channel {
                    reserve_durable_channel(&mut tx, log_id, channel, existing_cost).await?;
                    tx.commit().await?;
                } else {
                    tx.rollback().await?;
                }
                return Ok((crate::money::round_money(existing_gift), existing_cost));
            }
        }
    }

    // 1.5 团队调用二次校验调用者身份、团队及成员有效性（不加锁 caller 行，严禁持有双 users 行锁导致死锁）
    if let Some(token) = token.filter(|t| t.team_id > 0) {
        let meta: Option<(f64, f64, i64, bool, i64)> = sqlx::query_as(
            "SELECT COALESCE(u.balance, 0.0), COALESCE(u.credit_limit, 0.0), \
                    COALESCE(u.team_enabled_override, ul.team_enabled, 0::BIGINT), \
                    EXISTS(SELECT 1 FROM user_team_members m JOIN user_teams t ON t.id = m.team_id \
                           WHERE m.team_id = $1 AND m.user_id = u.id AND m.status = 1 AND t.status = 1 AND t.owner_user_id = $2), \
                    COALESCE((SELECT is_active FROM users WHERE id = $2), 0::BIGINT) \
             FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = $3",
        )
        .bind(token.team_id)
        .bind(payer_user_id)
        .bind(&token.user_id)
        .fetch_optional(&mut *tx)
        .await?;
        let (u_bal, u_credit, team_enabled, member_ok, owner_status) =
            meta.unwrap_or((0.0, 0.0, 0, false, 0));
        if crate::money::is_cash_in_arrears(u_bal, u_credit) {
            tx.rollback().await?;
            return Err(sqlx::Error::Protocol("ACCOUNT_ARREARS".into()));
        }
        if team_enabled != 1 {
            tx.rollback().await?;
            return Err(sqlx::Error::Protocol("TEAM_DISABLED".into()));
        }
        if !member_ok {
            tx.rollback().await?;
            return Err(sqlx::Error::Protocol("TEAM_CLOSED".into()));
        }
        if owner_status != 1 {
            tx.rollback().await?;
            return Err(sqlx::Error::Protocol("TEAM_OWNER_DISABLED".into()));
        }
    }

    // 直属无卡券的常规预扣在锁付款人前写日志，资金校验失败时随事务回滚。
    let logs_pre_updated = merchant_id == 0 && amount > 0.0 && !has_card && !has_count_voucher;
    if let Some(log_id) = pending_log_id.filter(|_| logs_pre_updated) {
        sqlx::query(
            "UPDATE logs SET cost = $1, pre_deduct_gift = 0, coupon_deduct = 0, pre_deduct_voucher = 0, \
             error_message = NULL, billing_detail = $2 WHERE id = $3",
        )
        .bind(amount)
        .bind(freeze_detail.as_deref())
        .bind(log_id)
        .execute(&mut *tx)
        .await?;
    }

    // 2. 锁定 users 行并校验实时可用余额与欠费状态
    let (bal, gift, credit, current_merchant): (f64, f64, f64, i64) = sqlx::query_as(&state.db.format_query(
        "SELECT balance, gift_balance, credit_limit, merchant_id FROM users WHERE id = ? FOR UPDATE",
    ))
    .bind(payer_user_id)
    .fetch_one(&mut *tx)
    .await?;
    if current_merchant != merchant_id {
        return Err(sqlx::Error::Protocol("merchant: user ownership changed".into()));
    }

    let avail = crate::money::user_available_funds(bal, gift, credit);
    if avail < 0.0 {
        tx.rollback().await?;
        return Err(sqlx::Error::Protocol(
            if token.is_some_and(|t| t.team_id > 0) { "TEAM_OWNER_ARREARS" } else { "ACCOUNT_ARREARS" }.into(),
        ));
    }

    #[cfg(feature = "commercial_plugins")]
    if merchant_id > 0 {
        let log_id = pending_log_id.ok_or_else(|| sqlx::Error::Protocol("merchant: pending log required".into()))?;
        sqlx::query("UPDATE logs SET merchant_id = $1 WHERE id = $2 AND merchant_id = 0 AND user_id = $3")
            .bind(merchant_id).bind(log_id).bind(user_id).execute(&mut *tx).await?;
        crate::relay::merchant_reservation::reserve(&mut tx, log_id, user_id, merchant_id, amount, model, authorized_scope).await
            .map_err(|e| match e {
                AppError::NotFound(_) => sqlx::Error::Protocol("MERCHANT_TOKEN_MODEL_FORBIDDEN".into()),
                AppError::Conflict(message) if message == "merchant token model policy invalid" => sqlx::Error::Protocol("MERCHANT_TOKEN_MODEL_POLICY_INVALID".into()),
                AppError::Forbidden(message) if message == "merchant user unavailable" => sqlx::Error::Protocol("MERCHANT_USER_UNAVAILABLE".into()),
                AppError::Forbidden(message) if message == "merchant token unavailable" => sqlx::Error::Protocol("MERCHANT_TOKEN_UNAVAILABLE".into()),
                AppError::Forbidden(message) if message == "merchant token IP policy changed" => sqlx::Error::Protocol("MERCHANT_TOKEN_IP_POLICY_CHANGED".into()),
                AppError::Forbidden(message) if message == "merchant token access scope changed" => sqlx::Error::Protocol("MERCHANT_TOKEN_SCOPE_CHANGED".into()),
                AppError::Forbidden(_) => sqlx::Error::Protocol("MERCHANT_TOKEN_QUOTA_EXCEEDED".into()),
                other => sqlx::Error::Protocol(format!("merchant reservation: {other}")),
            })?;
    }


    // 按次卡券优先于金额预扣，按请求的实际付款人冻结卡券。
    if let Some(log_id) = pending_log_id.filter(|_| merchant_id == 0 && has_count_voucher) {
        let held_count = if has_voucher {
            crate::relay::voucher::try_hold_count_for_log(
                &state.db, &mut tx, payer_user_id, log_id, model,
            )
            .await?
            .is_some()
        } else {
            false
        };
        #[cfg(feature = "commercial_plugins")]
        let held_count = held_count
            || (has_coupon
                && crate::api::plugins::marketing_membership::billing::try_hold_count_coupon_for_log(
                    state, &mut tx, payer_user_id, log_id, model,
                )
                .await?
                .is_some());
        if held_count {
            if let Some(channel) = selected_channel {
                reserve_durable_channel(&mut tx, log_id, channel, 0.0).await?;
            }
            state.in_flight_logs.insert(log_id, std::time::Instant::now());
            tx.commit().await?;
            return Ok((0.0, 0.0));
        }
    }
    if let (Some(log_id), Some(channel)) = (pending_log_id, selected_channel) {
        reserve_durable_channel(&mut tx, log_id, channel, amount).await?;
    }
    if amount <= 0.0 && merchant_id == 0 {
        if avail <= 0.0 && !has_card {
            tx.rollback().await?;
            return Err(sqlx::Error::RowNotFound);
        }
        // 零额也有持久渠道预占。先提交并释放连接，最后一次按次卡被抢占时再复核金额卡容量。
        // 容量不足由预扣失败关单事务释放本次渠道预占。
        tx.commit().await?;
        drop(_wallet_permit);
        if avail <= 0.0 && super::access::model_card_capacity(state, payer_user_id, merchant_id, db_model, model, false).await <= 0.0 {
            return Err(sqlx::Error::RowNotFound);
        }
        return Ok((0.0, 0.0));
    }

    // 有卡券时账户不足也先不拦：卡券优先承担后再按剩余部分校验账户
    if avail < amount && !has_card {
        tx.rollback().await?;
        return Err(sqlx::Error::RowNotFound);
    }


    // 2.5 卡券优先：先占模型卡券，再占会员面值（同一事务、按 users → 卡券顺序加锁；占用写入 holds 表供结算/退款归还）
    let (voucher_held, coupon_held) = if let Some(log_id) = pending_log_id.filter(|_| has_card) {
        let voucher = if has_voucher {
            crate::relay::voucher::retarget_for_log(
                &state.db, &mut tx, payer_user_id, log_id, model, amount,
            )
            .await?
            .0
        } else {
            0.0
        };
        #[cfg(feature = "commercial_plugins")]
        let coupon = if has_coupon {
            crate::api::plugins::marketing_membership::billing::retarget_for_log(
                state,
                &mut tx,
                payer_user_id,
                log_id,
                model,
                crate::money::round_money(amount - voucher),
            )
            .await?
            .0
        } else {
            0.0
        };
        #[cfg(not(feature = "commercial_plugins"))]
        let coupon = 0.0;
        (voucher, coupon)
    } else {
        (0.0, 0.0)
    };
    let wallet_amount = crate::money::round_money(amount - voucher_held - coupon_held).max(0.0);
    if avail < wallet_amount {
        // 卡券盖不住的部分账户也付不起：整笔回滚，卡券占用一并撤销
        tx.rollback().await?;
        return Err(sqlx::Error::RowNotFound);
    }

    let (gift_deducted, balance_deducted) = crate::money::split_gift_first(wallet_amount, gift);

    // 3. 写入 logs 预扣凭证（行已在阶段 1 锁定，HA 续试时可重置状态供清理命中）
    // cost 记整笔预扣；卡券承担部分写 pre_deduct_voucher（模型卡券）/ coupon_deduct（会员面值）。
    if let Some(log_id) = pending_log_id {
        state
            .in_flight_logs
            .insert(log_id, std::time::Instant::now());
        if logs_pre_updated {
            if gift_deducted > 0.0 {
                sqlx::query("UPDATE logs SET pre_deduct_gift = $1 WHERE id = $2")
                    .bind(gift_deducted)
                    .bind(log_id)
                    .execute(&mut *tx)
                    .await?;
            }
        } else {
            sqlx::query(&state.db.format_query(
                "UPDATE logs SET cost = ?, pre_deduct_gift = ?, coupon_deduct = ?, pre_deduct_voucher = ?, status_code = 0, is_completed = 0, \
                 error_message = NULL, billing_detail = ?, merchant_id = ?, billing_features = COALESCE(?, billing_features) WHERE id = ?",
            ))
            .bind(amount)
            .bind(gift_deducted)
            .bind(coupon_held)
            .bind(voucher_held)
            .bind(if let Some(unit) = currency.as_deref() { Some(format!("预扣费冻结 | 冻结: {}{}", crate::money::format_clean_money(amount), unit)) } else { freeze_detail })
            .bind(merchant_id)
            .bind(merchant_features)
            .bind(log_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    // 4. 扣减 users 钱包，紧随 commit 极速放锁（持有 users 锁 < 0.3ms）
    if merchant_id != 0 {
        let result = sqlx::query(
            "UPDATE users SET balance = (balance::text::numeric - $1::float8::text::numeric)::float8, \
             gift_balance = (gift_balance::text::numeric - $2::float8::text::numeric)::float8 WHERE id = $3 AND CASE \
             WHEN balance > '-Infinity'::float8 AND balance < 'Infinity'::float8 AND gift_balance >= 0 AND gift_balance < 'Infinity'::float8 THEN \
             (balance::text::numeric - $1::float8::text::numeric)::float8::text::numeric = balance::text::numeric - $1::float8::text::numeric AND \
             (gift_balance::text::numeric - $2::float8::text::numeric)::float8::text::numeric = gift_balance::text::numeric - $2::float8::text::numeric \
             ELSE FALSE END",
        ).bind(balance_deducted).bind(gift_deducted).bind(user_id).execute(&mut *tx).await?;
        if result.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant: wallet prepayment precision mismatch".into())); }
    } else {
        sqlx::query(&state.db.format_query(
            "UPDATE users SET balance = ROUND((balance - ?)::numeric, 6)::double precision, gift_balance = GREATEST(ROUND((gift_balance - ?)::numeric, 6)::double precision, 0) WHERE id = ?",
        ))
        .bind(balance_deducted)
        .bind(gift_deducted)
        .bind(payer_user_id)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok((gift_deducted, amount))
}

#[inline]
pub(crate) fn normalize_pending_frozen(row: Option<(f64, f64)>) -> (f64, f64) {
    let Some((cost, gift)) = row else {
        return (0.0, 0.0);
    };
    let cost = crate::money::round_money(cost).max(0.0);
    let gift = crate::money::round_money(gift).clamp(0.0, cost);
    (cost, gift)
}

async fn load_pending_frozen(state: &AppState, log_id: Option<i64>) -> Result<(f64, f64), sqlx::Error> {
    let Some(log_id) = log_id else { return Err(sqlx::Error::RowNotFound); };
    let row = sqlx::query_as::<_, (f64, f64)>(&state.db.format_query("SELECT cost, pre_deduct_gift FROM logs WHERE id = ? AND status_code = 0"))
        .bind(log_id).fetch_one(&state.db.pool).await?;
    if !row.0.is_finite() || !row.1.is_finite() || row.0 < 0.0 || row.1 < 0.0 || row.1 > row.0 {
        return Err(sqlx::Error::Protocol("pending frozen amount invalid".into()));
    }
    Ok(normalize_pending_frozen(Some(row)))
}

/// 预扣费与行锁实时资金校验；余额不足或欠费时写 402 日志并拦截（零预扣仍校验，角色无豁免）
pub async fn pre_deduct_or_intercept(
    state: &Arc<AppState>,
    token: &ApiToken,
    channel: &crate::models::Channel,
    model: &str,
    pre_deduction: f64,
    ep: &str,
    start_time: std::time::Instant,
    is_stream: i64,
    request_content_str: &str,
    upstream_body_str: &str,
    ep_tag: Option<String>,
    pending_log_id: Option<i64>,
    db_model: Option<&crate::models::Model>,
    category: Option<&str>,
    merchant_id: i64,
) -> AppResult<(f64, f64)> {
    let Some(_log_id) = pending_log_id else {
        return Err(AppError::Internal("预扣费日志未创建，请重试".into()));
    };
    #[cfg(feature = "commercial_plugins")]
    if merchant_id != 0 {
        if validate_merchant_prepayment(pre_deduction, 0.0).is_err() {
            if merchant_id > 0 { close_unfunded_merchant_prelog(state, &token.user_id, merchant_id, pending_log_id, 500, "商户预扣费金额无效").await; }
            return Err(AppError::Internal("商户预扣费金额无效".into()));
        }
    }
    let pre_deduction = crate::money::round_money(pre_deduction).max(0.0);
    let payer_user_id = super::team_wallet::resolve_payer_user_id(&state.db, &token.user_id, token.team_id).await?;
    // 商户计费与卡券互斥，个人和团队按付款人读取卡券标记。
    let (has_voucher, has_coupon) = if merchant_id != 0 || (channel.is_self_hosting() && pre_deduction <= 0.0) {
        (false, false)
    } else if let Some(flags) = crate::relay::relay_settings::get_cached_user_card_flags(&payer_user_id) {
        flags
    } else {
        let _ = user_has_any_active_voucher_or_coupon(state, &payer_user_id).await;
        crate::relay::relay_settings::get_cached_user_card_flags(&payer_user_id).unwrap_or((false, false))
    };
    let has_count_voucher = !channel.is_self_hosting() && has_available_count_card(
        state,
        &payer_user_id,
        has_voucher,
        has_coupon,
        db_model,
        model,
    )
    .await;
    let quota_pre = if has_count_voucher { 0.0 } else { pre_deduction };

    let quota_err = if token.has_any_quota_limit() {
        let timedisplay =
            crate::relay::relay_settings::get_cached_user_timedisplay(&state.db, &token.user_id)
                .await;
        state
            .quota_memory
            .reserve_for_log(token, quota_pre, &timedisplay, pending_log_id)
            .err()
            .map(|e| e.to_string())
    } else {
        None
    };
    let quota_err = match quota_err {
        Some(err) => Some(err),
        None if token.team_id > 0 => {
            let owner_tz = crate::relay::relay_settings::get_cached_user_timedisplay(
                &state.db,
                &payer_user_id,
            )
            .await;
            super::team_wallet::reserve_member_for_log(
                &state.db,
                token.team_id,
                &token.user_id,
                quota_pre,
                &owner_tz,
                pending_log_id,
            )
            .await
            .err()
        }
        None => None,
    };
    if let Some(err_msg) = quota_err {
        // HA 续试切子渠时，前序尝试可能已在该 pending 行冻结资金：按真实冻结额关单，保证全额退回
        let (frozen_cost, frozen_gift) = match load_pending_frozen(state, pending_log_id).await {
            Ok(row) => row,
            Err(error) => { tracing::warn!("[PreDeduct] 额度拦截时读取预扣日志失败，不执行零额关单 log_id={:?}: {:?}", pending_log_id, error); return Err(AppError::Internal("预扣记录读取失败，请核对后处理".into())); }
        };
        let latency_ms = start_time.elapsed().as_millis() as u32;
        let _ = record_zero_cost_fail(ZeroCostUpstreamFail {
            state,
            token,
            channel,
            model,
            prefer_http_status: Some(403),
            endpoint: ep,
            latency_ms,
            is_stream,
            request_content: request_content_str.to_string(),
            response_body: err_msg.clone(),
            response_content: Some(err_msg.clone()),
            upstream_req_content: Some(upstream_body_str.to_string()),
            billing_detail: ep_tag,
            hint_category: category,
            pending_log_id,
            db_model,
            client_msg: Some(&err_msg),
            pre_deducted: frozen_cost,
            pre_deduct_gift: frozen_gift,
            upstream_request_id: None,
        })
        .await;
        return Err(AppError::Forbidden(err_msg));
    }

    match pre_deduct_with_body(
        state,
        &token.user_id,
        &payer_user_id,
        Some(token),
        model,
        db_model,
        pre_deduction,
        pending_log_id,
        has_count_voucher,
        has_voucher,
        has_coupon,
        merchant_id,
        Some(upstream_body_str),
        Some(request_content_str),
        AuthorizedTokenScope::from(token),
        Some(channel),
    )
    .await
    {
        Ok(frozen) => Ok(frozen),
        Err(e) => {
            if matches!(&e, sqlx::Error::Protocol(message) if message == "durable channel dispatch replay requires review") {
                return Err(AppError::Conflict("请求已预扣，受理结果需核对，请勿重复提交".into()));
            }
            if merchant_id != 0 && matches!(&e, sqlx::Error::Protocol(message) if message == "merchant: pending log has card holds") {
                return Err(AppError::Internal("商户预扣费凭证存在卡券占用，需人工核对".into()));
            }
            let (status_code, err_msg) = match &e {
                sqlx::Error::Protocol(m) if m == "MERCHANT_FAL_RATE_UNAVAILABLE" => (400, "商户视频分辨率费率未配置".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_IMAGE_COUNT_UNREPRESENTABLE" => (400, "商户请求的参考图数量超出可计价范围".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_OUTPUT_COUNT_UNBILLABLE" => (400, "商户请求的出图数量必须是 1 到 100 的整数，并与候选数量一致".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_KLING_SERIES_UNBILLABLE" => (400, "商户可灵组图数量必须是确定的正整数".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_TEXT_LENGTH_UNREPRESENTABLE" => (400, "商户请求文本超出可计价长度".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_TOKEN_MODEL_FORBIDDEN" => (404, format!("This API key is not allowed to use model: {}", model)),
                sqlx::Error::Protocol(m) if m == "MERCHANT_MODEL_FORBIDDEN" => (403, "商户模型未开放或商户已停用".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_TOKEN_QUOTA_EXCEEDED" => (403, "令牌额度已用尽或被在途请求占用".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_TOKEN_UNAVAILABLE" => (403, "令牌已停用或过期".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_USER_UNAVAILABLE" => (403, "用户已停用".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_TOKEN_IP_POLICY_CHANGED" => (403, "令牌 IP 白名单已变更，请重试".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_TOKEN_SCOPE_CHANGED" => (403, "令牌访问范围已变更，请重试".to_string()),
                sqlx::Error::Protocol(m) if m == "MERCHANT_TOKEN_MODEL_POLICY_INVALID" => (500, "令牌模型权限配置无效".to_string()),
                sqlx::Error::Protocol(m) if m == "ACCOUNT_ARREARS" => (402, "账户已欠费，请先充值补齐欠款后再发起调用".to_string()),
                sqlx::Error::Protocol(m) if m == "TEAM_OWNER_ARREARS" => (402, "团队创建者账户已欠费，请先补齐欠款后再发起调用".to_string()),
                sqlx::Error::Protocol(m) if m == "TEAM_OWNER_DISABLED" => (403, "团队创建者账户已被禁用".to_string()),
                sqlx::Error::RowNotFound => (
                    402,
                    if token.team_id > 0 {
                        "团队创建者可用余额不足"
                    } else {
                        "账户余额不足"
                    }
                    .to_string(),
                ),
                sqlx::Error::Protocol(m) if m == "TEAM_DISABLED" => (403, "当前等级未开启团队功能".to_string()),
                sqlx::Error::Protocol(m) if m == "TEAM_CLOSED" => (403, "团队不可用或你已不在团队中".to_string()),
                sqlx::Error::Protocol(m) if m == "channel reservation: config quota exhausted or unresolved zero estimate" => (403, "当前渠道上游预设额度已用尽或被在途请求占用".to_string()),
                sqlx::Error::Protocol(m) if m == "channel reservation: quota exhausted or unresolved zero estimate" => (403, "当前渠道额度已用尽或被在途请求占用".to_string()),
                sqlx::Error::Protocol(m) if m.contains("pending log missing") => (500, "预扣记账失败，请重试".to_string()),
                sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed => {
                    tracing::warn!("[PreDeduct] 钱包事务繁忙 用户ID={}: {:?}", token.user_id, e);
                    return Err(AppError::ServiceUnavailable("服务繁忙，请稍后重试".into()));
                }
                _ => (500, format!("预扣费失败: {:?}", e)),
            };
            if status_code == 403
                && err_msg.starts_with("当前渠道")
                && channel
                    .group_aid
                    .as_deref()
                    .is_some_and(crate::relay::ha::is_ha_aid)
                && token.high_availability != 0
                && crate::relay::relay_settings::get_cached_ha_enabled(&state.db).await
            {
                // HA 子渠并发满额：本次事务已回滚，保留 pending 日志与已冻资金，交由外层 HA 环自动切换同组其他子渠道
                return Err(AppError::Forbidden(err_msg));
            }
            if merchant_id > 0 {
                close_unfunded_merchant_prelog(state, &token.user_id, merchant_id, pending_log_id, status_code as i64, &err_msg).await;
                return Err(match status_code {
                    400 => AppError::BadRequest(err_msg),
                    402 => AppError::PaymentRequired(err_msg),
                    403 => AppError::Forbidden(err_msg),
                    404 => AppError::NotFound(err_msg),
                    _ => AppError::Internal(err_msg),
                });
            }
            if status_code == 402 {
                crate::relay_debug!(
                    "[PreDeduct] 拦截 用户ID={} 原因={}",
                    token.user_id,
                    err_msg
                );
            } else {
                tracing::warn!("[PreDeduct] 预扣费失败 用户ID={}: {:?}", token.user_id, e);
            }
            let (frozen_cost, frozen_gift) = match load_pending_frozen(state, pending_log_id).await {
                Ok(row) => row,
                Err(error) => { tracing::warn!("[PreDeduct] 预扣失败后读取日志失败，不执行零额关单 log_id={:?}: {:?}", pending_log_id, error); return Err(AppError::Internal("预扣记录读取失败，请核对后处理".into())); }
            };
            let latency_ms = start_time.elapsed().as_millis() as u32;
            let _ = record_zero_cost_fail(ZeroCostUpstreamFail {
                state,
                token,
                channel,
                model,
                prefer_http_status: Some(status_code),
                endpoint: ep,
                latency_ms,
                is_stream,
                request_content: request_content_str.to_string(),
                response_body: err_msg.clone(),
                response_content: Some(err_msg.clone()),
                upstream_req_content: Some(upstream_body_str.to_string()),
                billing_detail: ep_tag,
                hint_category: category,
                pending_log_id,
                db_model,
                client_msg: Some(&err_msg),
                pre_deducted: frozen_cost,
                pre_deduct_gift: frozen_gift,
                upstream_request_id: None,
            })
            .await;
            Err(match status_code {
                402 => AppError::PaymentRequired(err_msg),
                403 => AppError::Forbidden(err_msg),
                _ => AppError::Internal(err_msg),
            })
        }
    }
}

async fn reserve_durable_channel(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, log_id: i64,
    (channel_id, config_id): (i64, i64), amount: f64,
) -> Result<(), sqlx::Error> {
    let (owner, merchant): (String, i64) = sqlx::query_as("SELECT user_id, merchant_id FROM logs WHERE id = $1 FOR UPDATE")
        .bind(log_id).fetch_one(&mut **tx).await?;
    let previous = super::log::durable_channel_request(tx, log_id).await?;
    let attempt_no = if let Some((_, _, attempt, _, _, _)) = previous {
        let released: bool = sqlx::query_scalar("SELECT state = 3 FROM channel_quota_reservation_attempts WHERE log_id = $1 AND attempt_no = $2")
            .bind(log_id).bind(attempt).fetch_one(&mut **tx).await?;
        if !released {
            return Err(sqlx::Error::Protocol("durable channel dispatch replay requires review".into()));
        }
        attempt.checked_add(1).ok_or_else(|| sqlx::Error::Protocol("durable channel attempt overflow".into()))?
    } else { 1 };
    let request = crate::relay::channel_quota::persistent::Request {
        log_id, attempt_no, user_id: &owner, merchant_id: merchant,
        channel_id, config_id,
        amount_micros: super::log::durable_channel_micros(amount)?,
    };
    crate::relay::channel_quota::persistent::reserve(tx, request).await?;
    sqlx::query("UPDATE logs SET channel_id = $2, channel_config_id = NULLIF($3,0) WHERE id = $1")
        .bind(log_id).bind(channel_id).bind(config_id).execute(&mut **tx).await?;
    Ok(())
}
