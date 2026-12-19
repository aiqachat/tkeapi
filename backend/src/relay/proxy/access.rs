/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::error::{AppError, AppResult};
use crate::models::ApiToken;
use crate::AppState;
use std::sync::Arc;

/// 根据 category 推断标准 endpoint 路径（用于错误日志记录）
pub fn category_endpoint(category: Option<&str>) -> &'static str {
    match category {
        Some("图片") => "/v1/images/generations",
        Some("视频") | Some("媒体工具") => "/v1/video/generations",
        Some("3D") | Some("3d") => "/v1/3d/generations",
        Some("音频") => "/v1/audio/speech",
        Some("向量") => "/v1/embeddings",
        Some("排序") => "/v1/rerank",
        _ => "/v1/chat/completions",
    }
}

/// 入口类型与模型真实类型是否互通（媒体工具兼容图片/视频/音频入口）
#[inline]
fn category_compatible(expected: &str, resolved: &str) -> bool {
    expected == resolved
        || (resolved == "媒体工具" && matches!(expected, "视频" | "图片" | "音频"))
        || (expected == "媒体工具" && matches!(resolved, "视频" | "图片" | "音频"))
}

/// 类型隔离失败文案：真实类型 + 实际入口（action_type 另记入口，见 check_access_with_model）
#[inline]
fn type_mismatch_message(model: &str, resolved_cat: &str, expected_cat: &str) -> String {
    format!(
        "模型 '{}' 为 '{}' 类型，不支持当前 '{}' 接口请求",
        model, resolved_cat, expected_cat
    )
}

/// 路径→类型兜底（仅鉴权中间件 / 历史日志补全等「业务模块尚未透传」场景）。
/// 业务失败日志应优先透传模块已知的 category，勿依赖本函数。
pub fn action_type_from_path(endpoint: &str) -> Option<&'static str> {
    let ep = endpoint
        .split('|')
        .next()
        .unwrap_or(endpoint)
        .to_ascii_lowercase();
    // 更具体的规则在前
    const RULES: &[(&str, &str)] = &[
        ("enhance-video", "媒体工具"),
        ("erase-video", "媒体工具"),
        ("video-frame-interpolation", "媒体工具"),
        ("video-depth", "媒体工具"),
        ("enhance-image", "媒体工具"),
        ("remove-image-background", "媒体工具"),
        ("/3d/", "3D"),
        ("contents/generations/tasks", "视频"),
        ("contents/generations", "音频"),
        ("video-generation", "视频"),
        ("video-synthesis", "视频"),
        ("videos", "视频"),
        ("/video/", "视频"),
        ("multimodal-generation", "图片"),
        ("/images/", "图片"),
        ("/image/", "图片"),
        ("/audio/", "音频"),
        ("/tts", "音频"),
        ("/speech", "音频"),
        ("embedding", "向量"),
        ("rerank", "排序"),
        ("/chat/", "聊天"),
        ("/v1/messages", "聊天"),
        ("/responses", "聊天"),
        ("v1beta/models", "聊天"),
    ];
    RULES.iter().find(|(k, _)| ep.contains(k)).map(|(_, v)| *v)
}

/// Token 模型权限校验（渠道选择 **之前** 调用，快速拦截未授权模型）。
/// `action_type`: 调用方已知类别（如 "图片"），失败落库时透传，保证日志 Tab 定位正确。
pub async fn check_model_permission(
    state: &Arc<AppState>,
    token: &ApiToken,
    model: &str,
    endpoint: &str,
    action_type: Option<&str>,
) -> AppResult<()> {
    if !token.is_model_allowed(model) {
        let msg = format!("This API key is not allowed to use model: {}", model);
        record_error_log(
            state,
            token,
            None,
            model,
            404,
            endpoint,
            action_type.unwrap_or_default(),
            &msg,
        )
        .await;
        return Err(AppError::NotFound(msg));
    }
    if token.team_id > 0 {
        let perm = match super::team_wallet::resolve_team_model_permission(
            state,
            token.team_id,
            &token.user_id,
        )
        .await
        {
            Ok(p) => p,
            Err(e) => {
                let msg = e.message();
                record_error_log(
                    state,
                    token,
                    None,
                    model,
                    e.http_status(),
                    endpoint,
                    action_type.unwrap_or_default(),
                    &msg,
                )
                .await;
                return Err(e);
            }
        };
        if !perm.scope.is_model_allowed(model) {
            let msg = format!("当前团队权限限制，暂不支持调用模型: {}", model);
            record_error_log(
                state,
                token,
                None,
                model,
                403,
                endpoint,
                action_type.unwrap_or_default(),
                &msg,
            )
            .await;
            return Err(AppError::Forbidden(msg));
        }
        if !super::team_wallet::is_model_visible_to_owner(
            state,
            &perm.owner_user_id,
            model,
            token.only_playground_2026 == 1,
        )
        .await?
        {
            let msg = format!("团队创建者当前无权显示或调用模型: {}", model);
            record_error_log(
                state,
                token,
                None,
                model,
                403,
                endpoint,
                action_type.unwrap_or_default(),
                &msg,
            )
            .await;
            return Err(AppError::Forbidden(msg));
        }
    }
    Ok(())
}

/// 请求内按 channel.id 复用鉴权结果（同 HA 组换子配免再查 models）。
pub struct AccessMemo {
    channel_id: i64,
    pre_deduction: f64,
    db_model: Option<crate::models::Model>,
    resolved_cat: String,
    inflight_seq: Option<(String, crate::models::InflightCat, u64, i64, bool)>,
    quota_hold: Option<crate::relay::quota_memory::PreLogQuotaHold>,
    member_hold: Option<super::team_wallet::PreLogMemberHold>,
    channel_hold: Option<crate::relay::channel_quota::PreLogChannelHold>,
}

impl Drop for AccessMemo {
    fn drop(&mut self) {
        if let Some((ref user_id, cat, seq, _, _)) = self.inflight_seq {
            crate::relay::relay_settings::release_pre_log_inflight_seq(user_id, cat, seq);
        }
    }
}

pub type AccessCache = Option<AccessMemo>;

/// 挂起流水落库前的内存预占凭证集合（低余额并发路数序号 + 令牌内存限额预占 + 成员团队限额预占 + 渠道/预设在途预占）
#[derive(Default)]
pub struct PreLogHold {
    pub inflight_seq: Option<(String, crate::models::InflightCat, u64, i64, bool)>,
    pub quota_hold: Option<crate::relay::quota_memory::PreLogQuotaHold>,
    pub member_hold: Option<super::team_wallet::PreLogMemberHold>,
    pub channel_hold: Option<crate::relay::channel_quota::PreLogChannelHold>,
}

/// 从 AccessCache 中取出内存预占序号（供 record_pending_log 落库后精确释放，避免 Drop 二次释放）
pub fn take_inflight_seq(cache: &mut AccessCache) -> PreLogHold {
    let Some(m) = cache.as_mut() else {
        return PreLogHold::default();
    };
    PreLogHold {
        inflight_seq: m.inflight_seq.take(),
        quota_hold: m.quota_hold.take(),
        member_hold: m.member_hold.take(),
        channel_hold: m.channel_hold.take(),
    }

}

/// 类型安全隔离 + 计费有效门禁 + 预扣费余额检查。调用方须先 `check_model_permission`。
/// `pre_fetched_model` 有值则跳过查表；`cache` 命中同 `channel.id` 则整段复用。
/// `rule_cache` 与随后 `get_model_billing_rule` 共用：门禁加载的计费规则直接复用，不额外查库。
#[allow(clippy::too_many_arguments)]
pub async fn check_access_with_model(
    state: &Arc<AppState>,
    token: &ApiToken,
    model: &str,
    ctx: &UserContext,
    category: Option<&str>,
    channel: &crate::models::Channel,
    pre_fetched_model: Option<&crate::models::Model>,
    cache: &mut AccessCache,
    rule_cache: &mut BillingRuleCache,
) -> AppResult<(f64, Option<crate::models::Model>, String)> {
    if let Some(memo) = cache.as_ref().filter(|m| m.channel_id == channel.id) {
        return Ok((
            memo.pre_deduction,
            memo.db_model.clone(),
            memo.resolved_cat.clone(),
        ));
    }

    let db_model = if let Some(m) = pre_fetched_model {
        Some(m.clone())
    } else {
        find_active_model_exact(state, model, category, Some(channel)).await
    };

    // 获取真实分类（图像工具模型及进入图片/音频入口的「媒体工具」模型在协议域收敛为对应模态，防被误判为视频）
    let mut resolved_cat = if let Some(ref m) = db_model {
        m.type_name
            .clone()
            .unwrap_or_else(|| category.unwrap_or("").to_string())
    } else {
        category.unwrap_or("").to_string()
    };
    if db_model.as_ref().is_some_and(crate::api::plugins::is_plugin_image_tool)
        && resolved_cat == "媒体工具"
    {
        resolved_cat = "图片".to_string();
    } else if resolved_cat == "媒体工具" {
        if let Some(cat @ ("图片" | "音频")) = category {
            resolved_cat = cat.to_string();
        }
    }
    let log_cat = super::log::log_action_type(db_model.as_ref(), &resolved_cat);

    let ep = category_endpoint(category);

    // 类型安全隔离：action_type 记入口 expected（Tab=endpoint），文案带模型真实类型 resolved
    if let Some(expected_cat) = category {
        if db_model.is_some() && !category_compatible(expected_cat, &resolved_cat) {
            let msg = type_mismatch_message(model, &resolved_cat, expected_cat);
            record_error_log(
                state,
                token,
                Some(channel),
                model,
                400,
                ep,
                expected_cat,
                &msg,
            )
            .await;
            return Err(AppError::BadRequest(msg));
        }
    }

    // 自用接口托管（BYOK）且平台路由服务费为 0%：跳过计费模板强拦截与站内钱包余额预扣门禁（0 扣费）
    // 严禁写 cache：确保 hosting_route_mode=2 首跳自用失败回退站点池时，仍完整走计费模板与防穿仓并发门禁
    if ctx.merchant_id == 0 && channel.is_self_hosting() && channel.hosting_self_fee_rate <= 0.0 {
        return Ok((0.0, db_model, resolved_cat));
    }

    // 计费失效拦截：未建档、未挂计费模板或模板已停用/删除，一律拒绝（预扣与上游转发之前），杜绝无规则兜底少扣。
    // 仅首轮校验（db_model 首轮即定型，HA 换渠续试不再查库）；加载的规则写入 rule_cache，后续取规则直接命中
    let billing_ready = cache.is_some()
        || get_model_billing_rule(state, db_model.as_ref(), rule_cache)
            .await
            .is_some();
    if !billing_ready {
        let msg = format!("模型 '{}' 计费已失效（未配置或已停用计费模板），暂不可用", model);
        record_error_log(
            state,
            token,
            Some(channel),
            model,
            403,
            ep,
            log_cat,
            &msg,
        )
        .await;
        return Err(AppError::Forbidden(msg));
    }

    let raw_pre = db_model.as_ref().map(|m| m.pre_deduction).unwrap_or(0.0);
    let pre_deduction = crate::money::round_money(if ctx.merchant_id == 0 && channel.is_self_hosting() {
        raw_pre * channel.hosting_self_fee_rate
    } else {
        raw_pre
    });
    // ctx.balance = 调用者个人可用资金（若系统+信控 < 0 则代表个人穿仓欠费）
    let avail = ctx.balance;
    let is_team = token.team_id > 0;
    let team_info = if is_team {
        if avail < 0.0 {
            let msg = "账户已欠费，请先充值补齐欠款后再发起调用".to_string();
            record_error_log(
                state,
                token,
                Some(channel),
                model,
                402,
                ep,
                log_cat,
                &msg,
            )
            .await;
            return Err(AppError::PaymentRequired(msg));
        }
        match super::team_wallet::check_team_access(state, token).await {
            Ok(info) => Some(info),
            Err(e) => {
                let msg = e.message();
                record_error_log(
                    state,
                    token,
                    Some(channel),
                    model,
                    e.http_status(),
                    ep,
                    log_cat,
                    &msg,
                )
                .await;
                return Err(e);
            }
        }
    } else {
        None
    };

    let (payer_user_id, payer_avail) = match team_info.as_ref() {
        Some(info) => (info.owner_user_id.as_str(), info.owner_avail),
        None => (token.user_id.as_str(), avail),
    };
    let is_arrears = payer_avail < 0.0;
    let check_count = ctx.merchant_id == 0 && !is_arrears && (pre_deduction > 0.0 || payer_avail <= 0.0);
    let (may_have_voucher, may_have_coupon) =
        crate::relay::relay_settings::get_cached_user_card_flags(payer_user_id)
            .unwrap_or((true, true));
    let has_count_voucher = check_count
        && !channel.is_self_hosting()
        && has_available_count_card(
            state,
            payer_user_id,
            may_have_voucher,
            may_have_coupon,
            db_model.as_ref(),
            model,
        )
        .await;
    let quota_pre = if has_count_voucher { 0.0 } else { pre_deduction };
    let mut card_cap: Option<f64> = has_count_voucher.then_some(1_000_000.0);
    let insufficient = if is_arrears {
        true
    } else if has_count_voucher || (payer_avail >= pre_deduction && payer_avail > 0.0) {
        false
    } else {
        let cap =
            model_card_capacity(state, payer_user_id, ctx.merchant_id, db_model.as_ref(), model, false).await;
        card_cap = Some(cap);
        if pre_deduction > 0.0 {
            cap <= 0.0 || crate::money::round_money(payer_avail.max(0.0) + cap) < pre_deduction
        } else {
            cap <= 0.0
        }
    };
    if insufficient {
        let msg = if is_arrears {
            if is_team {
                "团队创建者账户已欠费，请先补齐欠款后再发起调用".to_string()
            } else {
                "账户已欠费，请先充值补齐欠款后再发起调用".to_string()
            }
        } else if pre_deduction > 0.0 {
            let currency_unit = crate::api::settings::get_currency_settings(state)
                .await
                .currency_unit;
            if is_team {
                format!("团队创建者可用余额不足{}{}", pre_deduction, currency_unit)
            } else {
                format!("账户余额不足{}{}", pre_deduction, currency_unit)
            }
        } else if is_team {
            "团队创建者可用余额及卡券不足".to_string()
        } else {
            "账户余额不足".to_string()
        };
        record_error_log(
            state,
            token,
            Some(channel),
            model,
            402,
            ep,
            log_cat,
            &msg,
        )
        .await;
        return Err(AppError::PaymentRequired(msg));
    }
    let cap = match card_cap {
        Some(c) => c,
        None if crate::relay::relay_settings::would_limit_inflight(
            &state.db,
            payer_avail,
            log_cat,
        )
        .await =>
        {
            model_card_capacity(state, payer_user_id, ctx.merchant_id, db_model.as_ref(), model, !check_count)
                .await
        }
        None => 0.0,
    };
    let mut effective_avail = if cap > 0.0 {
        crate::money::round_money(payer_avail.max(0.0) + cap)
    } else {
        payer_avail
    };

    // 低余额、令牌/成员限额与渠道/预设限额前置门禁：仅首轮请求入口单次校验并原子预占，HA 换子渠续试继承凭证不二次预占
    let (inflight_seq, quota_hold, member_hold, channel_hold) = if let Some(prev) = cache.as_mut() {
        let _ = prev.channel_hold.take();
        (
            prev.inflight_seq.take(),
            prev.quota_hold.take(),
            prev.member_hold.take(),
            None,
        )
    } else {
        let (quota_hold, quota_rem) = if token.has_any_quota_limit() {
            let timedisplay =
                crate::relay::relay_settings::get_cached_user_timedisplay(&state.db, &token.user_id)
                    .await;
            match state
                .quota_memory
                .reserve_pre_log(token, quota_pre, &timedisplay)
            {
                Ok(v) => v,
                Err(e) => {
                    let msg = e.to_string();
                    record_error_log(
                        state,
                        token,
                        Some(channel),
                        model,
                        403,
                        ep,
                        log_cat,
                        &msg,
                    )
                    .await;
                    return Err(AppError::Forbidden(msg));
                }
            }
        } else {
            (None, None)
        };

        let (member_hold, member_rem) = if let Some(ref info) = team_info {
            match super::team_wallet::reserve_member_pre_log(
                info,
                token.team_id,
                &token.user_id,
                quota_pre,
            ) {
                Ok(v) => v,
                Err(msg) => {
                    record_error_log(
                        state,
                        token,
                        Some(channel),
                        model,
                        403,
                        ep,
                        log_cat,
                        &msg,
                    )
                    .await;
                    return Err(AppError::Forbidden(msg));
                }
            }
        } else {
            (None, None)
        };

        // Channel/preset admission is authoritative in the wallet transaction.
        let channel_hold = None;

        if effective_avail >= 0.0 {
            if let Some(rem) = quota_rem {
                effective_avail = effective_avail.min(rem);
            }
            if let Some(rem) = member_rem {
                effective_avail = effective_avail.min(rem);
            }
        }
        let seq = match crate::relay::relay_settings::enforce_inflight_gate_scoped(
            &state.db,
            token,
            effective_avail,
            log_cat,
        )
        .await
        {
            Ok(res) => res,
            Err(e) => {
                if let AppError::TooManyRequests(msg) = &e {
                    record_error_log(
                        state,
                        token,
                        Some(channel),
                        model,
                        429,
                        ep,
                        log_cat,
                        msg,
                    )
                    .await;
                }
                return Err(e);
            }
        };
        (seq, quota_hold, member_hold, channel_hold)
    };

    *cache = Some(AccessMemo {
        channel_id: channel.id,
        pre_deduction,
        db_model: db_model.clone(),
        resolved_cat: resolved_cat.clone(),
        inflight_seq,
        quota_hold,
        member_hold,
        channel_hold,
    });
    Ok((pre_deduction, db_model, resolved_cat))
}

/// 检查用户是否持有任意未过期且剩余额度 > 0 的模型兑换卡券或会员消费面值。
pub async fn user_has_any_active_voucher_or_coupon(state: &AppState, user_id: &str) -> bool {
    if user_id.trim().is_empty() {
        return false;
    }
    if let Some((has_v, has_c)) = crate::relay::relay_settings::get_cached_user_card_flags(user_id) {
        #[cfg(feature = "commercial_plugins")]
        let coupon_ok =
            has_c && crate::api::plugins::marketing_membership::billing::plugin_enabled(state).await;
        #[cfg(not(feature = "commercial_plugins"))]
        let coupon_ok = {
            let _ = has_c;
            false
        };
        return has_v || coupon_ok;
    }
    let has_voucher: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT 1::BIGINT FROM user_model_vouchers \
         WHERE user_id = ? AND status = 1 AND remaining > 0 \
           AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
         LIMIT 1",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    let v_ok = has_voucher.is_some();

    #[cfg(feature = "commercial_plugins")]
    let c_ok = if crate::api::plugins::marketing_membership::billing::plugin_enabled(state).await {
        let has_coupon: Option<i64> = sqlx::query_scalar(&state.db.format_query(
            "SELECT 1::BIGINT FROM mkt_member_credits \
             WHERE user_id = ? AND status = 'active' AND remaining > 0 \
               AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
             LIMIT 1",
        ))
        .bind(user_id)
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten();
        has_coupon.is_some()
    } else {
        false
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let c_ok = false;

    crate::relay::relay_settings::put_cached_user_card_flags(user_id, v_ok, c_ok);
    v_ok || c_ok
}

/// 检查用户是否持有可用于本模型的按次卡券（兑换码按次卡券或会员按次卡券）。
pub async fn has_available_count_card(
    state: &AppState,
    user_id: &str,
    may_have_voucher: bool,
    may_have_coupon: bool,
    db_model: Option<&crate::models::Model>,
    model_name: &str,
) -> bool {
    if may_have_voucher
        && crate::relay::voucher::has_available_count_voucher(
            &state.db,
            user_id,
            db_model,
            model_name,
            model_name,
        )
        .await
    {
        return true;
    }
    #[cfg(feature = "commercial_plugins")]
    if may_have_coupon
        && crate::api::plugins::marketing_membership::billing::has_available_count_coupon(
            state,
            user_id,
            db_model,
            model_name,
            model_name,
        )
        .await
    {
        return true;
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = may_have_coupon;
    false
}

/// 本模型当前可用的卡券总额（模型卡券 + 会员消费面值）。仅供入口快速判定；实际占用以预扣行锁事务为准。
pub(crate) async fn model_card_capacity(
    state: &AppState,
    user_id: &str,
    merchant_id: i64,
    db_model: Option<&crate::models::Model>,
    model_name: &str,
    check_count: bool,
) -> f64 {
    if merchant_id != 0 { return 0.0; }
    let (may_have_voucher, may_have_coupon) =
        crate::relay::relay_settings::get_cached_user_card_flags(user_id).unwrap_or((true, true));
    if !may_have_voucher && !may_have_coupon {
        return 0.0;
    }
    if check_count
        && has_available_count_card(
            state,
            user_id,
            may_have_voucher,
            may_have_coupon,
            db_model,
            model_name,
        )
        .await
    {
        return 1_000_000.0;
    }
    let vouchers: f64 = if may_have_voucher {
        crate::relay::voucher::active_vouchers_for_model(
            &state.db,
            user_id,
            db_model,
            model_name,
            model_name,
            None,
        )
        .await
        .iter()
        .map(|v| v.remaining)
        .sum()
    } else {
        0.0
    };
    #[cfg(feature = "commercial_plugins")]
    let coupons: f64 = if may_have_coupon {
        crate::api::plugins::marketing_membership::billing::active_coupon_credits_for_model(
            state,
            user_id,
            db_model,
            model_name,
            model_name,
            None,
        )
        .await
        .iter()
        .map(|c| c.remaining)
        .sum()
    } else {
        0.0
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let coupons = {
        let _ = may_have_coupon;
        0.0
    };
    crate::money::round_money(vouchers + coupons)
}

/// 预扣门槛：付款账户可用资金（余额 + 赠送 + 信控）加上本模型可用卡券能否覆盖 `pre_deduction`。
/// 团队密钥（`team_id > 0`）核验团队创建者账户资金与创建者名下卡券；个人密钥核验调用者本人账户。
pub async fn funds_cover_pre_deduction(
    state: &AppState,
    token: &ApiToken,
    merchant_id: i64,
    avail: f64,
    pre_deduction: f64,
    db_model: Option<&crate::models::Model>,
    model_name: &str,
) -> bool {
    let (payer_user_id, payer_avail) = if token.team_id > 0 {
        if avail < 0.0 {
            return false;
        }
        let Ok(info) = super::team_wallet::check_team_access(state, token).await else {
            return false;
        };
        (info.owner_user_id, info.owner_avail)
    } else {
        (token.user_id.clone(), avail)
    };
    if payer_avail < 0.0 {
        return false;
    }
    if payer_avail >= pre_deduction && payer_avail > 0.0 {
        return true;
    }
    let cap = model_card_capacity(state, &payer_user_id, merchant_id, db_model, model_name, true).await;
    cap > 0.0 && crate::money::round_money(payer_avail.max(0.0) + cap) >= pre_deduction
}

/// 校验用户是否具备可用资金（系统余额 + 赠送余额 + 授信额度 > 0，或持有有效模型卡券/会员面值；且现金账户未处于欠费状态）。
/// 用于网关鉴权层（`api_key_middleware`）及付费插件/素材入口拦截零资金“白号”与欠费账户。
pub async fn ensure_user_has_funds(state: &AppState, user_id: &str) -> AppResult<()> {
    let row: Option<(f64, f64, f64, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT balance, gift_balance, credit_limit, merchant_id FROM users WHERE id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((b, gb, cl, merchant_id)) = row else {
        return Err(AppError::Unauthorized);
    };

    let avail = crate::money::user_available_funds(b, gb, cl);
    if avail < 0.0 {
        return Err(AppError::PaymentRequired(
            "账户已欠费，请先充值补齐欠款后再发起调用".to_string(),
        ));
    }

    if avail > 0.0 {
        return Ok(());
    }

    if merchant_id == 0 && user_has_any_active_voucher_or_coupon(state, user_id).await {
        return Ok(());
    }

    Err(AppError::PaymentRequired(
        "账户无可用资金，请先充值后再发起调用".to_string(),
    ))
}
