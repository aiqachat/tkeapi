//! Durable channel/config reservations shared by direct and merchant traffic.
//!
//! Integration lock order: log -> user/token/wallet -> site settings (SHARE) ->
//! ALL old/new channels ascending -> ALL old/new configs ascending -> attempts.
//! Call before taking any target lock. READ COMMITTED is mandatory. Commit with
//! pending log/wallet; finish with final log/wallet. An error requires rollback.
//! Before enabling: drain every legacy instance and in-flight request, flush all
//! local quota buffers, and fence old writers. Mixed buffered/durable writers are
//! unsupported: row locks cannot account for another process's unflushed usage.
use sqlx::{Postgres, Transaction};


#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub log_id: i64,
    pub attempt_no: i64,
    pub user_id: &'a str,
    /// Zero is direct traffic, positive is merchant traffic.
    pub merchant_id: i64,
    pub channel_id: i64,
    /// Zero means no preset. Never omit a selected preset, even if unlimited.
    pub config_id: i64,
    pub amount_micros: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reserved { Created(i64), Existing(i64) }
// Existing is a transaction replay acknowledgement, NEVER permission to resend
// upstream. Dispatch exactly once only after the Created transaction commits.
#[derive(Clone, Copy, Debug)]
pub enum Finish {
    Convert { actual_micros: i64 },
    /// Only with positive evidence that upstream did not accept/incur cost.
    Release,
    /// Network ambiguity, expired lease, restart or missing terminal evidence.
    Unknown,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Finished { Converted, Released, Review }

fn invalid(message: &str) -> sqlx::Error { sqlx::Error::Protocol(format!("channel reservation: {message}")) }
fn amount(micros: i64) -> Result<String, sqlx::Error> {
    if micros < 0 { return Err(invalid("negative amount")); }
    Ok(format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000))
}

#[derive(sqlx::FromRow)]
struct Target {
    kind: i64, id: i64,
    total_epoch: i64, daily_epoch: i64, weekly_epoch: i64, monthly_epoch: i64,
    reset_hour: Option<i64>, reset_minute: Option<i64>, reset_cooldown: Option<i64>, reset_revision: Option<i64>,
}
impl Target {
    fn table(&self) -> &'static str { if self.kind == 1 { "channels" } else { "channel_configs" } }
    fn keys(&self, zone: &str) -> (String, String, String) {
        let (day, week, month) = crate::models::quota_period_keys(zone);
        (if self.kind == 2 { crate::time_system::quota_day_key_with_cutover(zone, self.reset_hour.unwrap_or(0), self.reset_minute.unwrap_or(0), self.reset_cooldown.unwrap_or(0)) } else { day }, week, month)
    }
}

/// This is the sole target lock entry point, including HA old/new union locks.
/// No attempt locks may precede it (target INSERT trigger locks its parent).
async fn lock_context(tx: &mut Transaction<'_, Postgres>, r: Request<'_>) -> Result<(String, i64, Vec<Target>), sqlx::Error> {
    if r.log_id <= 0 || r.attempt_no <= 0 || r.channel_id <= 0 || r.config_id < 0 || r.merchant_id < 0 || r.user_id.is_empty() || r.amount_micros < 0 { return Err(invalid("invalid identity or amount")); }
    let isolation: String = sqlx::query_scalar("SELECT current_setting('transaction_isolation')").fetch_one(&mut **tx).await?;
    if isolation != "read committed" { return Err(invalid("READ COMMITTED required")); }
    let owner: Option<(String, i64)> = sqlx::query_as("SELECT user_id, merchant_id FROM logs WHERE id = $1 FOR UPDATE")
        .bind(r.log_id).fetch_optional(&mut **tx).await?;
    if owner.as_ref().is_none_or(|(user, merchant)| user != r.user_id || *merchant != r.merchant_id) { return Err(invalid("log owner mismatch")); }
    let settings: Option<(String, i64)> = sqlx::query_as("SELECT value, mc_quota_site_revision FROM settings WHERE key = 'site_settings' FOR SHARE").fetch_optional(&mut **tx).await?;
    let Some((value, revision)) = settings else { return Err(invalid("site settings missing")); };
    let settings: crate::models::SiteSettings = serde_json::from_str(&value).map_err(|_| invalid("site settings invalid"))?;
    let zone = crate::time_system::try_iana_timezone_name(&settings.default_timezone).ok_or_else(|| invalid("site timezone invalid"))?;
    let mut ids: Vec<(i64, i64)> = sqlx::query_as("SELECT DISTINCT t.target_kind, t.target_id FROM channel_quota_reservation_targets t JOIN channel_quota_reservation_attempts a ON a.id = t.attempt_id WHERE a.log_id = $1")
        .bind(r.log_id).fetch_all(&mut **tx).await?;
    ids.push((1, r.channel_id));
    if r.config_id > 0 { ids.push((2, r.config_id)); }
    ids.sort_unstable(); ids.dedup();
    let mut targets = Vec::with_capacity(ids.len());
    for (kind, id) in ids {
        let (table, reset) = match kind {
            1 => ("channels", "NULL::bigint reset_hour, NULL::bigint reset_minute, NULL::bigint reset_cooldown, NULL::bigint reset_revision"),
            2 => ("channel_configs", "daily_reset_hour reset_hour, daily_reset_minute reset_minute, daily_reset_cooldown_minutes reset_cooldown, mc_quota_reset_revision reset_revision"),
            _ => return Err(invalid("invalid target kind")),
        };
        let sql = format!("SELECT $2::bigint kind, id, mc_total_epoch total_epoch, mc_daily_epoch daily_epoch, mc_weekly_epoch weekly_epoch, mc_monthly_epoch monthly_epoch, {reset} FROM {table} WHERE id = $1 FOR UPDATE");
        let target = sqlx::query_as::<_, Target>(&sql).bind(id).bind(kind).fetch_optional(&mut **tx).await?;
        let Some(target) = target else { return Err(invalid("quota target missing; preserve evidence for review")); };
        targets.push(target);
    }
    let legacy: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM channel_quota_reservation_attempts WHERE protocol_version = 0 AND state IN (0,1))").fetch_one(&mut **tx).await?;
    if legacy { return Err(invalid("legacy unresolved attempts require reconciliation")); }
    Ok((zone, revision, targets))
}

/// Settlement/refund uses the identical old/new target lock union as reserve.
/// The caller has already locked the log, wallet and token rows.
pub(crate) async fn lock_settlement_targets(tx: &mut Transaction<'_, Postgres>, r: Request<'_>) -> Result<(), sqlx::Error> {
    lock_context(tx, r).await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Attempt { id: i64, state: i64, same: bool, settled_same: bool }
async fn existing(tx: &mut Transaction<'_, Postgres>, r: Request<'_>, actual: Option<&str>, config_actual: Option<&str>) -> Result<Option<Attempt>, sqlx::Error> {
    sqlx::query_as("SELECT id, state, protocol_version = 1 AND user_id = $3 AND merchant_id = $4 AND expected_channel_id = $5 AND expected_config_id = $6 AND expected_amount = $7::numeric AS same, (settled_amount IS NOT DISTINCT FROM $8::numeric AND COALESCE(settled_config_amount, settled_amount) IS NOT DISTINCT FROM $9::numeric) AS settled_same FROM channel_quota_reservation_attempts WHERE log_id = $1 AND attempt_no = $2 FOR UPDATE")
        .bind(r.log_id).bind(r.attempt_no).bind(r.user_id).bind(r.merchant_id).bind(r.channel_id).bind(r.config_id).bind(amount(r.amount_micros)?).bind(actual).bind(config_actual).fetch_optional(&mut **tx).await
}

pub async fn reserve(tx: &mut Transaction<'_, Postgres>, r: Request<'_>) -> Result<Reserved, sqlx::Error> {
    let (zone, revision, targets) = lock_context(tx, r).await?;
    if let Some(a) = existing(tx, r, None, None).await? {
        return if a.same && a.state == 0 { Ok(Reserved::Existing(a.id)) } else { Err(invalid("retry differs or attempt is no longer held")) };
    }
    let pending: bool = sqlx::query_scalar("SELECT is_completed = 0 AND status_code = 0 FROM logs WHERE id = $1").bind(r.log_id).fetch_one(&mut **tx).await?;
    let previous: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(attempt_no),0) FROM channel_quota_reservation_attempts WHERE log_id = $1").bind(r.log_id).fetch_one(&mut **tx).await?;
    if !pending || previous.checked_add(1) != Some(r.attempt_no) { return Err(invalid("pending log and consecutive HA attempt required")); }
    let value = amount(r.amount_micros)?;
    for t in targets.iter().filter(|t| (t.kind == 1 && t.id == r.channel_id) || (t.kind == 2 && t.id == r.config_id)) {
        let (day, week, month) = t.keys(&zone);
        // All unresolved holds count in EVERY current dimension, regardless of
        // their snapshot period/epoch. Zero estimates serialize finite targets.
        // Review freezes finite targets: actual exposure may exceed the estimate.
        // Round each stored operand before subtraction, matching
        // to_quota_micros: 1.0000004 limit minus 1 used is exhausted.
        // Reject non-finite and out-of-i64-range values explicitly; do not
        // allow numeric arithmetic or a lossy float cast to saturate them.
        let sql = format!("WITH held AS (SELECT COALESCE(SUM(t.amount),0) used, COUNT(*) FILTER (WHERE t.amount = 0) zeros, COUNT(*) FILTER (WHERE a.state = 1) reviews FROM channel_quota_reservation_targets t JOIN channel_quota_reservation_attempts a ON a.id = t.attempt_id WHERE t.target_kind = $1 AND t.target_id = $2 AND a.state IN (0,1)) SELECT bool_and(CASE WHEN v.lim > '-Infinity'::float8 AND v.lim < 'Infinity'::float8 AND v.used >= 0 AND v.used < 'Infinity'::float8 THEN round(v.used::text::numeric,6) <= 9223372036854.775807::numeric AND h.used >= 0 AND h.used <= 9223372036854.775807::numeric AND (v.lim < 0 OR (round(v.lim::text::numeric,6) <= 9223372036854.775807::numeric AND h.zeros = 0 AND h.reviews = 0 AND round(v.used::text::numeric,6) + h.used < round(v.lim::text::numeric,6) AND round(v.used::text::numeric,6) + h.used + $3::numeric <= round(v.lim::text::numeric,6))) ELSE FALSE END) FROM {} q CROSS JOIN held h CROSS JOIN LATERAL (VALUES (q.quota_limit,q.quota_used), (q.daily_quota_limit,CASE WHEN q.last_reset_day = $4 THEN q.daily_quota_used ELSE 0 END), (q.weekly_quota_limit,CASE WHEN q.last_reset_week = $5 THEN q.weekly_quota_used ELSE 0 END), (q.monthly_quota_limit,CASE WHEN q.last_reset_month = $6 THEN q.monthly_quota_used ELSE 0 END)) v(lim,used) WHERE q.id = $2", t.table());
        let allowed: bool = sqlx::query_scalar(&sql).bind(t.kind).bind(t.id).bind(&value).bind(&day).bind(&week).bind(&month).fetch_one(&mut **tx).await?;
        if !allowed {
            return Err(invalid(if t.kind == 2 {
                "config quota exhausted or unresolved zero estimate"
            } else {
                "quota exhausted or unresolved zero estimate"
            }));
        }
    }
    let id: i64 = sqlx::query_scalar("INSERT INTO channel_quota_reservation_attempts (log_id,attempt_no,user_id,merchant_id,state,protocol_version,expected_channel_id,expected_config_id,expected_amount) VALUES ($1,$2,$3,$4,0,1,$5,$6,$7::numeric) RETURNING id")
        .bind(r.log_id).bind(r.attempt_no).bind(r.user_id).bind(r.merchant_id).bind(r.channel_id).bind(r.config_id).bind(&value).fetch_one(&mut **tx).await?;
    for t in targets.iter().filter(|t| (t.kind == 1 && t.id == r.channel_id) || (t.kind == 2 && t.id == r.config_id)) {
        let (day, week, month) = t.keys(&zone);
        sqlx::query("INSERT INTO channel_quota_reservation_targets (attempt_id,target_kind,target_id,amount,total_epoch,daily_epoch,weekly_epoch,monthly_epoch,day,week,month,site_timezone,site_timezone_revision,config_reset_hour,config_reset_minute,config_reset_cooldown,config_reset_revision) VALUES ($1,$2,$3,$4::numeric,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)")
            .bind(id).bind(t.kind).bind(t.id).bind(&value).bind(t.total_epoch).bind(t.daily_epoch).bind(t.weekly_epoch).bind(t.monthly_epoch).bind(day).bind(week).bind(month).bind(&zone).bind(revision).bind(t.reset_hour).bind(t.reset_minute).bind(t.reset_cooldown).bind(t.reset_revision).execute(&mut **tx).await?;
    }
    Ok(Reserved::Created(id))
}

/// Review must commit only the review marker, without finalizing/refunding the
/// wallet/log. Reconcile it with authoritative upstream evidence; no TTL release.
/// Successful conversion writes usage immediately: NEVER enqueue legacy buffers.
pub async fn finish(tx: &mut Transaction<'_, Postgres>, r: Request<'_>, outcome: Finish) -> Result<Finished, sqlx::Error> {
    finish_with_config(tx, r, outcome, None).await
}

pub(crate) async fn finish_with_config(
    tx: &mut Transaction<'_, Postgres>, r: Request<'_>, outcome: Finish, config_micros: Option<i64>,
) -> Result<Finished, sqlx::Error> {
    let (zone, revision, targets) = lock_context(tx, r).await?;
    let actual = match outcome { Finish::Convert { actual_micros } => Some(amount(actual_micros)?), Finish::Release => Some(amount(0)?), Finish::Unknown => None };
    let config_actual = config_micros.map(amount).transpose()?;
    let config_value = config_actual.as_deref().or(actual.as_deref());
    let Some(a) = existing(tx, r, actual.as_deref(), config_value).await? else { return Err(invalid("attempt missing")); };
    if !a.same { return Err(invalid("attempt identity or amount mismatch")); }
    if a.state >= 2 {
        return match (a.state, outcome, a.settled_same) {
            (2, Finish::Convert { .. }, true) => Ok(Finished::Converted),
            (3, Finish::Release, true) => Ok(Finished::Released),
            _ => Err(invalid("terminal outcome mismatch")),
        };
    }
    let mut review = matches!(outcome, Finish::Unknown);
    if matches!(outcome, Finish::Convert { .. }) {
        for t in targets.iter().filter(|t| (t.kind == 1 && t.id == r.channel_id) || (t.kind == 2 && t.id == r.config_id)) {
            // Calendar rollover is normal: consume into current keys below.
            // Manual epochs/timezone/reset revisions must still match exactly.
            let same: bool = sqlx::query_scalar("SELECT total_epoch = $4 AND daily_epoch = $5 AND weekly_epoch = $6 AND monthly_epoch = $7 AND site_timezone = $8 AND site_timezone_revision = $9 AND config_reset_revision IS NOT DISTINCT FROM $10 FROM channel_quota_reservation_targets WHERE attempt_id = $1 AND target_kind = $2 AND target_id = $3")
                .bind(a.id).bind(t.kind).bind(t.id).bind(t.total_epoch).bind(t.daily_epoch).bind(t.weekly_epoch).bind(t.monthly_epoch).bind(&zone).bind(revision).bind(t.reset_revision).fetch_one(&mut **tx).await?;
            review |= !same;
        }
    }
    if review {
        sqlx::query("UPDATE channel_quota_reservation_attempts SET state = 1, updated_at = CURRENT_TIMESTAMP WHERE id = $1").bind(a.id).execute(&mut **tx).await?;
        return Ok(Finished::Review);
    }
    if matches!(outcome, Finish::Convert { .. }) {
        for t in targets.iter().filter(|t| (t.kind == 1 && t.id == r.channel_id) || (t.kind == 2 && t.id == r.config_id)) {
            let (day, week, month) = t.keys(&zone);
            // Normalize legacy FLOAT8 tails to the six-decimal money scale before
            // adding exact micros. Keep raw-negative, i64-range and strict float
            // round-trip guards: an unrepresentable micro must roll back, not vanish.
            let sql = format!("WITH q AS (SELECT id, round(quota_used::text::numeric,6) + $2::numeric total, (CASE WHEN last_reset_day = $3 THEN round(daily_quota_used::text::numeric,6) ELSE 0 END) + $2::numeric daily, (CASE WHEN last_reset_week = $4 THEN round(weekly_quota_used::text::numeric,6) ELSE 0 END) + $2::numeric weekly, (CASE WHEN last_reset_month = $5 THEN round(monthly_quota_used::text::numeric,6) ELSE 0 END) + $2::numeric monthly FROM {} WHERE id = $1 AND quota_used >= 0 AND (last_reset_day IS DISTINCT FROM $3 OR daily_quota_used >= 0) AND (last_reset_week IS DISTINCT FROM $4 OR weekly_quota_used >= 0) AND (last_reset_month IS DISTINCT FROM $5 OR monthly_quota_used >= 0)) UPDATE {} t SET quota_used = q.total::float8, daily_quota_used = q.daily::float8, weekly_quota_used = q.weekly::float8, monthly_quota_used = q.monthly::float8, last_reset_day = $3, last_reset_week = $4, last_reset_month = $5, last_used_at = CURRENT_TIMESTAMP FROM q WHERE t.id = q.id AND q.total >= 0 AND q.total <= 9223372036854.775807::numeric AND q.daily >= 0 AND q.daily <= 9223372036854.775807::numeric AND q.weekly >= 0 AND q.weekly <= 9223372036854.775807::numeric AND q.monthly >= 0 AND q.monthly <= 9223372036854.775807::numeric AND q.total::float8::text::numeric = q.total AND q.daily::float8::text::numeric = q.daily AND q.weekly::float8::text::numeric = q.weekly AND q.monthly::float8::text::numeric = q.monthly", t.table(), t.table());
            let result = sqlx::query(&sql).bind(t.id).bind(if t.kind == 2 { config_value } else { actual.as_deref() }).bind(day).bind(week).bind(month).execute(&mut **tx).await?;
            if result.rows_affected() != 1 { return Err(invalid("quota usage precision mismatch")); }
        }
    }
    let state = if matches!(outcome, Finish::Release) { 3_i64 } else { 2_i64 };
    sqlx::query("UPDATE channel_quota_reservation_attempts SET state = $2, settled_amount = $3::numeric, settled_config_amount = NULLIF($4::numeric, $3::numeric), updated_at = CURRENT_TIMESTAMP WHERE id = $1")
        .bind(a.id).bind(state).bind(actual.as_deref()).bind(config_value).execute(&mut **tx).await?;
    Ok(if state == 3 { Finished::Released } else { Finished::Converted })
}

#[cfg(test)]
#[path = "channel_reservation_tests.rs"]
mod tests;
