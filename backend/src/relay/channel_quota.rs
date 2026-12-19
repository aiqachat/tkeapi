/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 渠道 / 上游预设额度累加、在途原子预占与退款

use crate::db::Database;
use crate::models::channel_quota::{
    is_quota_exhausted_reason, quota_exhausted_reason_from_msg, refund_quota_sql, to_quota_micros,
    QUOTA_EXHAUSTED_HA_ALL_REASON,
};
use crate::models::quota_period_keys;
#[cfg(test)]
use crate::models::Channel;
use crate::AppState;
use sqlx::{Postgres, Transaction};
use std::sync::Arc;

#[path = "channel_reservation.rs"]
pub mod persistent;

async fn execute_consume<'e, E>(
    executor: E,
    sql: &str,
    amount: f64,
    now_day: &str,
    now_week: &str,
    now_month: &str,
    id: i64,
) -> Result<(), sqlx::Error>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    sqlx::query(sql)
        .bind(amount)
        .bind(now_day)
        .bind(amount)
        .bind(amount)
        .bind(now_week)
        .bind(amount)
        .bind(amount)
        .bind(now_month)
        .bind(amount)
        .bind(amount)
        .bind(now_day)
        .bind(now_week)
        .bind(now_month)
        .bind(id)
        .execute(executor)
        .await?;
    Ok(())
}

/// Apply merchant quota consumption inside the same transaction as the wallet and log.
pub(crate) async fn consume_channel_in_tx(_db: &Database, tx: &mut Transaction<'_, Postgres>, id: i64, amount: f64, tz_name: &str) -> Result<(), sqlx::Error> {
    if id <= 0 || amount == 0.0 { return Ok(()); }
    if !amount.is_finite() || amount < 0.0 { return Err(sqlx::Error::Protocol("merchant channel quota: invalid amount".into())); }
    let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM channels WHERE id = $1 FOR UPDATE")
        .bind(id).fetch_optional(&mut **tx).await?;
    if locked.is_none() { return Err(sqlx::Error::Protocol("merchant channel quota: precision mismatch or target missing".into())); }
    let (day, week, month) = quota_period_keys(tz_name);
    consume_merchant_quota(tx, "channels", id, amount, &day, &week, &month).await
}

pub(crate) async fn consume_config_in_tx(db: &Database, tx: &mut Transaction<'_, Postgres>, id: i64, amount: f64, tz_name: &str) -> Result<(), sqlx::Error> {
    if id <= 0 || amount == 0.0 { return Ok(()); }
    let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM channel_configs WHERE id = $1 FOR UPDATE")
        .bind(id).fetch_optional(&mut **tx).await?;
    if locked.is_none() { return Err(sqlx::Error::Protocol("merchant channel quota: config missing".into())); }
    let (day, week, month) = config_period_keys(db, &mut **tx, id, tz_name).await?;
    consume_merchant_quota(tx, "channel_configs", id, amount, &day, &week, &month).await
}

async fn consume_merchant_quota(
    tx: &mut Transaction<'_, Postgres>, table: &str, id: i64, amount: f64, day: &str, week: &str, month: &str,
) -> Result<(), sqlx::Error> {
    let table = match table { "channels" => "channels", "channel_configs" => "channel_configs", _ => return Err(sqlx::Error::Protocol("merchant channel quota: invalid target".into())) };
    if !amount.is_finite() || amount < 0.0 { return Err(sqlx::Error::Protocol("merchant channel quota: invalid amount".into())); }
    let sql = format!(
        "WITH amounts AS (SELECT $2::float8::text::numeric AS amount), \
         quota_values AS (SELECT t.id, t.quota_used::text::numeric + a.amount AS total, \
             CASE WHEN COALESCE(t.last_reset_day, '') <> $3 THEN a.amount ELSE t.daily_quota_used::text::numeric + a.amount END AS daily, \
             CASE WHEN COALESCE(t.last_reset_week, '') <> $4 THEN a.amount ELSE t.weekly_quota_used::text::numeric + a.amount END AS weekly, \
             CASE WHEN COALESCE(t.last_reset_month, '') <> $5 THEN a.amount ELSE t.monthly_quota_used::text::numeric + a.amount END AS monthly \
             FROM {table} t CROSS JOIN amounts a WHERE t.id = $1 \
             AND t.quota_used > '-Infinity'::float8 AND t.quota_used < 'Infinity'::float8 \
             AND t.daily_quota_used > '-Infinity'::float8 AND t.daily_quota_used < 'Infinity'::float8 \
             AND t.weekly_quota_used > '-Infinity'::float8 AND t.weekly_quota_used < 'Infinity'::float8 \
             AND t.monthly_quota_used > '-Infinity'::float8 AND t.monthly_quota_used < 'Infinity'::float8 \
             AND t.quota_used >= 0 \
             AND (COALESCE(t.last_reset_day, '') <> $3 OR t.daily_quota_used >= 0) \
             AND (COALESCE(t.last_reset_week, '') <> $4 OR t.weekly_quota_used >= 0) \
             AND (COALESCE(t.last_reset_month, '') <> $5 OR t.monthly_quota_used >= 0) FOR UPDATE OF t) \
         UPDATE {table} t SET quota_used = q.total::float8, daily_quota_used = q.daily::float8, \
             weekly_quota_used = q.weekly::float8, monthly_quota_used = q.monthly::float8, \
             last_reset_day = $3, last_reset_week = $4, last_reset_month = $5 FROM quota_values q \
         WHERE t.id = q.id AND q.total::float8::text::numeric = q.total AND q.daily::float8::text::numeric = q.daily \
             AND q.weekly::float8::text::numeric = q.weekly AND q.monthly::float8::text::numeric = q.monthly"
    );
    let result = sqlx::query(&sql).bind(id).bind(amount).bind(day).bind(week).bind(month).execute(&mut **tx).await?;
    if result.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant channel quota: precision mismatch or target missing".into())); }
    Ok(())
}

pub(crate) async fn refund_merchant_quota(
    tx: &mut Transaction<'_, Postgres>, table: &str, id: i64, amount: f64, day: Option<&str>, week: Option<&str>, month: Option<&str>, epochs: (i64, i64, i64, i64),
) -> Result<(), sqlx::Error> {
    let (table, token_timestamps) = match table {
        "api_tokens" => ("api_tokens", ", last_used_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP"),
        "channels" => ("channels", ""), "channel_configs" => ("channel_configs", ""),
        _ => return Err(sqlx::Error::Protocol("merchant quota refund: invalid target".into())),
    };
    if id <= 0 || amount == 0.0 { return Ok(()); }
    if !amount.is_finite() || amount < 0.0 { return Err(sqlx::Error::Protocol("merchant quota refund: invalid amount".into())); }
    let locked: Option<i64> = sqlx::query_scalar(&format!("SELECT id FROM {table} WHERE id = $1 FOR UPDATE"))
        .bind(id).fetch_optional(&mut **tx).await?;
    if locked.is_none() { return Ok(()); }
    // 历史 FLOAT8 累计值可能带尾差，只按六位金额精度归一本次实际扣减的维度。
    let sql = format!(
        "WITH amounts AS (SELECT $2::float8::text::numeric AS amount), \
         quota_values AS (SELECT t.id, CASE WHEN t.mc_total_epoch = $6 THEN GREATEST(0, round(t.quota_used::text::numeric, {places}) - a.amount) ELSE t.quota_used::text::numeric END AS total, \
             CASE WHEN t.mc_daily_epoch = $7 AND COALESCE(t.last_reset_day, '') = $3 THEN GREATEST(0, round(t.daily_quota_used::text::numeric, {places}) - a.amount) ELSE t.daily_quota_used::text::numeric END AS daily, \
             CASE WHEN t.mc_weekly_epoch = $8 AND COALESCE(t.last_reset_week, '') = $4 THEN GREATEST(0, round(t.weekly_quota_used::text::numeric, {places}) - a.amount) ELSE t.weekly_quota_used::text::numeric END AS weekly, \
             CASE WHEN t.mc_monthly_epoch = $9 AND COALESCE(t.last_reset_month, '') = $5 THEN GREATEST(0, round(t.monthly_quota_used::text::numeric, {places}) - a.amount) ELSE t.monthly_quota_used::text::numeric END AS monthly \
             FROM {table} t CROSS JOIN amounts a WHERE t.id = $1 \
             AND t.quota_used > '-Infinity'::float8 AND t.quota_used < 'Infinity'::float8 \
             AND t.daily_quota_used > '-Infinity'::float8 AND t.daily_quota_used < 'Infinity'::float8 \
             AND t.weekly_quota_used > '-Infinity'::float8 AND t.weekly_quota_used < 'Infinity'::float8 \
             AND t.monthly_quota_used > '-Infinity'::float8 AND t.monthly_quota_used < 'Infinity'::float8 \
             AND t.quota_used >= 0 \
             AND (COALESCE(t.last_reset_day, '') IS DISTINCT FROM $3 OR t.daily_quota_used >= 0) \
             AND (COALESCE(t.last_reset_week, '') IS DISTINCT FROM $4 OR t.weekly_quota_used >= 0) \
             AND (COALESCE(t.last_reset_month, '') IS DISTINCT FROM $5 OR t.monthly_quota_used >= 0)) \
         UPDATE {table} t SET quota_used = q.total::float8, daily_quota_used = q.daily::float8, \
             weekly_quota_used = q.weekly::float8, monthly_quota_used = q.monthly::float8 {token_timestamps} FROM quota_values q \
         WHERE t.id = q.id AND q.total::float8::text::numeric = q.total AND q.daily::float8::text::numeric = q.daily \
             AND q.weekly::float8::text::numeric = q.weekly AND q.monthly::float8::text::numeric = q.monthly",
        places = crate::money::MONEY_DECIMAL_PLACES,
    );
    let result = sqlx::query(&sql).bind(id).bind(amount).bind(day).bind(week).bind(month).bind(epochs.0).bind(epochs.1).bind(epochs.2).bind(epochs.3).execute(&mut **tx).await?;
    if result.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant quota refund: precision mismatch".into())); }
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn refund_merchant_channel(tx: &mut Transaction<'_, Postgres>, id: i64, amount: f64, tz_name: &str, original: (&str, &str, &str), epochs: (i64, i64, i64, i64)) -> Result<(), sqlx::Error> {
    if id <= 0 || amount == 0.0 { return Ok(()); }
    if !amount.is_finite() || amount < 0.0 { return Err(sqlx::Error::Protocol("merchant quota refund: invalid amount".into())); }
    let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM channels WHERE id = $1 FOR UPDATE")
        .bind(id).fetch_optional(&mut **tx).await?;
    if locked.is_none() { return Ok(()); }
    let (day, week, month) = quota_period_keys(tz_name);
    refund_merchant_quota(tx, "channels", id, amount, (day == original.0).then_some(original.0), (week == original.1).then_some(original.1), (month == original.2).then_some(original.2), epochs).await
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn refund_merchant_config(_db: &Database, tx: &mut Transaction<'_, Postgres>, id: i64, amount: f64, tz_name: &str, original: (&str, &str, &str), original_reset: (i64, i64, i64, i64), epochs: (i64, i64, i64, i64)) -> Result<(), sqlx::Error> {
    if id <= 0 || amount == 0.0 { return Ok(()); }
    if !amount.is_finite() || amount < 0.0 { return Err(sqlx::Error::Protocol("merchant quota refund: invalid amount".into())); }
    let locked: Option<(i64, i64, i64, i64)> = sqlx::query_as("SELECT daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes, mc_quota_reset_revision FROM channel_configs WHERE id = $1 FOR UPDATE")
        .bind(id).fetch_optional(&mut **tx).await?;
    let Some(reset) = locked else { return Ok(()) };
    if reset != original_reset { return Err(sqlx::Error::Protocol("merchant quota refund: config period changed".into())); }
    let day = crate::time_system::quota_day_key_with_cutover(tz_name, reset.0, reset.1, reset.2);
    let (_, week, month) = quota_period_keys(tz_name);
    refund_merchant_quota(tx, "channel_configs", id, amount, (day == original.0).then_some(original.0), (week == original.1).then_some(original.1), (month == original.2).then_some(original.2), epochs).await
}

async fn refund_with_keys(
    db: &Database,
    tx: &mut Transaction<'_, Postgres>,
    table: &str,
    id: i64,
    amount: f64,
    now_day: &str,
    now_week: &str,
    now_month: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(&db.format_query(&refund_quota_sql(table)))
        .bind(amount)
        .bind(now_day)
        .bind(amount)
        .bind(now_week)
        .bind(amount)
        .bind(now_month)
        .bind(amount)
        .bind(id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// 退款：扣减总/日/周/月已用量
pub async fn refund(
    db: &Database,
    tx: &mut Transaction<'_, Postgres>,
    table: &str,
    id: i64,
    amount: f64,
    tz_name: &str,
) -> Result<(), sqlx::Error> {
    if amount <= 0.0 || id <= 0 {
        return Ok(());
    }
    let (now_day, now_week, now_month) = quota_period_keys(tz_name);
    refund_with_keys(db, tx, table, id, amount, &now_day, &now_week, &now_month).await
}

pub async fn refund_channel(
    db: &Database,
    tx: &mut Transaction<'_, Postgres>,
    channel_id: i64,
    amount: f64,
    tz_name: &str,
) -> Result<(), sqlx::Error> {
    refund(db, tx, "channels", channel_id, amount, tz_name).await?;
    crate::relay::router::invalidate_channel_cache();
    Ok(())
}

#[derive(sqlx::FromRow)]
struct ConfigDailyReset {
    daily_reset_hour: i64,
    daily_reset_minute: i64,
    daily_reset_cooldown_minutes: i64,
}

async fn config_period_keys<'e, E>(
    db: &Database,
    executor: E,
    config_id: i64,
    tz_name: &str,
) -> Result<(String, String, String), sqlx::Error>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    let (_, now_week, now_month) = quota_period_keys(tz_name);
    let row: Option<ConfigDailyReset> = sqlx::query_as(&db.format_query(
        "SELECT daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes FROM channel_configs WHERE id = ?",
    ))
    .bind(config_id)
    .fetch_optional(executor)
    .await?;
    let (h, m, c) = row
        .map(|r| {
            (
                r.daily_reset_hour,
                r.daily_reset_minute,
                r.daily_reset_cooldown_minutes,
            )
        })
        .unwrap_or((0, 0, 0));
    let now_day = crate::time_system::quota_day_key_with_cutover(tz_name, h, m, c);
    Ok((now_day, now_week, now_month))
}

pub async fn refund_config(
    db: &Database,
    tx: &mut Transaction<'_, Postgres>,
    config_id: i64,
    amount: f64,
    tz_name: &str,
) -> Result<(), sqlx::Error> {
    if amount <= 0.0 || config_id <= 0 {
        return Ok(());
    }
    let (now_day, now_week, now_month) =
        config_period_keys(db, &mut **tx, config_id, tz_name).await?;
    refund_with_keys(
        db,
        tx,
        "channel_configs",
        config_id,
        amount,
        &now_day,
        &now_week,
        &now_month,
    )
    .await?;
    crate::relay::router::invalidate_channel_configs_cache();
    Ok(())
}

// ═══════════════════════════════════════════════════════════════
// 渠道与配置额度异步聚合流水线 + 在途原子预占（0 行锁等待，每 2 秒批量刷库）
// ═══════════════════════════════════════════════════════════════

use dashmap::DashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum QuotaTarget {
    Channel(i64),
    Config(i64),
}

/// Lock a quota target and read every unresolved persistent hold in micro-units.
/// Callers must use READ COMMITTED and acquire channel locks before config locks;
/// every writer that converts, releases, resets or flushes usage must use the same
/// target locks before this can be used for admission.
#[cfg(test)]
pub async fn lock_persistent_held_micros(tx: &mut Transaction<'_, Postgres>, target: QuotaTarget) -> Result<u64, sqlx::Error> {
    let isolation: String = sqlx::query_scalar("SELECT current_setting('transaction_isolation')").fetch_one(&mut **tx).await?;
    if isolation != "read committed" { return Err(sqlx::Error::Protocol("channel quota reservation requires read committed".into())); }
    let (id, kind, lock_sql) = match target {
        QuotaTarget::Channel(id) => (id, 1_i64, "SELECT id FROM channels WHERE id = $1 FOR UPDATE"),
        QuotaTarget::Config(id) => (id, 2_i64, "SELECT id FROM channel_configs WHERE id = $1 FOR UPDATE"),
    };
    if id <= 0 { return Err(sqlx::Error::Protocol("channel quota reservation target invalid".into())); }
    let locked: Option<i64> = sqlx::query_scalar(lock_sql).bind(id).fetch_optional(&mut **tx).await?;
    if locked.is_none() { return Err(sqlx::Error::Protocol("channel quota reservation target missing".into())); }
    // Legacy attempts may have no target at all, so their effect cannot be scoped safely.
    let legacy: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM channel_quota_reservation_attempts WHERE protocol_version = 0 AND state IN (0, 1))")
        .fetch_one(&mut **tx).await?;
    if legacy { return Err(sqlx::Error::Protocol("legacy channel quota reservation requires review".into())); }
    let held: String = sqlx::query_scalar(
        "SELECT LEAST(COALESCE(SUM(t.amount) * 1000000, 0), 18446744073709551616::numeric)::numeric(20,0)::text \
         FROM channel_quota_reservation_targets t JOIN channel_quota_reservation_attempts a ON a.id = t.attempt_id \
         WHERE t.target_kind = $1 AND t.target_id = $2 AND a.state IN (0, 1)",
    ).bind(kind).bind(id).fetch_one(&mut **tx).await?;
    held.parse::<u64>().map_err(|_| sqlx::Error::Protocol("channel quota reservation total exceeds micro-unit range".into()))
}

#[derive(Default)]
struct QuotaSlot {
    micros: AtomicU64,
    touched: AtomicBool,
}

pub(crate) struct FlushSample {
    pub(crate) target: QuotaTarget,
    pub(crate) micros: u64,
    slot: Arc<QuotaSlot>,
}

type LogChannelHoldPair = (Option<(i64, u64)>, Option<(i64, u64)>);

#[inline]
fn saturating_sub_atomic(atom: &AtomicU64, micros: u64) {
    if micros == 0 {
        return;
    }
    let mut cur = atom.load(Ordering::Acquire);
    while let Err(actual) = atom.compare_exchange_weak(
        cur,
        cur.saturating_sub(micros),
        Ordering::AcqRel,
        Ordering::Acquire,
    ) {
        cur = actual;
    }
}

#[inline]
fn saturating_sub_map(map: &DashMap<QuotaTarget, AtomicU64>, target: QuotaTarget, micros: u64) {
    if let Some(entry) = map.get(&target) {
        saturating_sub_atomic(entry.value(), micros);
    }
}

/// Apply the existing finite-quota boundary to buffered and reserved usage in micro-units.
#[cfg(test)]
#[inline]
pub(crate) fn quota_reservation_allowed(remaining: u64, buffered: u64, reserved: u64, request: u64) -> bool {
    let used = buffered.saturating_add(reserved);
    used < remaining && request <= remaining - used
}

/// 渠道与预设额度内存无锁累加与在途预占器（微单位整型：`MONEY_SCALE = 1_000_000`）
#[derive(Default)]
pub struct ChannelQuotaAggregator {
    /// 同一目标的在途额度与待刷用量必须在同一短锁下读取和变更。
    target_locks: DashMap<QuotaTarget, Arc<Mutex<()>>>,
    /// 已结算待刷库的消耗增量与调用触达标记（刷盘成功落库后才按实刷微单位饱和扣减）
    buffers: DashMap<QuotaTarget, Arc<QuotaSlot>>,
    /// 正在请求上游但尚未结算的在途预占总额
    inflight: DashMap<QuotaTarget, AtomicU64>,
    /// 按挂起流水 `log_id` 记录的在途预占明细 `(channel_hold, config_hold)`，保证多路径幂等释放
    inflight_logs: DashMap<i64, LogChannelHoldPair>,
    /// 模型默认预扣费内存缓存（供 `router::select_channel` 0 查库感知单次请求预扣门槛）
    model_pre_deduction: DashMap<String, u64>,
    #[cfg(test)]
    reserve_pause: Option<std::sync::Arc<std::sync::Barrier>>,
}

impl ChannelQuotaAggregator {
    pub fn new() -> Self {
        Self::default()
    }

    fn target_lock(&self, target: QuotaTarget) -> Arc<Mutex<()>> {
        self.target_locks.entry(target).or_default().clone()
    }

    #[cfg(test)]
    #[inline]
    pub fn record_channel(&self, channel_id: i64, amount: f64) {
        if channel_id > 0 {
            self.record_inner(QuotaTarget::Channel(channel_id), amount);
        }
    }

    #[cfg(test)]
    #[inline]
    pub fn record_config(&self, config_id: i64, amount: f64) {
        if config_id > 0 {
            self.record_inner(QuotaTarget::Config(config_id), amount);
        }
    }

    #[cfg(test)]
    fn record_inner(&self, target: QuotaTarget, amount: f64) {
        if amount < 0.0 {
            return;
        }
        let micros = to_quota_micros(amount);
        let lock = self.target_lock(target);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        let slot = self.buffers.entry(target).or_default();
        if micros > 0 {
            slot.micros.fetch_add(micros, Ordering::AcqRel);
        }
        slot.touched.store(true, Ordering::Release);
    }

    #[cfg(test)]
    pub fn drain_deltas(&self) -> Vec<(QuotaTarget, f64)> {
        let mut deltas = Vec::new();
        for entry in self.buffers.iter() {
            let val = entry.micros.swap(0, Ordering::AcqRel);
            let touched = entry.touched.swap(false, Ordering::AcqRel);
            if val > 0 || touched {
                let amount = (val as f64) / (crate::money::MONEY_SCALE as f64);
                deltas.push((*entry.key(), amount));
            }
        }
        deltas
    }

    /// 读取指定目标的「待刷库增量 + 在途预占」合计微单位
    #[inline]
    pub fn pending_extra_micros(&self, target: QuotaTarget) -> u64 {
        let lock = self.target_lock(target);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        let buf = self
            .buffers
            .get(&target)
            .map(|v| v.micros.load(Ordering::Acquire))
            .unwrap_or(0);
        let inf = self
            .inflight
            .get(&target)
            .map(|v| v.load(Ordering::Acquire))
            .unwrap_or(0);
        buf.saturating_add(inf)
    }

    /// 读取指定目标的「已结算待刷库增量」微单位（不含瞬态在途预占）
    #[inline]
    pub fn pending_buffered_micros(&self, target: QuotaTarget) -> u64 {
        self.buffers
            .get(&target)
            .map(|v| v.micros.load(Ordering::Acquire))
            .unwrap_or(0)
    }

    /// 采样所有非零待刷库增量或有调用触达的条目（不提前清零 micros，待 DB UPDATE 成功后才扣减）
    pub(crate) fn peek_nonzero_buffers(&self) -> Vec<FlushSample> {
        self.buffers
            .iter()
            .filter_map(|entry| {
                let slot = Arc::clone(entry.value());
                let val = slot.micros.load(Ordering::Acquire);
                let touched = slot.touched.swap(false, Ordering::AcqRel);
                (val > 0 || touched).then_some(FlushSample { target: *entry.key(), micros: val, slot })
            })
            .collect()
    }

    #[inline]
    pub(crate) fn sub_flushed(&self, sample: &FlushSample) {
        let lock = self.target_lock(sample.target);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        saturating_sub_atomic(&sample.slot.micros, sample.micros);
    }

    pub(crate) fn sample_target(&self, target: QuotaTarget) -> Option<FlushSample> {
        let entry = self.buffers.get(&target)?;
        let slot = Arc::clone(entry.value());
        let micros = slot.micros.load(Ordering::Acquire);
        Some(FlushSample { target, micros, slot })
    }

    #[cfg(test)]
    pub(crate) fn sample_target_for_test(&self, target: QuotaTarget) -> Option<FlushSample> {
        self.sample_target(target)
    }

    #[cfg(test)]
    #[inline]
    pub(crate) fn try_reserve_target(
        &self,
        target: QuotaTarget,
        db_rem_micros: u64,
        err_msg: &'static str,
        req_micros: u64,
    ) -> Result<u64, &'static str> {
        let lock = self.target_lock(target);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        let buf_micros = self
            .buffers
            .get(&target)
            .map(|v| v.micros.load(Ordering::Acquire))
            .unwrap_or(0);
        if let Some(pause) = &self.reserve_pause { pause.wait(); pause.wait(); }
        let entry = self.inflight.entry(target).or_default();
        let mut cur = entry.load(Ordering::Acquire);
        loop {
            if !quota_reservation_allowed(db_rem_micros, buf_micros, cur, req_micros) {
                return Err(err_msg);
            }
            if req_micros == 0 {
                return Ok(0);
            }
            match entry.compare_exchange_weak(
                cur,
                cur.saturating_add(req_micros),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Ok(req_micros),
                Err(actual) => cur = actual,
            }
        }
    }

    #[inline]
    pub(crate) fn release_target(&self, target: QuotaTarget, micros: u64) {
        let lock = self.target_lock(target);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        saturating_sub_map(&self.inflight, target, micros);
    }

    #[inline]
    pub fn clear_target(&self, target: QuotaTarget) {
        let lock = self.target_lock(target);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        self.buffers.remove(&target);
    }

    #[cfg(test)]
    pub(crate) fn clear_all_for_test(&self, target: QuotaTarget) {
        let lock = self.target_lock(target);
        let _guard = lock.lock().unwrap_or_else(|error| error.into_inner());
        self.buffers.remove(&target);
        self.inflight.remove(&target);
    }
}

static AGGREGATOR: LazyLock<ChannelQuotaAggregator> = LazyLock::new(ChannelQuotaAggregator::new);
/// 串行化配额刷盘、退款前局部刷盘与手动清零，杜绝并发双刷或旧缓冲覆盖清零结果
static FLUSH_LOCK: LazyLock<tokio::sync::Mutex<()>> = LazyLock::new(|| tokio::sync::Mutex::new(()));
/// 限额预设结算触达耗尽阈值时的即时刷盘唤醒信号（消除 2 秒等待窗口）
static FLUSH_NOTIFY: LazyLock<tokio::sync::Notify> = LazyLock::new(tokio::sync::Notify::new);
/// 本节点已完成关渠同步的耗尽预设短时去重窗口（压住耗尽瞬间的在途收尾风暴，过期自动失效杜绝多副本或跨日假阳性）
const EXHAUSTED_SYNC_DEDUPE_TTL: Duration = Duration::from_secs(10);
static SYNCED_EXHAUSTED_CONFIGS: LazyLock<DashMap<i64, (&'static str, Instant)>> =
    LazyLock::new(DashMap::new);

#[inline]
fn is_recently_synced_exhausted(config_id: i64, reason: Option<&str>) -> bool {
    SYNCED_EXHAUSTED_CONFIGS.get(&config_id).is_some_and(|v| {
        v.1.elapsed() < EXHAUSTED_SYNC_DEDUPE_TTL && reason.is_none_or(|r| v.0 == r)
    })
}

#[cfg(test)]
pub(crate) fn aggregator() -> &'static ChannelQuotaAggregator {
    &AGGREGATOR
}

#[cfg(test)]
impl PreLogChannelHold {
    pub(crate) fn new_for_test(ch: Option<(i64, u64)>, cfg: Option<(i64, u64)>) -> Self {
        Self { ch, cfg }
    }
}

#[inline]
fn release_pair((ch, cfg): LogChannelHoldPair) {
    if let Some((id, m)) = ch {
        AGGREGATOR.release_target(QuotaTarget::Channel(id), m);
    }
    if let Some((id, m)) = cfg {
        AGGREGATOR.release_target(QuotaTarget::Config(id), m);
    }
}

/// 为测试向全局聚合器写入预设配置的待刷用量（设限预设首次触达耗尽阈值时唤醒刷盘协程即刻落库关渠）。
#[cfg(test)]
#[inline]
pub fn record_config_quota(config_id: i64, amount: f64) {
    AGGREGATOR.record_config(config_id, amount);
    if config_id > 0 && amount > 0.0 && !is_recently_synced_exhausted(config_id, None) {
        if let Some(db_rem) =
            crate::relay::router::cached_config_quota_remaining_for_notify(config_id)
        {
            if db_rem <= pending_buffered_config_micros(config_id) {
                FLUSH_NOTIFY.notify_one();
            }
        }
    }
}

/// 事务内直写消耗上游预设额度后，热路径单锁判断是否触达耗尽阈值，供提交后按需即时同步关渠
#[inline]
pub(crate) fn should_sync_config_after_consume(config_id: i64, amount: f64) -> bool {
    if config_id <= 0 || amount <= 0.0 || is_recently_synced_exhausted(config_id, None) {
        return false;
    }
    crate::relay::router::cached_config_quota_remaining_for_notify(config_id)
        .is_some_and(|db_rem| db_rem <= to_quota_micros(amount))
}

/// 读取指定渠道的「待刷库增量 + 在途预占」实时微单位总额
#[inline]
pub fn pending_extra_channel_micros(channel_id: i64) -> u64 {
    if channel_id <= 0 {
        0
    } else {
        AGGREGATOR.pending_extra_micros(QuotaTarget::Channel(channel_id))
    }
}

/// 读取指定上游预设的「待刷库增量 + 在途预占」实时微单位总额
#[inline]
pub fn pending_extra_config_micros(config_id: i64) -> u64 {
    if config_id <= 0 {
        0
    } else {
        AGGREGATOR.pending_extra_micros(QuotaTarget::Config(config_id))
    }
}

/// 读取指定上游预设的「已结算待刷库增量」微单位（不含瞬态在途预占，供耗尽关渠与巡检判定复用）
#[inline]
pub fn pending_buffered_config_micros(config_id: i64) -> u64 {
    if config_id <= 0 {
        0
    } else {
        AGGREGATOR.pending_buffered_micros(QuotaTarget::Config(config_id))
    }
}

#[cfg(test)]
#[inline]
pub fn pending_extra_config(config_id: i64) -> f64 {
    (pending_extra_config_micros(config_id) as f64) / (crate::money::MONEY_SCALE as f64)
}

/// 记录模型默认预扣费（供 `router::select_channel` 选路时 0 查库过滤剩余额度不足单次预扣的子渠道/预设）
#[inline]
pub fn note_model_pre_deduction(model: &str, pre_deduction: f64) {
    if model.is_empty() {
        return;
    }
    let micros = to_quota_micros(pre_deduction);
    if let Some(mut v) = AGGREGATOR.model_pre_deduction.get_mut(model) {
        *v = micros;
    } else {
        AGGREGATOR
            .model_pre_deduction
            .insert(model.to_string(), micros);
    }
}

/// 获取模型默认预扣费（未缓存时回退 0.0）
#[inline]
pub fn get_model_pre_deduction(model: &str) -> f64 {
    AGGREGATOR
        .model_pre_deduction
        .get(model)
        .map(|v| (*v as f64) / (crate::money::MONEY_SCALE as f64))
        .unwrap_or(0.0)
}

/// 清理指定渠道的内存待刷配额增量（手动清零或删除渠道时调用，防止旧增量回写）
#[inline]
pub fn clear_channel_quota_buffer(channel_id: i64) {
    if channel_id > 0 {
        AGGREGATOR.clear_target(QuotaTarget::Channel(channel_id));
        crate::relay::router::invalidate_channel_cache();
    }
}

/// 清理指定预设配置的内存待刷配额增量（手动清零或删除预设时调用，防止旧增量回写）
#[inline]
pub fn clear_config_quota_buffer(config_id: i64) {
    if config_id > 0 {
        AGGREGATOR.clear_target(QuotaTarget::Config(config_id));
        SYNCED_EXHAUSTED_CONFIGS.remove(&config_id);
        crate::relay::router::invalidate_channel_configs_cache();
    }
}

/// `record_pending_log` 落库前的渠道/预设在途预占 RAII 句柄；提前退出未绑定 `log_id` 时自动释放
pub struct PreLogChannelHold {
    ch: Option<(i64, u64)>,
    cfg: Option<(i64, u64)>,
}

impl Drop for PreLogChannelHold {
    fn drop(&mut self) {
        release_pair((self.ch.take(), self.cfg.take()));
    }
}

#[cfg(test)]
async fn config_db_remaining_min_micros(
    db: &Database,
    config_id: i64,
    tz_name: &str,
    now_week: &str,
    now_month: &str,
) -> Result<Option<(u64, &'static str)>, sqlx::Error> {
    if let Some(res) = crate::relay::router::cached_config_db_remaining_micros(
        config_id, tz_name, now_week, now_month,
    ) {
        return Ok(res);
    }
    let configs = crate::relay::router::get_cached_channel_configs(db).await?;
    Ok(configs
        .get(&config_id)
        .and_then(|cfg| cfg.db_remaining_min_micros(tz_name, now_week, now_month)))
}

/// 将上游预设配额耗尽文案标明「上游预设」前缀，便于日志排障及 HA 换渠精确区分「子渠预设满额」与「HA 分组自身满额」
#[cfg(test)]
#[inline]
fn config_quota_err_msg(msg: &'static str) -> &'static str {
    let bare = msg
        .strip_prefix("上游")
        .or_else(|| msg.strip_prefix("渠道"))
        .unwrap_or(msg);
    match bare {
        "总额度已耗尽" => "上游预设总额度已耗尽",
        "今日额度已耗尽" => "上游预设今日额度已耗尽",
        "本周额度已耗尽" => "上游预设本周额度已耗尽",
        "本月额度已耗尽" => "上游预设本月额度已耗尽",
        _ => "上游预设额度已耗尽",
    }
}

/// 旧的进程内渠道/预设预占保留给回归测试；配置读取失败或取消时，由 RAII 释放已取得的占用。
#[cfg(test)]
pub async fn reserve_pre_log(
    db: &Database,
    channel: &Channel,
    amount: f64,
) -> Result<Option<PreLogChannelHold>, &'static str> {
    let ch_limited = channel.has_any_quota_limit();
    let cfg_id = crate::relay::ha::resolve_config_id(channel).filter(|&id| id > 0);
    let cfg_limited = cfg_id.is_some_and(crate::relay::router::cached_config_has_quota_limit);
    if !ch_limited && !cfg_limited {
        return Ok(None);
    }

    let req_micros = to_quota_micros(amount);
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(db).await;
    let (now_day, now_week, now_month) = quota_period_keys(&tz_name);

    let mut hold = PreLogChannelHold { ch: None, cfg: None };
    if ch_limited {
        if let Some((db_rem, err_msg)) =
            channel.db_remaining_min_micros(&now_day, &now_week, &now_month)
        {
            let m = AGGREGATOR.try_reserve_target(
                QuotaTarget::Channel(channel.id),
                db_rem,
                err_msg,
                req_micros,
            )?;
            if m > 0 {
                hold.ch = Some((channel.id, m));
            }
        }
    }

    if let Some(cid) = cfg_id.filter(|_| cfg_limited) {
        let remaining = match config_db_remaining_min_micros(db, cid, &tz_name, &now_week, &now_month).await {
            Ok(remaining) => remaining,
            Err(error) => {
                tracing::warn!("[ChannelQuota] 上游预设额度读取失败 config_id={}: {:?}", cid, error);
                return Err("上游预设额度读取失败");
            }
        };
        if let Some((db_rem, err_msg)) = remaining {
            match AGGREGATOR.try_reserve_target(
                QuotaTarget::Config(cid),
                db_rem,
                err_msg,
                req_micros,
            ) {
                Ok(m) => {
                    if m > 0 {
                        hold.cfg = Some((cid, m));
                    }
                }
                Err(e) => {
                    return Err(config_quota_err_msg(e));
                }
            }
        }
    }

    Ok((hold.ch.is_some() || hold.cfg.is_some()).then_some(hold))
}

/// `record_pending_log` 落库成功后，将渠道/预设预占句柄交棒绑定到 `log_id`
pub fn bind_pre_log_to_log(log_id: i64, mut hold: PreLogChannelHold) {
    let pair = (hold.ch.take(), hold.cfg.take());
    if pair.0.is_none() && pair.1.is_none() {
        return;
    }
    if log_id <= 0 {
        release_pair(pair);
        return;
    }
    if let Some(old_pair) = AGGREGATOR.inflight_logs.insert(log_id, pair) {
        release_pair(old_pair);
    }
}

/// 结算、失败退款、HA 放弃或孤儿回收时，幂等释放 `log_id` 绑定的渠道/预设在途预占额度
#[inline]
pub fn release_for_log(pending_log_id: Option<i64>) {
    if let Some(log_id) = pending_log_id.filter(|&id| id > 0) {
        if let Some((_, pair)) = AGGREGATOR.inflight_logs.remove(&log_id) {
            release_pair(pair);
        }
    }
}

#[derive(sqlx::FromRow)]
struct ConfigQuotaSnapshot {
    id: i64,
    status: i64,
    quota_limit: f64,
    quota_used: f64,
    daily_quota_limit: f64,
    daily_quota_used: f64,
    weekly_quota_limit: f64,
    weekly_quota_used: f64,
    monthly_quota_limit: f64,
    monthly_quota_used: f64,
    last_reset_day: String,
    last_reset_week: String,
    last_reset_month: String,
    daily_reset_hour: i64,
    daily_reset_minute: i64,
    daily_reset_cooldown_minutes: i64,
}

const CONFIG_QUOTA_COLS: &str = "id, status, quota_limit, quota_used, daily_quota_limit, daily_quota_used, \
    weekly_quota_limit, weekly_quota_used, monthly_quota_limit, monthly_quota_used, \
    COALESCE(last_reset_day, '') AS last_reset_day, \
    COALESCE(last_reset_week, '') AS last_reset_week, \
    COALESCE(last_reset_month, '') AS last_reset_month, \
    daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes";

/// 上游预设当前同步态（区分耗尽、正常可恢复、管理员全局禁用、已删除，杜绝误恢复已禁/缺失预设）
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ConfigSyncState {
    Exhausted(&'static str),
    Recovered,
    GloballyDisabled,
    Missing,
}

impl ConfigQuotaSnapshot {
    #[inline]
    fn has_any_quota_limit(&self) -> bool {
        self.quota_limit >= 0.0
            || self.daily_quota_limit >= 0.0
            || self.weekly_quota_limit >= 0.0
            || self.monthly_quota_limit >= 0.0
    }

    fn quota_exhausted_reason(
        &self,
        tz_name: &str,
        now_week: &str,
        now_month: &str,
    ) -> Option<&'static str> {
        if !self.has_any_quota_limit() {
            return None;
        }
        let now_day = if self.daily_quota_limit >= 0.0 {
            crate::time_system::quota_day_key_with_cutover(
                tz_name,
                self.daily_reset_hour,
                self.daily_reset_minute,
                self.daily_reset_cooldown_minutes,
            )
        } else {
            String::new()
        };
        let (db_rem, msg) = crate::models::channel_quota::db_remaining_min_micros(
            self.quota_limit,
            self.quota_used,
            self.daily_quota_limit,
            self.daily_quota_used,
            &self.last_reset_day,
            &now_day,
            self.weekly_quota_limit,
            self.weekly_quota_used,
            &self.last_reset_week,
            now_week,
            self.monthly_quota_limit,
            self.monthly_quota_used,
            &self.last_reset_month,
            now_month,
            true,
        )?;
        let buffered = pending_buffered_config_micros(self.id);
        (db_rem <= buffered).then(|| quota_exhausted_reason_from_msg(msg))
    }

    #[inline]
    fn sync_state(&self, tz_name: &str, now_week: &str, now_month: &str) -> ConfigSyncState {
        if let Some(reason) = self.quota_exhausted_reason(tz_name, now_week, now_month) {
            ConfigSyncState::Exhausted(reason)
        } else if self.status == 1 {
            ConfigSyncState::Recovered
        } else {
            ConfigSyncState::GloballyDisabled
        }
    }
}

/// 优先从 5 秒内存缓存取预设日切点参数（0 查库），未命中再回退查库；默认 00:00 无冷却直接复用 `default_day` 省去二次时区解析
async fn config_period_day<'e, E>(
    db: &Database,
    executor: E,
    config_id: i64,
    tz_name: &str,
    default_day: &str,
) -> String
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    let (h, m, c) = if let Some(cached) = crate::relay::router::cached_config_daily_reset(config_id)
    {
        cached
    } else {
        sqlx::query_as::<_, ConfigDailyReset>(&db.format_query(
            "SELECT daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes FROM channel_configs WHERE id = ?",
        ))
        .bind(config_id)
        .fetch_optional(executor)
        .await
        .ok()
        .flatten()
        .map(|r| {
            (
                r.daily_reset_hour,
                r.daily_reset_minute,
                r.daily_reset_cooldown_minutes,
            )
        })
        .unwrap_or((0, 0, 0))
    };
    if h == 0 && m == 0 && c == 0 {
        default_day.to_string()
    } else {
        crate::time_system::quota_day_key_with_cutover(tz_name, h, m, c)
    }
}

async fn execute_consume_config_returning<'e, E>(
    executor: E,
    sql: &str,
    amount: f64,
    now_day: &str,
    now_week: &str,
    now_month: &str,
    id: i64,
) -> Result<Option<ConfigQuotaSnapshot>, sqlx::Error>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    sqlx::query_as(sql)
        .bind(amount)
        .bind(now_day)
        .bind(amount)
        .bind(amount)
        .bind(now_week)
        .bind(amount)
        .bind(amount)
        .bind(now_month)
        .bind(amount)
        .bind(amount)
        .bind(now_day)
        .bind(now_week)
        .bind(now_month)
        .bind(id)
        .fetch_optional(executor)
        .await
}

/// 异步退款/结案扣减前将指定渠道/预设的待刷缓冲提前落库，防止冻结后 2 秒内退款撞上 DB 0 值被 `GREATEST(0, ...)` 吞掉。
/// 若预设提前落库后刚好触发耗尽，返回 `Some((config_id, reason))`；当调用方后续事务未发生实际退款（如 CAS 未命中或回滚）时用于补同步关渠，杜绝漏关。
pub async fn flush_targets_if_pending(
    db: &Database,
    channel_id: Option<i64>,
    config_id: Option<i64>,
) -> Option<(i64, &'static str)> {
    let ch_target = channel_id
        .filter(|&id| id > 0)
        .map(QuotaTarget::Channel)
        .filter(|&t| AGGREGATOR.pending_buffered_micros(t) > 0);
    let cfg_target = config_id
        .filter(|&id| id > 0)
        .map(QuotaTarget::Config)
        .filter(|&t| AGGREGATOR.pending_buffered_micros(t) > 0);
    if ch_target.is_none() && cfg_target.is_none() {
        return None;
    }

    let _guard = FLUSH_LOCK.lock().await;
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(db).await;
    let (now_day, now_week, now_month) = quota_period_keys(&tz_name);
    let mut flushed_exhausted: Option<(i64, &'static str)> = None;

    if let Some(target @ QuotaTarget::Channel(id)) = ch_target {
        if let Some(sample) = AGGREGATOR.sample_target(target).filter(|s| s.micros > 0) {
            let amount = (sample.micros as f64) / (crate::money::MONEY_SCALE as f64);
            let sql = db.format_query(&crate::models::channel_quota::consume_quota_sql("channels"));
            if execute_consume(&db.pool, &sql, amount, &now_day, &now_week, &now_month, id)
                .await
                .is_ok()
            {
                AGGREGATOR.sub_flushed(&sample);
                crate::relay::router::invalidate_channel_cache();
            }
        }
    }
    if let Some(target @ QuotaTarget::Config(id)) = cfg_target {
        if let Some(sample) = AGGREGATOR.sample_target(target).filter(|s| s.micros > 0) {
            let amount = (sample.micros as f64) / (crate::money::MONEY_SCALE as f64);
            let day = config_period_day(db, &db.pool, id, &tz_name, &now_day).await;
            let sql = db.format_query(&format!(
                "{} RETURNING {CONFIG_QUOTA_COLS}",
                crate::models::channel_quota::consume_quota_sql("channel_configs")
            ));
            if let Ok(snap_opt) = execute_consume_config_returning(
                &db.pool, &sql, amount, &day, &now_week, &now_month, id,
            )
            .await
            {
                AGGREGATOR.sub_flushed(&sample);
                crate::relay::router::invalidate_channel_configs_cache();
                if let Some(snap) = snap_opt {
                    if let Some(reason) =
                        snap.quota_exhausted_reason(&tz_name, &now_week, &now_month)
                    {
                        if !is_recently_synced_exhausted(id, Some(reason)) {
                            flushed_exhausted = Some((id, reason));
                        }
                    } else {
                        SYNCED_EXHAUSTED_CONFIGS.remove(&id);
                    }
                }
            }
        }
    }
    flushed_exhausted
}

/// 配合 `flush_targets_if_pending` 使用：若提前刷盘触发预设耗尽但后续退款事务未实际提交，立即补同步关渠/暂禁状态
pub async fn sync_flushed_exhausted(state: &AppState, exhausted: Option<(i64, &'static str)>) {
    if let Some((cfg_id, reason)) = exhausted {
        sync_config_quota_bindings_with_state(state, cfg_id, ConfigSyncState::Exhausted(reason))
            .await;
    }
}

/// 串行化清零上游预设已用额度并立即恢复因额度耗尽被自动关闭/暂时禁用的绑定渠道分组
pub async fn reset_config_quota_synced(
    state: &AppState,
    config_id: i64,
) -> Result<u64, sqlx::Error> {
    let rows = {
        let _guard = FLUSH_LOCK.lock().await;
        let result = sqlx::query(&state.db.format_query(
            &crate::models::channel_quota::reset_quota_sql("channel_configs"),
        ))
        .bind(config_id)
        .execute(&state.db.pool)
        .await?;
        clear_config_quota_buffer(config_id);
        result.rows_affected()
    };
    if rows > 0 {
        sync_config_quota_bindings(state, config_id).await;
    }
    Ok(rows)
}

/// 串行化清理指定预设的内存待刷配额缓冲（删除预设时调用，避免并发刷盘回写）
pub async fn clear_config_quota_buffer_synced(config_id: i64) {
    if config_id <= 0 {
        return;
    }
    let _guard = FLUSH_LOCK.lock().await;
    clear_config_quota_buffer(config_id);
}

// ═══════════════════════════════════════════════════════════════
// 上游预设额度耗尽自动联动：HA 组关闭子渠道/全耗尽禁组 / 单上游渠道分组暂禁 & 恢复
// ═══════════════════════════════════════════════════════════════

/// 仅失效渠道路由与模型广场只读可见性缓存（不触发全量定价历史比对后台任务）
async fn invalidate_channel_visibility_caches() {
    crate::relay::router::invalidate_channel_cache();
    crate::api::plugins::get_marketplace_cache()
        .write()
        .await
        .invalidate();
    crate::api::plugins::site_advanced_api::invalidate_open_models_catalog_cache();
}

/// 从 JSON 数组提取有效正整数 ID 列表（兼容整数与数字字符串）
#[inline]
fn parse_json_i64(v: &serde_json::Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.trim().parse().ok())
}

/// 从高可用渠道分组 `config.sub_channels` 提取去重后的子渠道预设 ID 列表
pub(crate) fn extract_sub_channel_ids(cfg_val: &serde_json::Value) -> Vec<i64> {
    let mut ids: Vec<i64> = cfg_val
        .get("sub_channels")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(parse_json_i64).collect())
        .unwrap_or_default();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// 判断高可用渠道分组 `config.sub_channels` 是否绑定了指定上游预设 ID
pub(crate) fn ha_sub_channels_contains(cfg_val: &serde_json::Value, config_id: i64) -> bool {
    cfg_val
        .get("sub_channels")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter()
                .filter_map(parse_json_i64)
                .any(|id| id == config_id)
        })
}

/// 检查 HA 分组 `config.upstream_overrides` 中是否至少存在 1 个因额度耗尽被自动关闭的已绑定子渠道
pub(crate) fn ha_has_any_quota_closed_sub(cfg_val: &serde_json::Value, sub_ids: &[i64]) -> bool {
    sub_ids.iter().any(|&sid| {
        crate::models::channel::extract_upstream_override(cfg_val, sid).is_some_and(|ov| {
            ov.status == Some(0) && is_quota_exhausted_reason(ov.disable_reason.as_deref())
        })
    })
}

/// 纯函数：计算高可用渠道分组内某绑定上游预设在「额度耗尽 / 恢复」下的 `upstream_overrides` 变更。
/// - 耗尽 (`Some(reason)`): 若本组尚未禁用则写入 `status = 0` + `disable_reason = reason`；
///   绝不覆盖管理员手动关闭 (`disable_reason = None`) 或域名白名单关闭 (`asset_domain:*`)。
/// - 恢复 (`None`): 仅恢复 `status == 0 && disable_reason` 为 `quota_exhausted*` 的项，完整保留自定义 `priority/weight/rpm_limit` 并清理空对象。
pub(crate) fn plan_ha_sub_quota_override(
    cfg_val: &mut serde_json::Value,
    config_id: i64,
    exhausted_reason: Option<&str>,
) -> bool {
    if !cfg_val.is_object() || !ha_sub_channels_contains(cfg_val, config_id) {
        return false;
    }
    let key = config_id.to_string();
    match exhausted_reason {
        Some(reason) => {
            if let Some(entry) = cfg_val
                .get("upstream_overrides")
                .and_then(|v| v.get(&key))
                .and_then(|v| v.as_object())
            {
                if entry.get("status").and_then(|v| v.as_i64()) == Some(0) {
                    let cur_reason = entry.get("disable_reason").and_then(|v| v.as_str());
                    if !is_quota_exhausted_reason(cur_reason) || cur_reason == Some(reason) {
                        return false;
                    }
                    cfg_val["upstream_overrides"][&key]["disable_reason"] =
                        serde_json::json!(reason);
                    return true;
                }
            }
            if !cfg_val["upstream_overrides"].is_object() {
                cfg_val["upstream_overrides"] = serde_json::json!({});
            }
            if !cfg_val["upstream_overrides"][&key].is_object() {
                cfg_val["upstream_overrides"][&key] = serde_json::json!({});
            }
            cfg_val["upstream_overrides"][&key]["status"] = serde_json::json!(0);
            cfg_val["upstream_overrides"][&key]["disable_reason"] = serde_json::json!(reason);
            true
        }
        None => {
            let should_restore = cfg_val
                .get("upstream_overrides")
                .and_then(|v| v.get(&key))
                .and_then(|v| v.as_object())
                .is_some_and(|entry| {
                    entry.get("status").and_then(|v| v.as_i64()) == Some(0)
                        && is_quota_exhausted_reason(
                            entry.get("disable_reason").and_then(|v| v.as_str()),
                        )
                });
            if !should_restore {
                return false;
            }
            let remove_entry = if let Some(entry) = cfg_val
                .get_mut("upstream_overrides")
                .and_then(|v| v.get_mut(&key))
                .and_then(|v| v.as_object_mut())
            {
                entry.remove("status");
                entry.remove("disable_reason");
                entry.is_empty()
            } else {
                false
            };
            if remove_entry {
                let remove_map = if let Some(ovs) = cfg_val
                    .get_mut("upstream_overrides")
                    .and_then(|v| v.as_object_mut())
                {
                    ovs.remove(&key);
                    ovs.is_empty()
                } else {
                    false
                };
                if remove_map {
                    if let Some(root) = cfg_val.as_object_mut() {
                        root.remove("upstream_overrides");
                    }
                }
            }
            true
        }
    }
}

/// 纯函数：计算高可用渠道分组整组启停状态（所有可用子渠道均因额度耗尽关闭/不可用时自动暂停整组，任一可用子渠恢复后自动启用）。
/// - `!has_any_usable_sub && has_any_quota_closed_sub`: 启用态 (`status == 1`) 自动暂禁为 `0` 并写入 `disable_reason = "quota_exhausted:ha_all"`；绝不覆盖管理员手动禁用 (`status == 0` 且无 `quota_exhausted*`)。
/// - `has_any_usable_sub || !has_any_quota_closed_sub`: 若顶层存在 `quota_exhausted*` 标记则清除；仅当存在可用子渠道且 `status == 0` 时自动恢复为 `status = 1`。
pub(crate) fn plan_ha_group_quota_state(
    status: i64,
    cfg_val: &mut serde_json::Value,
    has_any_usable_sub: bool,
    has_any_quota_closed_sub: bool,
) -> Option<i64> {
    let existing = crate::models::channel::extract_channel_disable_reason(cfg_val);
    if !has_any_usable_sub && has_any_quota_closed_sub {
        if status == 1 {
            if !cfg_val.is_object() {
                *cfg_val = serde_json::json!({});
            }
            cfg_val["disable_reason"] = serde_json::json!(QUOTA_EXHAUSTED_HA_ALL_REASON);
            Some(0)
        } else if status == 0 && is_quota_exhausted_reason(existing.as_deref()) {
            if existing.as_deref() == Some(QUOTA_EXHAUSTED_HA_ALL_REASON) {
                None
            } else {
                if !cfg_val.is_object() {
                    *cfg_val = serde_json::json!({});
                }
                cfg_val["disable_reason"] = serde_json::json!(QUOTA_EXHAUSTED_HA_ALL_REASON);
                Some(0)
            }
        } else {
            None
        }
    } else {
        if !is_quota_exhausted_reason(existing.as_deref()) {
            return None;
        }
        if let Some(obj) = cfg_val.as_object_mut() {
            obj.remove("disable_reason");
        }
        Some(if status == 0 && has_any_usable_sub {
            1
        } else {
            status
        })
    }
}

/// 纯函数：计算单上游模型渠道分组在预设各状态下的 `status` 与顶层 `config.disable_reason` 变更。
/// - `Exhausted(reason)`: 启用中 (`status == 1`) 暂时禁用为 `0` 并写入 `config.disable_reason`；绝不覆盖管理员手动禁用。
/// - `Recovered`: 仅当存在 `quota_exhausted*` 标记时清理原因并恢复 `status = 1`。
/// - `GloballyDisabled`: 预设已被全局禁用时，暂禁态渠道保持 `status = 0`（等待预设重新启用后再自动恢复，避免 `/v1/models` 误露停用模型）。
/// - `Missing`: 预设已不存在时仅清理残留 `quota_exhausted*` 标记，绝不重新启用。
pub(crate) fn plan_single_channel_quota_state(
    status: i64,
    cfg_val: &mut serde_json::Value,
    sync_state: ConfigSyncState,
) -> Option<i64> {
    let existing = crate::models::channel::extract_channel_disable_reason(cfg_val);
    match sync_state {
        ConfigSyncState::Exhausted(reason) => {
            if status == 1 {
                if !cfg_val.is_object() {
                    *cfg_val = serde_json::json!({});
                }
                cfg_val["disable_reason"] = serde_json::json!(reason);
                Some(0)
            } else if status == 0 && is_quota_exhausted_reason(existing.as_deref()) {
                if existing.as_deref() == Some(reason) {
                    None
                } else {
                    if !cfg_val.is_object() {
                        *cfg_val = serde_json::json!({});
                    }
                    cfg_val["disable_reason"] = serde_json::json!(reason);
                    Some(0)
                }
            } else {
                None
            }
        }
        ConfigSyncState::Recovered => {
            if !is_quota_exhausted_reason(existing.as_deref()) {
                return None;
            }
            if let Some(obj) = cfg_val.as_object_mut() {
                obj.remove("disable_reason");
            }
            Some(if status == 0 { 1 } else { status })
        }
        ConfigSyncState::GloballyDisabled => {
            if status != 0 && is_quota_exhausted_reason(existing.as_deref()) {
                if let Some(obj) = cfg_val.as_object_mut() {
                    obj.remove("disable_reason");
                }
                Some(status)
            } else {
                None
            }
        }
        ConfigSyncState::Missing => {
            if !is_quota_exhausted_reason(existing.as_deref()) {
                return None;
            }
            if let Some(obj) = cfg_val.as_object_mut() {
                obj.remove("disable_reason");
            }
            Some(status)
        }
    }
}

#[derive(sqlx::FromRow)]
struct ChannelQuotaBindingRow {
    id: i64,
    provider_type: String,
    preset_id: Option<i64>,
    status: i64,
    config: String,
    group_aid: Option<String>,
}

/// 在 PG 行锁事务内幂等更新单条模型渠道分组的额度禁用/恢复状态（按需写库，绝不覆盖并发编辑）
async fn persist_channel_quota_sync(
    state: &AppState,
    channel_id: i64,
    updates: &[(i64, ConfigSyncState)],
    clear_unbound_stale_reason: bool,
) -> bool {
    let step: Result<Option<Vec<String>>, sqlx::Error> = async {
        let mut tx = state.db.pool.begin().await?;
        let Some(row): Option<ChannelQuotaBindingRow> = sqlx::query_as(&state.db.format_query(
            "SELECT id, provider_type, preset_id, status, config, group_aid FROM channels WHERE id = ? FOR UPDATE",
        ))
        .bind(channel_id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Ok(None);
        };

        let mut cfg_val: serde_json::Value =
            serde_json::from_str(&row.config).unwrap_or_else(|_| serde_json::json!({}));
        let mut new_status = row.status;
        let mut changed = false;
        let mut clear_melt_keys: Vec<String> = Vec::new();

        if row.provider_type == "high_availability_group" {
            for &(cfg_id, st) in updates {
                let sub_reason = match st {
                    ConfigSyncState::Exhausted(r) => Some(r),
                    _ => None,
                };
                if plan_ha_sub_quota_override(&mut cfg_val, cfg_id, sub_reason) {
                    changed = true;
                    clear_melt_keys.push(crate::relay::ha::ha_sub_channel_key(row.id, cfg_id));
                }
            }
            // 同步评估 HA 组整组可用性：若全子渠均关闭/不可用且含额度耗尽子渠则自动暂停整组；任一可用子渠恢复则自动启用整组
            let sub_ids = extract_sub_channel_ids(&cfg_val);
            let non_closed_subs: Vec<i64> = sub_ids
                .iter()
                .copied()
                .filter(|&sid| {
                    crate::models::channel::extract_upstream_override(&cfg_val, sid)
                        .and_then(|ov| ov.status)
                        != Some(0)
                })
                .collect();
            let has_any_usable_sub = if non_closed_subs.is_empty() {
                false
            } else {
                sqlx::query_scalar::<_, bool>(&state.db.format_query(
                    "SELECT EXISTS(SELECT 1 FROM channel_configs WHERE id = ANY(?) AND status = 1)",
                ))
                .bind(&non_closed_subs)
                .fetch_one(&mut *tx)
                .await?
            };
            let has_any_quota_closed = ha_has_any_quota_closed_sub(&cfg_val, &sub_ids);
            if let Some(next_status) = plan_ha_group_quota_state(
                row.status,
                &mut cfg_val,
                has_any_usable_sub,
                has_any_quota_closed,
            ) {
                new_status = next_status;
                changed = true;
                if let Some(aid) = row.group_aid.as_deref().filter(|s| !s.is_empty()) {
                    clear_melt_keys.push(aid.to_string());
                }
            }
        } else if let Some(pid) = row.preset_id {
            if let Some(&(_, st)) = updates.iter().find(|&&(cid, _)| cid == pid) {
                if let Some(next_status) =
                    plan_single_channel_quota_state(row.status, &mut cfg_val, st)
                {
                    new_status = next_status;
                    changed = true;
                    if let Some(aid) = row.group_aid.as_deref().filter(|s| !s.is_empty()) {
                        clear_melt_keys.push(aid.to_string());
                    }
                }
            }
        } else if clear_unbound_stale_reason {
            let existing = crate::models::channel::extract_channel_disable_reason(&cfg_val);
            if is_quota_exhausted_reason(existing.as_deref()) {
                if let Some(obj) = cfg_val.as_object_mut() {
                    obj.remove("disable_reason");
                }
                changed = true;
            }
        }

        if !changed {
            return Ok(None);
        }

        let new_cfg_str = serde_json::to_string(&cfg_val).unwrap_or_else(|_| "{}".to_string());
        sqlx::query(&state.db.format_query(
            "UPDATE channels SET status = ?, config = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(new_status)
        .bind(&new_cfg_str)
        .bind(row.id)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(Some(clear_melt_keys))
    }
    .await;

    match step {
        Ok(Some(melt_keys)) => {
            for key in melt_keys {
                crate::relay::ha::clear_melted_and_wake(state, &key);
            }
            crate::relay_debug!(
                "[ChannelQuotaSync] 已同步渠道分组额度状态 渠道ID={} 变更数={}",
                channel_id,
                updates.len()
            );
            true
        }
        Ok(None) => false,
        Err(e) => {
            tracing::warn!(
                "[ChannelQuotaSync] 同步渠道分组额度状态失败 渠道ID={}: {:?}",
                channel_id,
                e
            );
            false
        }
    }
}

/// 删除上游预设后对其曾绑定的 HA 渠道分组即时重评整组可用性（剩余全为已耗尽/不可用子渠则暂停整组，无耗尽子渠则清理残留原因）
pub async fn reconcile_ha_group_quota_state(state: &AppState, channel_id: i64) {
    if channel_id <= 0 {
        return;
    }
    let _ = persist_channel_quota_sync(state, channel_id, &[], false).await;
}

/// 按单个上游预设当前额度与启用状态同步所有绑定的模型渠道分组（HA 组关/开子渠并联动全耗尽整组启停；单上游分组暂禁/恢复）
pub async fn sync_config_quota_bindings(state: &AppState, config_id: i64) {
    if config_id <= 0 {
        return;
    }
    let sql = state.db.format_query(&format!(
        "SELECT {CONFIG_QUOTA_COLS} FROM channel_configs WHERE id = ?"
    ));
    let snapshot: Option<ConfigQuotaSnapshot> = match sqlx::query_as(&sql)
        .bind(config_id)
        .fetch_optional(&state.db.pool)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(
                "[ChannelQuotaSync] 查询上游预设额度失败 config_id={}: {:?}",
                config_id,
                e
            );
            return;
        }
    };
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (_, now_week, now_month) = quota_period_keys(&tz_name);
    let sync_state = match snapshot.as_ref() {
        Some(s) => s.sync_state(&tz_name, &now_week, &now_month),
        None => ConfigSyncState::Missing,
    };
    sync_config_quota_bindings_with_state(state, config_id, sync_state).await;
}

async fn sync_config_quota_bindings_with_state(
    state: &AppState,
    config_id: i64,
    sync_state: ConfigSyncState,
) {
    if config_id <= 0 {
        return;
    }
    let id_like = format!("%{config_id}%");
    let candidates: Vec<ChannelQuotaBindingRow> = match sync_state {
        ConfigSyncState::Exhausted(_) => {
            match sqlx::query_as(&state.db.format_query(
                "SELECT id, provider_type, preset_id, status, config, group_aid FROM channels \
                 WHERE (provider_type <> 'high_availability_group' AND preset_id = ?) \
                    OR (provider_type = 'high_availability_group' AND config LIKE '%sub_channels%' AND config LIKE ?)",
            ))
            .bind(config_id)
            .bind(&id_like)
            .fetch_all(&state.db.pool)
            .await
            {
                Ok(rows) => rows,
                Err(e) => {
                    tracing::warn!(
                        "[ChannelQuotaSync] 查询绑定渠道失败 config_id={}: {:?}",
                        config_id,
                        e
                    );
                    return;
                }
            }
        }
        ConfigSyncState::Recovered
        | ConfigSyncState::GloballyDisabled
        | ConfigSyncState::Missing => {
            match sqlx::query_as(&state.db.format_query(
                "SELECT id, provider_type, preset_id, status, config, group_aid FROM channels \
                 WHERE config LIKE '%quota_exhausted%' \
                   AND ((provider_type <> 'high_availability_group' AND preset_id = ?) \
                        OR (provider_type = 'high_availability_group' AND config LIKE ?))",
            ))
            .bind(config_id)
            .bind(&id_like)
            .fetch_all(&state.db.pool)
            .await
            {
                Ok(rows) => rows,
                Err(e) => {
                    tracing::warn!(
                        "[ChannelQuotaSync] 查询待恢复渠道失败 config_id={}: {:?}",
                        config_id,
                        e
                    );
                    return;
                }
            }
        }
    };

    let updates = [(config_id, sync_state)];
    let sub_reason = match sync_state {
        ConfigSyncState::Exhausted(r) => Some(r),
        _ => None,
    };
    let mut any_changed = false;
    for row in candidates {
        let mut dry_cfg: serde_json::Value =
            serde_json::from_str(&row.config).unwrap_or_else(|_| serde_json::json!({}));
        let needs_update = if row.provider_type == "high_availability_group" {
            if !ha_sub_channels_contains(&dry_cfg, config_id) {
                false
            } else {
                let sub_changed = plan_ha_sub_quota_override(&mut dry_cfg, config_id, sub_reason);
                if sub_changed {
                    true
                } else {
                    let sub_ids = extract_sub_channel_ids(&dry_cfg);
                    let group_auto_paused = is_quota_exhausted_reason(
                        crate::models::channel::extract_channel_disable_reason(&dry_cfg).as_deref(),
                    );
                    // 当同组其他子渠已因额度关闭，或本 HA 组正处于整组额度暂停态时，进入行锁核验整组是否需暂停/恢复
                    group_auto_paused
                        || (row.status == 1 && ha_has_any_quota_closed_sub(&dry_cfg, &sub_ids))
                }
            }
        } else if row.preset_id == Some(config_id) {
            plan_single_channel_quota_state(row.status, &mut dry_cfg, sync_state).is_some()
        } else {
            false
        };
        if needs_update && persist_channel_quota_sync(state, row.id, &updates, false).await {
            any_changed = true;
        }
    }

    match sync_state {
        ConfigSyncState::Exhausted(reason) => {
            SYNCED_EXHAUSTED_CONFIGS.insert(config_id, (reason, Instant::now()));
        }
        _ => {
            SYNCED_EXHAUSTED_CONFIGS.remove(&config_id);
        }
    }

    if any_changed {
        invalidate_channel_visibility_caches().await;
    }
}

/// 定时巡检（每 60 秒单例执行）：跨日/周/月刷新、自定义日切点+冷却到期或重启后，自动恢复/对齐所有绑定渠道分组状态。
/// 无耗尽预设且无残留 `quota_exhausted` 标记时零 JSON 解析、零写库、亚毫秒级返回。
pub async fn patrol_all_config_quota_bindings(state: Arc<AppState>) {
    let limited_sql = state.db.format_query(&format!(
        "SELECT {CONFIG_QUOTA_COLS} FROM channel_configs \
         WHERE quota_limit >= 0 OR daily_quota_limit >= 0 OR weekly_quota_limit >= 0 OR monthly_quota_limit >= 0"
    ));
    let limited_configs: Vec<ConfigQuotaSnapshot> =
        match sqlx::query_as(&limited_sql).fetch_all(&state.db.pool).await {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!("[ChannelQuotaPatrol] 查询设限上游预设失败: {:?}", e);
                return;
            }
        };

    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let (_, now_week, now_month) = quota_period_keys(&tz_name);
    let mut state_map: std::collections::HashMap<i64, ConfigSyncState> =
        std::collections::HashMap::with_capacity(limited_configs.len());
    let mut exhausted_ids: Vec<i64> = Vec::new();
    for cfg in &limited_configs {
        let st = cfg.sync_state(&tz_name, &now_week, &now_month);
        if let ConfigSyncState::Exhausted(_) = st {
            exhausted_ids.push(cfg.id);
        } else {
            SYNCED_EXHAUSTED_CONFIGS.remove(&cfg.id);
        }
        state_map.insert(cfg.id, st);
    }

    let channels: Vec<ChannelQuotaBindingRow> = if exhausted_ids.is_empty() {
        match sqlx::query_as(&state.db.format_query(
            "SELECT id, provider_type, preset_id, status, config, group_aid FROM channels \
             WHERE config LIKE '%quota_exhausted%'",
        ))
        .fetch_all(&state.db.pool)
        .await
        {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!("[ChannelQuotaPatrol] 查询残留额度禁用渠道失败: {:?}", e);
                return;
            }
        }
    } else {
        match sqlx::query_as(&state.db.format_query(
            "SELECT id, provider_type, preset_id, status, config, group_aid FROM channels \
             WHERE config LIKE '%quota_exhausted%' \
                OR (provider_type <> 'high_availability_group' AND preset_id = ANY(?)) \
                OR (provider_type = 'high_availability_group' AND config LIKE '%sub_channels%')",
        ))
        .bind(&exhausted_ids)
        .fetch_all(&state.db.pool)
        .await
        {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!("[ChannelQuotaPatrol] 查询渠道分组失败: {:?}", e);
                return;
            }
        }
    };

    if channels.is_empty() {
        return;
    }

    // 预解析候选渠道的 config，收集不在 state_map 中但被渠道引用的预设 ID（如取消限额、全局禁用或已被删除的预设），单次批量点查其状态
    let mut parsed_rows: Vec<(ChannelQuotaBindingRow, serde_json::Value)> =
        Vec::with_capacity(channels.len());
    let mut extra_preset_ids: Vec<i64> = Vec::new();
    for row in channels {
        let dry_cfg: serde_json::Value =
            serde_json::from_str(&row.config).unwrap_or_else(|_| serde_json::json!({}));
        if row.provider_type == "high_availability_group" {
            for sid in extract_sub_channel_ids(&dry_cfg) {
                if !state_map.contains_key(&sid) {
                    extra_preset_ids.push(sid);
                }
            }
        } else if let Some(pid) = row.preset_id {
            if !state_map.contains_key(&pid) {
                extra_preset_ids.push(pid);
            }
        }
        parsed_rows.push((row, dry_cfg));
    }
    if !extra_preset_ids.is_empty() {
        extra_preset_ids.sort_unstable();
        extra_preset_ids.dedup();
        if let Ok(extra_rows) = sqlx::query_as::<_, (i64, i64)>(&state.db.format_query(
            "SELECT id, status FROM channel_configs WHERE id = ANY(?)",
        ))
        .bind(&extra_preset_ids)
        .fetch_all(&state.db.pool)
        .await
        {
            for (cid, status) in extra_rows {
                state_map.insert(
                    cid,
                    if status == 1 {
                        ConfigSyncState::Recovered
                    } else {
                        ConfigSyncState::GloballyDisabled
                    },
                );
            }
        }
        for cid in extra_preset_ids {
            state_map.entry(cid).or_insert(ConfigSyncState::Missing);
        }
    }

    let mut any_changed = false;
    for (row, mut dry_cfg) in parsed_rows {
        let mut updates: Vec<(i64, ConfigSyncState)> = Vec::new();
        let mut clear_unbound_stale = false;
        let mut ha_group_needs_sync = false;

        if row.provider_type == "high_availability_group" {
            let sub_ids = extract_sub_channel_ids(&dry_cfg);
            for &sid in &sub_ids {
                let st = state_map.get(&sid).copied().unwrap_or(ConfigSyncState::Missing);
                let sub_reason = match st {
                    ConfigSyncState::Exhausted(r) => Some(r),
                    _ => None,
                };
                if plan_ha_sub_quota_override(&mut dry_cfg, sid, sub_reason) {
                    updates.push((sid, st));
                }
            }
            let has_any_usable_sub = sub_ids.iter().any(|&sid| {
                let not_closed = crate::models::channel::extract_upstream_override(&dry_cfg, sid)
                    .and_then(|ov| ov.status)
                    != Some(0);
                let preset_active = matches!(
                    state_map.get(&sid),
                    Some(ConfigSyncState::Recovered)
                );
                not_closed && preset_active
            });
            let has_any_quota_closed = ha_has_any_quota_closed_sub(&dry_cfg, &sub_ids);
            if plan_ha_group_quota_state(
                row.status,
                &mut dry_cfg,
                has_any_usable_sub,
                has_any_quota_closed,
            )
            .is_some()
            {
                ha_group_needs_sync = true;
            }
        } else if let Some(pid) = row.preset_id {
            let st = state_map
                .get(&pid)
                .copied()
                .unwrap_or(ConfigSyncState::Missing);
            if plan_single_channel_quota_state(row.status, &mut dry_cfg, st).is_some() {
                updates.push((pid, st));
            }
        } else if is_quota_exhausted_reason(
            crate::models::channel::extract_channel_disable_reason(&dry_cfg).as_deref(),
        ) {
            clear_unbound_stale = true;
        }

        if (!updates.is_empty() || ha_group_needs_sync || clear_unbound_stale)
            && persist_channel_quota_sync(&state, row.id, &updates, clear_unbound_stale).await
        {
            any_changed = true;
        }
    }

    for cfg in &limited_configs {
        if let Some(&ConfigSyncState::Exhausted(reason)) = state_map.get(&cfg.id) {
            SYNCED_EXHAUSTED_CONFIGS.insert(cfg.id, (reason, Instant::now()));
        }
    }

    if any_changed {
        invalidate_channel_visibility_caches().await;
    }
}

/// 批量刷盘：将内存累加值写回 channels 与 channel_configs 表（落库成功后才饱和扣减缓冲区、刷新路由缓存，并对耗尽预设联动关渠/暂禁）
pub async fn flush_channel_quotas(state: &AppState) {
    let db = &state.db;
    let mut exhausted_configs: Vec<(i64, &'static str)> = Vec::new();
    let (flushed_channel, flushed_config) = {
        let _guard = FLUSH_LOCK.lock().await;
        let snapshots = AGGREGATOR.peek_nonzero_buffers();
        if snapshots.is_empty() {
            return;
        }
        let tz_name = crate::relay::relay_settings::get_cached_site_timezone(db).await;
        let (now_day, now_week, now_month) = quota_period_keys(&tz_name);
        let mut flushed_channel = false;
        let mut flushed_config = false;

        for sample in snapshots {
            let target = sample.target;
            let micros = sample.micros;
            let amount = (micros as f64) / (crate::money::MONEY_SCALE as f64);
            match target {
                QuotaTarget::Channel(id) => {
                    let sql =
                        db.format_query(&crate::models::channel_quota::consume_quota_sql("channels"));
                    match execute_consume(
                        &db.pool, &sql, amount, &now_day, &now_week, &now_month, id,
                    )
                    .await
                    {
                        Ok(()) => {
                            AGGREGATOR.sub_flushed(&sample);
                            flushed_channel = true;
                        }
                        Err(e) => {
                            tracing::warn!(
                                "[ChannelQuotaPipeline] 批量刷盘失败 (table=channels, id={}): {:?}",
                                id,
                                e
                            );
                        }
                    }
                }
                QuotaTarget::Config(id) => {
                    let day = config_period_day(db, &db.pool, id, &tz_name, &now_day).await;
                    let sql = db.format_query(&format!(
                        "{} RETURNING {CONFIG_QUOTA_COLS}",
                        crate::models::channel_quota::consume_quota_sql("channel_configs")
                    ));
                    match execute_consume_config_returning(
                        &db.pool, &sql, amount, &day, &now_week, &now_month, id,
                    )
                    .await
                    {
                        Ok(snap_opt) => {
                            AGGREGATOR.sub_flushed(&sample);
                            flushed_config = true;
                            if let Some(snap) = snap_opt {
                                if let Some(reason) =
                                    snap.quota_exhausted_reason(&tz_name, &now_week, &now_month)
                                {
                                    if !is_recently_synced_exhausted(id, Some(reason)) {
                                        exhausted_configs.push((id, reason));
                                    }
                                } else {
                                    SYNCED_EXHAUSTED_CONFIGS.remove(&id);
                                }
                            }
                        }
                        Err(e) => {
                            tracing::warn!(
                                "[ChannelQuotaPipeline] 批量刷盘失败 (table=channel_configs, id={}): {:?}",
                                id,
                                e
                            );
                        }
                    }
                }
            }
        }

        (flushed_channel, flushed_config)
    };

    if flushed_channel {
        crate::relay::router::invalidate_channel_cache();
    }
    if flushed_config {
        crate::relay::router::invalidate_channel_configs_cache();
    }

    for (cfg_id, reason) in exhausted_configs {
        sync_config_quota_bindings_with_state(state, cfg_id, ConfigSyncState::Exhausted(reason))
            .await;
    }
}

/// 启动后台定期批量刷盘循环（渠道配额每 2 秒一次且预设耗尽即时唤醒，模型最后调用时间每 5 分钟节流一次，退出时一并排空）
pub fn start(
    state: Arc<AppState>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(2));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        interval.tick().await;
        let mut last_model_flush = std::time::Instant::now();
        #[cfg(feature = "commercial_plugins")]
        let mut last_em_flush = std::time::Instant::now();
        #[cfg(feature = "commercial_plugins")]
        let mut last_em_refresh = std::time::Instant::now();

        loop {
            tokio::select! {
                _ = interval.tick() => {
                    flush_channel_quotas(&state).await;
                    crate::relay::model_last_used::flush_if_due(&state.db, &mut last_model_flush).await;
                    #[cfg(feature = "commercial_plugins")]
                    crate::api::plugins::error_mapping::tick_background(
                        &state.db,
                        &mut last_em_flush,
                        &mut last_em_refresh,
                    )
                    .await;
                }
                _ = FLUSH_NOTIFY.notified() => {
                    flush_channel_quotas(&state).await;
                }
                _ = shutdown_rx.changed() => {
                    flush_channel_quotas(&state).await;
                    crate::relay::model_last_used::flush_pending(&state.db).await;
                    #[cfg(feature = "commercial_plugins")]
                    crate::api::plugins::error_mapping::flush_pending(&state.db).await;
                    crate::relay_debug!("[ChannelQuotaPipeline] 渠道配额与模型调用时间刷盘协程已排空并退出");
                    return;
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn persistent_hold_read_counts_unresolved_and_rejects_legacy_or_overflow() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
        let control = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let schema = format!("channel_hold_read_{}", ulid::Ulid::new().to_string().to_lowercase());
        sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&control).await.unwrap();
        let search_path = schema.clone();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(move |conn, _| {
            let sql = format!("SET search_path TO {search_path}");
            Box::pin(async move { sqlx::query(&sql).execute(conn).await?; Ok(()) })
        }).connect(&url).await.unwrap();
        sqlx::raw_sql("CREATE TABLE channels (id BIGINT PRIMARY KEY); CREATE TABLE channel_configs (id BIGINT PRIMARY KEY); CREATE TABLE channel_quota_reservation_attempts (id BIGINT PRIMARY KEY, state BIGINT NOT NULL, protocol_version BIGINT NOT NULL); CREATE TABLE channel_quota_reservation_targets (attempt_id BIGINT NOT NULL, target_kind BIGINT NOT NULL, target_id BIGINT NOT NULL, amount NUMERIC NOT NULL); INSERT INTO channels VALUES (1), (2); INSERT INTO channel_configs VALUES (1); INSERT INTO channel_quota_reservation_attempts VALUES (1,0,1), (2,1,1), (3,2,1), (4,3,1); INSERT INTO channel_quota_reservation_targets VALUES (1,1,1,0.000001), (2,1,1,0.999999), (3,1,1,8), (4,1,1,9), (1,2,1,0.25), (2,1,2,3)").execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert_eq!(super::lock_persistent_held_micros(&mut tx, super::QuotaTarget::Channel(1)).await.unwrap(), 1_000_000);
        assert_eq!(super::lock_persistent_held_micros(&mut tx, super::QuotaTarget::Config(1)).await.unwrap(), 250_000);
        tx.rollback().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ").execute(&mut *tx).await.unwrap();
        assert!(super::lock_persistent_held_micros(&mut tx, super::QuotaTarget::Channel(1)).await.is_err());
        tx.rollback().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert!(super::lock_persistent_held_micros(&mut tx, super::QuotaTarget::Channel(999)).await.is_err());
        tx.rollback().await.unwrap();
        sqlx::query("INSERT INTO channel_quota_reservation_attempts VALUES (5, 1, 0)").execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert!(super::lock_persistent_held_micros(&mut tx, super::QuotaTarget::Channel(1)).await.is_err());
        tx.rollback().await.unwrap();
        sqlx::raw_sql("DELETE FROM channel_quota_reservation_attempts WHERE id = 5; INSERT INTO channel_quota_reservation_attempts VALUES (6,0,1); INSERT INTO channel_quota_reservation_targets VALUES (6,1,1,18446744073709.551615)").execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert!(super::lock_persistent_held_micros(&mut tx, super::QuotaTarget::Channel(1)).await.is_err());
        tx.rollback().await.unwrap();
        pool.close().await;
        sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&control).await.unwrap();
    }

    #[test]
    fn reservation_boundary_preserves_zero_and_overflow_rules() {
        for (remaining, buffered, reserved, request, expected) in [
            (0, 0, 0, 0, false),
            (10, 4, 5, 1, true),
            (10, 4, 6, 0, false),
            (u64::MAX, u64::MAX, 1, 0, false),
            (u64::MAX, 0, u64::MAX - 1, 1, true),
            (1, 0, 0, 0, true),
            (1, 0, 0, 1, true),
        ] {
            assert_eq!(quota_reservation_allowed(remaining, buffered, reserved, request), expected);
        }
    }

    #[test]
    fn quota_micros_rounds_at_half_micro() {
        assert_eq!(to_quota_micros(0.0000005), 1);
        assert_eq!(to_quota_micros(0.000000499), 0);
        assert_eq!(to_quota_micros(0.0), 0);
        assert_eq!(to_quota_micros(-1.0), 0);
    }

    #[test]
    fn exhausted_rounded_quota_rejects_sub_micro_request() {
        let (remaining, message) = crate::models::channel_quota::db_remaining_min_micros(
            1.0000004, 1.0, -1.0, 0.0, "", "", -1.0, 0.0, "", "", -1.0, 0.0, "", "", false,
        ).unwrap();
        let request = to_quota_micros(0.0000004);
        assert_eq!((remaining, request), (0, 0));
        let aggregator = ChannelQuotaAggregator::new();
        for target in [QuotaTarget::Channel(48), QuotaTarget::Config(49)] {
            assert_eq!(aggregator.try_reserve_target(target, remaining, message, request), Err(message));
        }
    }

    #[test]
    fn old_flush_sample_must_not_remove_post_reset_usage() {
        // In-memory ordering only; this does not exercise a database or multiple processes.
        for target in [QuotaTarget::Channel(44), QuotaTarget::Config(45)] {
            let aggregator = ChannelQuotaAggregator::new();
            match target { QuotaTarget::Channel(id) => aggregator.record_channel(id, 1.0), QuotaTarget::Config(id) => aggregator.record_config(id, 1.0) }
            let sampled = aggregator.peek_nonzero_buffers().pop().unwrap();
            aggregator.clear_target(target);
            match target { QuotaTarget::Channel(id) => aggregator.record_channel(id, 1.0), QuotaTarget::Config(id) => aggregator.record_config(id, 1.0) }
            aggregator.sub_flushed(&sampled);
            assert_eq!(aggregator.pending_extra_micros(target), 1_000_000);
        }
    }

    #[test]
    fn flush_sample_preserves_new_usage_and_new_zero_cost_touch() {
        for target in [QuotaTarget::Channel(50), QuotaTarget::Config(51)] {
            let aggregator = ChannelQuotaAggregator::new();
            match target { QuotaTarget::Channel(id) => aggregator.record_channel(id, 1.0), QuotaTarget::Config(id) => aggregator.record_config(id, 1.0) }
            let sample = aggregator.peek_nonzero_buffers().pop().unwrap();
            match target { QuotaTarget::Channel(id) => aggregator.record_channel(id, 2.0), QuotaTarget::Config(id) => aggregator.record_config(id, 2.0) }
            aggregator.sub_flushed(&sample);
            assert_eq!(aggregator.pending_extra_micros(target), 2_000_000);
            aggregator.clear_target(target);
            match target { QuotaTarget::Channel(id) => aggregator.record_channel(id, 0.0), QuotaTarget::Config(id) => aggregator.record_config(id, 0.0) }
            let zero = aggregator.peek_nonzero_buffers().pop().unwrap();
            aggregator.clear_target(target);
            match target { QuotaTarget::Channel(id) => aggregator.record_channel(id, 0.0), QuotaTarget::Config(id) => aggregator.record_config(id, 0.0) }
            aggregator.sub_flushed(&zero);
            let new_touch = aggregator.peek_nonzero_buffers().pop().unwrap();
            assert_eq!(new_touch.target, target);
            assert_eq!(new_touch.micros, 0);
        }
    }

    #[test]
    #[ignore = "known failure: post-reset usage can be cleared after the database reset"]
    fn reset_cleanup_must_not_remove_new_usage() {
        // Models reset UPDATE completing before record, followed by local buffer cleanup only.
        // This does not exercise a database or multiple processes.
        for target in [QuotaTarget::Channel(46), QuotaTarget::Config(47)] {
            let aggregator = ChannelQuotaAggregator::new();
            match target { QuotaTarget::Channel(id) => aggregator.record_channel(id, 1.0), QuotaTarget::Config(id) => aggregator.record_config(id, 1.0) }
            aggregator.clear_target(target);
            // Expected to fail today: cleanup cannot distinguish the new record.
            assert_eq!(aggregator.pending_extra_micros(target), 1_000_000);
        }
    }

    #[test]
    #[ignore = "known failure: independent instances do not share channel reservations"]
    fn independent_instances_must_not_reserve_the_same_remaining_quota() {
        // Two independent aggregators model separate instances reading the same database balance.
        // This does not exercise a real database or separate processes.
        let first = ChannelQuotaAggregator::new();
        let second = ChannelQuotaAggregator::new();
        let target = QuotaTarget::Channel(43);
        let remaining = 1_000_000;
        assert_eq!(first.try_reserve_target(target, remaining, "limit", remaining), Ok(remaining));
        // Expected to fail today: the second instance cannot see the first instance's hold.
        assert_eq!(second.try_reserve_target(target, remaining, "limit", remaining), Err("limit"));
    }

    #[test]
    #[ignore = "requires controlled thread scheduling; not yet validated"]
    fn completed_usage_cannot_be_bypassed_by_stale_buffer_sample() {
        let mut aggregator = ChannelQuotaAggregator::new();
        let target = QuotaTarget::Channel(41);
        assert_eq!(aggregator.try_reserve_target(target, 1_000_000, "limit", 1_000_000), Ok(1_000_000));
        let pause = std::sync::Arc::new(std::sync::Barrier::new(2));
        aggregator.reserve_pause = Some(pause.clone());
        let aggregator = std::sync::Arc::new(aggregator);
        let requester = aggregator.clone();
        let pending = std::thread::spawn(move || requester.try_reserve_target(target, 1_000_000, "limit", 1_000_000));
        pause.wait();
        let target_lock = aggregator.target_lock(target);
        let blocked = matches!(target_lock.try_lock(), Err(std::sync::TryLockError::WouldBlock));
        let settlement = aggregator.clone();
        let (started, running) = std::sync::mpsc::channel();
        let complete = std::thread::spawn(move || {
            started.send(()).unwrap();
            settlement.record_channel(41, 1.0);
            settlement.release_target(target, 1_000_000);
        });
        running.recv().unwrap();
        pause.wait();
        assert_eq!(pending.join().unwrap(), Err("limit"));
        complete.join().unwrap();
        assert!(blocked);
        assert_eq!(aggregator.pending_extra_micros(target), 1_000_000);
    }

    #[test]
    #[ignore = "known race: a selected channel snapshot can predate a completed flush"]
    fn flushed_usage_cannot_be_bypassed_by_old_channel_snapshot() {
        let aggregator = ChannelQuotaAggregator::new();
        let target = QuotaTarget::Channel(42);
        let old_db_remaining = 1_000_000;
        aggregator.record_channel(42, 1.0);
        // The caller still holds its old selected channel after the database flush completes.
        let sample = aggregator.peek_nonzero_buffers().pop().unwrap();
        aggregator.sub_flushed(&sample);
        assert_eq!(aggregator.try_reserve_target(target, old_db_remaining, "limit", 1_000_000), Err("limit"));
    }

    #[tokio::test]
    #[ignore = "uses the shared channel configuration cache; run in isolation"]
    async fn config_read_failure_releases_channel_hold() {
        let pool = sqlx::postgres::PgPoolOptions::new().connect_lazy("postgres://unused:unused@127.0.0.1:1/unused").unwrap();
        pool.close().await;
        let db = crate::db::Database { pool };
        let channel_id = 9_000_000_000_001_i64;
        let config_id = 9_000_000_000_002_i64;
        let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
            "id": channel_id, "preset_id": config_id, "name": "test", "provider_type": "test", "base_url": "https://example.invalid", "api_key": "", "models": "[]", "model_mapping": "{}",
            "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
            "quota_limit": 10, "quota_used": 0, "daily_quota_limit": -1, "daily_quota_used": 0, "weekly_quota_limit": -1, "weekly_quota_used": 0,
            "monthly_quota_limit": -1, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
        })).unwrap();
        crate::relay::router::invalidate_channel_configs_cache();
        AGGREGATOR.clear_all_for_test(QuotaTarget::Channel(channel_id));
        let result = reserve_pre_log(&db, &channel, 1.0).await;
        assert!(matches!(result, Err("上游预设额度读取失败")));
        assert_eq!(pending_extra_channel_micros(channel_id), 0);
        crate::relay::router::invalidate_channel_configs_cache();
        AGGREGATOR.clear_all_for_test(QuotaTarget::Channel(channel_id));
    }

    #[tokio::test]
    #[ignore = "requires MERCHANT_TEST_DATABASE_URL and the shared channel configuration cache"]
    async fn cancelling_config_read_releases_only_its_channel_hold() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        let db = crate::db::Database { pool: pool.clone() };
        let tz = crate::relay::relay_settings::get_cached_site_timezone(&db).await;
        crate::relay::relay_settings::put_cached_site_timezone(&tz);
        let connection = pool.acquire().await.unwrap();
        let channel_id = 9_000_000_000_011_i64;
        let config_id = 9_000_000_000_012_i64;
        let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
            "id": channel_id, "preset_id": config_id, "name": "test", "provider_type": "test", "base_url": "https://example.invalid", "api_key": "", "models": "[]", "model_mapping": "{}",
            "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
            "quota_limit": 10, "quota_used": 0, "daily_quota_limit": -1, "daily_quota_used": 0, "weekly_quota_limit": -1, "weekly_quota_used": 0,
            "monthly_quota_limit": -1, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
        })).unwrap();
        crate::relay::router::invalidate_channel_configs_cache();
        let target = QuotaTarget::Channel(channel_id);
        AGGREGATOR.clear_all_for_test(target);
        let other = AGGREGATOR.try_reserve_target(target, 10_000_000, "limit", 1_000_000).unwrap();
        let task = tokio::spawn(async move { reserve_pre_log(&db, &channel, 1.0).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while pending_extra_channel_micros(channel_id) != 2_000_000 { tokio::task::yield_now().await; }
        }).await.unwrap();
        task.abort();
        assert!(matches!(task.await, Err(error) if error.is_cancelled()));
        assert_eq!(pending_extra_channel_micros(channel_id), 1_000_000);
        release_pair((Some((channel_id, other)), None));
        assert_eq!(pending_extra_channel_micros(channel_id), 0);
        drop(connection);
        crate::relay::router::invalidate_channel_configs_cache();
        AGGREGATOR.clear_all_for_test(target);
    }

    #[test]
    fn aggregator_drains_positive_and_zero_cost_touches() {
        let agg = ChannelQuotaAggregator::new();
        agg.record_channel(10, 0.0);
        agg.record_channel(20, 1.25);
        agg.record_config(30, 0.5);

        let mut deltas = agg.drain_deltas();
        deltas.sort_by_key(|(target, _)| match *target {
            QuotaTarget::Channel(id) => (0, id),
            QuotaTarget::Config(id) => (1, id),
        });
        assert_eq!(deltas.len(), 3);
        assert_eq!(deltas[0].0, QuotaTarget::Channel(10));
        assert!((deltas[0].1 - 0.0).abs() < 1e-9);
        assert_eq!(deltas[1].0, QuotaTarget::Channel(20));
        assert!((deltas[1].1 - 1.25).abs() < 1e-6);
        assert_eq!(deltas[2].0, QuotaTarget::Config(30));
        assert!((deltas[2].1 - 0.5).abs() < 1e-6);

        assert!(agg.drain_deltas().is_empty());
    }

    #[test]
    fn consume_sql_updates_last_used_at_without_touching_updated_at() {
        let sql = crate::models::channel_quota::consume_quota_sql("channels");
        assert!(sql.contains("last_used_at = CURRENT_TIMESTAMP"));
        assert!(!sql.contains("updated_at"));
    }

    #[test]
    fn plan_ha_sub_quota_override_disables_preserves_custom_and_restores_cleanly() {
        // 1. 保留自定义 priority/weight/rpm_limit，写入 quota_exhausted 禁用态
        let mut cfg = serde_json::json!({
            "sub_channels": [10, 20],
            "upstream_overrides": {
                "10": { "priority": 5, "weight": 3, "rpm_limit": 60 }
            }
        });
        assert!(plan_ha_sub_quota_override(
            &mut cfg,
            10,
            Some("quota_exhausted:daily")
        ));
        assert_eq!(cfg["upstream_overrides"]["10"]["status"], 0);
        assert_eq!(
            cfg["upstream_overrides"]["10"]["disable_reason"],
            "quota_exhausted:daily"
        );
        assert_eq!(cfg["upstream_overrides"]["10"]["priority"], 5);
        assert_eq!(cfg["upstream_overrides"]["10"]["weight"], 3);
        assert_eq!(cfg["upstream_overrides"]["10"]["rpm_limit"], 60);
        // 幂等：重复调用无变更
        assert!(!plan_ha_sub_quota_override(
            &mut cfg,
            10,
            Some("quota_exhausted:daily")
        ));
        // 维度升级（日 -> 总）更新原因
        assert!(plan_ha_sub_quota_override(
            &mut cfg,
            10,
            Some("quota_exhausted:total")
        ));
        assert_eq!(
            cfg["upstream_overrides"]["10"]["disable_reason"],
            "quota_exhausted:total"
        );

        // 2. 额度恢复：移除 status 与 disable_reason，完整保留自定义调度项
        assert!(plan_ha_sub_quota_override(&mut cfg, 10, None));
        assert!(cfg["upstream_overrides"]["10"].get("status").is_none());
        assert!(cfg["upstream_overrides"]["10"]
            .get("disable_reason")
            .is_none());
        assert_eq!(cfg["upstream_overrides"]["10"]["priority"], 5);

        // 3. 无自定义调度项的子渠：恢复后彻底清理空对象与空的 upstream_overrides
        let mut simple = serde_json::json!({ "sub_channels": [20] });
        assert!(plan_ha_sub_quota_override(
            &mut simple,
            20,
            Some("quota_exhausted:monthly")
        ));
        assert!(plan_ha_sub_quota_override(&mut simple, 20, None));
        assert!(simple.get("upstream_overrides").is_none());

        // 4. 绝不覆盖管理员手动关闭或产物域名白名单关闭，且额度恢复时绝不误开
        let mut protected = serde_json::json!({
            "sub_channels": [30, 31],
            "upstream_overrides": {
                "30": { "status": 0 },
                "31": { "status": 0, "disable_reason": "asset_domain:bad.cdn.com" }
            }
        });
        assert!(!plan_ha_sub_quota_override(
            &mut protected,
            30,
            Some("quota_exhausted:daily")
        ));
        assert!(!plan_ha_sub_quota_override(
            &mut protected,
            31,
            Some("quota_exhausted:daily")
        ));
        assert!(!plan_ha_sub_quota_override(&mut protected, 30, None));
        assert!(!plan_ha_sub_quota_override(&mut protected, 31, None));
        assert_eq!(protected["upstream_overrides"]["30"]["status"], 0);
        assert_eq!(
            protected["upstream_overrides"]["31"]["disable_reason"],
            "asset_domain:bad.cdn.com"
        );

        // 5. 未绑定的子渠 ID 无操作
        assert!(!plan_ha_sub_quota_override(
            &mut simple,
            999,
            Some("quota_exhausted:total")
        ));
    }

    #[test]
    fn plan_single_channel_quota_state_disables_protects_manual_and_restores() {
        // 1. 启用态耗尽 -> 暂时禁用并写入 disable_reason
        let mut cfg = serde_json::json!({ "tos_storage_enabled": true });
        assert_eq!(
            plan_single_channel_quota_state(
                1,
                &mut cfg,
                ConfigSyncState::Exhausted("quota_exhausted:daily")
            ),
            Some(0)
        );
        assert_eq!(cfg["disable_reason"], "quota_exhausted:daily");
        assert_eq!(cfg["tos_storage_enabled"], true);
        // 幂等
        assert_eq!(
            plan_single_channel_quota_state(
                0,
                &mut cfg,
                ConfigSyncState::Exhausted("quota_exhausted:daily")
            ),
            None
        );
        // 维度升级
        assert_eq!(
            plan_single_channel_quota_state(
                0,
                &mut cfg,
                ConfigSyncState::Exhausted("quota_exhausted:total")
            ),
            Some(0)
        );
        assert_eq!(cfg["disable_reason"], "quota_exhausted:total");
        // 预设被全局手动禁用期间不误恢复为启用
        assert_eq!(
            plan_single_channel_quota_state(0, &mut cfg, ConfigSyncState::GloballyDisabled),
            None
        );
        // 预设恢复启用且有余量 -> 重新启用并清理 disable_reason
        assert_eq!(
            plan_single_channel_quota_state(0, &mut cfg, ConfigSyncState::Recovered),
            Some(1)
        );
        assert!(cfg.get("disable_reason").is_none());

        // 2. 预设被外部删除（Missing）：仅清理残留 reason，绝不重新启用
        let mut missing = serde_json::json!({ "disable_reason": "quota_exhausted:daily" });
        assert_eq!(
            plan_single_channel_quota_state(0, &mut missing, ConfigSyncState::Missing),
            Some(0)
        );
        assert!(missing.get("disable_reason").is_none());

        // 3. 管理员手动禁用 (status=0, 无 disable_reason)：耗尽不覆盖，恢复不误启用
        let mut manual = serde_json::json!({});
        assert_eq!(
            plan_single_channel_quota_state(
                0,
                &mut manual,
                ConfigSyncState::Exhausted("quota_exhausted:daily")
            ),
            None
        );
        assert!(manual.get("disable_reason").is_none());
        assert_eq!(
            plan_single_channel_quota_state(0, &mut manual, ConfigSyncState::Recovered),
            None
        );
    }

    #[test]
    fn plan_ha_group_quota_state_pauses_when_all_exhausted_and_restores_on_any_usable() {
        // 1. 尚有可用子渠：整组保持启用
        let mut cfg = serde_json::json!({ "sub_channels": [10, 20] });
        assert_eq!(plan_ha_group_quota_state(1, &mut cfg, true, true), None);

        // 2. 所有可用子渠均已耗尽/关闭且含额度关闭子渠：整组自动暂停并打 quota_exhausted:ha_all
        assert_eq!(plan_ha_group_quota_state(1, &mut cfg, false, true), Some(0));
        assert_eq!(cfg["disable_reason"], QUOTA_EXHAUSTED_HA_ALL_REASON);
        // 幂等
        assert_eq!(plan_ha_group_quota_state(0, &mut cfg, false, true), None);

        // 3. 任一可用子渠恢复（即使另一子渠仍耗尽）：整组自动重新启用并清理 disable_reason
        assert_eq!(plan_ha_group_quota_state(0, &mut cfg, true, true), Some(1));
        assert!(cfg.get("disable_reason").is_none());

        // 4. 全部额度关闭子渠转为手动关闭（无可用子渠且无额度关闭子渠）：清掉自动恢复标记并维持禁用
        let mut converted = serde_json::json!({ "disable_reason": QUOTA_EXHAUSTED_HA_ALL_REASON });
        assert_eq!(
            plan_ha_group_quota_state(0, &mut converted, false, false),
            Some(0)
        );
        assert!(converted.get("disable_reason").is_none());

        // 5. 管理员手动禁用的 HA 组：全子渠耗尽不覆盖，恢复也不误启用
        let mut manual = serde_json::json!({});
        assert_eq!(
            plan_ha_group_quota_state(0, &mut manual, false, true),
            None
        );
        assert!(manual.get("disable_reason").is_none());
        assert_eq!(plan_ha_group_quota_state(0, &mut manual, true, false), None);
    }

    #[test]
    fn config_quota_snapshot_exhausted_respects_buffer_and_ignores_inflight() {
        let cfg_id = 995_101_i64;
        aggregator().clear_all_for_test(QuotaTarget::Config(cfg_id));
        let (now_day, now_week, now_month) = quota_period_keys("Asia/Shanghai");
        let mut snap = ConfigQuotaSnapshot {
            id: cfg_id,
            status: 1,
            quota_limit: 100.0,
            quota_used: 0.0,
            daily_quota_limit: 10.0,
            daily_quota_used: 9.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            last_reset_day: now_day.clone(),
            last_reset_week: now_week.clone(),
            last_reset_month: now_month.clone(),
            daily_reset_hour: 0,
            daily_reset_minute: 0,
            daily_reset_cooldown_minutes: 0,
        };
        assert_eq!(
            snap.quota_exhausted_reason("Asia/Shanghai", &now_week, &now_month),
            None
        );

        // 仅在途预占（未结算）填满 1.0：不得提前触发 DB 关渠
        let _ = aggregator()
            .try_reserve_target(
                QuotaTarget::Config(cfg_id),
                to_quota_micros(1.0),
                "今日额度已耗尽",
                to_quota_micros(1.0),
            )
            .unwrap();
        assert_eq!(
            snap.quota_exhausted_reason("Asia/Shanghai", &now_week, &now_month),
            None
        );

        // 已结算缓冲写入 1.0 -> DB 9.0 + buf 1.0 >= 10.0 -> 判定日额度耗尽
        aggregator().record_config(cfg_id, 1.0);
        assert_eq!(
            snap.quota_exhausted_reason("Asia/Shanghai", &now_week, &now_month),
            Some("quota_exhausted:daily")
        );

        // 跨日后缓冲清零且 last_reset_day 过期 -> 自动恢复
        aggregator().clear_all_for_test(QuotaTarget::Config(cfg_id));
        snap.daily_quota_used = 10.0;
        snap.last_reset_day = "2000-01-01".to_string();
        assert_eq!(
            snap.quota_exhausted_reason("Asia/Shanghai", &now_week, &now_month),
            None
        );

        // 总额度耗尽即使跨日仍保持耗尽（总优先于日）
        snap.quota_used = 100.0;
        assert_eq!(
            snap.quota_exhausted_reason("Asia/Shanghai", &now_week, &now_month),
            Some("quota_exhausted:total")
        );
    }
}
