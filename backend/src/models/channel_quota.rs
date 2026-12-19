/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 渠道分组 / 上游预设共用的日·周·月·总额度判定（-1 = 无限）及额度统计口径（折后实付价 / 模型原价）

/// 额度统计方式：0 = 按站点实际给用户折扣计价后的金额（默认，保持既有行为不变）
pub const QUOTA_BILLING_MODE_DISCOUNTED: i64 = 0;
/// 额度统计方式：1 = 按站点模型不打折计费规则的原始价格
pub const QUOTA_BILLING_MODE_ORIGINAL: i64 = 1;

/// 额度耗尽自动关闭/暂时禁用原因前缀（写入 `channels.config.disable_reason` 或 `upstream_overrides[id].disable_reason`）
pub const QUOTA_EXHAUSTED_REASON_PREFIX: &str = "quota_exhausted";
/// 高可用渠道分组因全部绑定子渠道均已耗尽/不可用而触发的整组暂时禁用原因
pub const QUOTA_EXHAUSTED_HA_ALL_REASON: &str = "quota_exhausted:ha_all";

/// 判断禁用原因是否由上游预设额度耗尽自动触发（用于周期刷新/重置/调额后安全自动恢复，绝不误动手动禁用或域名白名单关闭）
#[inline]
pub fn is_quota_exhausted_reason(reason: Option<&str>) -> bool {
    reason.is_some_and(|r| r.starts_with(QUOTA_EXHAUSTED_REASON_PREFIX))
}

/// 将 `db_remaining_min_micros` 的维度耗尽文案映射为持久化原因编码
#[inline]
pub fn quota_exhausted_reason_from_msg(msg: &str) -> &'static str {
    let bare = msg
        .strip_prefix("渠道")
        .or_else(|| msg.strip_prefix("上游"))
        .unwrap_or(msg);
    match bare {
        "总额度已耗尽" => "quota_exhausted:total",
        "今日额度已耗尽" => "quota_exhausted:daily",
        "本周额度已耗尽" => "quota_exhausted:weekly",
        "本月额度已耗尽" => "quota_exhausted:monthly",
        _ => QUOTA_EXHAUSTED_REASON_PREFIX,
    }
}

/// 将持久化原因编码还原为中文维度提示文案（供接口拦截提示与日志复用）
#[inline]
pub fn quota_exhausted_label_cn(reason: &str) -> &'static str {
    match reason {
        "quota_exhausted:total" => "总额度已耗尽",
        "quota_exhausted:daily" => "今日额度已耗尽",
        "quota_exhausted:weekly" => "本周额度已耗尽",
        "quota_exhausted:monthly" => "本月额度已耗尽",
        QUOTA_EXHAUSTED_HA_ALL_REASON => "所有上游渠道额度均已耗尽",
        _ => "额度已耗尽",
    }
}

/// 规范化额度统计方式输入（仅接受 0 / 1，非法值回退默认 0）
#[inline(always)]
pub fn normalize_quota_billing_mode(mode: i64) -> i64 {
    if mode == QUOTA_BILLING_MODE_ORIGINAL {
        QUOTA_BILLING_MODE_ORIGINAL
    } else {
        QUOTA_BILLING_MODE_DISCOUNTED
    }
}

/// 按额度统计口径选择应计入配额的金额（0=折后实付价，1=模型计费规则原价）
#[inline(always)]
pub fn select_quota_amount(mode: i64, discounted_cost: f64, original_cost: f64) -> f64 {
    if mode == QUOTA_BILLING_MODE_ORIGINAL {
        original_cost.max(0.0)
    } else {
        discounted_cost.max(0.0)
    }
}

#[inline(always)]
pub fn to_quota_micros(v: f64) -> u64 {
    if v <= 0.0 {
        0
    } else {
        (v * crate::money::MONEY_SCALE).round() as u64
    }
}

/// 周期内有效已用量：跨周期则视为 0
#[inline]
pub fn effective_period_used(used: f64, last_reset: &str, now_key: &str) -> f64 {
    if last_reset != now_key {
        0.0
    } else {
        used
    }
}

const QUOTA_MSGS: [[&str; 4]; 2] = [
    [
        "渠道总额度已耗尽",
        "渠道今日额度已耗尽",
        "渠道本周额度已耗尽",
        "渠道本月额度已耗尽",
    ],
    [
        "上游总额度已耗尽",
        "上游今日额度已耗尽",
        "上游本周额度已耗尽",
        "上游本月额度已耗尽",
    ],
];

/// 校验剩余额度是否足以覆盖在途/待刷增量与本次请求开销（无线额时短路，0 DashMap 访问、0 堆分配）
#[inline]
pub fn check_remaining_quota(
    rem_opt: Option<(u64, &'static str)>,
    extra_micros: impl FnOnce() -> u64,
    req_cost: f64,
) -> Result<(), &'static str> {
    let Some((rem, msg)) = rem_opt else {
        return Ok(());
    };
    let extra = extra_micros();
    if extra >= rem || rem - extra < to_quota_micros(req_cost) {
        return Err(msg);
    }
    Ok(())
}

/// 计算 DB 基准已用量距离四维限额的最小剩余微单位额度及对应耗尽文案（按 总→日→周→月 优先级；全无限额时返回 None）
#[allow(clippy::too_many_arguments)]
pub fn db_remaining_min_micros(
    total_limit: f64,
    total_used: f64,
    daily_limit: f64,
    daily_used: f64,
    last_reset_day: &str,
    now_day: &str,
    weekly_limit: f64,
    weekly_used: f64,
    last_reset_week: &str,
    now_week: &str,
    monthly_limit: f64,
    monthly_used: f64,
    last_reset_month: &str,
    now_month: &str,
    is_upstream: bool,
) -> Option<(u64, &'static str)> {
    let msgs = &QUOTA_MSGS[usize::from(is_upstream)];
    let mut min_rem: Option<(u64, &'static str)> = None;
    let mut check_dim = |limit: f64, used: f64, msg: &'static str| {
        if limit >= 0.0 {
            let rem = to_quota_micros(limit).saturating_sub(to_quota_micros(used.max(0.0)));
            if min_rem.is_none_or(|(cur, _)| rem < cur) {
                min_rem = Some((rem, msg));
            }
        }
    };
    check_dim(total_limit, total_used, msgs[0]);
    if daily_limit >= 0.0 {
        check_dim(
            daily_limit,
            effective_period_used(daily_used, last_reset_day, now_day),
            msgs[1],
        );
    }
    if weekly_limit >= 0.0 {
        check_dim(
            weekly_limit,
            effective_period_used(weekly_used, last_reset_week, now_week),
            msgs[2],
        );
    }
    if monthly_limit >= 0.0 {
        check_dim(
            monthly_limit,
            effective_period_used(monthly_used, last_reset_month, now_month),
            msgs[3],
        );
    }
    min_rem
}

/// 消费累加（跨日/周/月懒重置，并刷新最后使用时间）
pub fn consume_quota_sql(table: &str) -> String {
    format!(
        "UPDATE {table} SET \
         quota_used = quota_used + ?, \
         daily_quota_used = CASE WHEN COALESCE(last_reset_day, '') <> ? THEN ? ELSE daily_quota_used + ? END, \
         weekly_quota_used = CASE WHEN COALESCE(last_reset_week, '') <> ? THEN ? ELSE weekly_quota_used + ? END, \
         monthly_quota_used = CASE WHEN COALESCE(last_reset_month, '') <> ? THEN ? ELSE monthly_quota_used + ? END, \
         last_reset_day = ?, \
         last_reset_week = ?, \
         last_reset_month = ?, \
         last_used_at = CURRENT_TIMESTAMP \
         WHERE id = ?"
    )
}

/// 退款扣减（仅回退当前周期内已用量）
pub fn refund_quota_sql(table: &str) -> String {
    format!(
        "UPDATE {table} SET \
         quota_used = GREATEST(0, quota_used - ?), \
         daily_quota_used = CASE WHEN COALESCE(last_reset_day, '') = ? THEN GREATEST(0, daily_quota_used - ?) ELSE daily_quota_used END, \
         weekly_quota_used = CASE WHEN COALESCE(last_reset_week, '') = ? THEN GREATEST(0, weekly_quota_used - ?) ELSE weekly_quota_used END, \
         monthly_quota_used = CASE WHEN COALESCE(last_reset_month, '') = ? THEN GREATEST(0, monthly_quota_used - ?) ELSE monthly_quota_used END \
         WHERE id = ?"
    )
}

/// 手动清零全部已用量
pub fn reset_quota_sql(table: &str) -> String {
    format!(
        "UPDATE {table} SET \
         quota_used = 0, \
         daily_quota_used = 0, \
         weekly_quota_used = 0, \
         monthly_quota_used = 0, \
         mc_total_epoch = mc_total_epoch + 1, \
         mc_daily_epoch = mc_daily_epoch + 1, \
         mc_weekly_epoch = mc_weekly_epoch + 1, \
         mc_monthly_epoch = mc_monthly_epoch + 1, \
         last_reset_day = '', \
         last_reset_week = '', \
         last_reset_month = '', \
         updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?"
    )
}
