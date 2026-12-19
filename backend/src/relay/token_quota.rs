/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 令牌额度累加 / 退款（事务内调用）
//! 热路径优先走内存拦截 + BillingPipeline 异步刷库；管道满或结算差额时同步写库。

use crate::db::Database;
use crate::models::ApiToken;
use crate::AppState;
use sqlx::{Postgres, Transaction};

pub(super) fn consume_sql() -> &'static str {
    "UPDATE api_tokens SET \
     quota_used = quota_used + ?, \
     usage_used = usage_used + ?, \
     daily_quota_used = CASE WHEN COALESCE(last_reset_day, '') <> ? THEN ? ELSE daily_quota_used + ? END, \
     weekly_quota_used = CASE WHEN COALESCE(last_reset_week, '') <> ? THEN ? ELSE weekly_quota_used + ? END, \
     monthly_quota_used = CASE WHEN COALESCE(last_reset_month, '') <> ? THEN ? ELSE monthly_quota_used + ? END, \
     last_reset_day = ?, \
     last_reset_week = ?, \
     last_reset_month = ?, \
     last_used_at = CURRENT_TIMESTAMP, \
     updated_at = CURRENT_TIMESTAMP \
     WHERE id = ?"
}

fn refund_sql() -> &'static str {
    "UPDATE api_tokens SET \
     quota_used = GREATEST(0, quota_used - ?), \
     usage_used = GREATEST(0, usage_used - ?), \
     daily_quota_used = CASE WHEN COALESCE(last_reset_day, '') = ? THEN GREATEST(0, daily_quota_used - ?) ELSE daily_quota_used END, \
     weekly_quota_used = CASE WHEN COALESCE(last_reset_week, '') = ? THEN GREATEST(0, weekly_quota_used - ?) ELSE weekly_quota_used END, \
     monthly_quota_used = CASE WHEN COALESCE(last_reset_month, '') = ? THEN GREATEST(0, monthly_quota_used - ?) ELSE monthly_quota_used END, \
     last_used_at = CURRENT_TIMESTAMP, \
     updated_at = CURRENT_TIMESTAMP \
     WHERE id = ?"
}

/// 结算第一步（只改内存）：释放该日志在途预占并累加已用，返回待落库事件（先释放后累加的原因见 `settle_for_log`）。
/// 事件必须在 `tx.commit()` 成功后交给 [`consume_flush`]；提交失败则 `apply_refund_with_count` 回退内存，DB 从未收到事件。
pub fn consume_mem(
    state: &AppState,
    token: &ApiToken,
    amount: f64,
    usage_count: i64,
    timedisplay: &str,
    pending_log_id: Option<i64>,
) -> super::billing_pipeline::ConsumeEvent {
    let incr = state
        .quota_memory
        .settle_for_log(token, amount, usage_count, timedisplay, pending_log_id);
    // 0 额度 0 次数时 incr 不带周期键，补当前周期键仅用于合并刷新 last_used_at
    let (day, week, month) = if incr.day.is_empty() {
        crate::models::quota_period_keys(timedisplay)
    } else {
        (incr.day, incr.week, incr.month)
    };
    super::billing_pipeline::ConsumeEvent {
        token_id: token.id,
        amount: incr.amount,
        usage_count: incr.usage_count,
        day,
        week,
        month,
    }
}

/// 结算第二步（提交成功后）：投递 MPSC 异步刷库；管道满则直接单语句同步落库，不占用 users 行锁事务。零事件只为刷新 `last_used_at`，满则丢弃。
pub async fn consume_flush(state: &AppState, ev: super::billing_pipeline::ConsumeEvent) {
    if state.billing_ingress.try_enqueue(ev.clone()) || (ev.amount <= 0.0 && ev.usage_count <= 0) {
        return;
    }
    tracing::warn!(
        "[TokenQuota] BillingPipeline 已满，回退同步落库 令牌ID={} 金额={:.6} 次数={}",
        ev.token_id,
        ev.amount,
        ev.usage_count
    );
    if let Err(e) = consume_db_with_keys(
        &state.db,
        &state.db.pool,
        ev.token_id,
        ev.amount,
        ev.usage_count,
        &ev.day,
        &ev.week,
        &ev.month,
    )
    .await
    {
        tracing::warn!("[TokenQuota] 同步落库失败 令牌ID={}: {:?}", ev.token_id, e);
    }
}

/// 仅写 DB（不改内存）；使用调用方锁定的 period keys。
async fn consume_db_with_keys<'e, E>(
    db: &Database,
    executor: E,
    token_id: i64,
    amount: f64,
    usage_count: i64,
    day: &str,
    week: &str,
    month: &str,
) -> Result<(), sqlx::Error>
where
    E: sqlx::Executor<'e, Database = Postgres>,
{
    sqlx::query(&db.format_query(consume_sql()))
        .bind(amount)
        .bind(usage_count)
        .bind(day)
        .bind(amount)
        .bind(amount)
        .bind(week)
        .bind(amount)
        .bind(amount)
        .bind(month)
        .bind(amount)
        .bind(amount)
        .bind(day)
        .bind(week)
        .bind(month)
        .bind(token_id)
        .execute(executor)
        .await?;
    Ok(())
}

/// 仅写 DB（不改内存）；按当前时刻 tz 算 keys（同步路径兼容）。
pub(crate) async fn consume_db_only(
    db: &Database,
    tx: &mut Transaction<'_, Postgres>,
    token_id: i64,
    amount: f64,
    usage_count: i64,
    tz_name: &str,
) -> Result<(), sqlx::Error> {
    if token_id <= 0 || !amount.is_finite() || amount <= 0.0 { return Ok(()); }
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(tz_name);
    consume_db_with_keys(
        db,
        &mut **tx,
        token_id,
        amount,
        usage_count,
        &now_day,
        &now_week,
        &now_month,
    )
    .await
}

/// Merchant billing must not commit if a token's exact quota increment cannot be stored.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn consume_merchant_db_only(
    tx: &mut Transaction<'_, Postgres>, token_id: i64, amount: f64, tz_name: &str,
) -> Result<(), sqlx::Error> {
    if !amount.is_finite() || amount == 0.0 { return Ok(()); }
    consume_merchant_with_count_db_only(tx, token_id, amount, 0, tz_name).await
}

/// Exact amount and call count update in the existing billing transaction, including async acceptance.
/// Acceptance/synchronous success uses count 1, async terminal amount adjustments use count 0.
/// Caller log CAS/reservation conversion owns idempotency; this primitive must not be called twice.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn consume_merchant_with_count_db_only(
    tx: &mut Transaction<'_, Postgres>, token_id: i64, amount: f64, usage_count: i64, tz_name: &str,
) -> Result<(), sqlx::Error> {
    if token_id <= 0 { return Ok(()); }
    if usage_count < 0 { return Err(sqlx::Error::Protocol("merchant token quota: invalid call count".into())); }
    if !amount.is_finite() || amount < 0.0 { return Err(sqlx::Error::Protocol("merchant token quota: invalid amount".into())); }
    let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM api_tokens WHERE id = $1 FOR UPDATE")
        .bind(token_id).fetch_optional(&mut **tx).await?;
    if locked.is_none() { return Err(sqlx::Error::Protocol("merchant token quota: precision mismatch or token missing".into())); }
    let (day, week, month) = crate::models::quota_period_keys(tz_name);
    let result = sqlx::query(
        "WITH amounts AS (SELECT $2::float8::text::numeric AS amount), \
         quota_values AS (SELECT t.id, t.quota_used::text::numeric + a.amount AS total, \
             CASE WHEN COALESCE(t.last_reset_day, '') <> $3 THEN a.amount ELSE t.daily_quota_used::text::numeric + a.amount END AS daily, \
             CASE WHEN COALESCE(t.last_reset_week, '') <> $4 THEN a.amount ELSE t.weekly_quota_used::text::numeric + a.amount END AS weekly, \
             CASE WHEN COALESCE(t.last_reset_month, '') <> $5 THEN a.amount ELSE t.monthly_quota_used::text::numeric + a.amount END AS monthly \
             FROM api_tokens t CROSS JOIN amounts a WHERE t.id = $1 \
             AND t.quota_used > '-Infinity'::float8 AND t.quota_used < 'Infinity'::float8 \
             AND t.daily_quota_used > '-Infinity'::float8 AND t.daily_quota_used < 'Infinity'::float8 \
             AND t.weekly_quota_used > '-Infinity'::float8 AND t.weekly_quota_used < 'Infinity'::float8 \
             AND t.monthly_quota_used > '-Infinity'::float8 AND t.monthly_quota_used < 'Infinity'::float8 \
             AND t.quota_used >= 0 \
             AND (COALESCE(t.last_reset_day, '') <> $3 OR t.daily_quota_used >= 0) \
             AND (COALESCE(t.last_reset_week, '') <> $4 OR t.weekly_quota_used >= 0) \
             AND (COALESCE(t.last_reset_month, '') <> $5 OR t.monthly_quota_used >= 0) FOR UPDATE OF t) \
         UPDATE api_tokens t SET usage_used = t.usage_used + $6::bigint, quota_used = q.total::float8, daily_quota_used = q.daily::float8, \
             weekly_quota_used = q.weekly::float8, monthly_quota_used = q.monthly::float8, \
             last_reset_day = $3, last_reset_week = $4, last_reset_month = $5, \
             last_used_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP FROM quota_values q \
         WHERE t.id = q.id AND t.usage_used >= 0 AND t.usage_used::numeric + $6::bigint::numeric <= 9223372036854775807 AND q.total::float8::text::numeric = q.total AND q.daily::float8::text::numeric = q.daily \
             AND q.weekly::float8::text::numeric = q.weekly AND q.monthly::float8::text::numeric = q.monthly",
    ).bind(token_id).bind(amount).bind(day).bind(week).bind(month).bind(usage_count).execute(&mut **tx).await?;
    if result.rows_affected() != 1 { return Err(sqlx::Error::Protocol("merchant token quota: precision mismatch or token missing".into())); }
    Ok(())
}

/// Refund accepted-call usage in the existing failure/refund transaction, including zero-money failures.
/// Requires the acceptance snapshot's usage epoch and a persisted `mc_usage_epoch` on api_tokens.
/// Missing legacy evidence fails closed; an epoch mismatch is an intentional no-op after count reset.
/// The caller owns the terminal log CAS. Do not derive the original epoch from the current token.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn refund_merchant_count_db_only(
    tx: &mut Transaction<'_, Postgres>, token_id: i64, refund_count: i64, original_epoch: Option<i64>,
) -> Result<(), sqlx::Error> {
    if token_id <= 0 || refund_count == 0 { return Ok(()); }
    if refund_count < 0 || original_epoch.is_none_or(|epoch| epoch < 0) {
        return Err(sqlx::Error::Protocol("merchant call refund: missing usage epoch or invalid count".into()));
    }
    let current: Option<(i64, i64)> = sqlx::query_as(
        "SELECT usage_used, mc_usage_epoch FROM api_tokens WHERE id = $1 FOR UPDATE",
    ).bind(token_id).fetch_optional(&mut **tx).await?;
    let Some((used, epoch)) = current else { return Ok(()); };
    if Some(epoch) != original_epoch { return Ok(()); }
    if used < refund_count { return Err(sqlx::Error::Protocol("merchant call refund: usage underflow".into())); }
    sqlx::query("UPDATE api_tokens SET usage_used = usage_used - $2::bigint, updated_at = CURRENT_TIMESTAMP WHERE id = $1")
        .bind(token_id).bind(refund_count).execute(&mut **tx).await?;
    Ok(())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn refund_merchant_db_only(tx: &mut Transaction<'_, Postgres>, token_id: i64, amount: f64, tz_name: &str, original: (&str, &str, &str), epochs: (i64, i64, i64, i64)) -> Result<(), sqlx::Error> {
    if token_id <= 0 || amount == 0.0 { return Ok(()); }
    if !amount.is_finite() || amount < 0.0 { return Err(sqlx::Error::Protocol("merchant quota refund: invalid amount".into())); }
    let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM api_tokens WHERE id = $1 FOR UPDATE")
        .bind(token_id).fetch_optional(&mut **tx).await?;
    if locked.is_none() { return Ok(()); }
    let (day, week, month) = crate::models::quota_period_keys(tz_name);
    crate::relay::channel_quota::refund_merchant_quota(tx, "api_tokens", token_id, amount, (day == original.0).then_some(original.0), (week == original.1).then_some(original.1), (month == original.2).then_some(original.2), epochs).await
}

/// 退款：扣减总额与当前周期已用量（不低于 0）；调用方应同步 `quota_memory.apply_refund`。
pub async fn refund(
    db: &Database,
    tx: &mut Transaction<'_, Postgres>,
    token_id: i64,
    amount: f64,
    tz_name: &str,
) -> Result<(), sqlx::Error> {
    refund_with_count(db, tx, token_id, amount, 0, tz_name).await
}

/// 退款（含调用次数退回）：用于异步任务失败/取消时同时扣减冻结金额与 1 次调用次数
pub async fn refund_with_count(
    db: &Database,
    tx: &mut Transaction<'_, Postgres>,
    token_id: i64,
    amount: f64,
    refund_count: i64,
    tz_name: &str,
) -> Result<(), sqlx::Error> {
    let amt = amount.max(0.0);
    let cnt = refund_count.max(0);
    if (amt <= 0.0 && cnt <= 0) || token_id <= 0 {
        return Ok(());
    }
    let (now_day, now_week, now_month) = crate::models::quota_period_keys(tz_name);
    sqlx::query(&db.format_query(refund_sql()))
        .bind(amt)
        .bind(cnt)
        .bind(&now_day)
        .bind(amt)
        .bind(&now_week)
        .bind(amt)
        .bind(&now_month)
        .bind(amt)
        .bind(token_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// 异步终态按事务调整额度，调用方仅在提交成功后使内存镜像失效。
pub async fn apply_delta_db_only(
    db: &Database, tx: &mut Transaction<'_, Postgres>, token_id: i64, delta: f64, timezone: &str,
) -> Result<(), sqlx::Error> {
    if delta > 0.0 {
        consume_db_only(db, tx, token_id, delta, 0, timezone).await
    } else {
        refund(db, tx, token_id, -delta, timezone).await
    }
}
