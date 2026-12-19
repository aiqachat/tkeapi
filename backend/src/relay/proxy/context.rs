/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::AppResult;
use crate::AppState;

#[derive(Clone)]
pub struct UserContext {
    pub user_id: String,
    pub merchant_id: i64,
    pub user_group: String,
    pub level_id: String,
    pub balance: f64,
    pub discount: f64,
    pub discount_type: i64,
    /// 用户模型单独折扣(JSON: {"mid": discount})，优先于用户等级折扣
    pub model_discounts: Option<String>,
    /// 用户是否持有有效（或本笔在途已占用）的模型兑换卡券
    pub has_active_voucher: bool,
    /// 用户是否持有有效（或本笔在途已占用）的会员消费面值
    pub has_active_coupon: bool,
}

impl UserContext {
    /// 仅折扣字段参与计费时的轻量上下文（异步任务结算等）
    pub fn from_discounts(
        discount: f64,
        discount_type: i64,
        model_discounts: Option<String>,
    ) -> Self {
        Self {
            user_id: String::new(),
            merchant_id: 0,
            user_group: String::new(),
            level_id: String::new(),
            balance: 0.0,
            discount,
            discount_type,
            model_discounts,
            has_active_voucher: false,
            has_active_coupon: false,
        }
    }
}

pub(super) fn merchant_card_flags(merchant_id: i64, voucher: bool, coupon: bool) -> (bool, bool) {
    if merchant_id == 0 { (voucher, coupon) } else { (false, false) }
}

pub async fn get_user_context(
    state: &AppState,
    user_id: &str,
    team_id: i64,
) -> AppResult<UserContext> {
    // 单次查询取齐调用者等级折扣与时区，同时确定计费付款人（个人为 u.id，团队为创建者 t.owner_user_id）
    // 与渠道路由权限归属（团队调用继承创建者等级，计价折扣仍沿用调用者本人等级），
    // 并按付款人探测有效模型卡券与会员消费面值（不污染调用者个人卡券缓存）。
    let sql = if team_id > 0 {
        "SELECT COALESCE(NULLIF(ou.user_group, ''), u.user_group), \
                CASE WHEN NULLIF(t.owner_user_id, '') IS NOT NULL THEN COALESCE(oul.id, 0) ELSE COALESCE(ul.id, 0) END, \
                u.balance, u.gift_balance, u.credit_limit, \
                COALESCE(ul.discount, 1.0), COALESCE(ul.discount_type, 0), u.model_discounts, u.timezone, \
                COALESCE(NULLIF(t.owner_user_id, ''), u.id) AS payer_id, \
                EXISTS ( \
                    SELECT 1 FROM user_model_vouchers v \
                    WHERE v.user_id = t.owner_user_id AND v.status = 1 \
                      AND (v.remaining > 0 OR EXISTS (SELECT 1 FROM user_model_voucher_holds h WHERE h.voucher_id = v.id)) \
                      AND (v.expires_at IS NULL OR v.expires_at > CURRENT_TIMESTAMP) \
                ), \
                EXISTS ( \
                    SELECT 1 FROM mkt_member_credits c \
                    WHERE c.user_id = t.owner_user_id AND c.status IN ('active', 'exhausted') \
                      AND (c.remaining > 0 OR EXISTS (SELECT 1 FROM mkt_coupon_holds h WHERE h.credit_id = c.id AND h.amount > h.restored)) \
                      AND (c.expires_at IS NULL OR c.expires_at > CURRENT_TIMESTAMP) \
                ), \
                COALESCE(ul.id, 0), u.merchant_id \
         FROM users u \
         LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         LEFT JOIN user_teams t ON t.id = ? \
         LEFT JOIN users ou ON ou.id = t.owner_user_id \
         LEFT JOIN user_levels oul ON ou.user_group = oul.group_key \
         WHERE u.id = ?"
    } else {
        "SELECT u.user_group, COALESCE(ul.id, 0), u.balance, u.gift_balance, u.credit_limit, \
                COALESCE(ul.discount, 1.0), COALESCE(ul.discount_type, 0), u.model_discounts, u.timezone, \
                u.id AS payer_id, \
                EXISTS ( \
                    SELECT 1 FROM user_model_vouchers v \
                    WHERE v.user_id = u.id AND v.status = 1 \
                      AND (v.remaining > 0 OR EXISTS (SELECT 1 FROM user_model_voucher_holds h WHERE h.voucher_id = v.id)) \
                      AND (v.expires_at IS NULL OR v.expires_at > CURRENT_TIMESTAMP) \
                ), \
                EXISTS ( \
                    SELECT 1 FROM mkt_member_credits c \
                    WHERE c.user_id = u.id AND c.status IN ('active', 'exhausted') \
                      AND (c.remaining > 0 OR EXISTS (SELECT 1 FROM mkt_coupon_holds h WHERE h.credit_id = c.id AND h.amount > h.restored)) \
                      AND (c.expires_at IS NULL OR c.expires_at > CURRENT_TIMESTAMP) \
                ), \
                COALESCE(ul.id, 0), u.merchant_id \
         FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         WHERE u.id = ?"
    };
    type UserCtxRow = (String, i64, f64, f64, f64, f64, i64, Option<String>, Option<String>, String, bool, bool, i64, i64);
    let formatted_sql = state.db.format_query(sql);
    let q = sqlx::query_as(&formatted_sql);
    let q = if team_id > 0 { q.bind(team_id) } else { q };
    let (mut g, mut l_id, b, gb, cl, mut d, mut dt, md, tz, payer_id, has_voucher, raw_has_coupon, caller_l_id, merchant_id): UserCtxRow =
        q.bind(user_id).fetch_one(&state.db.pool).await?;

    crate::relay::relay_settings::put_cached_user_timedisplay(user_id, tz.as_deref());
    #[cfg(feature = "commercial_plugins")]
    let has_coupon = raw_has_coupon
        && crate::api::plugins::marketing_membership::billing::plugin_enabled(state).await;
    #[cfg(not(feature = "commercial_plugins"))]
    let has_coupon = {
        let _ = raw_has_coupon;
        false
    };
    let (has_voucher, has_coupon) = merchant_card_flags(merchant_id, has_voucher, has_coupon);
    crate::relay::relay_settings::put_cached_user_card_flags(&payer_id, has_voucher, has_coupon);

    // 若渠道权限归属等级或调用者等级已被删除/失配，回退继承系统默认等级，防退化为 0 (DISC_ALL)
    if l_id == 0 || caller_l_id == 0 {
        if let Ok(Some((def_id, def_group, def_d, def_dt))) =
            sqlx::query_as::<_, (i64, String, f64, i64)>(&state.db.format_query(
                "SELECT id, group_key, discount, discount_type FROM user_levels \
                 WHERE is_default = 1 OR group_key = 'default' \
                 ORDER BY is_default DESC, id ASC LIMIT 1",
            ))
            .fetch_optional(&state.db.pool)
            .await
        {
            if l_id == 0 {
                l_id = def_id;
                g = def_group;
            }
            if caller_l_id == 0 {
                d = def_d;
                dt = def_dt;
            }
        }
    }

    let total_avail = crate::money::user_available_funds(b, gb, cl);
    Ok(UserContext {
        user_id: payer_id,
        merchant_id,
        user_group: g,
        level_id: l_id.to_string(),
        balance: total_avail,
        discount: d,
        discount_type: dt,
        model_discounts: md,
        has_active_voucher: has_voucher,
        has_active_coupon: has_coupon,
    })
}

/// 正常商户请求继续走冻结定价与结算；非法归属不能降级成直属计费。
pub fn require_merchant_pricing(ctx: &UserContext) -> AppResult<()> {
    if ctx.merchant_id < 0 {
        return Err(crate::error::AppError::Forbidden("商户归属无效".into()));
    }
    #[cfg(not(feature = "commercial_plugins"))]
    if ctx.merchant_id > 0 {
        return Err(crate::error::AppError::Forbidden("当前版本不支持商户计费".into()));
    }
    Ok(())
}

pub const DISC_LEVEL: i64 = 1;      // 1. 用户等级折扣
pub const DISC_USER_MODEL: i64 = 2; // 2. 用户模型折扣
pub const DISC_GLOBAL: i64 = 4;     // 3. 模型全站折扣
pub const DISC_CHANNEL: i64 = 8;    // 4. 上游渠道倍率
pub const DISC_ALL: i64 = 15;
pub const DISC_V2_FLAG: i64 = 16;
/// 5. 模型站点折扣限价（仅单选，与前 4 项互斥；编码为 `DISC_V2_FLAG | DISC_SITE_FLOOR = 48`）
pub const DISC_SITE_FLOOR: i64 = 32;

#[inline]
pub fn normalize_discount_mask(discount_type: i64) -> i64 {
    if discount_type >= DISC_V2_FLAG {
        if (discount_type & DISC_SITE_FLOOR) != 0 {
            DISC_SITE_FLOOR
        } else {
            discount_type & DISC_ALL
        }
    } else {
        match discount_type {
            1 => DISC_USER_MODEL | DISC_GLOBAL,
            2 => DISC_LEVEL | DISC_USER_MODEL,
            _ => DISC_ALL,
        }
    }
}

/// 落库前规范化 `user_levels.discount_type`：保持旧枚举兼容，新版位掩码严格收敛为合法位且强制第 5 项单选互斥
#[inline]
pub fn normalize_stored_discount_type(discount_type: i64) -> i64 {
    if discount_type >= DISC_V2_FLAG {
        DISC_V2_FLAG | normalize_discount_mask(discount_type)
    } else {
        discount_type
    }
}

fn resolve_discount_with_model_rates(
    site_floor: Option<f64>,
    global_disc: Option<f64>,
    level_discount: f64,
    user_model_discount: Option<f64>,
    channel_rate: f64,
    discount_type: i64,
) -> (f64, &'static str) {
    let mask = normalize_discount_mask(discount_type);
    if mask == DISC_SITE_FLOOR {
        if let Some(floor) = site_floor.filter(|&v| v.is_finite() && v >= 0.0) {
            return (floor, "站点折扣限价");
        }
        if let Some(global) = global_disc.filter(|&v| v.is_finite() && v >= 0.0) {
            return (global, "全站折扣");
        }
        return (1.0, "默认倍率");
    }
    let candidates = [
        (DISC_LEVEL, Some(level_discount), "用户等级折扣"),
        (DISC_USER_MODEL, user_model_discount, "用户模型折扣"),
        (DISC_GLOBAL, global_disc, "全站折扣"),
        (DISC_CHANNEL, Some(channel_rate), "渠道倍率"),
    ];

    let mut min_discount = f64::MAX;
    let mut source = "默认倍率";
    for (bit, val_opt, label) in candidates {
        if (mask & bit) != 0 {
            if let Some(val) = val_opt.filter(|&v| {
                v.is_finite()
                    && v < min_discount
                    && if bit == DISC_GLOBAL { v >= 0.0 } else { v > 0.0 }
            }) {
                min_discount = val;
                source = label;
            }
        }
    }

    if min_discount == f64::MAX {
        (1.0, "默认倍率")
    } else {
        (min_discount, source)
    }
}

/// 统一折扣策略：
/// - 勾选互斥项 `DISC_SITE_FLOOR` 时：开启 API 折扣限价直接按生效限价计费，未开启限价按模型全站折扣（未打折则 1.0 原价）计费；
/// - 否则对已勾选的前 4 项（等级/用户模型/全站/渠道倍率）取最低值，再由 `clamp_discount_floor` 保底限价。
pub fn resolve_discount(
    db_model: Option<&crate::models::Model>,
    level_discount: f64,
    user_model_discount: Option<f64>,
    channel_rate: f64,
    discount_type: i64,
) -> (f64, &'static str) {
    let site_floor = db_model
        .filter(|m| m.site_discount_enabled == 1)
        .map(|m| m.site_discount);
    let global_disc = db_model
        .filter(|m| m.global_discount_enabled == 1)
        .map(|m| m.global_discount);
    resolve_discount_with_model_rates(
        site_floor,
        global_disc,
        level_discount,
        user_model_discount,
        channel_rate,
        discount_type,
    )
}

/// 聊天模型缓存读取独立折扣策略：
/// - 限价与全站维度分别改用 `effective_cache_read_site_discount` / `effective_cache_read_global_discount`（未单开时跟随常规生效值），其余维度同 `resolve_discount`。
pub fn resolve_cache_read_discount(
    db_model: Option<&crate::models::Model>,
    level_discount: f64,
    user_model_discount: Option<f64>,
    channel_rate: f64,
    discount_type: i64,
) -> (f64, &'static str) {
    let site_floor = db_model
        .filter(|m| m.site_discount_enabled == 1)
        .map(crate::models::Model::effective_cache_read_site_discount);
    let global_disc = db_model
        .filter(|m| m.global_discount_enabled == 1)
        .map(crate::models::Model::effective_cache_read_global_discount);
    resolve_discount_with_model_rates(
        site_floor,
        global_disc,
        level_discount,
        user_model_discount,
        channel_rate,
        discount_type,
    )
}

/// API折扣限价：有效倍率不得低于模型 `site_discount`（未建档模型默认以 1.0 保底防穿透）
#[inline]
pub fn clamp_discount_floor(
    effective: f64,
    db_model: Option<&crate::models::Model>,
) -> Option<f64> {
    let floor = match db_model {
        Some(m) if m.site_discount_enabled == 1 => m.site_discount,
        Some(_) => return None,
        None => 1.0,
    };
    (effective < floor - 1e-6).then_some(floor)
}

/// 聊天模型缓存读取 API 折扣限价：当 `site_discount_enabled == 1` 时按 `effective_cache_read_site_discount` 保底（未单独开启时跟随 `site_discount`）
#[inline]
pub fn clamp_cache_read_discount_floor(
    effective: f64,
    db_model: Option<&crate::models::Model>,
) -> Option<f64> {
    let floor = match db_model {
        Some(m) if m.site_discount_enabled == 1 => m.effective_cache_read_site_discount(),
        Some(_) => return None,
        None => 1.0,
    };
    (effective < floor - 1e-6).then_some(floor)
}

/// 卡券折扣限价：模型开启独立「卡券折扣限价」(`voucher_site_discount_enabled == 1`) 时按 `voucher_site_discount` 保底；
/// 未开启时回退遵循原来的「API折扣限价」(`clamp_discount_floor`)
#[inline]
pub fn clamp_voucher_discount_floor(
    effective: f64,
    db_model: Option<&crate::models::Model>,
) -> Option<f64> {
    if let Some(m) = db_model {
        if m.voucher_site_discount_enabled == 1
            && m.voucher_site_discount.is_finite()
            && m.voucher_site_discount > 0.0
        {
            return (effective < m.voucher_site_discount - 1e-6)
                .then_some(m.voucher_site_discount);
        }
    }
    clamp_discount_floor(effective, db_model)
}

/// 聊天模型缓存读取卡券折扣限价：开启独立「卡券折扣限价」时，若单独开启缓存读取卡券限价则按 `cache_read_voucher_site_discount` 保底，
/// 否则跟随 `voucher_site_discount`；未开启「卡券折扣限价」时回退缓存读取 API 限价
#[inline]
pub fn clamp_cache_read_voucher_discount_floor(
    effective: f64,
    db_model: Option<&crate::models::Model>,
) -> Option<f64> {
    if let Some(m) = db_model {
        if m.voucher_site_discount_enabled == 1 {
            if m.cache_read_voucher_site_discount_enabled == 1 {
                let floor =
                    crate::models::normalize_positive_discount(m.cache_read_voucher_site_discount);
                return (effective < floor - 1e-6).then_some(floor);
            }
            if m.voucher_site_discount.is_finite() && m.voucher_site_discount > 0.0 {
                return (effective < m.voucher_site_discount - 1e-6)
                    .then_some(m.voucher_site_discount);
            }
        }
    }
    clamp_cache_read_discount_floor(effective, db_model)
}

/// 一次解析用户 model_discounts JSON，返回 `(常规生效专属折扣, 聊天缓存读取生效专属折扣)`
pub fn parse_user_model_discount_pair_at(
    model_discounts: &Option<String>,
    mid: &str,
    is_seedance2: bool,
    tier: Option<&str>,
    current_dt: chrono::NaiveDateTime,
) -> (Option<f64>, Option<f64>) {
    let map = crate::models::parse_user_model_discounts(model_discounts.as_deref());
    match map.get(mid) {
        Some(entry) => (
            entry.resolve_for_billing(is_seedance2, tier, current_dt),
            entry.resolve_cache_read_for_billing(current_dt),
        ),
        None => (None, None),
    }
}

/// 从用户 model_discounts JSON 中按站点当前墙钟时间与分辨率档位提取指定模型(mid)的生效中专属折扣
#[cfg(test)]
pub fn parse_user_model_discount_at(
    model_discounts: &Option<String>,
    mid: &str,
    is_seedance2: bool,
    tier: Option<&str>,
    current_dt: chrono::NaiveDateTime,
) -> Option<f64> {
    parse_user_model_discount_pair_at(model_discounts, mid, is_seedance2, tier, current_dt).0
}
