/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 团队计费归属、成员日/周/月配额守卫与钱包结算（SSOT）。
//! 团队不再维护独立钱包：
//! - 成员调用直扣团队创建者（`user_teams.owner_user_id`）的个人钱包、模型卡券与会员消费面值；
//! - 每个成员在 `user_team_members` 上独立配置 `daily / weekly / monthly` 限额，按创建者时区自然周期懒重置，
//!   并在内存中持在途预占槽位防并发穿仓。

use dashmap::DashMap;
use sqlx::{Postgres, Transaction};
use std::sync::{Arc, OnceLock};

use crate::db::Database;
use crate::error::{AppError, AppResult};
use crate::models::ApiToken;
use crate::relay::quota_memory::{to_micros, QuotaSlot};
use crate::time_system::local_period_keys;
use crate::AppState;

/// 团队归属创建者缓存（团队创建者不可变更，解散或清库时驱逐）
fn team_owner_map() -> &'static DashMap<i64, String> {
    static MAP: OnceLock<DashMap<i64, String>> = OnceLock::new();
    MAP.get_or_init(DashMap::new)
}

/// 成员配额内存槽位 `(team_id, user_id) -> QuotaSlot`
fn member_quota_slots() -> &'static DashMap<(i64, String), Arc<QuotaSlot>> {
    static MAP: OnceLock<DashMap<(i64, String), Arc<QuotaSlot>>> = OnceLock::new();
    MAP.get_or_init(DashMap::new)
}

/// 在途挂起日志绑定的成员配额预占 `log_id -> (slot, held_micros)`
fn member_inflight_logs() -> &'static DashMap<i64, (Arc<QuotaSlot>, u64)> {
    static MAP: OnceLock<DashMap<i64, (Arc<QuotaSlot>, u64)>> = OnceLock::new();
    MAP.get_or_init(DashMap::new)
}

/// 按付款人隔离的钱包事务并发许可：限制单户最多 3 路同时进钱包锁，防止单大户占满全站连接池
const USER_WALLET_TX_CONCURRENCY: usize = 3;
pub(crate) const USER_WALLET_TX_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

fn user_wallet_semaphores() -> &'static DashMap<String, std::sync::Weak<tokio::sync::Semaphore>> {
    static MAP: OnceLock<DashMap<String, std::sync::Weak<tokio::sync::Semaphore>>> =
        OnceLock::new();
    MAP.get_or_init(DashMap::new)
}

/// 获取付款人钱包事务并发许可（预扣传 `Some(USER_WALLET_TX_WAIT)` 超时返 503，结算传 `None` 严防误退）
pub(crate) async fn acquire_user_wallet_permit(
    payer_user_id: &str,
    wait: Option<std::time::Duration>,
) -> Result<Option<tokio::sync::OwnedSemaphorePermit>, sqlx::Error> {
    if payer_user_id.is_empty() {
        return Ok(None);
    }
    let map = user_wallet_semaphores();
    let sem = if let Some(existing) = map.get(payer_user_id).and_then(|w| w.upgrade()) {
        existing
    } else {
        let mut entry = map.entry(payer_user_id.to_string()).or_default();
        entry.upgrade().unwrap_or_else(|| {
            let fresh = Arc::new(tokio::sync::Semaphore::new(USER_WALLET_TX_CONCURRENCY));
            *entry = Arc::downgrade(&fresh);
            fresh
        })
    };
    let permit = match wait {
        Some(limit) => match tokio::time::timeout(limit, sem.acquire_owned()).await {
            Ok(Ok(p)) => p,
            Ok(Err(_)) | Err(_) => return Err(sqlx::Error::PoolTimedOut),
        },
        None => sem
            .acquire_owned()
            .await
            .map_err(|_| sqlx::Error::PoolTimedOut)?,
    };
    Ok(Some(permit))
}

pub(crate) fn vacuum_user_wallet_semaphores() {
    user_wallet_semaphores().retain(|_, w| w.strong_count() > 0);
}

pub fn invalidate_member_quota(team_id: i64, user_id: &str) {
    if team_id > 0 && !user_id.is_empty() {
        member_quota_slots().remove(&(team_id, user_id.to_string()));
    }
}

pub fn invalidate_team(team_id: i64) {
    if team_id > 0 {
        team_owner_map().remove(&team_id);
        member_quota_slots().retain(|k, _| k.0 != team_id);
    }
}

pub fn clear_all() {
    team_owner_map().clear();
    member_quota_slots().clear();
    member_inflight_logs().clear();
    user_wallet_semaphores().clear();
}

/// 解析团队实际付款人 `owner_user_id`（不过滤 status，确保异步终态结算/退费仍能原路退回创建者）。
pub async fn resolve_team_payer_id(db: &Database, team_id: i64) -> Result<String, sqlx::Error> {
    if team_id <= 0 {
        return Ok(String::new());
    }
    if let Some(owner) = team_owner_map().get(&team_id) {
        return Ok(owner.value().clone());
    }
    let owner: Option<String> = sqlx::query_scalar(&db.format_query(
        "SELECT owner_user_id FROM user_teams WHERE id = ?",
    ))
    .bind(team_id)
    .fetch_optional(&db.pool)
    .await?;
    let owner = owner.unwrap_or_default();
    if !owner.is_empty() {
        team_owner_map().insert(team_id, owner.clone());
    }
    Ok(owner)
}

/// 统一解析账单归属付款用户：`team_id > 0` 为团队创建者，否则为 `user_id` 本人。
pub async fn resolve_payer_user_id(
    db: &Database,
    user_id: &str,
    team_id: i64,
) -> Result<String, sqlx::Error> {
    if team_id <= 0 {
        return Ok(user_id.to_string());
    }
    let owner = resolve_team_payer_id(db, team_id).await?;
    if owner.is_empty() {
        return Err(sqlx::Error::RowNotFound);
    }
    Ok(owner)
}

#[derive(Debug, Clone)]
pub struct TeamAccessInfo {
    pub owner_user_id: String,
    pub owner_avail: f64,
    pub owner_timedisplay: Arc<str>,
    pub member_daily_limit: f64,
    pub member_weekly_limit: f64,
    pub member_monthly_limit: f64,
    pub member_daily_used: f64,
    pub member_weekly_used: f64,
    pub member_monthly_used: f64,
    pub member_last_reset_day: String,
    pub member_last_reset_week: String,
    pub member_last_reset_month: String,
}

#[derive(sqlx::FromRow)]
struct TeamAccessRow {
    u_bal: f64,
    u_credit: f64,
    team_enabled: i64,
    active_member: Option<i64>,
    owner_user_id: Option<String>,
    owner_status: i64,
    owner_bal: f64,
    owner_gift: f64,
    owner_credit: f64,
    owner_tz: Option<String>,
    member_daily_limit: f64,
    member_weekly_limit: f64,
    member_monthly_limit: f64,
    member_daily_used: f64,
    member_weekly_used: f64,
    member_monthly_used: f64,
    member_last_reset_day: String,
    member_last_reset_week: String,
    member_last_reset_month: String,
}

/// 团队令牌运行期准入、创建者可用资金与成员配额单次核验（SSOT）：
/// 1. 校验调用者个人现金账户未穿仓欠费（402）；
/// 2. 校验调用者等级或个人覆盖已开启团队功能（403）；
/// 3. 校验团队处于启用状态、创建者启用且调用者仍在团队内（403）；
/// 4. 校验团队创建者现金账户未穿仓欠费（402），返回创建者可用资金 `user_available_funds`、创建者时区与成员周期配额快照。
pub async fn check_team_access(
    state: &AppState,
    token: &ApiToken,
) -> AppResult<TeamAccessInfo> {
    let row: Option<TeamAccessRow> = sqlx::query_as(
        "SELECT COALESCE(u.balance, 0.0) AS u_bal, \
                COALESCE(u.credit_limit, 0.0) AS u_credit, \
                COALESCE(u.team_enabled_override, ul.team_enabled, 0::BIGINT) AS team_enabled, \
                CASE WHEN m.status = 1 AND t.status = 1 THEN 1::BIGINT ELSE NULL END AS active_member, \
                t.owner_user_id, \
                COALESCE(ou.is_active, 0::BIGINT) AS owner_status, \
                COALESCE(ou.balance, 0.0) AS owner_bal, \
                COALESCE(ou.gift_balance, 0.0) AS owner_gift, \
                COALESCE(ou.credit_limit, 0.0) AS owner_credit, \
                ou.timezone AS owner_tz, \
                COALESCE(m.daily_quota_limit, -1.0) AS member_daily_limit, \
                COALESCE(m.weekly_quota_limit, -1.0) AS member_weekly_limit, \
                COALESCE(m.monthly_quota_limit, -1.0) AS member_monthly_limit, \
                COALESCE(m.daily_quota_used, 0.0) AS member_daily_used, \
                COALESCE(m.weekly_quota_used, 0.0) AS member_weekly_used, \
                COALESCE(m.monthly_quota_used, 0.0) AS member_monthly_used, \
                COALESCE(m.last_reset_day, '') AS member_last_reset_day, \
                COALESCE(m.last_reset_week, '') AS member_last_reset_week, \
                COALESCE(m.last_reset_month, '') AS member_last_reset_month \
         FROM users u \
         LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         LEFT JOIN user_team_members m ON m.team_id = $1 AND m.user_id = u.id AND m.status = 1 \
         LEFT JOIN user_teams t ON t.id = $1 AND t.status = 1 \
         LEFT JOIN users ou ON ou.id = t.owner_user_id \
         WHERE u.id = $2",
    )
    .bind(token.team_id)
    .bind(&token.user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(r) = row else {
        return Err(AppError::Unauthorized);
    };

    if crate::money::is_cash_in_arrears(r.u_bal, r.u_credit) {
        return Err(AppError::PaymentRequired(
            "账户已欠费，请先充值补齐欠款后再发起调用".to_string(),
        ));
    }
    if r.team_enabled != 1 {
        return Err(AppError::Forbidden("当前等级未开启团队功能".to_string()));
    }
    let (Some(1), Some(owner_user_id)) =
        (r.active_member, r.owner_user_id.filter(|s| !s.is_empty()))
    else {
        return Err(AppError::Forbidden("团队不可用或你已不在团队中".to_string()));
    };
    if r.owner_status != 1 {
        return Err(AppError::Forbidden("团队创建者账户已被禁用".to_string()));
    }
    team_owner_map().insert(token.team_id, owner_user_id.clone());

    let owner_avail =
        crate::money::user_available_funds(r.owner_bal, r.owner_gift, r.owner_credit);
    if owner_avail < 0.0 {
        return Err(AppError::PaymentRequired(
            "团队创建者账户已欠费，请先补齐欠款后再发起调用".to_string(),
        ));
    }
    let owner_timedisplay = crate::relay::relay_settings::put_cached_user_timedisplay(
        &owner_user_id,
        r.owner_tz.as_deref(),
    );

    Ok(TeamAccessInfo {
        owner_user_id,
        owner_avail,
        owner_timedisplay,
        member_daily_limit: r.member_daily_limit,
        member_weekly_limit: r.member_weekly_limit,
        member_monthly_limit: r.member_monthly_limit,
        member_daily_used: r.member_daily_used,
        member_weekly_used: r.member_weekly_used,
        member_monthly_used: r.member_monthly_used,
        member_last_reset_day: r.member_last_reset_day,
        member_last_reset_week: r.member_last_reset_week,
        member_last_reset_month: r.member_last_reset_month,
    })
}

/// 挂起流水落库前的成员配额 RAII 预占凭证；Drop 时自动释放未绑定 `log_id` 的在途预占。
#[derive(Debug)]
pub struct PreLogMemberHold {
    slot: Arc<QuotaSlot>,
    amount: u64,
}

impl Drop for PreLogMemberHold {
    fn drop(&mut self) {
        if self.amount > 0 {
            self.slot.release_hold(self.amount, 0);
        }
    }
}

fn get_or_init_member_slot(info: &TeamAccessInfo, team_id: i64, user_id: &str) -> Arc<QuotaSlot> {
    let keys = local_period_keys(&info.owner_timedisplay);
    let slot = member_quota_slots()
        .entry((team_id, user_id.to_string()))
        .or_insert_with(|| {
            Arc::new(QuotaSlot::from_period_limits(
                info.member_daily_limit,
                info.member_weekly_limit,
                info.member_monthly_limit,
                info.member_daily_used,
                info.member_weekly_used,
                info.member_monthly_used,
                &info.member_last_reset_day,
                &info.member_last_reset_week,
                &info.member_last_reset_month,
                &keys,
            ))
        })
        .value()
        .clone();
    slot.refresh_period(&keys);
    slot
}

async fn load_or_init_member_slot(
    db: &Database,
    team_id: i64,
    user_id: &str,
    owner_tz: &str,
) -> Option<Arc<QuotaSlot>> {
    if team_id <= 0 || user_id.is_empty() {
        return None;
    }
    let keys = local_period_keys(owner_tz);
    let key = (team_id, user_id.to_string());
    if let Some(slot) = member_quota_slots().get(&key) {
        slot.refresh_period(&keys);
        return Some(slot.value().clone());
    }
    let row: Option<(f64, f64, f64, f64, f64, f64, String, String, String)> = sqlx::query_as(
        &db.format_query(
            "SELECT COALESCE(daily_quota_limit, -1.0), COALESCE(weekly_quota_limit, -1.0), COALESCE(monthly_quota_limit, -1.0), \
                    COALESCE(daily_quota_used, 0.0), COALESCE(weekly_quota_used, 0.0), COALESCE(monthly_quota_used, 0.0), \
                    COALESCE(last_reset_day, ''), COALESCE(last_reset_week, ''), COALESCE(last_reset_month, '') \
             FROM user_team_members WHERE team_id = ? AND user_id = ? AND status = 1 LIMIT 1",
        ),
    )
    .bind(team_id)
    .bind(user_id)
    .fetch_optional(&db.pool)
    .await
    .ok()
    .flatten();
    let (dl, wl, ml, du, wu, mu, ld, lw, lm) = row?;
    let slot = member_quota_slots()
        .entry(key)
        .or_insert_with(|| {
            Arc::new(QuotaSlot::from_period_limits(
                dl, wl, ml, du, wu, mu, &ld, &lw, &lm, &keys,
            ))
        })
        .value()
        .clone();
    slot.refresh_period(&keys);
    Some(slot)
}

/// 准入阶段按 `(team_id, user_id)` 原子预占成员日/周/月配额，返回 `(RAII 预占句柄, 成员最小剩余额度)`。
pub fn reserve_member_pre_log(
    info: &TeamAccessInfo,
    team_id: i64,
    user_id: &str,
    amount: f64,
) -> Result<(Option<PreLogMemberHold>, Option<f64>), String> {
    if team_id <= 0 || user_id.is_empty() {
        return Ok((None, None));
    }
    let slot = get_or_init_member_slot(info, team_id, user_id);
    if !slot.has_amount_limit() {
        return Ok((None, None));
    }
    let add = slot.hold_micros(to_micros(amount));
    slot.try_reserve(add, false)
        .map_err(|e| e.member_message().to_string())?;
    let rem = slot
        .remaining_min_micros()
        .map(|m| crate::money::round_money(m as f64 / crate::money::MONEY_SCALE));
    let hold = (add > 0).then_some(PreLogMemberHold { slot, amount: add });
    Ok((hold, rem))
}

/// `record_pending_log` 落库成功后，将成员配额预占交棒给 `log_id`。
pub fn bind_member_pre_log_to_log(log_id: i64, mut hold: PreLogMemberHold) {
    let amount = std::mem::replace(&mut hold.amount, 0);
    if amount > 0 && log_id > 0 {
        member_inflight_logs().insert(log_id, (Arc::clone(&hold.slot), amount));
    }
}

/// 释放挂起日志对应的成员在途配额预占（天然幂等）。
pub fn release_member_for_log(pending_log_id: Option<i64>) {
    if let Some(log_id) = pending_log_id.filter(|&id| id > 0) {
        if let Some((_, (slot, held))) = member_inflight_logs().remove(&log_id) {
            slot.release_hold(held, 0);
        }
    }
}

/// 预扣阶段按 `pending_log_id` 原子预占或补足成员配额（视频按秒放大或无预占链路直入时兜底）。
pub async fn reserve_member_for_log(
    db: &Database,
    team_id: i64,
    user_id: &str,
    amount: f64,
    owner_tz: &str,
    pending_log_id: Option<i64>,
) -> Result<(), String> {
    if team_id <= 0 || user_id.is_empty() {
        return Ok(());
    }
    let target = to_micros(amount);
    if let Some(log_id) = pending_log_id.filter(|&id| id > 0) {
        if let Some(mut entry) = member_inflight_logs().get_mut(&log_id) {
            let (ref slot, held) = *entry;
            if target > held {
                slot.try_reserve(target - held, false)
                    .map_err(|e| e.member_message().to_string())?;
                entry.1 = target;
            }
            return Ok(());
        }
    }
    let Some(slot) = load_or_init_member_slot(db, team_id, user_id, owner_tz).await else {
        return Ok(());
    };
    if !slot.has_amount_limit() {
        return Ok(());
    }
    let eff_target = slot.hold_micros(target);
    let Some(log_id) = pending_log_id.filter(|&id| id > 0) else {
        return slot
            .assert_can_cover(eff_target, false)
            .map(|_| ())
            .map_err(|e| e.member_message().to_string());
    };
    slot.try_reserve(eff_target, false)
        .map_err(|e| e.member_message().to_string())?;
    if eff_target > 0 {
        member_inflight_logs().insert(log_id, (slot, eff_target));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct MemberConsumeEvent {
    pub team_id: i64,
    pub user_id: String,
    pub amount: f64,
    pub day: String,
    pub week: String,
    pub month: String,
}

/// 结算第一步（仅内存）：释放成员在途预占并将 `amount` 累加进内存已用。
pub fn settle_member_mem(
    team_id: i64,
    user_id: &str,
    amount: f64,
    owner_tz: &str,
    pending_log_id: Option<i64>,
) -> Option<MemberConsumeEvent> {
    release_member_for_log(pending_log_id);
    let amt = crate::money::round_money(amount.max(0.0));
    if team_id <= 0 || user_id.is_empty() || amt <= 0.0 {
        return None;
    }
    let keys = local_period_keys(owner_tz);
    if let Some(slot) = member_quota_slots().get(&(team_id, user_id.to_string())) {
        slot.refresh_period(&keys);
        slot.force_add(to_micros(amt), 0);
    }
    Some(MemberConsumeEvent {
        team_id,
        user_id: user_id.to_string(),
        amount: amt,
        day: keys.day,
        week: keys.week,
        month: keys.month,
    })
}

pub fn apply_member_refund_mem(team_id: i64, user_id: &str, amount: f64) {
    if team_id <= 0 || user_id.is_empty() || amount <= 0.0 {
        return;
    }
    if let Some(slot) = member_quota_slots().get(&(team_id, user_id.to_string())) {
        slot.force_sub(amount, 0);
    }
}

const CONSUME_MEMBER_SQL: &str = "UPDATE user_team_members SET \
     daily_quota_used = CASE WHEN COALESCE(last_reset_day, '') <> $1 THEN $4 ELSE ROUND((daily_quota_used + $4)::numeric, 6)::double precision END, \
     weekly_quota_used = CASE WHEN COALESCE(last_reset_week, '') <> $2 THEN $4 ELSE ROUND((weekly_quota_used + $4)::numeric, 6)::double precision END, \
     monthly_quota_used = CASE WHEN COALESCE(last_reset_month, '') <> $3 THEN $4 ELSE ROUND((monthly_quota_used + $4)::numeric, 6)::double precision END, \
     last_reset_day = $1, \
     last_reset_week = $2, \
     last_reset_month = $3 \
     WHERE id = (SELECT id FROM user_team_members WHERE team_id = $5 AND user_id = $6 ORDER BY status DESC, id DESC LIMIT 1)";

const REFUND_MEMBER_SQL: &str = "UPDATE user_team_members SET \
     daily_quota_used = CASE WHEN COALESCE(last_reset_day, '') = $1 THEN GREATEST(ROUND((daily_quota_used - $4)::numeric, 6)::double precision, 0) ELSE daily_quota_used END, \
     weekly_quota_used = CASE WHEN COALESCE(last_reset_week, '') = $2 THEN GREATEST(ROUND((weekly_quota_used - $4)::numeric, 6)::double precision, 0) ELSE weekly_quota_used END, \
     monthly_quota_used = CASE WHEN COALESCE(last_reset_month, '') = $3 THEN GREATEST(ROUND((monthly_quota_used - $4)::numeric, 6)::double precision, 0) ELSE monthly_quota_used END \
     WHERE id = (SELECT id FROM user_team_members WHERE team_id = $5 AND user_id = $6 ORDER BY status DESC, id DESC LIMIT 1)";

/// 结算第二步（提交成功后）：将成员日/周/月已用额度持久化到 `user_team_members`。
pub async fn consume_member_flush(db: &Database, ev: Option<MemberConsumeEvent>) {
    let Some(ev) = ev.filter(|e| e.amount > 0.0) else {
        return;
    };
    if let Err(e) = sqlx::query(CONSUME_MEMBER_SQL)
        .bind(&ev.day)
        .bind(&ev.week)
        .bind(&ev.month)
        .bind(ev.amount)
        .bind(ev.team_id)
        .bind(&ev.user_id)
        .execute(&db.pool)
        .await
    {
        tracing::warn!(
            "[TeamMemberQuota] 成员配额落库失败 team_id={} user_id={} amount={:.6}: {:?}",
            ev.team_id,
            ev.user_id,
            ev.amount,
            e
        );
    }
}

/// 异步任务终态差额修正：按 `delta` 同步增减成员 DB 与内存周期已用。
pub async fn apply_member_delta_with_memory(
    tx: &mut Transaction<'_, Postgres>,
    team_id: i64,
    user_id: &str,
    delta: f64,
    owner_tz: &str,
) -> Result<(), sqlx::Error> {
    if team_id <= 0 || user_id.is_empty() || delta == 0.0 {
        return Ok(());
    }
    if delta > 0.0 {
        let amt = crate::money::round_money(delta);
        let keys = local_period_keys(owner_tz);
        sqlx::query(CONSUME_MEMBER_SQL)
            .bind(&keys.day)
            .bind(&keys.week)
            .bind(&keys.month)
            .bind(amt)
            .bind(team_id)
            .bind(user_id)
            .execute(&mut **tx)
            .await?;
        if let Some(slot) = member_quota_slots().get(&(team_id, user_id.to_string())) {
            slot.refresh_period(&keys);
            slot.force_add(to_micros(amt), 0);
        }
    } else {
        let amt = crate::money::round_money(-delta);
        refund_member_db(tx, team_id, user_id, amt, owner_tz).await?;
        apply_member_refund_mem(team_id, user_id, amt);
    }
    Ok(())
}

/// 异步任务失败/取消退款：同步退还成员周期已用额度。
pub async fn refund_member_with_memory(
    tx: &mut Transaction<'_, Postgres>,
    team_id: i64,
    user_id: &str,
    amount: f64,
    owner_tz: &str,
) -> Result<(), sqlx::Error> {
    if team_id <= 0 || user_id.is_empty() || amount <= 0.0 {
        return Ok(());
    }
    let amt = crate::money::round_money(amount);
    refund_member_db(tx, team_id, user_id, amt, owner_tz).await?;
    apply_member_refund_mem(team_id, user_id, amt);
    Ok(())
}

async fn refund_member_db(
    tx: &mut Transaction<'_, Postgres>,
    team_id: i64,
    user_id: &str,
    amount: f64,
    owner_tz: &str,
) -> Result<(), sqlx::Error> {
    let keys = local_period_keys(owner_tz);
    sqlx::query(REFUND_MEMBER_SQL)
        .bind(&keys.day)
        .bind(&keys.week)
        .bind(&keys.month)
        .bind(amount)
        .bind(team_id)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// 核算本条日志由赠送金承担（或冻结）的金额：
/// - `wallet_apply > 0`：预扣赠送金 + 本次补扣中由当前 `gift_balance` 抵扣的部分；
/// - `is_freeze`：异步受理阶段保留原冻结赠送金快照；
/// - 其余终态：收敛至 `min(wallet_settled, pre_deduct_gift)`（0 元退款时自动归 `0.0`）。
#[inline]
pub fn settled_gift_amount(
    wallet_apply: f64,
    wallet_settled: f64,
    pre_deduct_gift: f64,
    gift_balance_before: f64,
    is_freeze: bool,
) -> f64 {
    let v = if wallet_apply > 0.0 {
        pre_deduct_gift.max(0.0) + wallet_apply.min(gift_balance_before.max(0.0))
    } else if is_freeze {
        pre_deduct_gift
    } else {
        wallet_settled.min(pre_deduct_gift)
    };
    crate::money::round_money(v.max(0.0))
}

/// 统一执行付款人 `users` 钱包多退少补与已用额度累加；
/// `prepared` 为 `Some` 时表示前置已锁定 `users` 行，直接单语句落库余额与免佣本金扣除；
/// 终态赠送金实耗与预填 `log_gift_sync` 不同时，按已持锁主键回写 `logs.pre_deduct_gift`。
#[allow(clippy::too_many_arguments)]
pub async fn apply_wallet_settlement(
    tx: &mut sqlx::Transaction<'_, Postgres>,
    payer_user_id: &str,
    wallet_apply: f64,
    wallet_settled: f64,
    pre_deduct_gift: f64,
    is_freeze: bool,
    log_gift_sync: (i64, f64),
    prepared: Option<&crate::services::affiliate::PreparedConsumption>,
) -> Result<(), sqlx::Error> {
    let (locked_gift, recharge_take, redemption_take) = match prepared {
        Some(p) => (
            Some(p.gift_before),
            p.recharge_principal_take,
            p.redemption_exempt_take,
        ),
        None => (None, 0.0, 0.0),
    };
    let final_gift = if wallet_apply > 0.0 {
        let gift_before = if let Some(gift_now) = locked_gift {
            let add_gift = wallet_apply.min(gift_now.max(0.0));
            sqlx::query(
                "UPDATE users SET
                 balance = ROUND((balance - $1)::numeric, 6)::double precision,
                 gift_used_quota = ROUND((gift_used_quota + $2)::numeric, 6)::double precision,
                 gift_balance = GREATEST(ROUND((COALESCE(gift_balance, 0.0) - $3)::numeric, 6)::double precision, 0.0),
                 used_quota = ROUND((used_quota + $4)::numeric, 6)::double precision,
                 commissioned_recharge_left = CASE WHEN $5 > 0.0 THEN GREATEST(ROUND((COALESCE(commissioned_recharge_left, 0.0) - $5)::numeric, 6)::double precision, 0.0) ELSE commissioned_recharge_left END,
                 redemption_commission_exempt = CASE WHEN $6 > 0.0 THEN GREATEST(ROUND((COALESCE(redemption_commission_exempt, 0.0) - $6)::numeric, 6)::double precision, 0.0) ELSE redemption_commission_exempt END,
                 updated_at = CURRENT_TIMESTAMP
                 WHERE id = $7",
            )
            .bind(wallet_apply - add_gift)
            .bind(pre_deduct_gift + add_gift)
            .bind(add_gift)
            .bind((wallet_settled - pre_deduct_gift - add_gift).max(0.0))
            .bind(recharge_take)
            .bind(redemption_take)
            .bind(payer_user_id)
            .execute(&mut **tx)
            .await?;
            gift_now
        } else {
            let gift_row: Option<f64> = sqlx::query_scalar(
                "UPDATE users AS u SET
                 balance = ROUND((u.balance - ($1 - o.add_gift))::numeric, 6)::double precision,
                 gift_used_quota = ROUND((u.gift_used_quota + $2 + o.add_gift)::numeric, 6)::double precision,
                 gift_balance = GREATEST(ROUND((o.gift_balance - o.add_gift)::numeric, 6)::double precision, 0.0),
                 used_quota = ROUND((u.used_quota + GREATEST($3 - $2 - o.add_gift, 0.0))::numeric, 6)::double precision,
                 updated_at = CURRENT_TIMESTAMP
                 FROM (SELECT id, COALESCE(gift_balance, 0.0) AS gift_balance, LEAST($1, GREATEST(COALESCE(gift_balance, 0.0), 0.0)) AS add_gift FROM users WHERE id = $4 FOR UPDATE) AS o
                 WHERE u.id = o.id
                 RETURNING o.gift_balance",
            )
            .bind(wallet_apply)
            .bind(pre_deduct_gift)
            .bind(wallet_settled)
            .bind(payer_user_id)
            .fetch_optional(&mut **tx)
            .await?;
            gift_row.unwrap_or(0.0)
        };
        settled_gift_amount(
            wallet_apply,
            wallet_settled,
            pre_deduct_gift,
            gift_before,
            is_freeze,
        )
    } else {
        let gift_cost = settled_gift_amount(
            0.0,
            wallet_settled,
            pre_deduct_gift,
            0.0,
            is_freeze && wallet_apply == 0.0,
        );
        let sys_cost = crate::money::round_money((wallet_settled - gift_cost).max(0.0));
        if wallet_apply < 0.0 {
            let gift_refund = pre_deduct_gift - gift_cost;
            sqlx::query(
                "UPDATE users SET balance = ROUND((balance + $1)::numeric, 6)::double precision, gift_balance = GREATEST(ROUND((gift_balance + $2)::numeric, 6)::double precision, 0), used_quota = ROUND((used_quota + $3)::numeric, 6)::double precision, gift_used_quota = ROUND((gift_used_quota + $4)::numeric, 6)::double precision, commissioned_recharge_left = CASE WHEN $5 > 0.0 THEN GREATEST(ROUND((COALESCE(commissioned_recharge_left, 0.0) - $5)::numeric, 6)::double precision, 0.0) ELSE commissioned_recharge_left END, redemption_commission_exempt = CASE WHEN $6 > 0.0 THEN GREATEST(ROUND((COALESCE(redemption_commission_exempt, 0.0) - $6)::numeric, 6)::double precision, 0.0) ELSE redemption_commission_exempt END, updated_at = CURRENT_TIMESTAMP WHERE id = $7",
            )
            .bind(-wallet_apply - gift_refund)
            .bind(gift_refund)
            .bind(sys_cost)
            .bind(gift_cost)
            .bind(recharge_take)
            .bind(redemption_take)
            .bind(payer_user_id)
            .execute(&mut **tx)
            .await?;
        } else if !is_freeze
            && (sys_cost > 0.0 || gift_cost > 0.0 || recharge_take > 0.0 || redemption_take > 0.0)
        {
            sqlx::query(
                "UPDATE users SET used_quota = ROUND((used_quota + $1)::numeric, 6)::double precision, gift_used_quota = ROUND((gift_used_quota + $2)::numeric, 6)::double precision, commissioned_recharge_left = CASE WHEN $3 > 0.0 THEN GREATEST(ROUND((COALESCE(commissioned_recharge_left, 0.0) - $3)::numeric, 6)::double precision, 0.0) ELSE commissioned_recharge_left END, redemption_commission_exempt = CASE WHEN $4 > 0.0 THEN GREATEST(ROUND((COALESCE(redemption_commission_exempt, 0.0) - $4)::numeric, 6)::double precision, 0.0) ELSE redemption_commission_exempt END, updated_at = CURRENT_TIMESTAMP WHERE id = $5",
            )
            .bind(sys_cost)
            .bind(gift_cost)
            .bind(recharge_take)
            .bind(redemption_take)
            .bind(payer_user_id)
            .execute(&mut **tx)
            .await?;
        }
        gift_cost
    };

    let (log_id, init_gift) = log_gift_sync;
    if !is_freeze && (final_gift - init_gift).abs() >= 1e-6 {
        sqlx::query("UPDATE logs SET pre_deduct_gift = $1 WHERE id = $2")
            .bind(final_gift)
            .bind(log_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// 规范化团队/成员模型白名单（去空白、去重、保序）
pub fn normalize_allowed_models(items: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::with_capacity(items.len());
    let mut out = Vec::with_capacity(items.len());
    for raw in items {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && seen.insert(trimmed.to_string()) {
            out.push(trimmed.to_string());
        }
    }
    out
}

/// 解析数据库 `allowed_models` JSON 数组并规范化
pub fn parse_allowed_models_json(raw: &str) -> Vec<String> {
    let parsed: Vec<String> = serde_json::from_str(raw).unwrap_or_default();
    normalize_allowed_models(&parsed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamModelScope {
    /// 不额外收窄（继承创建者全部可用模型）
    AllOwnerModels,
    /// 仅允许集合内的 model_id（同时须在创建者可见/可调用模型范围内）
    AllowList(std::collections::HashSet<String>),
}

impl TeamModelScope {
    /// 按「团队模型最高优先级上限 ∩ 成员指定配置」收敛可用模型范围：
    /// - `team_limit_enabled == 1` 时，团队 `allowed_models` 为全员绝对上限：
    ///   - `member_limit_mode == 1`：取 `member_allowed_models ∩ team_allowed_models`；
    ///   - 其余（`0` 或历史遗留 `2`）：直接使用 `team_allowed_models`，绝不可越出团队范围；
    /// - `team_limit_enabled != 1`（团队不限模型）时：
    ///   - `member_limit_mode == 1`：使用 `member_allowed_models`；
    ///   - 其余：继承创建者全部可用模型（`AllOwnerModels`）。
    pub fn from_config(
        team_limit_enabled: i64,
        team_allowed_models: &str,
        member_limit_mode: i64,
        member_allowed_models: &str,
    ) -> Self {
        if team_limit_enabled == 1 {
            let team_set: std::collections::HashSet<String> =
                parse_allowed_models_json(team_allowed_models)
                    .into_iter()
                    .collect();
            if member_limit_mode == 1 {
                return Self::AllowList(
                    parse_allowed_models_json(member_allowed_models)
                        .into_iter()
                        .filter(|m| team_set.contains(m))
                        .collect(),
                );
            }
            return Self::AllowList(team_set);
        }
        if member_limit_mode == 1 {
            return Self::AllowList(
                parse_allowed_models_json(member_allowed_models)
                    .into_iter()
                    .collect(),
            );
        }
        Self::AllOwnerModels
    }

    #[inline]
    pub fn is_model_allowed(&self, model_id: &str) -> bool {
        match self {
            Self::AllOwnerModels => true,
            Self::AllowList(set) => set.contains(model_id),
        }
    }
}

#[derive(Debug, Clone)]
pub struct TeamModelPermission {
    pub owner_user_id: String,
    pub scope: TeamModelScope,
}

#[derive(sqlx::FromRow)]
struct TeamModelPermissionRow {
    team_enabled: i64,
    active_member: Option<i64>,
    owner_user_id: Option<String>,
    owner_status: i64,
    team_limit_enabled: i64,
    team_allowed_models: String,
    member_limit_mode: i64,
    member_allowed_models: String,
}

/// 解析团队调用者模型权限范围与创建者 ID（SSOT）：
/// 校验调用者团队开关、团队有效性与创建者状态，并按「团队模型最高优先级上限 ∩ 成员（含创建者）指定配置」收敛模型白名单。
pub async fn resolve_team_model_permission(
    state: &AppState,
    team_id: i64,
    user_id: &str,
) -> AppResult<TeamModelPermission> {
    let row: Option<TeamModelPermissionRow> = sqlx::query_as(
        "SELECT COALESCE(u.team_enabled_override, ul.team_enabled, 0::BIGINT) AS team_enabled, \
                CASE WHEN m.status = 1 AND t.status = 1 THEN 1::BIGINT ELSE NULL END AS active_member, \
                t.owner_user_id, \
                COALESCE(ou.is_active, 0::BIGINT) AS owner_status, \
                COALESCE(t.model_limit_enabled, 0::BIGINT) AS team_limit_enabled, \
                COALESCE(t.allowed_models, '[]') AS team_allowed_models, \
                COALESCE(m.model_limit_mode, 0::BIGINT) AS member_limit_mode, \
                COALESCE(m.allowed_models, '[]') AS member_allowed_models \
         FROM users u \
         LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         LEFT JOIN user_team_members m ON m.team_id = $1 AND m.user_id = u.id AND m.status = 1 \
         LEFT JOIN user_teams t ON t.id = $1 AND t.status = 1 \
         LEFT JOIN users ou ON ou.id = t.owner_user_id \
         WHERE u.id = $2",
    )
    .bind(team_id)
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(r) = row else {
        return Err(AppError::Unauthorized);
    };
    if r.team_enabled != 1 {
        return Err(AppError::Forbidden("当前等级未开启团队功能".to_string()));
    }
    let (Some(1), Some(owner_user_id)) = (
        r.active_member,
        r.owner_user_id.filter(|s| !s.is_empty()),
    ) else {
        return Err(AppError::Forbidden("团队不可用或你已不在团队中".to_string()));
    };
    if r.owner_status != 1 {
        return Err(AppError::Forbidden("团队创建者账户已被禁用".to_string()));
    }
    team_owner_map().insert(team_id, owner_user_id.clone());

    let scope = TeamModelScope::from_config(
        r.team_limit_enabled,
        &r.team_allowed_models,
        r.member_limit_mode,
        &r.member_allowed_models,
    );
    Ok(TeamModelPermission {
        owner_user_id,
        scope,
    })
}

/// 解析用户所属等级 `(user_group, level_id)`，等级失配时自动回退默认等级。
pub async fn resolve_user_group_and_level_id(
    db: &Database,
    user_id: &str,
) -> AppResult<(String, i64)> {
    let (mut user_group, mut level_id): (String, i64) = sqlx::query_as(&db.format_query(
        "SELECT COALESCE(u.user_group, 'default'), COALESCE(ul.id, 0) \
         FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
         WHERE u.id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&db.pool)
    .await?
    .unwrap_or_else(|| ("default".to_string(), 0));

    if level_id == 0 {
        if let Ok(Some((def_id, def_group))) = sqlx::query_as::<_, (i64, String)>(&db.format_query(
            "SELECT id, group_key FROM user_levels \
             WHERE is_default = 1 OR group_key = 'default' \
             ORDER BY is_default DESC, id ASC LIMIT 1",
        ))
        .fetch_optional(&db.pool)
        .await
        {
            level_id = def_id;
            user_group = def_group;
        }
    }
    Ok((user_group, level_id))
}

#[cfg(feature = "plugin_volcengine_enhance")]
#[inline]
pub(crate) fn is_volc_mediakit_preset_row(
    mid: &str,
    model_id: &str,
    library_mid: Option<&str>,
) -> bool {
    crate::api::plugins::is_volc_preset_mid(mid)
        || crate::api::plugins::is_volc_preset_mid(model_id)
        || library_mid.is_some_and(crate::api::plugins::is_volc_preset_mid)
}

/// 判定指定 `model_id` 是否对团队创建者可见（根据显示模型权限校验）。
/// - `is_playground_2026 == true`：对齐 `playground_public_config`，支持创作中心 2026 独立展示模式（`follow_marketplace` / `show` / `hide`）与自身「可见范围」白名单；
/// - `is_playground_2026 == false`：团队普通 API 令牌仍仅遵循模型广场展示规则（与 MediaKit 豁免）；
/// - 若该模型不存在于启用的上架模型表，交由下游渠道/计费门禁返回对应标准错误，不在此误报。
pub async fn is_model_visible_to_owner(
    state: &AppState,
    owner_user_id: &str,
    model_id: &str,
    is_playground_2026: bool,
) -> AppResult<bool> {
    use crate::api::plugins::manager::playground::{
        load_pg2026_viewer, lookup_pg2026_model_config, pg2026_is_conf_visible_to_viewer,
        pg2026_parse_display_mode, Pg2026DisplayMode,
    };

    if !is_playground_2026
        && !crate::api::plugins::is_plugin_enabled(state, "model_marketplace").await
    {
        return Ok(true);
    }

    let rows: Vec<(i64, String, String, Option<String>)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, mid, model_id, library_mid FROM models WHERE model_id = ? AND is_active = 1 AND is_listed = 1",
    ))
    .bind(model_id)
    .fetch_all(&state.db.pool)
    .await?;
    if rows.is_empty() {
        return Ok(true);
    }

    #[cfg(feature = "plugin_volcengine_enhance")]
    let volc_enhance_on = crate::api::plugins::is_plugin_enabled(state, "volcengine_enhance").await;

    let (pg2026_configs, pg_viewer) = if is_playground_2026 {
        let cfgs = crate::api::plugins::load_plugin_configs_pub(state, "playground_2026")
            .await
            .unwrap_or_default();
        let viewer = load_pg2026_viewer(state, owner_user_id).await;
        (cfgs, viewer)
    } else {
        (std::collections::HashMap::new(), None)
    };

    let mut checked_any = false;
    let mut mp_fallback_rows: Vec<(i64, Option<serde_json::Value>)> = Vec::with_capacity(rows.len());
    for (id, mid, mid_str, library_mid) in rows {
        #[cfg(feature = "plugin_volcengine_enhance")]
        if is_volc_mediakit_preset_row(&mid, &mid_str, library_mid.as_deref()) {
            if !volc_enhance_on {
                continue;
            }
            let is_image_tool = crate::api::plugins::is_image_tool_mid(&mid)
                || crate::api::plugins::is_image_tool_mid(&mid_str)
                || library_mid
                    .as_deref()
                    .is_some_and(crate::api::plugins::is_image_tool_mid);
            // 火山 MediaKit 预置视频/图像工具模型（含 AI Super 超画质各子工具与库副本）由插件激活开关管控，
            // 豁免模型广场对外展示开关（对齐 playground_public_config，且同时放行创作中心与团队 API 令牌直调）。
            if !is_playground_2026 || is_image_tool {
                return Ok(true);
            }
            checked_any = true;
            if let Some(pg_conf) = lookup_pg2026_model_config(&pg2026_configs, id, &mid)
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
            {
                if pg_conf
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
                {
                    if pg2026_is_conf_visible_to_viewer(&pg_conf, true, true, pg_viewer.as_ref()) {
                        return Ok(true);
                    }
                    continue;
                }
            }
            return Ok(true);
        }
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        let _ = (&mid_str, &library_mid);

        checked_any = true;
        if is_playground_2026 {
            if let Some(pg_conf) = lookup_pg2026_model_config(&pg2026_configs, id, &mid)
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
            {
                if pg_conf
                    .get("enabled")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false)
                {
                    match pg2026_parse_display_mode(&pg_conf) {
                        Pg2026DisplayMode::Hide => continue,
                        Pg2026DisplayMode::Show => {
                            if pg2026_is_conf_visible_to_viewer(
                                &pg_conf,
                                false,
                                true,
                                pg_viewer.as_ref(),
                            ) {
                                return Ok(true);
                            }
                            continue;
                        }
                        Pg2026DisplayMode::FollowMarketplace => {
                            mp_fallback_rows.push((id, Some(pg_conf)));
                            continue;
                        }
                    }
                }
            }
        }
        mp_fallback_rows.push((id, None));
    }
    if mp_fallback_rows.is_empty() {
        return Ok(!checked_any);
    }

    let viewer = crate::api::plugins::marketplace_viewer_for_user_id(state, owner_user_id).await;
    let configs = crate::api::plugins::load_plugin_configs_pub(state, "model_marketplace")
        .await
        .unwrap_or_default();
    let is_blacklist = configs
        .get("mp_display_mode")
        .map(String::as_str)
        .unwrap_or("blacklist")
        == "blacklist";
    let admin_open_all = crate::api::plugins::mp_admin_open_all(&configs);
    let open_all_level_ids = crate::api::plugins::mp_open_all_level_ids(&configs);
    let global_priority_mode = crate::api::plugins::mp_priority_mode(&configs);

    for (id, pg_conf_opt) in mp_fallback_rows {
        let config_key = format!("mp_model_id_{id}");
        let model_conf: serde_json::Value = configs
            .get(&config_key)
            .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
            .unwrap_or_else(|| serde_json::json!({}));
        let level_ids = crate::api::plugins::parse_mp_level_ids(&model_conf);
        let level_mode = crate::api::plugins::parse_mp_level_mode(&model_conf);
        let is_enabled = crate::api::plugins::mp_enabled(&model_conf, is_blacklist);
        let model_priority =
            crate::api::plugins::parse_mp_model_priority_mode(&model_conf).unwrap_or(global_priority_mode);
        let mp_visible = crate::api::plugins::mp_visible_to_with_priority(
            is_enabled,
            &level_ids,
            level_mode,
            viewer,
            admin_open_all,
            open_all_level_ids.as_deref(),
            model_priority,
        );
        let row_visible = match pg_conf_opt.as_ref() {
            Some(pg_conf) => {
                pg2026_is_conf_visible_to_viewer(pg_conf, false, mp_visible, pg_viewer.as_ref())
            }
            None => mp_visible,
        };
        if row_visible {
            return Ok(true);
        }
    }
    Ok(false)
}
