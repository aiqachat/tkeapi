//! Merchant token reservations are committed with wallet prepayment.
//! Each pending reservation holds one call; conversion consumes it at synchronous billing or async acceptance.
use crate::error::{AppError, AppResult};
use sqlx::{Postgres, Transaction};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Reserve { Created, Existing }

/// Recheck a rejected cache entry using a consistent database snapshot. This does not reserve quota.
pub(crate) async fn recheck_exhausted(db: &crate::db::Database, cached: &crate::models::ApiToken) -> Result<Option<crate::models::ApiToken>, sqlx::Error> {
    let mut tx = db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let current: Option<crate::models::ApiToken> = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1 AND user_id = $2 AND token_key = $3")
        .bind(cached.id).bind(&cached.user_id).bind(&cached.token_key).fetch_optional(&mut *tx).await?;
    let Some(current) = current else { return Ok(None); };
    if current.is_active != crate::models::TOKEN_ACTIVE || current.is_expired() || current.is_idle_expired() { return Ok(None); }
    let user: Option<(i64, i64, Option<String>, i64)> = sqlx::query_as("SELECT is_active, merchant_id, timezone, mc_quota_timezone_revision FROM users WHERE id = $1")
        .bind(&current.user_id).fetch_optional(&mut *tx).await?;
    let Some((active, merchant, zone, revision)) = user else { return Ok(None); };
    if active == 0 || merchant <= 0 { return Ok(None); }
    let tz = crate::time_system::resolve_user_end_timedisplay(None, zone.as_deref());
    let (day, week, month) = crate::models::quota_period_keys(tz.name());
    let available: bool = sqlx::query_scalar("WITH pending AS (SELECT COALESCE(SUM(amount), 0) total, COUNT(*) amount_count, COUNT(*) FILTER (WHERE amount = 0) zero_count, \
        COUNT(*) FILTER (WHERE user_id <> $2 OR merchant_id <> $6 OR timezone_revision <> $7 OR token_timezone <> $8) conflicts \
        FROM mc_token_quota_reservations WHERE token_id = $1) \
        SELECT t.usage_used >= 0 AND (t.usage_limit < 0 OR t.usage_used::numeric + p.amount_count < t.usage_limit::numeric) AND p.conflicts = 0 AND ((t.quota_limit < 0 AND t.daily_quota_limit < 0 AND t.weekly_quota_limit < 0 AND t.monthly_quota_limit < 0) OR p.zero_count = 0) AND \
        t.quota_limit > '-Infinity'::float8 AND t.quota_limit < 'Infinity'::float8 AND t.quota_used >= 0 AND t.quota_used < 'Infinity'::float8 AND \
        t.daily_quota_limit > '-Infinity'::float8 AND t.daily_quota_limit < 'Infinity'::float8 AND t.daily_quota_used >= 0 AND t.daily_quota_used < 'Infinity'::float8 AND \
        t.weekly_quota_limit > '-Infinity'::float8 AND t.weekly_quota_limit < 'Infinity'::float8 AND t.weekly_quota_used >= 0 AND t.weekly_quota_used < 'Infinity'::float8 AND \
        t.monthly_quota_limit > '-Infinity'::float8 AND t.monthly_quota_limit < 'Infinity'::float8 AND t.monthly_quota_used >= 0 AND t.monthly_quota_used < 'Infinity'::float8 AND \
        (t.quota_limit < 0 OR t.quota_used::text::numeric + p.total < t.quota_limit::text::numeric) AND \
        (t.daily_quota_limit < 0 OR (CASE WHEN t.last_reset_day = $3 THEN t.daily_quota_used::text::numeric ELSE 0 END) + p.total < t.daily_quota_limit::text::numeric) AND \
        (t.weekly_quota_limit < 0 OR (CASE WHEN t.last_reset_week = $4 THEN t.weekly_quota_used::text::numeric ELSE 0 END) + p.total < t.weekly_quota_limit::text::numeric) AND \
        (t.monthly_quota_limit < 0 OR (CASE WHEN t.last_reset_month = $5 THEN t.monthly_quota_used::text::numeric ELSE 0 END) + p.total < t.monthly_quota_limit::text::numeric) \
        FROM api_tokens t CROSS JOIN pending p WHERE t.id = $1 AND t.user_id = $2")
        .bind(current.id).bind(&current.user_id).bind(day).bind(week).bind(month).bind(merchant).bind(revision).bind(tz.name()).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(available.then_some(current))
}

pub(crate) async fn reserve(tx: &mut Transaction<'_, Postgres>, log_id: i64, owner: &str, merchant: i64, amount: f64, model: &str, authorized_scope: crate::relay::proxy::AuthorizedTokenScope<'_>) -> AppResult<Reserve> {
    if log_id <= 0 || merchant <= 0 || !amount.is_finite() || amount < 0.0 || crate::money::round_money(amount) != amount {
        return Err(AppError::BadRequest("invalid merchant reservation".into()));
    }
    let log: Option<(String, i64, Option<i64>, i64)> = sqlx::query_as("SELECT user_id, merchant_id, token_id, mc_quota_reservation_version FROM logs WHERE id = $1 AND is_completed = 0 AND status_code = 0 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut **tx).await?;
    let Some((logged_owner, logged_merchant, Some(token), version)) = log else { return Err(AppError::Conflict("reservation log missing".into())); };
    if token <= 0 || logged_owner != owner || logged_merchant != merchant { return Err(AppError::Conflict("reservation log mismatch".into())); }
    let user: Option<(i64, Option<String>, i64, i64)> = sqlx::query_as("SELECT merchant_id, timezone, mc_quota_timezone_revision, is_active FROM users WHERE id = $1 FOR UPDATE")
        .bind(owner).fetch_optional(&mut **tx).await?;
    let Some((current_merchant, zone, revision, active)) = user else { return Err(AppError::Conflict("reservation user missing".into())); };
    if current_merchant != merchant { return Err(AppError::Conflict("reservation owner changed".into())); }
    let tz = crate::time_system::resolve_user_end_timedisplay(None, zone.as_deref());
    let token_record: Option<crate::models::ApiToken> = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1 AND user_id = $2 FOR UPDATE")
        .bind(token).bind(owner).fetch_optional(&mut **tx).await?;
    let Some(token_record) = token_record else { return Err(AppError::Conflict("reservation token missing".into())); };
    let existing: Option<bool> = sqlx::query_scalar("SELECT token_id = $2 AND user_id = $3 AND merchant_id = $4 AND amount = $5::float8::text::numeric AND token_timezone = $6 AND timezone_revision = $7 FROM mc_token_quota_reservations WHERE log_id = $1")
        .bind(log_id).bind(token).bind(owner).bind(merchant).bind(amount).bind(tz.name()).bind(revision).fetch_optional(&mut **tx).await?;
    if let Some(same) = existing { return if same && version == 1 { Ok(Reserve::Existing) } else { Err(AppError::Conflict("reservation retry mismatch".into())) }; }
    if version != 0 { return Err(AppError::Conflict("reservation missing or unsupported version".into())); }
    if active != 1 { return Err(AppError::Forbidden("merchant user unavailable".into())); }
    if token_record.is_active != crate::models::TOKEN_ACTIVE || token_record.is_expired() || token_record.is_idle_expired() {
        return Err(AppError::Forbidden("merchant token unavailable".into()));
    }
    let models: Vec<String> = serde_json::from_str(&token_record.allowed_models)
        .map_err(|_| AppError::Conflict("merchant token model policy invalid".into()))?;
    if !models.is_empty() && !models.iter().any(|allowed| allowed == model) {
        return Err(AppError::NotFound("merchant token model forbidden".into()));
    }
    if token_record.allowed_ips != authorized_scope.ips {
        return Err(AppError::Forbidden("merchant token IP policy changed".into()));
    }
    if token_record.only_playground != authorized_scope.only_playground || token_record.only_playground_2026 != authorized_scope.only_playground_2026
        || crate::api::tokens::is_mcp_token(&token_record.name) != authorized_scope.mcp
        || crate::api::tokens::is_mobile_app_token(&token_record.name, token_record.only_playground_2026) != authorized_scope.mobile {
        return Err(AppError::Forbidden("merchant token access scope changed".into()));
    }
    let valid: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM api_tokens t WHERE t.id = $1 AND t.user_id = $2 AND \
        t.usage_used >= 0 AND t.quota_limit > '-Infinity'::float8 AND t.quota_limit < 'Infinity'::float8 AND t.quota_used >= 0 AND t.quota_used < 'Infinity'::float8 AND \
        t.daily_quota_limit > '-Infinity'::float8 AND t.daily_quota_limit < 'Infinity'::float8 AND t.daily_quota_used >= 0 AND t.daily_quota_used < 'Infinity'::float8 AND \
        t.weekly_quota_limit > '-Infinity'::float8 AND t.weekly_quota_limit < 'Infinity'::float8 AND t.weekly_quota_used >= 0 AND t.weekly_quota_used < 'Infinity'::float8 AND \
        t.monthly_quota_limit > '-Infinity'::float8 AND t.monthly_quota_limit < 'Infinity'::float8 AND t.monthly_quota_used >= 0 AND t.monthly_quota_used < 'Infinity'::float8)")
        .bind(token).bind(owner).fetch_one(&mut **tx).await?;
    if !valid { return Err(AppError::Conflict("invalid token quota".into())); }
    let conflict: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE token_id = $1 AND (user_id <> $2 OR merchant_id <> $3 OR timezone_revision <> $4 OR token_timezone <> $5))")
        .bind(token).bind(owner).bind(merchant).bind(revision).bind(tz.name()).fetch_one(&mut **tx).await?;
    if conflict { return Err(AppError::Conflict("reservation context changed".into())); }
    let (day, week, month) = crate::models::quota_period_keys(tz.name());
    // 各周期都计入全部未决预占；过期任务仍可能产生费用。本次金额必须纳入持锁准入，恰好覆盖允许、已耗尽拒绝零额。
    let allowed: bool = sqlx::query_scalar("WITH pending AS (SELECT COALESCE(SUM(amount), 0) total, \
        COUNT(*) amount_count, COUNT(*) FILTER (WHERE amount = 0) zero_count FROM mc_token_quota_reservations WHERE token_id = $1) \
        SELECT (t.usage_limit < 0 OR t.usage_used::numeric + p.amount_count < t.usage_limit::numeric) AND NOT EXISTS (SELECT 1 FROM (VALUES \
            (t.quota_limit, t.quota_used), \
            (t.daily_quota_limit, CASE WHEN t.last_reset_day = $3 THEN t.daily_quota_used ELSE 0 END), \
            (t.weekly_quota_limit, CASE WHEN t.last_reset_week = $4 THEN t.weekly_quota_used ELSE 0 END), \
            (t.monthly_quota_limit, CASE WHEN t.last_reset_month = $5 THEN t.monthly_quota_used ELSE 0 END) \
        ) AS period(quota_limit, quota_used) WHERE period.quota_limit >= 0 AND \
            (round(period.quota_used::text::numeric, 6) + p.total >= round(period.quota_limit::text::numeric, 6) OR \
             round(period.quota_used::text::numeric, 6) + p.total + $6::float8::text::numeric > round(period.quota_limit::text::numeric, 6))) AND \
        ((t.quota_limit < 0 AND t.daily_quota_limit < 0 AND t.weekly_quota_limit < 0 AND t.monthly_quota_limit < 0) OR (p.zero_count = 0 AND ($6::float8 <> 0 OR p.amount_count = 0))) \
        FROM api_tokens t CROSS JOIN pending p WHERE t.id = $1 AND t.user_id = $2")
        .bind(token).bind(owner).bind(&day).bind(&week).bind(&month).bind(amount).fetch_one(&mut **tx).await?;
    if !allowed { return Err(AppError::Forbidden("merchant token quota exhausted or reserved".into())); }
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1,$2,$3,$4,$5::float8::text::numeric,$6,$7,$8,$9,$10)")
        .bind(log_id).bind(token).bind(owner).bind(merchant).bind(amount).bind(day).bind(week).bind(month).bind(tz.name()).bind(revision).execute(&mut **tx).await?;
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 1 WHERE id = $1 AND mc_quota_reservation_version = 0").bind(log_id).execute(&mut **tx).await?;
    Ok(Reserve::Created)
}

/// Compatibility entry: positive amount consumes a call; zero amount keeps the historic failure/release meaning.
/// Call `convert_with_count(..., 1)` for successful zero-cost calls and async acceptance, including zero-cost acceptance.
#[cfg(test)]
pub(crate) async fn convert(tx: &mut Transaction<'_, Postgres>, log_id: i64, owner: &str, merchant: i64, token: i64, held: f64, actual: f64, timezone: &str) -> AppResult<()> {
    convert_with_count(tx, log_id, owner, merchant, token, held, actual, timezone, i64::from(actual > 0.0)).await
}

/// Convert once in the existing wallet/log transaction: 1 for success/async acceptance, 0 for failure.
/// Async terminal success applies only the existing amount delta (count 0); it must not convert again.
/// No new log versions: version 0 remains legacy, version 1 requires deleting exactly one matching hold.
/// The caller's pending/frozen log CAS guards legacy retries and all later refunds/terminal settlement.
pub(crate) async fn convert_with_count(tx: &mut Transaction<'_, Postgres>, log_id: i64, owner: &str, merchant: i64, token: i64, held: f64, actual: f64, timezone: &str, usage_count: i64) -> AppResult<()> {
    if !(0..=1).contains(&usage_count) || (usage_count == 0 && actual != 0.0) {
        return Err(AppError::BadRequest("invalid merchant conversion call count".into()));
    }
    if log_id <= 0 || merchant <= 0 || !held.is_finite() || held < 0.0 || crate::money::round_money(held) != held
        || !actual.is_finite() || actual < 0.0 || crate::money::round_money(actual) != actual {
        return Err(AppError::BadRequest("invalid merchant reservation conversion".into()));
    }
    let log: Option<(String, i64, Option<i64>, i64)> = sqlx::query_as("SELECT user_id, merchant_id, token_id, mc_quota_reservation_version FROM logs WHERE id = $1 FOR UPDATE")
        .bind(log_id).fetch_optional(&mut **tx).await?;
    let Some((logged_owner, logged_merchant, logged_token, version)) = log else { return Err(AppError::Conflict("reservation log missing".into())); };
    if logged_owner != owner || logged_merchant != merchant || logged_token.unwrap_or(0) != token { return Err(AppError::Conflict("reservation log mismatch".into())); }
    if version == 0 {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1)").bind(log_id).fetch_one(&mut **tx).await?;
        if exists { return Err(AppError::Conflict("legacy reservation conflict".into())); }
        if usage_count > 0 { crate::relay::token_quota::consume_merchant_with_count_db_only(tx, token, actual, usage_count, timezone).await?; }
        return Ok(());
    }
    if version != 1 || token <= 0 { return Err(AppError::Conflict("unsupported reservation version or token".into())); }
    if usage_count == 0 { return release_pending(tx, log_id, owner, merchant, held).await; }
    let user: Option<(i64, Option<String>, i64)> = sqlx::query_as("SELECT merchant_id, timezone, mc_quota_timezone_revision FROM users WHERE id = $1 FOR UPDATE")
        .bind(owner).fetch_optional(&mut **tx).await?;
    let Some((current_merchant, zone, revision)) = user else { return Err(AppError::Conflict("reservation user missing".into())); };
    let current_timezone = crate::time_system::resolve_user_end_timedisplay(None, zone.as_deref());
    if current_merchant != merchant || current_timezone.name() != timezone { return Err(AppError::Conflict("reservation context changed".into())); }
    let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM api_tokens WHERE id = $1 AND user_id = $2 FOR UPDATE)")
        .bind(token).bind(owner).fetch_one(&mut **tx).await?;
    if !exists { return Err(AppError::Conflict("reservation token missing".into())); }
    let removed = sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1 AND token_id = $2 AND user_id = $3 AND merchant_id = $4 AND amount = $5::float8::text::numeric AND token_timezone = $6 AND timezone_revision = $7")
        .bind(log_id).bind(token).bind(owner).bind(merchant).bind(held).bind(timezone).bind(revision).execute(&mut **tx).await?;
    if removed.rows_affected() != 1 { return Err(AppError::Conflict("reservation missing or mismatched".into())); }
    crate::relay::token_quota::consume_merchant_with_count_db_only(tx, token, actual, usage_count, timezone).await?;
    Ok(())
}

/// Release an unbilled hold within the transaction that refunds its prepayment.
pub(crate) async fn release_pending(tx: &mut Transaction<'_, Postgres>, log_id: i64, owner: &str, merchant: i64, held: f64) -> AppResult<()> {
    if log_id <= 0 || merchant <= 0 || !held.is_finite() || held < 0.0 || crate::money::round_money(held) != held {
        return Err(AppError::BadRequest("invalid merchant reservation release".into()));
    }
    let log: Option<(Option<i64>, i64)> = sqlx::query_as("SELECT token_id, mc_quota_reservation_version FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 FOR UPDATE")
        .bind(log_id).bind(owner).bind(merchant).fetch_optional(&mut **tx).await?;
    let Some((token, version)) = log else { return Err(AppError::Conflict("reservation log missing".into())); };
    if version == 0 {
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_token_quota_reservations WHERE log_id = $1)").bind(log_id).fetch_one(&mut **tx).await?;
        if exists { return Err(AppError::Conflict("legacy reservation conflict".into())); }
        return Ok(());
    }
    if version != 1 { return Err(AppError::Conflict("unsupported reservation version".into())); }
    let Some(token) = token else { return Err(AppError::Conflict("reservation token missing".into())); };
    if token <= 0 { return Err(AppError::Conflict("reservation token invalid".into())); }
    let user: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1 FOR UPDATE").bind(owner).fetch_optional(&mut **tx).await?;
    if user.is_none() { return Err(AppError::Conflict("reservation user missing".into())); }
    let _: Option<i64> = sqlx::query_scalar("SELECT id FROM api_tokens WHERE id = $1 AND user_id = $2 FOR UPDATE")
        .bind(token).bind(owner).fetch_optional(&mut **tx).await?;
    let removed = sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1 AND token_id = $2 AND user_id = $3 AND merchant_id = $4 AND amount = $5::float8::text::numeric")
        .bind(log_id).bind(token).bind(owner).bind(merchant).bind(held).execute(&mut **tx).await?;
    if removed.rows_affected() != 1 { return Err(AppError::Conflict("reservation missing or mismatched".into())); }
    Ok(())
}

#[cfg(test)]
mod tests {
use super::*;

    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn exhausted_cache_recheck_uses_current_merchant_quota_through_http() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('quota-owner', '889001', 'quota_owner', 'owner@quota.test', 'unused'), ('quota-user', '889002', 'quota_user', 'user@quota.test', 'unused')").execute(&pool).await.unwrap();
        let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status) VALUES ('quota-owner', 'QUOTATEST', 'Quota test', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'quota-user'").bind(merchant).execute(&pool).await.unwrap();
        let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit, quota_used) VALUES ('quota-user', 'merchant-quota-recheck-key', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: "test".into(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let app = axum::Router::new().route("/quota-test", axum::routing::post(|axum::Extension(token): axum::Extension<crate::models::ApiToken>| async move { token.allowed_models }))
            .layer(axum::middleware::from_fn_with_state(state.clone(), crate::middleware::api_key_middleware)).with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/quota-test", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let send = || client.post(&base).bearer_auth("merchant-quota-recheck-key").send();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE api_tokens SET quota_used = 0 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::OK);
        sqlx::query("UPDATE api_tokens SET allowed_models = '[\"new-model\"]', allowed_ips = '203.0.113.1' WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE api_tokens SET allowed_ips = '', only_playground = 1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE api_tokens SET only_playground = 0 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().text().await.unwrap(), "[\"new-model\"]");
        sqlx::query("UPDATE users SET balance = 10, gift_balance = 1 WHERE id = 'quota-user'").execute(&pool).await.unwrap();
        let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('quota-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('quota-mid', 'quota model', 'quota-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('quota-mid', 1, 1, 3)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'quota-mid', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
        let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
        let logs: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) SELECT 'quota-user', $1, $2, 'quota-mid', 0, 0 FROM generate_series(1, 2) RETURNING id")
            .bind(merchant).bind(token).fetch_all(&pool).await.unwrap();
        // Both requests passed the earlier read; one commits its hold before the other prepays.
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::OK);
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::OK);
        let mut revoke = pool.begin().await.unwrap();
        sqlx::query("UPDATE api_tokens SET is_active = 0 WHERE id = $1").bind(token).execute(&mut *revoke).await.unwrap();
        let waiting_state = state.clone();
        let waiting_model = model.clone();
        let waiting_log = logs[0];
        let prepay = tokio::spawn(async move { crate::relay::proxy::pre_deduct(&waiting_state, "quota-user", "quota-model", 1.0, Some(waiting_log), false, false, merchant, Some(&waiting_model)).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let blocked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid <> pg_backend_pid() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM api_tokens WHERE id = %FOR UPDATE')").fetch_one(&pool).await.unwrap();
                if blocked { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.expect("prepayment did not wait for token revocation");
        revoke.commit().await.unwrap();
        assert!(prepay.await.unwrap().is_err());
        let revoked: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE token_id = $2) FROM users u JOIN logs l ON l.user_id = u.id WHERE l.id = $1")
            .bind(logs[0]).bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(revoked, (10.0, 1.0, 0.0, 0));
        sqlx::query("UPDATE api_tokens SET is_active = 1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        let mut expiring = pool.begin().await.unwrap();
        sqlx::query("UPDATE api_tokens SET expires_at = (clock_timestamp() + INTERVAL '1 second') WHERE id = $1").bind(token).execute(&mut *expiring).await.unwrap();
        let waiting_state = state.clone();
        let waiting_model = model.clone();
        let waiting_log = logs[0];
        let prepay = tokio::spawn(async move { crate::relay::proxy::pre_deduct(&waiting_state, "quota-user", "quota-model", 1.0, Some(waiting_log), false, false, merchant, Some(&waiting_model)).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let blocked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid <> pg_backend_pid() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM api_tokens WHERE id = %FOR UPDATE')").fetch_one(&pool).await.unwrap();
                if blocked { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.expect("prepayment did not wait for token expiration");
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        expiring.commit().await.unwrap();
        assert!(prepay.await.unwrap().is_err());
        sqlx::query("UPDATE api_tokens SET expires_at = NULL, created_at = (clock_timestamp() - INTERVAL '31 days'), updated_at = (clock_timestamp() - INTERVAL '31 days'), last_used_at = NULL WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert!(crate::relay::proxy::pre_deduct(&state, "quota-user", "quota-model", 1.0, Some(logs[0]), false, false, merchant, Some(&model)).await.is_err());
        let expired: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE token_id = $2) FROM users u JOIN logs l ON l.user_id = u.id WHERE l.id = $1")
            .bind(logs[0]).bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(expired, (10.0, 1.0, 0.0, 0));
        sqlx::query("UPDATE api_tokens SET updated_at = clock_timestamp() WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        let mut restrict = pool.begin().await.unwrap();
        sqlx::query("UPDATE api_tokens SET allowed_models = '[\"another-model\"]' WHERE id = $1").bind(token).execute(&mut *restrict).await.unwrap();
        let waiting_state = state.clone();
        let waiting_model = model.clone();
        let waiting_log = logs[0];
        let prepay = tokio::spawn(async move { crate::relay::proxy::pre_deduct(&waiting_state, "quota-user", "quota-model", 1.0, Some(waiting_log), false, false, merchant, Some(&waiting_model)).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let blocked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE pid <> pg_backend_pid() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM api_tokens WHERE id = %FOR UPDATE')").fetch_one(&pool).await.unwrap();
                if blocked { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.expect("prepayment did not wait for model restriction");
        restrict.commit().await.unwrap();
        assert!(matches!(prepay.await.unwrap(), Err(sqlx::Error::Protocol(message)) if message == "MERCHANT_TOKEN_MODEL_FORBIDDEN"));
        let restricted: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE token_id = $2) FROM users u JOIN logs l ON l.user_id = u.id WHERE l.id = $1")
            .bind(logs[0]).bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(restricted, (10.0, 1.0, 0.0, 0));
        sqlx::query("UPDATE api_tokens SET allowed_models = '[\"quota-model\"]', quota_limit = 1.5 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert_eq!(crate::relay::proxy::pre_deduct(&state, "quota-user", "quota-model", 1.0, Some(logs[0]), false, false, merchant, Some(&model)).await.unwrap(), (1.0, 1.5));
        assert!(crate::relay::proxy::pre_deduct(&state, "quota-user", "quota-model", 1.0, Some(logs[1]), false, false, merchant, Some(&model)).await.is_err());
        let observed: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE token_id = $2) FROM users u JOIN logs l ON l.user_id = u.id WHERE l.id = $1")
            .bind(logs[1]).bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(observed, (9.5, 0.0, 0.0, 1));
        sqlx::query("DELETE FROM mc_token_quota_reservations WHERE token_id = $1").bind(token).execute(&pool).await.unwrap();
        sqlx::query("DELETE FROM logs WHERE id = ANY($1)").bind(&logs).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES (919001, $1, 'quota-user', $2, 1, 'old', 'old', 'old', 'Asia/Shanghai', 0)")
            .bind(token).bind(merchant).execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE mc_token_quota_reservations SET amount = 0 WHERE log_id = 919001").execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE api_tokens SET quota_limit = -1, daily_quota_limit = -1, weekly_quota_limit = -1, monthly_quota_limit = -1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::OK);
        sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = 919001").execute(&pool).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = 0 WHERE id = 'quota-user'").execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'quota-user'").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("UPDATE api_tokens SET is_active = 0 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query("UPDATE api_tokens SET is_active = 1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        sqlx::query("DROP TABLE mc_token_quota_reservations").execute(&pool).await.unwrap();
        assert_eq!(send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        server.abort();
    }

    #[tokio::test]
    #[ignore = "requires disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn reservations_serialize_retries_and_fail_closed_on_context_change() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
        assert!(name.starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
        sqlx::raw_sql("CREATE TABLE users(id TEXT PRIMARY KEY, merchant_id BIGINT NOT NULL, timezone TEXT, mc_quota_timezone_revision BIGINT NOT NULL, is_active BIGINT NOT NULL DEFAULT 1); CREATE TABLE logs(id BIGINT PRIMARY KEY, user_id TEXT NOT NULL, merchant_id BIGINT NOT NULL, token_id BIGINT, is_completed BIGINT NOT NULL, status_code BIGINT NOT NULL DEFAULT 0, mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0); CREATE TABLE api_tokens(id BIGINT PRIMARY KEY, user_id TEXT NOT NULL, quota_limit FLOAT8 NOT NULL, quota_used FLOAT8 NOT NULL, usage_limit BIGINT NOT NULL DEFAULT -1, usage_used BIGINT NOT NULL DEFAULT 0, daily_quota_limit FLOAT8 NOT NULL, daily_quota_used FLOAT8 NOT NULL, weekly_quota_limit FLOAT8 NOT NULL, weekly_quota_used FLOAT8 NOT NULL, monthly_quota_limit FLOAT8 NOT NULL, monthly_quota_used FLOAT8 NOT NULL, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, is_active BIGINT NOT NULL DEFAULT 1, token_key TEXT NOT NULL DEFAULT 'test', name TEXT NOT NULL DEFAULT 'test', allowed_models TEXT NOT NULL DEFAULT '[]', allowed_ips TEXT NOT NULL DEFAULT '', rps_limit BIGINT NOT NULL DEFAULT 0, rpm_limit BIGINT NOT NULL DEFAULT 0, expires_at TEXT, created_at TEXT NOT NULL DEFAULT now()::text, updated_at TEXT NOT NULL DEFAULT now()::text, only_playground BIGINT NOT NULL DEFAULT 0, only_playground_2026 BIGINT NOT NULL DEFAULT 0); CREATE TABLE mc_token_quota_reservations(log_id BIGINT PRIMARY KEY, token_id BIGINT NOT NULL, user_id TEXT NOT NULL, merchant_id BIGINT NOT NULL, amount NUMERIC NOT NULL, day TEXT NOT NULL, week TEXT NOT NULL, month TEXT NOT NULL, token_timezone TEXT NOT NULL, timezone_revision BIGINT NOT NULL); INSERT INTO users VALUES ('user', 7, 'UTC', 0); INSERT INTO logs (id, user_id, merchant_id, token_id, is_completed) SELECT n, 'user', 7, 1, 0 FROM generate_series(1,5) n; INSERT INTO api_tokens (id,user_id,quota_limit,quota_used,daily_quota_limit,daily_quota_used,weekly_quota_limit,weekly_quota_used,monthly_quota_limit,monthly_quota_used,last_reset_day,last_reset_week,last_reset_month) VALUES (1,'user',1,0,-1,0,-1,0,-1,0,NULL,NULL,NULL)").execute(&pool).await.unwrap();
        sqlx::query("ALTER TABLE api_tokens ADD COLUMN last_used_at TIMESTAMPTZ").execute(&pool).await.unwrap();
        async fn attempt(pool: &sqlx::PgPool, id: i64, amount: f64) -> AppResult<Reserve> {
            let mut tx = pool.begin().await?;
            let outcome = reserve(&mut tx, id, "user", 7, amount, "test-model", crate::relay::proxy::unrestricted_test_scope()).await?;
            tx.commit().await?;
            Ok(outcome)
        }
        for limit in ["quota_limit", "daily_quota_limit", "weekly_quota_limit", "monthly_quota_limit"] {
            sqlx::raw_sql(&format!("UPDATE api_tokens SET quota_limit = -1, daily_quota_limit = -1, weekly_quota_limit = -1, monthly_quota_limit = -1 WHERE id = 1; UPDATE api_tokens SET {limit} = 1 WHERE id = 1")).execute(&pool).await.unwrap();
            assert!(attempt(&pool, 1, 1.000001).await.is_err(), "{limit}");
            assert_eq!(attempt(&pool, 1, 0.6).await.unwrap(), Reserve::Created);
            assert!(attempt(&pool, 2, 0.6).await.is_err(), "{limit}");
            assert_eq!(attempt(&pool, 2, 0.4).await.unwrap(), Reserve::Created);
            assert!(attempt(&pool, 3, 0.0).await.is_err(), "{limit}");
            sqlx::raw_sql("DELETE FROM mc_token_quota_reservations; UPDATE logs SET mc_quota_reservation_version = 0").execute(&pool).await.unwrap();
        }
        sqlx::query("UPDATE api_tokens SET quota_limit = 1, monthly_quota_limit = -1 WHERE id = 1").execute(&pool).await.unwrap();
        assert!(attempt(&pool, 1, 1.000001).await.is_err());
        let (a, b) = tokio::join!(attempt(&pool, 1, 1.0), attempt(&pool, 2, 1.0));
        assert_ne!(a.is_ok(), b.is_ok());
        let winner = if a.is_ok() { 1 } else { 2 };
        assert_eq!(attempt(&pool, winner, 1.0).await.unwrap(), Reserve::Existing);
        assert!(attempt(&pool, winner, 0.5).await.is_err());
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_token_quota_reservations").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
        sqlx::query("UPDATE users SET mc_quota_timezone_revision = 1 WHERE id = 'user'").execute(&pool).await.unwrap();
        assert!(attempt(&pool, 3, 0.1).await.is_err());
        sqlx::raw_sql("DELETE FROM mc_token_quota_reservations; UPDATE logs SET mc_quota_reservation_version = 0; UPDATE users SET mc_quota_timezone_revision = 0 WHERE id = 'user'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET status_code = 200 WHERE id = 4").execute(&pool).await.unwrap();
        assert!(attempt(&pool, 4, 0.1).await.is_err());
        sqlx::query("UPDATE logs SET status_code = 0 WHERE id = 4").execute(&pool).await.unwrap();
        assert_eq!(attempt(&pool, 3, 0.0).await.unwrap(), Reserve::Created);
        assert!(attempt(&pool, 4, 0.0).await.is_err());
        assert!(attempt(&pool, 4, 0.1).await.is_err());
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = 3").execute(&mut *tx).await.unwrap();
        tx.rollback().await.unwrap();
        assert!(attempt(&pool, 5, 0.1).await.is_err());
        sqlx::raw_sql("DELETE FROM mc_token_quota_reservations; UPDATE logs SET mc_quota_reservation_version = 0; UPDATE api_tokens SET quota_limit = -1, daily_quota_limit = 1 WHERE id = 1").execute(&pool).await.unwrap();
        assert_eq!(attempt(&pool, 3, 1.0).await.unwrap(), Reserve::Created);
        sqlx::query("UPDATE mc_token_quota_reservations SET day = '1900-01-01' WHERE log_id = 3").execute(&pool).await.unwrap();
        assert!(attempt(&pool, 4, 0.1).await.is_err());
        let mut conversion = pool.begin().await.unwrap();
        convert(&mut conversion, 3, "user", 7, 1, 1.0, 0.7, "UTC").await.unwrap();
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move { attempt(&waiting_pool, 4, 0.4).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let blocked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT merchant_id, timezone, mc_quota_timezone_revision, is_active FROM users%FOR UPDATE%')").fetch_one(&pool).await.unwrap();
                if blocked { break; }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        conversion.commit().await.unwrap();
        assert!(waiting.await.unwrap().is_err());
        assert_eq!(attempt(&pool, 4, 0.3).await.unwrap(), Reserve::Created);
        let used: (f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used FROM api_tokens WHERE id = 1").fetch_one(&pool).await.unwrap();
        assert_eq!(used, (0.7, 0.7));
        assert!(attempt(&pool, 5, 0.1).await.is_err());
        sqlx::query("UPDATE api_tokens SET quota_used = 0, daily_quota_used = 0, weekly_quota_used = 0, monthly_quota_used = 0 WHERE id = 1").execute(&pool).await.unwrap();
        sqlx::raw_sql("DELETE FROM mc_token_quota_reservations; UPDATE logs SET mc_quota_reservation_version = 0").execute(&pool).await.unwrap();
        let mut blocker = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM api_tokens WHERE id = 1 FOR UPDATE").fetch_one(&mut *blocker).await.unwrap();
        let waiting_pool = pool.clone();
        let waiting = tokio::spawn(async move { attempt(&waiting_pool, 5, 0.1).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let blocked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM api_tokens%FOR UPDATE%')").fetch_one(&pool).await.unwrap();
                if blocked { break; }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        blocker.commit().await.unwrap();
        assert_eq!(waiting.await.unwrap().unwrap(), Reserve::Created);
        let stored: (String, String, String) = sqlx::query_as("SELECT day, week, month FROM mc_token_quota_reservations WHERE log_id = 5").fetch_one(&pool).await.unwrap();
        assert_eq!(stored, crate::models::quota_period_keys("UTC"));
        sqlx::raw_sql("DELETE FROM mc_token_quota_reservations; UPDATE logs SET mc_quota_reservation_version = 0").execute(&pool).await.unwrap();
        let mut prepay = pool.begin().await.unwrap();
        assert_eq!(reserve(&mut prepay, 3, "user", 7, 0.1, "test-model", crate::relay::proxy::unrestricted_test_scope()).await.unwrap(), Reserve::Created);
        let revoke_pool = pool.clone();
        let revoke = tokio::spawn(async move { sqlx::query("UPDATE api_tokens SET is_active = 0 WHERE id = 1").execute(&revoke_pool).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let blocked: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'UPDATE api_tokens SET is_active = 0 WHERE id = 1')").fetch_one(&pool).await.unwrap();
                if blocked { break; }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        prepay.commit().await.unwrap();
        revoke.await.unwrap().unwrap();
        assert_eq!(attempt(&pool, 3, 0.1).await.unwrap(), Reserve::Existing);
        assert!(attempt(&pool, 4, 0.1).await.is_err());
        sqlx::query("UPDATE api_tokens SET is_active = 1, allowed_ips = '203.0.113.1' WHERE id = 1").execute(&pool).await.unwrap();
        assert_eq!(attempt(&pool, 3, 0.1).await.unwrap(), Reserve::Existing);
        assert!(matches!(attempt(&pool, 4, 0.1).await, Err(AppError::Forbidden(message)) if message == "merchant token IP policy changed"));
        sqlx::query("UPDATE users SET is_active = 0 WHERE id = 'user'").execute(&pool).await.unwrap();
        assert_eq!(attempt(&pool, 3, 0.1).await.unwrap(), Reserve::Existing);
        assert!(matches!(attempt(&pool, 4, 0.1).await, Err(AppError::Forbidden(message)) if message == "merchant user unavailable"));
        sqlx::raw_sql("UPDATE users SET is_active = 1 WHERE id = 'user'; UPDATE api_tokens SET allowed_ips = '', allowed_models = 'invalid-json' WHERE id = 1").execute(&pool).await.unwrap();
        assert_eq!(attempt(&pool, 3, 0.1).await.unwrap(), Reserve::Existing);
        assert!(matches!(attempt(&pool, 4, 0.1).await, Err(AppError::Conflict(message)) if message == "merchant token model policy invalid"));
        sqlx::query("UPDATE api_tokens SET allowed_models = '[]', only_playground = 1 WHERE id = 1").execute(&pool).await.unwrap();
        assert!(matches!(attempt(&pool, 4, 0.1).await, Err(AppError::Forbidden(message)) if message == "merchant token access scope changed"));
        sqlx::query("UPDATE api_tokens SET only_playground = 0, name = 'MCP服务' WHERE id = 1").execute(&pool).await.unwrap();
        assert!(matches!(attempt(&pool, 4, 0.1).await, Err(AppError::Forbidden(message)) if message == "merchant token access scope changed"));
        assert_eq!(attempt(&pool, 3, 0.1).await.unwrap(), Reserve::Existing);
    }
    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn reservation_and_wallet_share_rollback_on_migrated_schema() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
        assert!(name.starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, balance, timezone) VALUES ('wallet-reserve', '904051', 'wallet_reserve', 'wallet@reserve.test', 'unused', 7, 10, 'UTC')").execute(&pool).await.unwrap();
        let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('wallet-reserve', 'reserve-test-token', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, status_code, is_completed) VALUES ('wallet-reserve', 7, $1, 0, 0) RETURNING id").bind(token).fetch_one(&pool).await.unwrap();
        sqlx::raw_sql("CREATE FUNCTION test_reject_reserve_wallet() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected wallet failure'; END $$; CREATE TRIGGER test_reject_reserve_wallet BEFORE UPDATE OF balance ON users FOR EACH ROW EXECUTE FUNCTION test_reject_reserve_wallet()").execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert_eq!(reserve(&mut tx, log, "wallet-reserve", 7, 0.5, "test-model", crate::relay::proxy::unrestricted_test_scope()).await.unwrap(), Reserve::Created);
        assert!(sqlx::query("UPDATE users SET balance = balance - 0.5 WHERE id = 'wallet-reserve'").execute(&mut *tx).await.is_err());
        tx.rollback().await.unwrap();
        let before: (f64, i64) = sqlx::query_as("SELECT balance, (SELECT COUNT(*) FROM mc_token_quota_reservations) FROM users WHERE id = 'wallet-reserve'").fetch_one(&pool).await.unwrap();
        assert_eq!(before, (10.0, 0));
        let rolled_back_version: i64 = sqlx::query_scalar("SELECT mc_quota_reservation_version FROM logs WHERE id = $1").bind(log).fetch_one(&pool).await.unwrap();
        assert_eq!(rolled_back_version, 0);
        sqlx::raw_sql("DROP TRIGGER test_reject_reserve_wallet ON users; DROP FUNCTION test_reject_reserve_wallet()").execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert_eq!(reserve(&mut tx, log, "wallet-reserve", 7, 0.5, "test-model", crate::relay::proxy::unrestricted_test_scope()).await.unwrap(), Reserve::Created);
        sqlx::query("UPDATE users SET balance = balance - 0.5 WHERE id = 'wallet-reserve'").execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        let after: (f64, i64) = sqlx::query_as("SELECT balance, (SELECT COUNT(*) FROM mc_token_quota_reservations) FROM users WHERE id = 'wallet-reserve'").fetch_one(&pool).await.unwrap();
        assert_eq!(after, (9.5, 1));
        sqlx::raw_sql("CREATE FUNCTION test_reject_conversion_wallet() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected conversion failure'; END $$; CREATE TRIGGER test_reject_conversion_wallet BEFORE UPDATE OF balance ON users FOR EACH ROW EXECUTE FUNCTION test_reject_conversion_wallet()").execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        convert(&mut tx, log, "wallet-reserve", 7, token, 0.5, 0.75, "UTC").await.unwrap();
        assert!(sqlx::query("UPDATE users SET balance = balance - 0.25 WHERE id = 'wallet-reserve'").execute(&mut *tx).await.is_err());
        tx.rollback().await.unwrap();
        let preserved: (f64, f64, i64) = sqlx::query_as("SELECT (SELECT balance FROM users WHERE id = 'wallet-reserve'), quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations) FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(preserved, (9.5, 0.0, 1));
        sqlx::raw_sql("DROP TRIGGER test_reject_conversion_wallet ON users; DROP FUNCTION test_reject_conversion_wallet()").execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        convert(&mut tx, log, "wallet-reserve", 7, token, 0.5, 0.75, "UTC").await.unwrap();
        tx.commit().await.unwrap();
        let converted: (f64, i64) = sqlx::query_as("SELECT quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations) FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(converted, (0.75, 0));
        let legacy: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, status_code, is_completed) VALUES ('wallet-reserve', 7, $1, 0, 0) RETURNING id").bind(token).fetch_one(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        convert(&mut tx, legacy, "wallet-reserve", 7, token, 0.5, 0.25, "UTC").await.unwrap();
        tx.rollback().await.unwrap();
        let after_rollback: f64 = sqlx::query_scalar("SELECT quota_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(after_rollback, 0.75);
        let mut tx = pool.begin().await.unwrap();
        convert(&mut tx, legacy, "wallet-reserve", 7, token, 0.5, 0.25, "UTC").await.unwrap();
        tx.commit().await.unwrap();
        let after_legacy: f64 = sqlx::query_scalar("SELECT quota_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(after_legacy, 1.0);
        let no_token: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, status_code, is_completed) VALUES ('wallet-reserve', 7, NULL, 0, 0) RETURNING id").fetch_one(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        convert(&mut tx, no_token, "wallet-reserve", 7, 0, 0.5, 0.25, "UTC").await.unwrap();
        tx.commit().await.unwrap();
        sqlx::query("UPDATE logs SET mc_quota_reservation_version = 1 WHERE id = $1").bind(no_token).execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        assert!(convert(&mut tx, no_token, "wallet-reserve", 7, 0, 0.5, 0.25, "UTC").await.is_err());
        tx.rollback().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn accepted_free_calls_count_once_and_refund_respects_reset_epoch() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        // Test seam for the dedicated count epoch migration owned by the main Agent.
        sqlx::query("ALTER TABLE api_tokens ADD COLUMN IF NOT EXISTS mc_usage_epoch BIGINT NOT NULL DEFAULT 0").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id, timezone) VALUES ('call-hold', '904052', 'call_hold', 'calls@reserve.test', 'unused', 7, 'UTC')").execute(&pool).await.unwrap();
        let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit, usage_limit) VALUES ('call-hold', 'call-hold-key', -1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let logs: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, status_code, is_completed) SELECT 'call-hold', 7, $1, 0, 0 FROM generate_series(1, 3) RETURNING id").bind(token).fetch_all(&pool).await.unwrap();
        async fn hold(pool: &sqlx::PgPool, log: i64) -> AppResult<Reserve> {
            let mut tx = pool.begin().await?;
            let result = reserve(&mut tx, log, "call-hold", 7, 0.0, "test-model", crate::relay::proxy::unrestricted_test_scope()).await?;
            tx.commit().await?;
            Ok(result)
        }
        let (a, b) = tokio::join!(hold(&pool, logs[0]), hold(&pool, logs[1]));
        assert_ne!(a.is_ok(), b.is_ok());
        let winner = if a.is_ok() { logs[0] } else { logs[1] };
        let loser = if a.is_ok() { logs[1] } else { logs[0] };
        assert_eq!(hold(&pool, winner).await.unwrap(), Reserve::Existing);
        let mut tx = pool.begin().await.unwrap();
        convert_with_count(&mut tx, winner, "call-hold", 7, token, 0.0, 0.0, "UTC", 1).await.unwrap();
        tx.rollback().await.unwrap();
        assert!(hold(&pool, loser).await.is_err());
        let mut tx = pool.begin().await.unwrap();
        convert_with_count(&mut tx, winner, "call-hold", 7, token, 0.0, 0.0, "UTC", 1).await.unwrap();
        tx.commit().await.unwrap();
        let accepted: (f64, i64, i64) = sqlx::query_as("SELECT quota_used, usage_used, (SELECT mc_quota_reservation_version FROM logs WHERE id = $2) FROM api_tokens WHERE id = $1").bind(token).bind(winner).fetch_one(&pool).await.unwrap();
        assert_eq!(accepted, (0.0, 1, 1));
        let mut tx = pool.begin().await.unwrap();
        assert!(convert_with_count(&mut tx, winner, "call-hold", 7, token, 0.0, 0.0, "UTC", 1).await.is_err());
        tx.rollback().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        // Existing async final settlement changes amount only; it never counts a second call.
        crate::relay::token_quota::consume_merchant_db_only(&mut tx, token, 0.25, "UTC").await.unwrap();
        tx.commit().await.unwrap();
        let settled: (f64, i64) = sqlx::query_as("SELECT quota_used, usage_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (0.25, 1));
        let mut tx = pool.begin().await.unwrap();
        assert!(crate::relay::token_quota::refund_merchant_count_db_only(&mut tx, token, 1, None).await.is_err());
        tx.rollback().await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        crate::relay::token_quota::refund_merchant_count_db_only(&mut tx, token, 1, Some(0)).await.unwrap();
        tx.rollback().await.unwrap();
        let used: i64 = sqlx::query_scalar("SELECT usage_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(used, 1);
        let mut tx = pool.begin().await.unwrap();
        crate::relay::token_quota::refund_merchant_count_db_only(&mut tx, token, 1, Some(0)).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(hold(&pool, loser).await.unwrap(), Reserve::Created);
        let mut tx = pool.begin().await.unwrap();
        convert_with_count(&mut tx, loser, "call-hold", 7, token, 0.0, 0.0, "UTC", 0).await.unwrap();
        tx.commit().await.unwrap();
        let used: i64 = sqlx::query_scalar("SELECT usage_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(used, 0); // Failed submission releases its hold without refunding accepted usage.
        sqlx::query("UPDATE api_tokens SET usage_used = 1, mc_usage_epoch = 1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
        let mut tx = pool.begin().await.unwrap();
        crate::relay::token_quota::refund_merchant_count_db_only(&mut tx, token, 1, Some(0)).await.unwrap();
        tx.commit().await.unwrap();
        let used: i64 = sqlx::query_scalar("SELECT usage_used FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
        assert_eq!(used, 1); // Old accepted-call refund cannot subtract usage after a count reset.
    }

}
