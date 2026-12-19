/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;

#[cfg(feature = "commercial_plugins")]
#[test]
fn billing_receipt_keeps_cascade_credentials_on_the_source_log() {
    let source = r#"{"cascade":{"api_key":"test-s2-secret","engine":"volc"}}"#;
    let accepted = r#"{"upstream_task":"s1","cascade":{"api_key":"test-s2-secret","engine":"volc","input_duration":4.5,"s1_task_id":"s1"}}"#;
    let (tag, key) = super::billing_receipt::redact_cascade_key(Some(accepted)).unwrap();
    assert_eq!(key.as_deref(), Some("test-s2-secret"));
    assert!(!tag.as_deref().unwrap().contains("test-s2-secret"));
    let restored = super::billing_receipt::restore_cascade_key(Some(source), tag.as_deref()).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&restored).unwrap(),
        serde_json::from_str::<serde_json::Value>(accepted).unwrap(),
    );
    assert!(super::billing_receipt::restore_cascade_key(Some("{}"), tag.as_deref()).is_err());
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_quota_rejects_stale_cached_timezones() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("CREATE TEMP TABLE users (id TEXT PRIMARY KEY, timezone TEXT, mc_quota_timezone_revision BIGINT NOT NULL DEFAULT 0) ON COMMIT DROP").execute(&mut *tx).await.unwrap();
    sqlx::query("CREATE TEMP TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, mc_quota_site_revision BIGINT NOT NULL DEFAULT 0) ON COMMIT DROP").execute(&mut *tx).await.unwrap();
    sqlx::query("INSERT INTO users (id, timezone) VALUES ('user', 'UTC')").execute(&mut *tx).await.unwrap();
    let revisions = super::log::verify_merchant_quota_timezones(&mut tx, "user", "UTC", "Asia/Shanghai", true, true).await.unwrap();
    assert_eq!(revisions, (Some(0), Some(0)));
    let defaults: String = sqlx::query_scalar("SELECT value FROM settings WHERE key = 'site_settings'").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(serde_json::from_str::<serde_json::Value>(&defaults).unwrap(), serde_json::to_value(crate::api::settings::default_site_settings()).unwrap());
    sqlx::query("DELETE FROM settings WHERE key = 'site_settings'").execute(&mut *tx).await.unwrap();
    sqlx::query("INSERT INTO settings (key, value) VALUES ('site_settings', '{\"default_timezone\":\"Asia/Shanghai\"}')").execute(&mut *tx).await.unwrap();
    super::log::verify_merchant_quota_timezones(&mut tx, "user", "UTC", "Asia/Shanghai", true, true).await.unwrap();
    assert!(super::log::verify_merchant_quota_timezones(&mut tx, "user", "Asia/Tokyo", "Asia/Shanghai", true, true).await.is_err());
    assert!(super::log::verify_merchant_quota_timezones(&mut tx, "user", "UTC", "UTC", true, true).await.is_err());
    sqlx::query("UPDATE settings SET value = '{' WHERE key = 'site_settings'").execute(&mut *tx).await.unwrap();
    assert!(super::log::verify_merchant_quota_timezones(&mut tx, "user", "UTC", "Asia/Shanghai", true, true).await.is_err());
    sqlx::query("UPDATE settings SET value = $1 WHERE key = 'site_settings'").bind(r#"{"default_timezone":"UTC","enable_multilingual":"invalid"}"#).execute(&mut *tx).await.unwrap();
    assert!(super::log::verify_merchant_quota_timezones(&mut tx, "user", "UTC", "UTC", true, true).await.is_ok());
    tx.rollback().await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_SITE_SETTINGS_TEST_URL"]
async fn merchant_quota_initializes_site_settings_without_overwriting_concurrent_configuration() {
    let url = std::env::var("MERCHANT_SITE_SETTINGS_TEST_URL").unwrap();
    assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_site_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    let migration_pool = pool.clone();
    tokio::spawn(async move { Box::pin(crate::db::migrations::run_pg(&migration_pool)).await }).await.unwrap().unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, timezone) VALUES ('site-test-user', '976001', 'site_test_user', 'site@test.invalid', 'unused', 'UTC')").execute(&pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO settings (key, value) VALUES ('site_settings', '{\"default_timezone\":\"UTC\"}')").execute(&mut *writer).await.unwrap();
    let reader_pool = pool.clone();
    let reader = tokio::spawn(async move {
        let mut tx = reader_pool.begin().await.unwrap();
        super::log::verify_merchant_quota_timezones(&mut tx, "site-test-user", "UTC", "Asia/Shanghai", true, true).await
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'INSERT INTO settings (key, value)%')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    }).await.unwrap();
    writer.commit().await.unwrap();
    assert!(reader.await.unwrap().is_err());
    let (value, revision): (String, i64) = sqlx::query_as("SELECT value, mc_quota_site_revision FROM settings WHERE key = 'site_settings'").fetch_one(&pool).await.unwrap();
    assert_eq!(value, "{\"default_timezone\":\"UTC\"}");
    assert!(revision > 0);
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(super::log::verify_merchant_quota_timezones(&mut tx, "site-test-user", "UTC", "UTC", true, true).await.unwrap().1, Some(revision));
    tx.rollback().await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_channel_quotas_preserve_precision_and_period_reset() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    let db = crate::db::Database { pool: pool.clone() };
    let mut tx = pool.begin().await.unwrap();
    for table in ["channels", "channel_configs"] {
        sqlx::query(&format!("CREATE TEMP TABLE {table} (id BIGINT PRIMARY KEY, quota_used DOUBLE PRECISION NOT NULL, daily_quota_used DOUBLE PRECISION NOT NULL, weekly_quota_used DOUBLE PRECISION NOT NULL, monthly_quota_used DOUBLE PRECISION NOT NULL, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, daily_reset_hour BIGINT DEFAULT 0, daily_reset_minute BIGINT DEFAULT 0, daily_reset_cooldown_minutes BIGINT DEFAULT 0, mc_quota_reset_revision BIGINT NOT NULL DEFAULT 0, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0) ON COMMIT DROP")).execute(&mut *tx).await.unwrap();
        let (_, week, month) = crate::models::quota_period_keys("UTC");
        sqlx::query(&format!("INSERT INTO {table} (id, quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used, last_reset_day, last_reset_week, last_reset_month) VALUES (1, 0.1, 9, 0.1, 0.1, 'old', $1, $2), (2, 1000000000000, 0, 0, 0, 'old', $1, $2)")).bind(week).bind(month).execute(&mut *tx).await.unwrap();
    }
    crate::relay::channel_quota::consume_channel_in_tx(&db, &mut tx, 1, 0.2, "UTC").await.unwrap();
    crate::relay::channel_quota::consume_config_in_tx(&db, &mut tx, 1, 0.2, "UTC").await.unwrap();
    assert!(crate::relay::channel_quota::consume_channel_in_tx(&db, &mut tx, 2, 0.000001, "UTC").await.is_err());
    assert!(crate::relay::channel_quota::consume_config_in_tx(&db, &mut tx, 3, 1.0, "UTC").await.is_err());
    for table in ["channels", "channel_configs"] {
        let quotas: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM {table} WHERE id = 1")).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(quotas, (0.3, 0.2, 0.3, 0.3));
    }
    sqlx::query("UPDATE channels SET last_reset_day = 'old' WHERE id = 1").execute(&mut *tx).await.unwrap();
    let (day, week, month) = crate::models::quota_period_keys("UTC");
    let config_day = crate::time_system::quota_day_key_with_cutover("UTC", 0, 0, 0);
    for (table, current_day) in [("channels", &day), ("channel_configs", &config_day)] {
        sqlx::query(&format!("INSERT INTO {table} (id, quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used, last_reset_day, last_reset_week, last_reset_month) VALUES (4, -1, 0, 0, 0, $1, $2, $3), (5, 1, -1, 0, 0, $1, $2, $3), (6, 1, -1, 0, 0, 'old', $2, $3)"))
            .bind(current_day).bind(&week).bind(&month).execute(&mut *tx).await.unwrap();
    }
    for id in [4, 5] {
        assert!(crate::relay::channel_quota::consume_channel_in_tx(&db, &mut tx, id, 0.1, "UTC").await.is_err());
        assert!(crate::relay::channel_quota::consume_config_in_tx(&db, &mut tx, id, 0.1, "UTC").await.is_err());
        assert!(crate::relay::channel_quota::refund_merchant_channel(&mut tx, id, 0.1, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.is_err());
        assert!(crate::relay::channel_quota::refund_merchant_config(&db, &mut tx, id, 0.1, "UTC", (&config_day, &week, &month), (0, 0, 0, 0), (0, 0, 0, 0)).await.is_err());
    }
    crate::relay::channel_quota::consume_channel_in_tx(&db, &mut tx, 6, 0.1, "UTC").await.unwrap();
    crate::relay::channel_quota::consume_config_in_tx(&db, &mut tx, 6, 0.1, "UTC").await.unwrap();
    for table in ["channels", "channel_configs"] {
        let old_period: (f64, f64) = sqlx::query_as(&format!("SELECT quota_used, daily_quota_used FROM {table} WHERE id = 6")).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(old_period, (1.1, 0.1));
    }
    crate::relay::channel_quota::refund_merchant_channel(&mut tx, 1, 0.1, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.unwrap();
    assert!(crate::relay::channel_quota::refund_merchant_config(&db, &mut tx, 1, 0.1, "UTC", (&config_day, &week, &month), (1, 0, 0, 0), (0, 0, 0, 0)).await.is_err());
    assert!(crate::relay::channel_quota::refund_merchant_config(&db, &mut tx, 1, 0.1, "UTC", (&config_day, &week, &month), (0, 0, 0, 1), (0, 0, 0, 0)).await.is_err());
    crate::relay::channel_quota::refund_merchant_config(&db, &mut tx, 1, 0.1, "UTC", (&config_day, &week, &month), (0, 0, 0, 0), (0, 0, 0, 0)).await.unwrap();
    crate::relay::channel_quota::refund_merchant_channel(&mut tx, 3, 0.1, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.unwrap();
    crate::relay::channel_quota::refund_merchant_config(&db, &mut tx, 3, 0.1, "UTC", (&config_day, &week, &month), (0, 0, 0, 0), (0, 0, 0, 0)).await.unwrap();
    assert!(crate::relay::channel_quota::refund_merchant_channel(&mut tx, 2, 0.000001, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.is_err());
    let channel: (f64, f64, f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM channels WHERE id = 1").fetch_one(&mut *tx).await.unwrap();
    let config: (f64, f64, f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM channel_configs WHERE id = 1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(channel, (0.2, 0.2, 0.2, 0.2));
    assert_eq!(config, (0.2, 0.1, 0.2, 0.2));
    for (table, current_day) in [("channels", &day), ("channel_configs", &config_day)] {
        sqlx::query(&format!("INSERT INTO {table} (id, quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used, last_reset_day, last_reset_week, last_reset_month, mc_total_epoch, mc_daily_epoch, mc_weekly_epoch, mc_monthly_epoch) VALUES (7, 5, 5, 5, 5, $1, $2, $3, 1, 2, 3, 4)"))
            .bind(current_day).bind(&week).bind(&month).execute(&mut *tx).await.unwrap();
    }
    crate::relay::channel_quota::refund_merchant_channel(&mut tx, 7, 2.0, "UTC", (&day, &week, &month), (0, 2, 0, 4)).await.unwrap();
    crate::relay::channel_quota::refund_merchant_config(&db, &mut tx, 7, 2.0, "UTC", (&config_day, &week, &month), (0, 0, 0, 0), (0, 2, 0, 4)).await.unwrap();
    for table in ["channels", "channel_configs"] {
        let isolated: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM {table} WHERE id = 7")).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(isolated, (5.0, 3.0, 5.0, 3.0));
    }
    tx.rollback().await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_token_quota_preserves_precision_and_period_reset() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("CREATE TEMP TABLE api_tokens (id BIGINT PRIMARY KEY, quota_used DOUBLE PRECISION NOT NULL, daily_quota_used DOUBLE PRECISION NOT NULL, weekly_quota_used DOUBLE PRECISION NOT NULL, monthly_quota_used DOUBLE PRECISION NOT NULL, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, last_used_at TIMESTAMPTZ, updated_at TIMESTAMPTZ, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0) ON COMMIT DROP").execute(&mut *tx).await.unwrap();
    let (_, week, month) = crate::models::quota_period_keys("UTC");
    sqlx::query("INSERT INTO api_tokens VALUES (1, 0.1, 9, 0.1, 0.1, 'old', $1, $2, NULL, NULL), (2, 1000000000000, 0, 0, 0, 'old', $1, $2, NULL, NULL)").bind(week).bind(month).execute(&mut *tx).await.unwrap();
    crate::relay::token_quota::consume_merchant_db_only(&mut tx, 1, 0.2, "UTC").await.unwrap();
    assert!(crate::relay::token_quota::consume_merchant_db_only(&mut tx, 2, 0.000001, "UTC").await.is_err());
    assert!(crate::relay::token_quota::consume_merchant_db_only(&mut tx, 3, 1.0, "UTC").await.is_err());
    let quotas: (f64, f64, f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM api_tokens WHERE id = 1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(quotas, (0.3, 0.2, 0.3, 0.3));
    let (day, week, month) = crate::models::quota_period_keys("UTC");
    sqlx::query("INSERT INTO api_tokens VALUES (4, -1, 0, 0, 0, $1, $2, $3, NULL, NULL), (5, 1, -1, 0, 0, $1, $2, $3, NULL, NULL), (6, 1, -1, 0, 0, 'old', $2, $3, NULL, NULL)")
        .bind(&day).bind(&week).bind(&month).execute(&mut *tx).await.unwrap();
    assert!(crate::relay::token_quota::consume_merchant_db_only(&mut tx, 4, 0.1, "UTC").await.is_err());
    assert!(crate::relay::token_quota::consume_merchant_db_only(&mut tx, 5, 0.1, "UTC").await.is_err());
    assert!(crate::relay::token_quota::refund_merchant_db_only(&mut tx, 4, 0.1, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.is_err());
    assert!(crate::relay::token_quota::refund_merchant_db_only(&mut tx, 5, 0.1, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.is_err());
    crate::relay::token_quota::consume_merchant_db_only(&mut tx, 6, 0.1, "UTC").await.unwrap();
    let old_period: (f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used FROM api_tokens WHERE id = 6").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(old_period, (1.1, 0.1));
    crate::relay::token_quota::refund_merchant_db_only(&mut tx, 1, 0.1, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.unwrap();
    crate::relay::token_quota::refund_merchant_db_only(&mut tx, 3, 0.1, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.unwrap();
    assert!(crate::relay::token_quota::refund_merchant_db_only(&mut tx, 2, 0.000001, "UTC", (&day, &week, &month), (0, 0, 0, 0)).await.is_err());
    let quotas: (f64, f64, f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM api_tokens WHERE id = 1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(quotas, (0.2, 0.1, 0.2, 0.2));
    crate::relay::token_quota::refund_merchant_db_only(&mut tx, 1, 0.1, "UTC", ("old", &week, &month), (0, 0, 0, 0)).await.unwrap();
    let cross_day: (f64, f64, f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM api_tokens WHERE id = 1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(cross_day, (0.1, 0.1, 0.1, 0.1));
    sqlx::query("INSERT INTO api_tokens (id, quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used, last_reset_day, last_reset_week, last_reset_month, mc_total_epoch, mc_daily_epoch, mc_weekly_epoch, mc_monthly_epoch) VALUES (7, 5, 5, 5, 5, $1, $2, $3, 1, 2, 3, 4)")
        .bind(&day).bind(&week).bind(&month).execute(&mut *tx).await.unwrap();
    crate::relay::token_quota::refund_merchant_db_only(&mut tx, 7, 2.0, "UTC", (&day, &week, &month), (0, 2, 0, 4)).await.unwrap();
    let isolated: (f64, f64, f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM api_tokens WHERE id = 7").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(isolated, (5.0, 3.0, 5.0, 3.0));
    tx.rollback().await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_settlement_wallet_checks_precision_and_preserves_shares() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("CREATE TEMP TABLE users (id TEXT PRIMARY KEY, balance DOUBLE PRECISION NOT NULL, gift_balance DOUBLE PRECISION NOT NULL, used_quota DOUBLE PRECISION NOT NULL, gift_used_quota DOUBLE PRECISION NOT NULL, updated_at TIMESTAMPTZ, commissioned_recharge_left DOUBLE PRECISION DEFAULT 0, redemption_commission_exempt DOUBLE PRECISION DEFAULT 0) ON COMMIT DROP").execute(&mut *tx).await.unwrap();
    sqlx::query("INSERT INTO users VALUES ('extra', 8, 0.5, 0, 0, now()), ('refund', 8, 0, 0, 0, now()), ('huge', 1000000000000, 0, 0, 0, now()), ('huge_used', 8, 0, 1000000000000, 0, now()), ('shortfall', 0, 0, 0, 0, now())").execute(&mut *tx).await.unwrap();
    super::log::settle_merchant_wallet(&mut tx, "extra", 2.0, 1.0, 3.0, 1.5, None).await.unwrap();
    super::log::settle_merchant_wallet(&mut tx, "refund", 3.0, 1.5, 1.0, 0.5, None).await.unwrap();
    // The upstream charge has already occurred; this records receivable debt, not a pre-charge cost cap.
    super::log::settle_merchant_wallet(&mut tx, "shortfall", 1.0, 0.0, 3.0, 0.0, None).await.unwrap();
    let shortfall: (f64, f64, f64) = sqlx::query_as("SELECT balance, gift_balance, used_quota FROM users WHERE id = 'shortfall'").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(shortfall, (-2.0, 0.0, 3.0));
    assert!(crate::money::is_cash_in_arrears(shortfall.0, 0.0));
    assert!(super::log::settle_merchant_wallet(&mut tx, "huge", 0.0, 0.0, 0.000001, 0.0, None).await.is_err());
    assert!(super::log::settle_merchant_wallet(&mut tx, "huge_used", 0.0, 0.0, 0.000001, 0.0, None).await.is_err());
    let extra: (f64, f64, f64, f64) = sqlx::query_as("SELECT balance, gift_balance, used_quota, gift_used_quota FROM users WHERE id = 'extra'").fetch_one(&mut *tx).await.unwrap();
    let refund: (f64, f64, f64, f64) = sqlx::query_as("SELECT balance, gift_balance, used_quota, gift_used_quota FROM users WHERE id = 'refund'").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(extra, (7.5, 0.0, 3.0, 1.5));
    assert_eq!(refund, (9.0, 1.0, 1.0, 0.5));
    super::log::refund_settled_merchant_wallet(&mut tx, "extra", 3.0, 1.5).await.unwrap();
    let restored: (f64, f64, f64, f64) = sqlx::query_as("SELECT balance, gift_balance, used_quota, gift_used_quota FROM users WHERE id = 'extra'").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(restored, (9.0, 1.5, 0.0, 0.0));
    assert!(super::log::refund_settled_merchant_wallet(&mut tx, "extra", 0.000001, 0.0).await.is_err());
    assert!(super::log::refund_settled_merchant_wallet(&mut tx, "huge_used", 0.000001, 0.0).await.is_err());
    tx.rollback().await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_prepayment_freezes_snapshot_and_reuses_it_under_race() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).connect(&url).await.unwrap();
    let schema = format!("merchant_prepay_{}", ulid::Ulid::new().to_string().to_lowercase());
    sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_ark_settlements (source_log_id BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_cascade_s1_observations (log_id BIGINT NOT NULL, user_id TEXT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_task_poll_claims (log_id BIGINT PRIMARY KEY, attempt_id UUID NOT NULL UNIQUE)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_billing_receipts (log_id BIGINT PRIMARY KEY, state BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    #[cfg(feature = "plugin_comfyui")]
    sqlx::raw_sql(&format!("CREATE TABLE {schema}.comfyui_request_queue (id BIGINT, log_id BIGINT, status TEXT NOT NULL DEFAULT 'queued', error_message TEXT, finished_at TIMESTAMPTZ, created_at TIMESTAMPTZ NOT NULL DEFAULT now() - interval '11 minutes', mc_accept_guard_version BIGINT NOT NULL DEFAULT 0, mc_submit_guard_version BIGINT NOT NULL DEFAULT 0, mc_submit_started BIGINT NOT NULL DEFAULT 0, mc_submit_token UUID, prompt_id TEXT, mc_delivery_review BIGINT NOT NULL DEFAULT 0, mc_audit_submit_started BIGINT NOT NULL DEFAULT 0); CREATE TABLE {schema}.comfyui_jobs (queue_id BIGINT, log_id BIGINT, task_id TEXT NOT NULL DEFAULT '', output_url TEXT, content_audit_task_id TEXT NOT NULL DEFAULT ''); CREATE TABLE {schema}.mc_comfy_manual_recoveries (log_id BIGINT PRIMARY KEY, queue_id BIGINT NOT NULL UNIQUE, merchant_id BIGINT NOT NULL, actor TEXT NOT NULL, charge DOUBLE PRECISION NOT NULL, gift_paid DOUBLE PRECISION NOT NULL, source TEXT NOT NULL DEFAULT 'manual', created_at TIMESTAMPTZ NOT NULL DEFAULT now())")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.users (id TEXT PRIMARY KEY, balance DOUBLE PRECISION NOT NULL, gift_balance DOUBLE PRECISION NOT NULL, credit_limit DOUBLE PRECISION NOT NULL, merchant_id BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.logs (id BIGINT PRIMARY KEY, user_id TEXT NOT NULL, merchant_id BIGINT NOT NULL DEFAULT 0, team_id BIGINT NOT NULL DEFAULT 0, model_mid TEXT NOT NULL, cost DOUBLE PRECISION NOT NULL DEFAULT 0, pre_deduct_gift DOUBLE PRECISION NOT NULL DEFAULT 0, pre_deduct_voucher DOUBLE PRECISION NOT NULL DEFAULT 0, coupon_deduct DOUBLE PRECISION NOT NULL DEFAULT 0, voucher_count_deduct BIGINT NOT NULL DEFAULT 0, status_code BIGINT NOT NULL DEFAULT 0, is_completed BIGINT NOT NULL DEFAULT 0, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), error_message TEXT, billing_detail TEXT, billing_features TEXT, plugin_tag TEXT, mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0, mc_image_ref_conflict BIGINT NOT NULL DEFAULT 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_merchants (id BIGINT PRIMARY KEY, status BIGINT NOT NULL, cost_discount DOUBLE PRECISION NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.plugins (name TEXT PRIMARY KEY, is_enabled BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.plugins VALUES ('merchant_center', 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.models (id BIGINT PRIMARY KEY, mid TEXT NOT NULL, model_id TEXT NOT NULL, is_active BIGINT NOT NULL, is_listed BIGINT NOT NULL, billing_rule_id BIGINT, pre_deduction DOUBLE PRECISION NOT NULL, site_discount DOUBLE PRECISION NOT NULL, site_discount_enabled BIGINT NOT NULL, discount_schedule TEXT NOT NULL, global_discount DOUBLE PRECISION NOT NULL, global_discount_enabled BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.models VALUES (1, 'model', 'model', 1, 1, 1, 1, 1, 1, '', 1, 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.billing_rules (id BIGINT PRIMARY KEY, name TEXT NOT NULL, billing_type TEXT NOT NULL, prompt_rate DOUBLE PRECISION NOT NULL, completion_rate DOUBLE PRECISION NOT NULL, fixed_rate DOUBLE PRECISION NOT NULL, duration_rate DOUBLE PRECISION NOT NULL, billing_rule TEXT NOT NULL, pricing_tiers TEXT NOT NULL, extended_config TEXT NOT NULL, is_active BIGINT NOT NULL, is_system BIGINT NOT NULL, pid TEXT NOT NULL, created_at TIMESTAMPTZ NOT NULL DEFAULT now(), updated_at TIMESTAMPTZ NOT NULL DEFAULT now())")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.billing_rules (id, name, billing_type, prompt_rate, completion_rate, fixed_rate, duration_rate, billing_rule, pricing_tiers, extended_config, is_active, is_system, pid) VALUES (1, 'rule', 'tokens', 1, 1, 0, 0, '', '{{}}', '{{}}', 1, 0, 'rule')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_pool_models (model_mid TEXT PRIMARY KEY, is_enabled BIGINT NOT NULL, min_ratio DOUBLE PRECISION NOT NULL, max_ratio DOUBLE PRECISION NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_merchant_models (merchant_id BIGINT NOT NULL, model_mid TEXT NOT NULL, ratio DOUBLE PRECISION NOT NULL, is_listed BIGINT NOT NULL)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.users VALUES ('user', 10, 1, 0, 7)")).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("ALTER TABLE {schema}.users ADD COLUMN timezone TEXT DEFAULT 'UTC', ADD COLUMN mc_quota_timezone_revision BIGINT NOT NULL DEFAULT 0, ADD COLUMN is_active BIGINT NOT NULL DEFAULT 1; ALTER TABLE {schema}.logs ADD COLUMN token_id BIGINT DEFAULT 1; CREATE TABLE {schema}.api_tokens (id BIGINT PRIMARY KEY, user_id TEXT NOT NULL, quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1, quota_used DOUBLE PRECISION NOT NULL DEFAULT 0, daily_quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1, daily_quota_used DOUBLE PRECISION NOT NULL DEFAULT 0, weekly_quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1, weekly_quota_used DOUBLE PRECISION NOT NULL DEFAULT 0, monthly_quota_limit DOUBLE PRECISION NOT NULL DEFAULT -1, monthly_quota_used DOUBLE PRECISION NOT NULL DEFAULT 0, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, last_used_at TIMESTAMPTZ, updated_at TIMESTAMPTZ NOT NULL DEFAULT now(), created_at TIMESTAMPTZ NOT NULL DEFAULT now(), token_key TEXT NOT NULL DEFAULT 'test', name TEXT NOT NULL DEFAULT 'test', allowed_models TEXT NOT NULL DEFAULT '[]', allowed_ips TEXT NOT NULL DEFAULT '', rps_limit BIGINT NOT NULL DEFAULT 0, rpm_limit BIGINT NOT NULL DEFAULT 0, expires_at TIMESTAMPTZ, is_active BIGINT NOT NULL DEFAULT 1, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0); CREATE TABLE {schema}.mc_token_quota_reservations (log_id BIGINT PRIMARY KEY, token_id BIGINT NOT NULL, user_id TEXT NOT NULL, merchant_id BIGINT NOT NULL, amount NUMERIC NOT NULL, day TEXT NOT NULL, week TEXT NOT NULL, month TEXT NOT NULL, token_timezone TEXT NOT NULL, timezone_revision BIGINT NOT NULL); INSERT INTO {schema}.api_tokens (id, user_id) VALUES (1, 'user'), (2, 'disabled-user')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid) VALUES (1, 'user', 'model'), (2, 'user', 'model'), (3, 'user', 'model'), (4, 'user', 'model'), (5, 'user', 'model')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_merchants VALUES (7, 1, 1)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_pool_models VALUES ('model', 1, 1, 3)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_merchant_models VALUES (7, 'model', 1.5, 1)")).execute(&pool).await.unwrap();
    let search_path = schema.clone();
    let test_pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(move |conn, _| {
        let sql = format!("SET search_path TO {search_path}");
        Box::pin(async move { sqlx::query(&sql).execute(conn).await?; Ok(()) })
    }).connect(&url).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: test_pool },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    sqlx::query(crate::db::migrations::MERCHANT_SNAPSHOT_EVIDENCE_SQL).execute(&state.db.pool).await.unwrap();
    let model: crate::models::Model = serde_json::from_value(serde_json::json!({
        "id": 1, "mid": "model", "name": "model", "model_id": "model", "original_id": "", "model_id_alias": "", "provider_id": null, "type_id": null,
        "api_provider_id": null, "group_ratios": "{}", "billing_rule_id": 1, "pre_deduction": 1.0, "is_active": 1, "forward_rule_ids": null,
        "enable_log_content": 0, "is_listed": 1, "site_discount": 1.0, "site_discount_enabled": 1, "global_discount": 1.0, "global_discount_enabled": 0,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let cascade_tag = r#"{"cascade":{"resolution":"720p","merchant_pricing":{"resolution":"720p","multiplier":1.5}}}"#;
    sqlx::query(&format!("INSERT INTO {schema}.logs (id,user_id,merchant_id,model_mid,plugin_tag) VALUES (130,'user',7,'model',$1)")).bind(cascade_tag).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(130), false, false, 7, Some(&model)).await.unwrap(), (1.0, 1.5));
    let stored: String = sqlx::query_scalar(&format!("SELECT billing_features FROM {schema}.logs WHERE id = 130")).fetch_one(&pool).await.unwrap();
    let stored: serde_json::Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(stored["locked_cascade_pricing"], serde_json::json!({"resolution":"720p","multiplier":1.5}));
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(130), false, false, 7, Some(&model)).await.unwrap(), (1.0, 1.5));
    assert!(crate::relay::video::verify_merchant_video_cascade_pricing(&state, Some(130), "user", 7, cascade_tag).await.is_ok());
    assert!(state.in_flight_logs.contains_key(&130));
    let changed_tag = r#"{"cascade":{"resolution":"720p","merchant_pricing":{"resolution":"720p","multiplier":2.0}}}"#;
    sqlx::query(&format!("UPDATE {schema}.logs SET plugin_tag = $1 WHERE id = 130")).bind(changed_tag).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(130), false, false, 7, Some(&model)).await.is_err());
    assert!(crate::relay::video::verify_merchant_video_cascade_pricing(&state, Some(130), "user", 7, changed_tag).await.is_err());
    assert!(!state.in_flight_logs.contains_key(&130));
    let reason: String = sqlx::query_scalar(&format!("SELECT error_message FROM {schema}.logs WHERE id = 130")).fetch_one(&pool).await.unwrap();
    assert_eq!(reason, super::MERCHANT_SETTLEMENT_REVIEW_REASON);
    let unchanged: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance,u.gift_balance,l.cost,(SELECT count(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = 130) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id=u.id WHERE l.id=130")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged, (9.5, 0.0, 1.5, 1));
    sqlx::query(&format!("DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id = 130")).execute(&pool).await.unwrap();
    sqlx::query(&format!("DELETE FROM {schema}.logs WHERE id = 130")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance=10,gift_balance=1 WHERE id='user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.users (id, balance, gift_balance, credit_limit, merchant_id) VALUES ('image-user', 10, 1, 0, 7)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.api_tokens (id, user_id) VALUES (3, 'image-user')")).execute(&pool).await.unwrap();
    {
        use chrono::Datelike;
        let old_tz: chrono_tz::Tz = "Pacific/Kiritimati".parse().unwrap();
        let new_tz: chrono_tz::Tz = "Etc/GMT+12".parse().unwrap();
        let now = chrono::Utc::now();
        let old_day = now.with_timezone(&old_tz).weekday().number_from_monday();
        let new_day = now.with_timezone(&new_tz).weekday().number_from_monday();
        assert_ne!(old_day, new_day);
        crate::relay::relay_settings::put_cached_site_timezone(old_tz.name());
        sqlx::query(&format!("INSERT INTO {schema}.settings (key, value) VALUES ('site_settings', $1)"))
            .bind(serde_json::json!({"default_timezone": old_tz.name()}).to_string()).execute(&pool).await.unwrap();
        let config = serde_json::json!({"enable_time_multipliers":true,"time_multipliers":[{"all_day":true,"days":[new_day],"multiplier":2.0}]}).to_string();
        sqlx::query(&format!("UPDATE {schema}.billing_rules SET extended_config = $1 WHERE id = 1")).bind(config).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, token_id) VALUES (23, 'image-user', 'model', 3)")).execute(&pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.settings SET value = $1 WHERE key = 'site_settings'"))
            .bind(serde_json::json!({"default_timezone": new_tz.name()}).to_string()).execute(&mut *writer).await.unwrap();
        let state_for_request = state.clone();
        let model_for_request = model.clone();
        let request = tokio::spawn(async move { super::prepay::pre_deduct(&state_for_request, "image-user", "model", 2.0, Some(23), false, false, 7, Some(&model_for_request)).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT value FROM settings%FOR SHARE%')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        writer.commit().await.unwrap();
        assert_eq!(request.await.unwrap().unwrap(), (1.0, 3.0));
        let frozen: String = sqlx::query_scalar(&format!("SELECT billing_features FROM {schema}.logs WHERE id = 23")).fetch_one(&pool).await.unwrap();
        let frozen: serde_json::Value = serde_json::from_str(&frozen).unwrap();
        assert_eq!(super::prepay::frozen_merchant_rule(&frozen, "model").unwrap().rule.applied_multiplier, 2.0);
        sqlx::query(&format!("DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id = 23")).execute(&pool).await.unwrap();
        sqlx::query(&format!("DELETE FROM {schema}.logs WHERE id = 23")).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 10, gift_balance = 1 WHERE id = 'image-user'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("DELETE FROM {schema}.settings WHERE key = 'site_settings'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, token_id) VALUES (24, 'image-user', 'model', 3)")).execute(&pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.settings (key, value) VALUES ('site_settings', $1)"))
            .bind(serde_json::json!({"default_timezone": new_tz.name()}).to_string()).execute(&mut *writer).await.unwrap();
        let state_for_request = state.clone();
        let model_for_request = model.clone();
        let request = tokio::spawn(async move { super::prepay::pre_deduct(&state_for_request, "image-user", "model", 2.0, Some(24), false, false, 7, Some(&model_for_request)).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'LOCK TABLE settings IN SHARE MODE')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.unwrap();
        writer.commit().await.unwrap();
        assert_eq!(request.await.unwrap().unwrap(), (1.0, 3.0));
        let frozen: String = sqlx::query_scalar(&format!("SELECT billing_features FROM {schema}.logs WHERE id = 24")).fetch_one(&pool).await.unwrap();
        let frozen: serde_json::Value = serde_json::from_str(&frozen).unwrap();
        assert_eq!(super::prepay::frozen_merchant_rule(&frozen, "model").unwrap().rule.applied_multiplier, 2.0);
        sqlx::query(&format!("DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id = 24")).execute(&pool).await.unwrap();
        sqlx::query(&format!("DELETE FROM {schema}.logs WHERE id = 24")).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 10, gift_balance = 1 WHERE id = 'image-user'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.billing_rules SET extended_config = '{{}}' WHERE id = 1")).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.settings SET value = '{{\"default_timezone\":\"UTC\"}}' WHERE key = 'site_settings'")).execute(&pool).await.unwrap();
        crate::relay::relay_settings::put_cached_site_timezone("UTC");
    }
    for (id, name, invalid_config, valid_config, invalid_tiers, valid_tiers) in [
        (17_i64, "vidu_image", r#"{"price_table":{"text|1k":-1}}"#, r#"{"price_table":{"text|1k":1}}"#, "[]", "[]"),
        (18_i64, "image_size_pixel", "{}", "{}", r#"[{"size":"512x512","quality_pricing":true,"rate_low":1}]"#, r#"[{"size":"512x512","rate":1}]"#),
        (19_i64, "image_resolution_io", "{}", "{}", "[]", r#"[{"resolution":"1k","rate":1,"input_rate":0}]"#),
        (20_i64, "image_resolution_io", "{}", "{}", r#"[{"resolution":"1k","rate":1}]"#, r#"[{"resolution":"1k","rate":1,"input_rate":0}]"#),
    ] {
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, token_id) VALUES ($1, 'image-user', 'model', 3)")).bind(id).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.billing_rules SET billing_type = 'requests', billing_rule = $1, extended_config = $2, pricing_tiers = $3 WHERE id = 1"))
            .bind(name).bind(invalid_config).bind(invalid_tiers).execute(&pool).await.unwrap();
        assert!(super::prepay::pre_deduct(&state, "image-user", "model", 2.0, Some(id), false, false, 7, Some(&model)).await.is_err());
        let untouched: (f64, f64, f64, i64, Option<String>, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.mc_quota_reservation_version, l.billing_features, (SELECT count(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = $1) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = $1"))
            .bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(untouched, (10.0, 1.0, 0.0, 0, None, 0));
        sqlx::query(&format!("UPDATE {schema}.billing_rules SET extended_config = $1, pricing_tiers = $2 WHERE id = 1")).bind(valid_config).bind(valid_tiers).execute(&pool).await.unwrap();
        assert_eq!(super::prepay::pre_deduct(&state, "image-user", "model", 2.0, Some(id), false, false, 7, Some(&model)).await.unwrap(), (1.0, 3.0));
        let frozen: (f64, f64, f64, i64, String, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.mc_quota_reservation_version, l.billing_features, (SELECT count(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = $1) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = $1"))
            .bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!((frozen.0, frozen.1, frozen.2, frozen.3, frozen.5), (8.0, 0.0, 3.0, 1, 1));
        let frozen_features: serde_json::Value = serde_json::from_str(&frozen.4).unwrap();
        assert_eq!(super::prepay::frozen_merchant_rule(&frozen_features, "model").unwrap().rule.billing_rule, name);
        if name == "image_resolution_io" {
            let mut invalid_snapshot = frozen_features.clone();
            invalid_snapshot["locked_merchant_rule"]["rule"]["pricing_tiers"] = serde_json::json!(invalid_tiers);
            assert!(super::prepay::frozen_merchant_rule(&invalid_snapshot, "model").is_err());
        }
        sqlx::query(&format!("DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id = $1")).bind(id).execute(&pool).await.unwrap();
        sqlx::query(&format!("DELETE FROM {schema}.logs WHERE id = $1")).bind(id).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 10, gift_balance = 1 WHERE id = 'image-user'")).execute(&pool).await.unwrap();
    }
    for (id, name) in [(21_i64, "tiered"), (22_i64, "doubao_chat")] {
        let invalid = r#"[{"max_prompt_tokens":8,"prompt_rate":1,"completion_rate":2},{"max_prompt_tokens":8,"max_completion_tokens":4,"prompt_rate":9,"completion_rate":2}]"#;
        let valid = r#"[{"max_prompt_tokens":8,"max_completion_tokens":4,"prompt_rate":9,"completion_rate":2},{"max_prompt_tokens":8,"prompt_rate":1,"completion_rate":2}]"#;
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, token_id) VALUES ($1, 'image-user', 'model', 3)")).bind(id).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.billing_rules SET billing_type = 'tokens', billing_rule = $1, extended_config = '{{}}', pricing_tiers = $2 WHERE id = 1"))
            .bind(name).bind(invalid).execute(&pool).await.unwrap();
        assert!(super::prepay::pre_deduct(&state, "image-user", "model", 2.0, Some(id), false, false, 7, Some(&model)).await.is_err());
        let untouched: (f64, f64, f64, i64, Option<String>, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.mc_quota_reservation_version, l.billing_features, (SELECT count(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = $1) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = $1"))
            .bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(untouched, (10.0, 1.0, 0.0, 0, None, 0));
        sqlx::query(&format!("UPDATE {schema}.billing_rules SET pricing_tiers = $1 WHERE id = 1")).bind(valid).execute(&pool).await.unwrap();
        assert_eq!(super::prepay::pre_deduct(&state, "image-user", "model", 2.0, Some(id), false, false, 7, Some(&model)).await.unwrap(), (1.0, 3.0));
        let frozen: String = sqlx::query_scalar(&format!("SELECT billing_features FROM {schema}.logs WHERE id = $1")).bind(id).fetch_one(&pool).await.unwrap();
        let mut frozen: serde_json::Value = serde_json::from_str(&frozen).unwrap();
        assert_eq!(super::prepay::frozen_merchant_rule(&frozen, "model").unwrap().rule.billing_rule, name);
        frozen["locked_merchant_rule"]["rule"]["pricing_tiers"] = serde_json::json!(invalid);
        assert!(super::prepay::frozen_merchant_rule(&frozen, "model").is_err());
        sqlx::query(&format!("DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id = $1")).bind(id).execute(&pool).await.unwrap();
        sqlx::query(&format!("DELETE FROM {schema}.logs WHERE id = $1")).bind(id).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET balance = 10, gift_balance = 1 WHERE id = 'image-user'")).execute(&pool).await.unwrap();
    }
    sqlx::query(&format!("DELETE FROM {schema}.api_tokens WHERE id = 3")).execute(&pool).await.unwrap();
    sqlx::query(&format!("DELETE FROM {schema}.users WHERE id = 'image-user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.billing_rules SET billing_type = 'tokens', billing_rule = '', extended_config = '{{}}', pricing_tiers = '{{}}' WHERE id = 1")).execute(&pool).await.unwrap();
    let (a, b) = tokio::join!(
        super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 7, Some(&model)),
        super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 7, Some(&model)),
    );
    assert_eq!(a.unwrap(), (1.0, 3.0));
    assert_eq!(b.unwrap(), (1.0, 3.0));
    sqlx::query(&format!("UPDATE {schema}.plugins SET is_enabled = 1 WHERE name = 'merchant_center'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_merchant_models SET ratio = 2.0 WHERE merchant_id = 7")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 7, Some(&model)).await.unwrap(), (1.0, 3.0));
    let frozen: (f64, f64, f64, f64, String) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.billing_features FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!((frozen.0, frozen.1, frozen.2, frozen.3), (8.0, 0.0, 3.0, 1.0));
    let features: serde_json::Value = serde_json::from_str(&frozen.4).unwrap();
    assert_eq!(super::prepay::frozen_merchant_snapshot(&features, 7).unwrap().unwrap().ratio, 1.5);
    assert_eq!(super::prepay::frozen_merchant_rule(&features, "model").unwrap().rule.prompt_rate, 1.0);
    sqlx::query(&format!("UPDATE {schema}.logs SET pre_deduct_voucher = 0.5 WHERE id = 1")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 7, Some(&model)).await.is_err());
    let held: f64 = sqlx::query_scalar(&format!("SELECT pre_deduct_voucher FROM {schema}.logs WHERE id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(held, 0.5);
    sqlx::query(&format!("UPDATE {schema}.logs SET pre_deduct_voucher = 0 WHERE id = 1")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET coupon_deduct = 0.5 WHERE id = 2")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(2), false, false, 7, Some(&model)).await.is_err());
    let cards_preserved: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT (SELECT balance FROM {schema}.users WHERE id = 'user'), (SELECT pre_deduct_voucher FROM {schema}.logs WHERE id = 1), cost, coupon_deduct FROM {schema}.logs WHERE id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(cards_preserved, (8.0, 0.0, 0.0, 0.5));
    sqlx::query(&format!("UPDATE {schema}.logs SET coupon_deduct = 0 WHERE id = 2")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 0, Some(&model)).await.is_err());
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, merchant_id) VALUES (100, 'user', 'model', 7)")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(100), false, false, 0, Some(&model)).await.is_err());
    let unchanged: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.merchant_id FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged, (8.0, 0.0, 3.0, 7));
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 7 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.billing_rules SET prompt_rate = 9 WHERE id = 1")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::frozen_merchant_rule(&features, "model").unwrap().rule.prompt_rate, 1.0);
    assert!(super::prepay::frozen_merchant_rule(&features, "other").is_err());
    let mut invalid_type = features.clone();
    invalid_type["locked_merchant_rule"]["rule"]["billing_type"] = serde_json::json!("unknown");
    assert!(super::prepay::frozen_merchant_rule(&invalid_type, "model").is_err());
    let mut invalid_subrule = features.clone();
    invalid_subrule["locked_merchant_rule"]["rule"]["billing_rule"] = serde_json::json!("video_quality");
    assert!(super::prepay::frozen_merchant_rule(&invalid_subrule, "model").is_err());
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 8 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 7, Some(&model)).await.is_err());
    let unchanged_retry: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged_retry, (8.0, 0.0, 3.0, 1.0));
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 7 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 7, Some(&model)).await.unwrap(), (1.0, 3.0));
    sqlx::query(&format!("UPDATE {schema}.plugins SET is_enabled = 0 WHERE name = 'merchant_center'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.users VALUES ('disabled-user', 10, 1, 0, 7)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid) VALUES (10001, 'disabled-user', 'model')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.logs SET token_id = 2 WHERE id = 10001")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "disabled-user", "model", 2.0, Some(10001), false, false, 7, Some(&model)).await.unwrap(), (1.0, 4.0));
    let disabled: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.merchant_id FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 10001")).fetch_one(&pool).await.unwrap();
    assert_eq!(disabled, (7.0, 0.0, 4.0, 7));
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(1), false, false, 7, Some(&model)).await.unwrap(), (1.0, 3.0));
    sqlx::query(&format!("UPDATE {schema}.plugins SET is_enabled = 1 WHERE name = 'merchant_center'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.models SET site_discount = 1.25 WHERE id = 1")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(2), false, false, 7, Some(&model)).await.is_err());
    let unchanged_model: (f64, f64) = sqlx::query_as(&format!("SELECT u.balance, l.cost FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged_model, (8.0, 0.0));
    sqlx::query(&format!("UPDATE {schema}.models SET site_discount = 1 WHERE id = 1")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_merchant_models SET is_listed = 0 WHERE merchant_id = 7")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(2), false, false, 7, Some(&model)).await.is_err());
    let unchanged: (f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.merchant_id FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged, (8.0, 0.0, 0));
    sqlx::query(&format!("UPDATE {schema}.mc_merchant_models SET is_listed = 1 WHERE merchant_id = 7")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 100.0, Some(3), false, false, 7, Some(&model)).await.is_err());
    let insufficient: (f64, f64, i64, Option<String>) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.merchant_id, l.billing_features FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 3")).fetch_one(&pool).await.unwrap();
    assert_eq!(insufficient, (8.0, 0.0, 0, None));
    assert!(super::prepay::pre_deduct(&state, "other", "model", 2.0, Some(4), false, false, 7, Some(&model)).await.is_err());
    let owner: (f64, i64, Option<String>) = sqlx::query_as(&format!("SELECT cost, merchant_id, billing_features FROM {schema}.logs WHERE id = 4")).fetch_one(&pool).await.unwrap();
    assert_eq!(owner, (0.0, 0, None));
    sqlx::query(&format!("UPDATE {schema}.logs SET merchant_id = 7, cost = 2.0, pre_deduct_gift = 3.0, billing_features = $1 WHERE id = 5"))
        .bind(&frozen.4).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(5), false, false, 7, Some(&model)).await.is_err());
    let corrupt: (f64, f64, f64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.pre_deduct_gift FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 5")).fetch_one(&pool).await.unwrap();
    assert_eq!(corrupt, (8.0, 2.0, 3.0));
    // Settle the actual frozen log through the synchronous billing entry, including a duplicate callback.
    sqlx::query(&format!("ALTER TABLE {schema}.users ADD COLUMN uid TEXT, ADD COLUMN referred_by TEXT, ADD COLUMN user_group TEXT, ADD COLUMN commissioned_recharge_left DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN redemption_commission_exempt DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN used_quota DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN gift_used_quota DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN updated_at TIMESTAMPTZ DEFAULT CURRENT_TIMESTAMP")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.user_levels (group_key TEXT, commission_ratio DOUBLE PRECISION, commission_basis TEXT, marketing_enabled BIGINT)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_profit_events (id BIGSERIAL PRIMARY KEY, merchant_id BIGINT NOT NULL, source_log_id BIGINT NOT NULL, state_version BIGINT NOT NULL, source_user_id TEXT, model_mid TEXT NOT NULL, charge DOUBLE PRECISION NOT NULL, base_cost DOUBLE PRECISION NOT NULL, profit DOUBLE PRECISION NOT NULL, event_type TEXT NOT NULL DEFAULT 'sale', UNIQUE (source_log_id, state_version))")).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("CREATE TABLE {schema}.channels (id BIGINT PRIMARY KEY, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0); CREATE TABLE {schema}.channel_configs (id BIGINT PRIMARY KEY, last_reset_day TEXT, last_reset_week TEXT, last_reset_month TEXT, daily_reset_hour BIGINT, daily_reset_minute BIGINT, daily_reset_cooldown_minutes BIGINT, mc_quota_reset_revision BIGINT, mc_total_epoch BIGINT NOT NULL DEFAULT 0, mc_daily_epoch BIGINT NOT NULL DEFAULT 0, mc_weekly_epoch BIGINT NOT NULL DEFAULT 0, mc_monthly_epoch BIGINT NOT NULL DEFAULT 0); CREATE TABLE {schema}.mc_task_quota_period_snapshots (log_id BIGINT PRIMARY KEY, token_id BIGINT NOT NULL, channel_id BIGINT NOT NULL, config_id BIGINT NOT NULL, token_day TEXT, token_week TEXT, token_month TEXT, channel_day TEXT, channel_week TEXT, channel_month TEXT, config_day TEXT, config_week TEXT, config_month TEXT, token_timezone TEXT, site_timezone TEXT, config_reset_hour BIGINT, config_reset_minute BIGINT, config_reset_cooldown BIGINT, token_timezone_revision BIGINT, site_timezone_revision BIGINT, config_reset_revision BIGINT, settlement_origin TEXT NOT NULL DEFAULT 'legacy', token_total_epoch BIGINT, token_daily_epoch BIGINT, token_weekly_epoch BIGINT, token_monthly_epoch BIGINT, channel_total_epoch BIGINT, channel_daily_epoch BIGINT, channel_weekly_epoch BIGINT, channel_monthly_epoch BIGINT, config_total_epoch BIGINT, config_daily_epoch BIGINT, config_weekly_epoch BIGINT, config_monthly_epoch BIGINT)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("ALTER TABLE {schema}.logs ADD COLUMN channel_id BIGINT, ADD COLUMN model TEXT, ADD COLUMN prompt_tokens BIGINT, ADD COLUMN completion_tokens BIGINT, ADD COLUMN cached_tokens BIGINT, ADD COLUMN endpoint TEXT, ADD COLUMN latency_ms BIGINT, ADD COLUMN request_content TEXT, ADD COLUMN response_content TEXT, ADD COLUMN post_response TEXT, ADD COLUMN upstream_url TEXT, ADD COLUMN upstream_req_content TEXT, ADD COLUMN task_id TEXT, ADD COLUMN action_type TEXT, ADD COLUMN billing_pid TEXT, ADD COLUMN channel_config_id BIGINT, ADD COLUMN is_ha BIGINT, ADD COLUMN upstream_request_id TEXT, ADD COLUMN has_video BIGINT, ADD COLUMN merchant_base_cost DOUBLE PRECISION NOT NULL DEFAULT 0, ADD COLUMN merchant_profit DOUBLE PRECISION NOT NULL DEFAULT 0")).execute(&pool).await.unwrap();
    let token: crate::models::ApiToken = serde_json::from_value(serde_json::json!({
        "id": 1, "user_id": "user", "token_key": "", "name": "test", "quota_limit": -1, "quota_used": 0,
        "allowed_models": "[]", "allowed_ips": "[]", "rps_limit": 0, "rpm_limit": 0, "is_active": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z", "only_playground": 0, "only_playground_2026": 0,
        "high_availability": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0
    })).unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let snapshot = super::prepay::frozen_merchant_snapshot(&features, 7).unwrap().unwrap();
    let rule = super::prepay::frozen_merchant_rule(&features, "model").unwrap().rule;
    sqlx::query(&format!("CREATE TABLE {schema}.user_model_vouchers (id BIGINT PRIMARY KEY, user_id TEXT NOT NULL, remaining DOUBLE PRECISION NOT NULL, allowed_models TEXT NOT NULL, credit_discount DOUBLE PRECISION, model_discounts TEXT, status BIGINT NOT NULL, voucher_type TEXT, expires_at TIMESTAMPTZ, redeemed_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.user_model_vouchers (id, user_id, remaining, allowed_models, credit_discount, model_discounts, status) VALUES (1, 'voucher-user', 0.5, '[\"model\"]', 0.5, '{{}}', 1)")).execute(&pool).await.unwrap();
    let mut direct_model = model.clone(); direct_model.site_discount_enabled = 0;
    let mut direct_ctx = UserContext::from_discounts(1.0, 0, None); direct_ctx.user_id = "voucher-user".into(); direct_ctx.has_active_voucher = true;
    let mut direct_rule = rule.clone(); direct_rule.billing_type = "requests".into(); direct_rule.billing_rule = String::new(); direct_rule.fixed_rate = 1.0; direct_rule.applied_multiplier = 1.0; direct_rule.is_multiplier_applied = false;
    let mut direct_features = crate::relay::usage_extractor::ExtractedFeatures::default();
    let (direct_cost, _) = crate::relay::calculate_relay_cost_with_cascade(&state, Some(&direct_model), Some(&mut direct_rule), &channel, &direct_ctx, &crate::relay::usage_extractor::UsageTokens::default(), &mut direct_features, None, "model", "model", None, Some((2.0, "1080p"))).await;
    assert_eq!(direct_cost, 1.5);
    let reported_tokens = crate::relay::usage_extractor::UsageTokens { prompt: 10, completion: 20, ..Default::default() };
    let (with_tokens, _) = crate::relay::calculate_relay_cost_with_cascade(&state, Some(&direct_model), Some(&mut direct_rule), &channel, &direct_ctx, &reported_tokens, &mut direct_features, None, "model", "model", None, Some((2.0, "1080p"))).await;
    assert_eq!(with_tokens, 1.5);
    direct_ctx.has_active_voucher = false;
    direct_rule.billing_type = "duration".into(); direct_rule.billing_rule = "standard".into(); direct_rule.duration_rate = 2.0;
    direct_features.duration_seconds = Some(5.0);
    let (duration_cost, _) = crate::relay::calculate_relay_cost_with_cascade(&state, Some(&direct_model), Some(&mut direct_rule), &channel, &direct_ctx, &reported_tokens, &mut direct_features, None, "model", "model", None, Some((2.0, "1080p"))).await;
    assert_eq!(duration_cost, 20.0);
    let mut changed_rule = rule.clone(); changed_rule.prompt_rate = 9.0; changed_rule.applied_multiplier = 8.0;
    let usage = crate::relay::usage_extractor::UsageTokens { prompt: 1_000_000, ..Default::default() };
    let mut expected_features = crate::relay::usage_extractor::ExtractedFeatures { time_multiplier: Some(rule.applied_multiplier), ..Default::default() };
    let expected_cost = snapshot.compute(Some(&model), Some(&rule), &usage, &expected_features).unwrap().0;
    expected_features.time_multiplier = Some(7.0);
    let mut merchant_ctx = UserContext::from_discounts(1.0, 0, None);
    merchant_ctx.user_id = "user".into(); merchant_ctx.merchant_id = 7;
    let (actual_cost, _) = crate::relay::calculate_relay_cost(&state, Some(&model), Some(&mut changed_rule), &channel, &merchant_ctx, &usage, &mut expected_features, None, "model", "model", Some(1)).await;
    assert_eq!(actual_cost, expected_cost);
    assert_eq!(expected_features.time_multiplier, Some(rule.applied_multiplier));
    for (id, name, tiers) in [
        (15_i64, "image_resolution", r#"[{"resolution":"1k","rate":5,"image_ref_multiplier":1},{"resolution":"2k","rate":2,"image_ref_multiplier":4}]"#),
        (16, "image_resolution_io", r#"[{"resolution":"1k","rate":5,"input_rate":0},{"resolution":"2k","rate":2,"input_rate":10}]"#),
    ] {
        let mut image_snapshot = features.clone();
        image_snapshot["locked_merchant_rule"]["rule"]["billing_type"] = serde_json::json!("requests");
        image_snapshot["locked_merchant_rule"]["rule"]["billing_rule"] = serde_json::json!(name);
        image_snapshot["locked_merchant_rule"]["rule"]["pricing_tiers"] = serde_json::json!(tiers);
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, billing_features) VALUES ($1, 'user', 7, 'model', $2)"))
            .bind(id).bind(image_snapshot.to_string()).execute(&pool).await.unwrap();
        let image_rule = super::prepay::frozen_merchant_rule(&image_snapshot, "model").unwrap().rule;
        let mut actual_features = crate::relay::usage_extractor::ExtractedFeatures { resolution: Some("unknown".into()), has_image_ref: true, image_ref_count: Some(2), image_count: Some(1), ..Default::default() };
        let exact_features = crate::relay::usage_extractor::ExtractedFeatures { resolution: Some("2k".into()), time_multiplier: Some(image_rule.applied_multiplier), ..actual_features.clone() };
        let expected = snapshot.compute(Some(&model), Some(&image_rule), &crate::relay::usage_extractor::UsageTokens::default(), &exact_features).unwrap();
        let (actual, detail) = crate::relay::calculate_relay_cost(&state, Some(&model), Some(&mut changed_rule), &channel, &merchant_ctx, &crate::relay::usage_extractor::UsageTokens::default(), &mut actual_features, None, "model", "model", Some(id)).await;
        let settlement = actual_features.merchant_settlement_price.as_ref().unwrap();
        assert_eq!((actual, settlement.charge, settlement.base_cost), (expected.0, expected.0, expected.1));
        assert_eq!(settlement.rule_snapshot.as_ref(), image_snapshot.get("locked_merchant_rule"));
        assert_eq!(actual_features.resolution.as_deref(), Some("unknown"));
        assert!(detail.contains("请求分辨率unknown未命中"));
        let expected_scaled = snapshot.compute_with_multiplier(Some(&model), Some(&image_rule), &crate::relay::usage_extractor::UsageTokens::default(), &exact_features, 2.0).unwrap();
        let mut scaled_features = crate::relay::usage_extractor::ExtractedFeatures { resolution: Some("unknown".into()), has_image_ref: true, image_ref_count: Some(2), image_count: Some(1), ..Default::default() };
        let (scaled, _) = crate::relay::calculate_relay_cost_with_cascade(&state, Some(&model), Some(&mut changed_rule), &channel, &merchant_ctx, &crate::relay::usage_extractor::UsageTokens::default(), &mut scaled_features, None, "model", "model", Some(id), Some((2.0, "1080p"))).await;
        let scaled_settlement = scaled_features.merchant_settlement_price.as_ref().unwrap();
        assert_eq!((scaled, scaled_settlement.charge, scaled_settlement.base_cost), (expected_scaled.0, expected_scaled.0, expected_scaled.1));
        sqlx::query(&format!("DELETE FROM {schema}.logs WHERE id = $1")).bind(id).execute(&pool).await.unwrap();
    }
    let mut pixel_snapshot = features.clone();
    pixel_snapshot["locked_merchant_rule"]["rule"]["billing_type"] = serde_json::json!("requests");
    pixel_snapshot["locked_merchant_rule"]["rule"]["billing_rule"] = serde_json::json!("image_size_pixel");
    pixel_snapshot["locked_merchant_rule"]["rule"]["pricing_tiers"] = serde_json::json!(r#"[{"size":"512x512","rate":5},{"size":"1024x1024","rate":2,"image_ref_multiplier":4}]"#);
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, billing_features) VALUES (15, 'user', 7, 'model', $1)"))
        .bind(pixel_snapshot.to_string()).execute(&pool).await.unwrap();
    let pixel_rule = super::prepay::frozen_merchant_rule(&pixel_snapshot, "model").unwrap().rule;
    let mut pixel_features = crate::relay::usage_extractor::ExtractedFeatures { size: Some("unknown".into()), has_image_ref: true, image_count: Some(1), ..Default::default() };
    let exact_pixel = crate::relay::usage_extractor::ExtractedFeatures { size: Some("1024x1024".into()), time_multiplier: Some(pixel_rule.applied_multiplier), ..pixel_features.clone() };
    let expected = snapshot.compute(Some(&model), Some(&pixel_rule), &crate::relay::usage_extractor::UsageTokens::default(), &exact_pixel).unwrap();
    let (actual, detail) = crate::relay::calculate_relay_cost(&state, Some(&model), Some(&mut changed_rule), &channel, &merchant_ctx, &crate::relay::usage_extractor::UsageTokens::default(), &mut pixel_features, None, "model", "model", Some(15)).await;
    let settlement = pixel_features.merchant_settlement_price.as_ref().unwrap();
    assert_eq!((actual, settlement.charge, settlement.base_cost), (expected.0, expected.0, expected.1));
    assert_eq!(settlement.rule_snapshot.as_ref(), pixel_snapshot.get("locked_merchant_rule"));
    assert_eq!(pixel_features.size.as_deref(), Some("unknown"));
    assert!(detail.contains("请求图片规格unknown未命中"));
    sqlx::query(&format!("DELETE FROM {schema}.logs WHERE id = 15")).execute(&pool).await.unwrap();
    let mut missing_rule = features.clone(); missing_rule.as_object_mut().unwrap().remove("locked_merchant_rule");
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, billing_features) VALUES (14, 'user', 7, 'model', $1)"))
        .bind(missing_rule.to_string()).execute(&pool).await.unwrap();
    let mut missing_features = crate::relay::usage_extractor::ExtractedFeatures::default();
    let (blocked_cost, _) = crate::relay::calculate_relay_cost(&state, Some(&model), Some(&mut changed_rule), &channel, &merchant_ctx, &usage, &mut missing_features, None, "model", "model", Some(14)).await;
    assert_eq!(blocked_cost, 0.0);
    assert!(missing_features.merchant_settlement_price.is_none());
    let bill = || super::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token, "model", "/v1/chat/completions").category("聊天").db(Some(&model)),
        channel: &channel, log_id: Some(1), usage: Default::default(), cost: 3.0, pre_deducted: 3.0, pre_deduct_gift: 1.0,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: None, upstream_req: None,
        detail: Some("商户结算".into()), features: Some(crate::relay::usage_extractor::ExtractedFeatures {
            locked_merchant: Some(snapshot.clone()), merchant_settlement_price: Some(crate::relay::usage_extractor::MerchantSettlementPrice { charge: 3.0, base_cost: 2.0, rule_snapshot: features.get("locked_merchant_rule").cloned() }), ..Default::default()
        }), time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    sqlx::query(&format!("INSERT INTO {schema}.users (id, balance, gift_balance, credit_limit, merchant_id) VALUES ('direct-frozen', 9, 0.75, 0, 0)")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, status_code, is_completed, billing_detail) VALUES (500, 'direct-frozen', 0, 'model', 1, 0.25, 0, 0, '预扣冻结')")).execute(&pool).await.unwrap();
    let mut direct_token = token.clone();
    direct_token.user_id = "direct-frozen".into();
    let mut stale_direct_failure = bill();
    stale_direct_failure.ctx = crate::relay::ha::HaBillCtx::new(&state, &direct_token, "model", "/v1/chat/completions").category("聊天").db(Some(&model));
    stale_direct_failure.log_id = Some(500); stale_direct_failure.status_code = 500; stale_direct_failure.cost = 0.0;
    stale_direct_failure.pre_deducted = 0.0; stale_direct_failure.pre_deduct_gift = 0.0; stale_direct_failure.features = None;
    assert!(!super::record_and_bill_inner(stale_direct_failure).await);
    // 客户端仍持有流式响应、尾帧尚未到达时，退出 HTTP handler 必须让流水继续等待结算。
    {
        use crate::relay::{ha, join_protected, spawn_protected, ProtectJoin, ProtectOut};
        let mut attempt = ha::HaAttempt::begin(&state, 0, std::time::Instant::now()).await;
        attempt.set_pending(Some(500));
        let receiver = spawn_protected(&state, &attempt, async {
            let chunks = futures::stream::pending::<Result<axum::body::Bytes, std::io::Error>>();
            let body = axum::body::Body::from_stream(chunks);
            Ok(ProtectOut::Live(axum::response::Response::new(body)))
        });
        let ctx = ha::HaBillCtx::new(&state, &direct_token, "model", "/v1/responses");
        let ProtectJoin::Ok(ProtectOut::Live(_response)) =
            join_protected(&mut attempt, receiver, &ctx, &channel, None).await
        else {
            panic!("expected a live response");
        };
        drop(attempt);
        state.relay_drain.wait_idle().await;
    }
    let preserved_direct: (f64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.status_code, l.is_completed FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 500")).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved_direct, (9.0, 0.75, 1.0, 0.25, 0, 0));
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_poll_claims (log_id, attempt_id) VALUES (500, $1)")).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
    assert!(!super::log::close_pending_and_refund_inner(&state, 500, 408, "timeout", "refund", true).await);
    let held_direct: (f64, f64, f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.status_code, l.is_completed FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 500")).fetch_one(&pool).await.unwrap();
    assert_eq!(held_direct, preserved_direct);
    sqlx::query(&format!("DELETE FROM {schema}.mc_task_poll_claims WHERE log_id = 500")).execute(&pool).await.unwrap();
    assert!(super::log::close_pending_and_refund_inner(&state, 500, 408, "timeout", "refund", true).await);
    let mut missing_log = bill();
    missing_log.log_id = None;
    assert!(!super::record_and_bill_inner(missing_log).await);
    let mut missing_features = bill();
    missing_features.log_id = None;
    missing_features.features = None;
    assert!(!super::record_and_bill_inner(missing_features).await);
    let unchanged_without_log: (f64, f64, i64) = sqlx::query_as(&format!("SELECT balance, gift_balance, (SELECT COUNT(*) FROM {schema}.logs) FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged_without_log, (8.0, 0.0, 8));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid) VALUES (104, 'user', 'model')")).execute(&pool).await.unwrap();
    assert!(!super::log::close_pending_and_refund_inner(&state, 104, 408, "timeout", "refund", true).await);
    let old_log_status: i64 = sqlx::query_scalar(&format!("SELECT status_code FROM {schema}.logs WHERE id = 104")).fetch_one(&pool).await.unwrap();
    assert_eq!(old_log_status, 0);
    let zero_prepay = |id| super::prepay::pre_deduct_or_intercept(&state, &token, &channel, "model", 0.0, "/v1/chat/completions", std::time::Instant::now(), 0, "", "", None, Some(id), Some(&model), None, 0);
    for amount in [0.0, 1.0] {
        assert!(super::prepay::pre_deduct_or_intercept(&state, &token, &channel, "model", amount, "/v1/chat/completions", std::time::Instant::now(), 0, "", "", None, None, Some(&model), None, 0).await.is_err());
    }
    let unchanged_missing_log: (f64, f64) = sqlx::query_as(&format!("SELECT balance, gift_balance FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged_missing_log, (8.0, 0.0));
    assert!(zero_prepay(104).await.is_err());
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(zero_prepay(1).await.is_err());
    assert_eq!(zero_prepay(104).await.unwrap(), (0.0, 0.0));
    assert!(zero_prepay(i64::MAX).await.is_err());
    sqlx::query(&format!("UPDATE {schema}.logs SET is_completed = 1 WHERE id = 104")).execute(&pool).await.unwrap();
    assert!(zero_prepay(104).await.is_err());
    sqlx::query(&format!("UPDATE {schema}.logs SET is_completed = 0 WHERE id = 104")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 7 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, merchant_id) VALUES (105, 'user', 'model', 7)")).execute(&pool).await.unwrap();
    let insufficient = super::prepay::pre_deduct_or_intercept(&state, &token, &channel, "model", 1000.0, "/v1/chat/completions", std::time::Instant::now(), 0, "", "", None, Some(105), Some(&model), None, 7).await;
    assert!(matches!(insufficient, Err(crate::error::AppError::PaymentRequired(_))));
    let closed_unfunded: (i64, i64, f64, f64) = sqlx::query_as(&format!("SELECT status_code, is_completed, cost, (SELECT balance FROM {schema}.users WHERE id = 'user') FROM {schema}.logs WHERE id = 105")).fetch_one(&pool).await.unwrap();
    assert_eq!(closed_unfunded, (402, 1, 0.0, 8.0));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, merchant_id) VALUES (106, 'user', 'different', 7)")).execute(&pool).await.unwrap();
    let bad_model = super::prepay::pre_deduct_or_intercept(&state, &token, &channel, "model", 1.0, "/v1/chat/completions", std::time::Instant::now(), 0, "", "", None, Some(106), Some(&model), None, 7).await;
    assert!(matches!(bad_model, Err(crate::error::AppError::Internal(_))));
    let closed_bad_model: (i64, i64, f64) = sqlx::query_as(&format!("SELECT status_code, is_completed, cost FROM {schema}.logs WHERE id = 106")).fetch_one(&pool).await.unwrap();
    assert_eq!(closed_bad_model, (500, 1, 0.0));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, merchant_id, billing_features) VALUES (107, 'user', 'model', 7, NULL), (108, 'user', 'model', 7, $1)"))
        .bind(&frozen.4).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, merchant_id, voucher_count_deduct) VALUES (109, 'user', 'model', 7, 1)")).execute(&pool).await.unwrap();
    let held_channel = 9_000_000_000_103_i64;
    let target = crate::relay::channel_quota::QuotaTarget::Channel(held_channel);
    crate::relay::channel_quota::aggregator().clear_all_for_test(target);
    for log_id in [107, 108, 109] {
        let amount = crate::relay::channel_quota::aggregator().try_reserve_target(target, 4_000_000, "limit", 1_000_000).unwrap();
        crate::relay::channel_quota::bind_pre_log_to_log(log_id, crate::relay::channel_quota::PreLogChannelHold::new_for_test(Some((held_channel, amount)), None));
    }
    for log_id in [107, 108, 109] {
        assert!(matches!(super::prepay::pre_deduct_or_intercept(&state, &token, &channel, "model", f64::NAN, "/v1/chat/completions", std::time::Instant::now(), 0, "", "", None, Some(log_id), Some(&model), None, 7).await, Err(crate::error::AppError::Internal(_))));
    }
    let invalid_amount_status: Vec<(i64, i64)> = sqlx::query_as(&format!("SELECT id, status_code FROM {schema}.logs WHERE id IN (107, 108, 109) ORDER BY id")).fetch_all(&pool).await.unwrap();
    assert_eq!(invalid_amount_status, vec![(107, 500), (108, 0), (109, 0)]);
    assert_eq!(crate::relay::channel_quota::pending_extra_channel_micros(held_channel), 2_000_000);
    crate::relay::channel_quota::release_for_log(Some(108));
    crate::relay::channel_quota::release_for_log(Some(109));
    crate::relay::channel_quota::aggregator().clear_all_for_test(target);
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, merchant_id) VALUES (102, 'user', 'model', 7), (103, 'user', 'model', 8)")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 0.0, Some(102), false, false, 7, Some(&model)).await.unwrap(), (0.0, 0.0));
    assert!(super::prepay::pre_deduct(&state, "user", "model", 0.0, Some(103), false, false, 7, Some(&model)).await.is_err());
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid, merchant_id, billing_features) VALUES (101, 'user', 'model', -1, $1)"))
        .bind(&frozen.4).execute(&pool).await.unwrap();
    let mut invalid_owner = bill();
    invalid_owner.log_id = Some(101);
    invalid_owner.status_code = 500;
    invalid_owner.cost = 0.0;
    invalid_owner.pre_deducted = 0.0;
    invalid_owner.pre_deduct_gift = 0.0;
    invalid_owner.features = None;
    assert!(!super::record_and_bill_inner(invalid_owner).await);
    let invalid_preserved: (i64, i64, f64, String) = sqlx::query_as(&format!("SELECT merchant_id, status_code, cost, billing_features FROM {schema}.logs WHERE id = 101")).fetch_one(&pool).await.unwrap();
    assert_eq!(invalid_preserved, (-1, 0, 0.0, frozen.4.clone()));
    let mut imprecise_cost = bill();
    imprecise_cost.pre_deducted = 3.0000004;
    assert!(!super::record_and_bill_inner(imprecise_cost).await);
    let mut imprecise_gift = bill();
    imprecise_gift.pre_deduct_gift = 1.0000004;
    assert!(!super::record_and_bill_inner(imprecise_gift).await);
    let mut imprecise_charge = bill();
    imprecise_charge.cost = 3.0000004;
    assert!(!super::record_and_bill_inner(imprecise_charge).await);
    let mut invalid_failure = bill();
    invalid_failure.status_code = 500;
    invalid_failure.cost = f64::NAN;
    invalid_failure.features = None;
    assert!(!super::record_and_bill_inner(invalid_failure).await);
    let untouched: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.status_code FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(untouched, (8.0, 0.0, 3.0, 0));
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_poll_claims (log_id, attempt_id) VALUES (1, $1)")).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
    assert!(!super::record_and_bill_inner(bill()).await);
    let still_held: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.status_code FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(still_held, untouched);
    sqlx::query(&format!("DELETE FROM {schema}.mc_task_poll_claims WHERE log_id = 1")).execute(&pool).await.unwrap();
    sqlx::query(&format!("ALTER TABLE {schema}.mc_task_poll_claims RENAME TO mc_task_poll_claims_unavailable")).execute(&pool).await.unwrap();
    assert!(!super::record_and_bill_inner(bill()).await);
    let unavailable: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.status_code FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(unavailable, untouched);
    sqlx::query(&format!("ALTER TABLE {schema}.mc_task_poll_claims_unavailable RENAME TO mc_task_poll_claims")).execute(&pool).await.unwrap();
    let (first, second) = tokio::join!(super::record_and_bill_inner(bill()), super::record_and_bill_inner(bill()));
    assert_ne!(first, second);
    let settled: (f64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.merchant_profit, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 1) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(settled, (8.0, 0.0, 3.0, 2.0, 0.666667, 1));
    let late_channel = 9_000_000_000_105_i64;
    let late_target = crate::relay::channel_quota::QuotaTarget::Channel(late_channel);
    crate::relay::channel_quota::aggregator().clear_all_for_test(late_target);
    let late_hold = crate::relay::channel_quota::aggregator().try_reserve_target(late_target, 2_000_000, "limit", 1_000_000).unwrap();
    crate::relay::channel_quota::bind_pre_log_to_log(1, crate::relay::channel_quota::PreLogChannelHold::new_for_test(Some((late_channel, late_hold)), None));
    assert!(!super::close_pending_and_refund(&state, 1, 500, "late close", "refund").await);
    assert_eq!(crate::relay::channel_quota::pending_extra_channel_micros(late_channel), 1_000_000);
    let mut late_attempt = crate::relay::ha::HaAttempt::begin(&state, 0, std::time::Instant::now()).await;
    late_attempt.set_pending(Some(1));
    let _ = late_attempt.finish(&crate::relay::ha::HaBillCtx::new(&state, &token, "model", "/v1/chat/completions")).await;
    assert_eq!(crate::relay::channel_quota::pending_extra_channel_micros(late_channel), 1_000_000);
    crate::relay::channel_quota::release_for_log(Some(1));
    crate::relay::channel_quota::aggregator().clear_all_for_test(late_target);
    let conversion: (f64, i64) = sqlx::query_as(&format!("SELECT quota_used, (SELECT COUNT(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = 1) FROM {schema}.api_tokens WHERE id = 1")).fetch_one(&pool).await.unwrap();
    assert_eq!(conversion, (3.0, 0));
    sqlx::query(&format!("UPDATE {schema}.mc_merchant_models SET ratio = 1.5 WHERE merchant_id = 7")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 2.0, Some(2), false, false, 7, Some(&model)).await.unwrap(), (0.0, 3.0));
    let mut stale_bill = bill();
    stale_bill.log_id = Some(2);
    stale_bill.pre_deducted = 2.0;
    stale_bill.pre_deduct_gift = 0.0;
    super::record_and_bill_inner(stale_bill).await;
    let still_frozen: (f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.status_code FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(still_frozen, (5.0, 3.0, 0));
    let mut attempt = crate::relay::ha::HaAttempt::begin(&state, 0, std::time::Instant::now()).await;
    attempt.set_pending(Some(2));
    attempt.on_access_err(crate::error::AppError::Internal("商户预扣费金额无效".into()));
    let _ = attempt.finish(&crate::relay::ha::HaBillCtx::new(&state, &token, "model", "/v1/chat/completions")).await;
    let after_finish: (f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.status_code FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(after_finish, (5.0, 3.0, 0));
    // A recovery candidate can become merchant-owned after selection; recheck under the log lock.
    assert!(!super::log::close_pending_and_refund_inner(&state, 2, 408, "timeout", "refund", true).await);
    let after_recovery: (f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.status_code FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(after_recovery, (5.0, 3.0, 0));
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 8 WHERE id = 'user'")).execute(&pool).await.unwrap();
    let mut wrong_owner = bill();
    wrong_owner.log_id = Some(2);
    wrong_owner.pre_deduct_gift = 0.0;
    super::record_and_bill_inner(wrong_owner).await;
    sqlx::query(&format!("UPDATE {schema}.users SET merchant_id = 7 WHERE id = 'user'")).execute(&pool).await.unwrap();
    let still_frozen: (f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.status_code FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(still_frozen, (5.0, 3.0, 0));
    let mut invalid_bill = bill();
    invalid_bill.log_id = Some(2);
    invalid_bill.pre_deduct_gift = 0.0;
    invalid_bill.features.as_mut().unwrap().merchant_settlement_price.as_mut().unwrap().base_cost = 4.0;
    assert!(!super::record_and_bill_inner(invalid_bill).await);
    let rolled_back: (f64, f64, i64, i64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.status_code, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 2) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 2")).fetch_one(&pool).await.unwrap();
    assert_eq!(rolled_back, (5.0, 3.0, 0, 0));
    // An explicit failure refund remains possible after the held case is examined.
    assert!(super::close_pending_and_refund(&state, 2, 500, "failure", "refund").await);
    // Merchant discounts ignore platform floors and remain frozen after repricing.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid) VALUES (6, 'user', 'model')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_merchants SET cost_discount = 0.5 WHERE id = 7")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_pool_models SET min_ratio = 0.4 WHERE model_mid = 'model'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_merchant_models SET ratio = 0.6 WHERE merchant_id = 7")).execute(&pool).await.unwrap();
    let mut scheduled_model = model.clone();
    scheduled_model.site_discount = 0.8;
    scheduled_model.global_discount_enabled = 1;
    scheduled_model.discount_schedule = r#"{"enabled":true,"slots":[{"all_day":true,"days":[1,2,3,4,5,6,7],"site_discount":0.9,"global_discount":1.0}]}"#.into();
    sqlx::query(&format!("UPDATE {schema}.models SET site_discount = $1, discount_schedule = $2, global_discount_enabled = 1 WHERE id = 1"))
        .bind(scheduled_model.site_discount).bind(&scheduled_model.discount_schedule).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(6), false, false, 7, Some(&scheduled_model)).await.unwrap(), (0.0, 0.6));
    let scheduled_features: String = sqlx::query_scalar(&format!("SELECT billing_features FROM {schema}.logs WHERE id = 6")).fetch_one(&pool).await.unwrap();
    let scheduled_features: serde_json::Value = serde_json::from_str(&scheduled_features).unwrap();
    let scheduled_snapshot = super::prepay::frozen_merchant_snapshot(&scheduled_features, 7).unwrap().unwrap();
    assert_eq!((scheduled_snapshot.cost_discount, scheduled_snapshot.ratio), (0.5, 0.6));
    scheduled_model.discount_schedule.clear();
    sqlx::query(&format!("UPDATE {schema}.mc_merchant_models SET ratio = 2.0 WHERE merchant_id = 7")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(6), false, false, 7, Some(&scheduled_model)).await.unwrap(), (0.0, 0.6));
    sqlx::query(&format!("UPDATE {schema}.models SET site_discount = 1, discount_schedule = '', global_discount_enabled = 0 WHERE id = 1")).execute(&pool).await.unwrap();
    let scheduled_wallet: (f64, f64) = sqlx::query_as(&format!("SELECT balance, gift_balance FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(scheduled_wallet, (7.4, 0.0));
    // Merchant prepayment must ignore even stale positive card flags and use the wallet only.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid) VALUES (7, 'user', 'model')")).execute(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(7), true, true, 7, Some(&model)).await.unwrap(), (0.0, 2.0));
    let card_free: (f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.pre_deduct_voucher, l.coupon_deduct FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 7")).fetch_one(&pool).await.unwrap();
    assert_eq!(card_free, (5.4, 2.0, 0.0, 0.0));
    // Subsequent refund cases start from their original independent wallet fixture.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 5.1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, pre_deduct_voucher, billing_features) VALUES (111, 'user', 7, 'model', 1, 0.4, 0, $1), (112, 'user', 7, 'model', 1, 0.4, 0.2, $1)"))
        .bind(&frozen.4).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("UPDATE {schema}.logs SET mc_quota_reservation_version = 1 WHERE id IN (111, 112); INSERT INTO {schema}.mc_token_quota_reservations VALUES (111, 1, 'user', 7, 1, 'd', 'w', 'm', 'UTC', 0), (112, 1, 'user', 7, 1, 'd', 'w', 'm', 'UTC', 0)")).execute(&pool).await.unwrap();
    #[cfg(feature = "plugin_comfyui")]
    {
        let mut billing_hold_token = token.clone();
        billing_hold_token.id = 9_000_000_111;
        billing_hold_token.quota_limit = 1.0;
        billing_hold_token.quota_used = 0.0;
        billing_hold_token.daily_quota_limit = -1.0;
        billing_hold_token.weekly_quota_limit = -1.0;
        billing_hold_token.monthly_quota_limit = -1.0;
        billing_hold_token.usage_limit = -1;
        state.quota_memory.reserve_for_log(&billing_hold_token, 1.0, "UTC", Some(111)).unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.comfyui_request_queue (id, log_id) VALUES (111, 111)")).execute(&pool).await.unwrap();
        let mut uncertain = bill();
        uncertain.log_id = Some(111); uncertain.status_code = 500; uncertain.cost = 0.0; uncertain.pre_deducted = 1.0; uncertain.pre_deduct_gift = 0.4; uncertain.features = None;
        assert!(!super::record_and_bill_inner(uncertain).await);
        assert_eq!(state.quota_memory.remaining_min_quota(&billing_hold_token, "UTC"), Some(0.0));
        state.quota_memory.release_for_log(Some(111));
        let retained: (f64, f64, i64) = sqlx::query_as(&format!("SELECT cost, pre_deduct_gift, is_completed FROM {schema}.logs WHERE id = 111")).fetch_one(&pool).await.unwrap();
        assert_eq!(retained, (1.0, 0.4, 0));
        sqlx::raw_sql(&format!("UPDATE {schema}.comfyui_request_queue SET log_id = NULL WHERE id = 111; INSERT INTO {schema}.comfyui_jobs (queue_id, log_id) VALUES (111, 111)")).execute(&pool).await.unwrap();
        let mut by_job = bill();
        by_job.log_id = Some(111); by_job.status_code = 500; by_job.cost = 0.0; by_job.pre_deducted = 1.0; by_job.pre_deduct_gift = 0.4; by_job.features = None;
        assert!(!super::record_and_bill_inner(by_job).await);
        sqlx::query(&format!("DELETE FROM {schema}.comfyui_request_queue WHERE id = 111")).execute(&pool).await.unwrap();
        let mut orphan = bill();
        orphan.log_id = Some(111); orphan.status_code = 500; orphan.cost = 0.0; orphan.pre_deducted = 1.0; orphan.pre_deduct_gift = 0.4; orphan.features = None;
        assert!(!super::record_and_bill_inner(orphan).await);
        sqlx::query(&format!("DELETE FROM {schema}.comfyui_jobs WHERE log_id = 111")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, pre_deduct_voucher, billing_features, mc_quota_reservation_version) VALUES (113,'user',7,'model',1,0.4,0,$1,1),(114,'user',7,'model',1,0.4,0,$1,1),(115,'user',7,'model',1,0.4,0,$1,1),(116,'user',7,'model',1,0.4,0,$1,1),(117,'user',7,'model',1,0.4,0,$1,1),(118,'user',7,'model',1,0.4,0,$1,1),(119,'user',7,'model',1,0.4,0,$1,1)")).bind(&frozen.4).execute(&pool).await.unwrap();
        sqlx::raw_sql(&format!("INSERT INTO {schema}.mc_token_quota_reservations VALUES (113,1,'user',7,1,'d','w','m','UTC',0),(114,1,'user',7,1,'d','w','m','UTC',0),(115,1,'user',7,2,'d','w','m','UTC',0),(116,1,'user',7,1,'d','w','m','UTC',0),(117,1,'user',7,1,'d','w','m','UTC',0),(118,1,'user',7,1,'d','w','m','UTC',0),(119,1,'user',7,1,'d','w','m','UTC',0); INSERT INTO {schema}.comfyui_request_queue (id, log_id, mc_accept_guard_version, mc_submit_guard_version, mc_submit_started) VALUES (113,113,1,1,0),(114,114,1,1,1),(115,115,1,1,0),(116,116,1,1,0),(117,117,1,1,0),(118,118,1,1,0),(119,119,1,1,0); INSERT INTO {schema}.comfyui_jobs (queue_id, log_id, task_id) VALUES (113,113,'recover-113'),(114,114,'recover-114'),(115,115,'recover-115'),(116,116,'recover-116'),(117,117,'recover-117'),(118,118,'recover-118'),(119,119,'recover-119'); UPDATE {schema}.comfyui_request_queue SET created_at = now() WHERE id = 118; UPDATE {schema}.logs SET is_completed = 1 WHERE id = 119")).execute(&pool).await.unwrap();
        let mut guarded_token = token.clone();
        guarded_token.id = 9_000_000_114;
        guarded_token.quota_limit = 1.0;
        guarded_token.quota_used = 0.0;
        guarded_token.daily_quota_limit = -1.0;
        guarded_token.weekly_quota_limit = -1.0;
        guarded_token.monthly_quota_limit = -1.0;
        guarded_token.usage_limit = -1;
        state.quota_memory.reserve_for_log(&guarded_token, 1.0, "UTC", Some(114)).unwrap();
        state.in_flight_logs.insert(114, std::time::Instant::now());
        assert!(!super::recover_unaccepted_comfy(&state, 114).await);
        assert_eq!(state.quota_memory.remaining_min_quota(&guarded_token, "UTC"), Some(0.0));
        assert!(state.in_flight_logs.contains_key(&114));
        state.quota_memory.release_for_log(Some(114));
        state.in_flight_logs.remove(&114);
        assert!(!super::recover_unaccepted_comfy(&state, 115).await);
        let (first, second) = tokio::join!(super::recover_unaccepted_comfy(&state, 113), super::recover_unaccepted_comfy(&state, 113));
        assert_ne!(first, second);
        let recovered: (i64, f64, f64, String, i64, f64, f64) = sqlx::query_as(&format!("SELECT l.status_code, l.cost, l.pre_deduct_gift, q.status, (SELECT COUNT(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = 113), u.balance, u.gift_balance FROM {schema}.logs l JOIN {schema}.comfyui_request_queue q ON q.log_id = l.id JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 113")).fetch_one(&pool).await.unwrap();
        assert_eq!(recovered, (408, 0.0, 0.0, "cancelled".into(), 0, 5.7, 0.4));
        let auto_audit: (String, String, f64, f64) = sqlx::query_as(&format!("SELECT source, actor, charge, gift_paid FROM {schema}.mc_comfy_manual_recoveries WHERE log_id = 113")).fetch_one(&pool).await.unwrap();
        assert_eq!(auto_audit, ("automatic".into(), "".into(), 1.0, 0.4));
        let mut accepting = pool.begin().await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.logs SET status_code = 200 WHERE id = 116")).execute(&mut *accepting).await.unwrap();
        let recovery_state = state.clone();
        let race = tokio::spawn(async move { super::recover_unaccepted_comfy(&recovery_state, 116).await });
        accepting.commit().await.unwrap();
        assert!(!race.await.unwrap());
        let accepted: (i64, String, f64) = sqlx::query_as(&format!("SELECT l.status_code, q.status, l.cost FROM {schema}.logs l JOIN {schema}.comfyui_request_queue q ON q.log_id = l.id WHERE l.id = 116")).fetch_one(&pool).await.unwrap();
        assert_eq!(accepted, (200, "queued".into(), 1.0));
        assert!(!super::recover_unaccepted_comfy(&state, 118).await);
        assert!(!super::recover_unaccepted_comfy(&state, 119).await);
        let ((), ()) = tokio::join!(crate::api::plugins::comfyui_bridge::test_submit_worker_tick(&state), crate::api::plugins::comfyui_bridge::test_submit_worker_tick(&state));
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let completed: i64 = sqlx::query_scalar(&format!("SELECT is_completed FROM {schema}.logs WHERE id = 117")).fetch_one(&pool).await.unwrap();
                if completed == 1 { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        let scheduled: (i64, String, f64, f64) = sqlx::query_as(&format!("SELECT l.status_code, q.status, u.balance, u.gift_balance FROM {schema}.logs l JOIN {schema}.comfyui_request_queue q ON q.log_id = l.id JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 117")).fetch_one(&pool).await.unwrap();
        assert_eq!(scheduled, (408, "cancelled".into(), 6.3, 0.8));
        let rolled_back: (i64, String, f64) = sqlx::query_as(&format!("SELECT l.status_code, q.status, l.cost FROM {schema}.logs l JOIN {schema}.comfyui_request_queue q ON q.log_id = l.id WHERE l.id = 115")).fetch_one(&pool).await.unwrap();
        assert_eq!(rolled_back, (0, "queued".into(), 1.0));
        let no_audit: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_comfy_manual_recoveries WHERE log_id = 115")).fetch_one(&pool).await.unwrap();
        assert_eq!(no_audit, 0);
        sqlx::raw_sql(&format!("DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id IN (114,115,116,118,119); DELETE FROM {schema}.mc_comfy_manual_recoveries WHERE log_id IN (113,114,115,116,117,118,119); DELETE FROM {schema}.comfyui_jobs WHERE log_id IN (113,114,115,116,117,118,119); DELETE FROM {schema}.comfyui_request_queue WHERE id IN (113,114,115,116,117,118,119); DELETE FROM {schema}.logs WHERE id IN (113,114,115,116,117,118,119); UPDATE {schema}.users SET balance = 5.1, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
        sqlx::raw_sql(&format!("ALTER TABLE {schema}.users ADD COLUMN role TEXT NOT NULL DEFAULT 'user', ADD COLUMN admin_group_id BIGINT; CREATE TABLE {schema}.admin_groups (id BIGINT PRIMARY KEY, permissions TEXT); INSERT INTO {schema}.users (id,balance,gift_balance,credit_limit,merchant_id,role) VALUES ('admin',0,0,0,0,'admin'); UPDATE {schema}.plugins SET is_enabled = 1 WHERE name = 'merchant_center'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, billing_features, mc_quota_reservation_version) VALUES (120,'user',7,'model',1,0.4,$1,1)")).bind(&frozen.4).execute(&pool).await.unwrap();
        sqlx::raw_sql(&format!("INSERT INTO {schema}.mc_token_quota_reservations VALUES (120,1,'user',7,1,'d','w','m','UTC',0); INSERT INTO {schema}.comfyui_request_queue (id,log_id,mc_accept_guard_version,mc_submit_guard_version) VALUES (120,120,1,1); INSERT INTO {schema}.comfyui_jobs (queue_id,log_id,task_id) VALUES (120,120,'manual-120')")).execute(&pool).await.unwrap();
        guarded_token.id = 9_000_000_120;
        state.quota_memory.reserve_for_log(&guarded_token, 1.0, "UTC", Some(120)).unwrap();
        state.in_flight_logs.insert(120, std::time::Instant::now());
        assert!(!super::manual_recover_unaccepted_comfy(&state, 120, 120, "nonadmin").await);
        assert_eq!(state.quota_memory.remaining_min_quota(&guarded_token, "UTC"), Some(0.0));
        assert!(state.in_flight_logs.contains_key(&120));
        state.quota_memory.release_for_log(Some(120));
        state.in_flight_logs.remove(&120);
        let mut disable = pool.begin().await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.plugins SET is_enabled = 0 WHERE name = 'merchant_center'")).execute(&mut *disable).await.unwrap();
        let recovery_state = state.clone();
        let mut recovery = tokio::spawn(async move { super::manual_recover_unaccepted_comfy(&recovery_state, 120, 120, "admin").await });
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut recovery).await.is_err());
        disable.commit().await.unwrap();
        assert!(!recovery.await.unwrap());
        let disabled: (f64, f64, f64, i64, String, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, q.status, (SELECT COUNT(*) FROM {schema}.mc_comfy_manual_recoveries WHERE log_id = 120) FROM {schema}.logs l JOIN {schema}.users u ON u.id = l.user_id JOIN {schema}.comfyui_request_queue q ON q.log_id = l.id WHERE l.id = 120")).fetch_one(&pool).await.unwrap();
        assert_eq!(disabled, (5.1, 0.0, 1.0, 0, "queued".into(), 0));
        sqlx::query(&format!("UPDATE {schema}.plugins SET is_enabled = 1 WHERE name = 'merchant_center'")).execute(&pool).await.unwrap();
        let manual_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let manual_addr = manual_listener.local_addr().unwrap();
        let manual_app = crate::api::plugins::merchant_center::admin_router().layer(axum::Extension(crate::auth::Claims { sub: "admin".into(), username: "admin".into(), role: "admin".into(), exp: usize::MAX, iat: 0, imp_by: None, team_view_team_id: None, team_view_by: None, admin_entry_hash: None })).with_state(state.clone());
        let manual_server = tokio::spawn(async move { axum::serve(manual_listener, manual_app).await.unwrap(); });
        let manual_url = format!("http://{manual_addr}/admin/pending-logs/120/recover-unaccepted-comfy");
        sqlx::query(&format!("UPDATE {schema}.users SET is_active = 0 WHERE id = 'admin'")).execute(&pool).await.unwrap();
        assert_eq!(state.http_client.post(&manual_url).json(&serde_json::json!({"queue_id":"120"})).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
        sqlx::query(&format!("UPDATE {schema}.users SET is_active = 1 WHERE id = 'admin'")).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO {schema}.admin_groups (id,permissions) VALUES (1,$1)")).bind(r#"{"view":["plugin:merchant_center"],"edit":[]}"#).execute(&pool).await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET admin_group_id = 1 WHERE id = 'admin'")).execute(&pool).await.unwrap();
        assert_eq!(state.http_client.post(&manual_url).json(&serde_json::json!({"queue_id":"120"})).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
        sqlx::query(&format!("UPDATE {schema}.users SET admin_group_id = NULL WHERE id = 'admin'")).execute(&pool).await.unwrap();
        assert_eq!(state.http_client.post(&manual_url).json(&serde_json::json!({"queue_id":"999"})).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
        sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, billing_features, mc_quota_reservation_version) VALUES (121,'user',7,'model',1,0.4,$1,1)")).bind(&frozen.4).execute(&pool).await.unwrap();
        sqlx::raw_sql(&format!("INSERT INTO {schema}.mc_token_quota_reservations VALUES (121,1,'user',7,2,'d','w','m','UTC',0); INSERT INTO {schema}.comfyui_request_queue (id,log_id,mc_accept_guard_version,mc_submit_guard_version) VALUES (121,121,1,1); INSERT INTO {schema}.comfyui_jobs (queue_id,log_id,task_id) VALUES (121,121,'manual-121')")).execute(&pool).await.unwrap();
        let invalid_url = format!("http://{manual_addr}/admin/pending-logs/121/recover-unaccepted-comfy");
        assert_eq!(state.http_client.post(&invalid_url).json(&serde_json::json!({"queue_id":"121"})).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
        let rollback: (i64, String, i64) = sqlx::query_as(&format!("SELECT l.status_code, q.status, (SELECT COUNT(*) FROM {schema}.mc_comfy_manual_recoveries WHERE log_id=121) FROM {schema}.logs l JOIN {schema}.comfyui_request_queue q ON q.log_id=l.id WHERE l.id=121")).fetch_one(&pool).await.unwrap();
        assert_eq!(rollback, (0, "queued".into(), 0));
        let (first, second) = tokio::join!(state.http_client.post(&manual_url).json(&serde_json::json!({"queue_id":"120"})).send(), state.http_client.post(&manual_url).json(&serde_json::json!({"queue_id":"120"})).send());
        assert_eq!(first.unwrap().status(), reqwest::StatusCode::OK);
        assert_eq!(second.unwrap().status(), reqwest::StatusCode::OK);
        let manual: (i64, String, i64, f64, f64, f64, f64) = sqlx::query_as(&format!("SELECT l.status_code, a.actor, a.queue_id, a.charge, a.gift_paid, u.balance, u.gift_balance FROM {schema}.logs l JOIN {schema}.mc_comfy_manual_recoveries a ON a.log_id = l.id JOIN {schema}.users u ON u.id = l.user_id WHERE l.id = 120")).fetch_one(&pool).await.unwrap();
        assert_eq!(manual, (408, "admin".into(), 120, 1.0, 0.4, 5.7, 0.4));
        sqlx::query(&format!("INSERT INTO {schema}.mc_comfy_manual_recoveries (log_id,queue_id,merchant_id,actor,charge,gift_paid,source) VALUES (9223372036854775807,9223372036854775807,7,'',1.25,0.25,'automatic')")).execute(&pool).await.unwrap();
        let audit_url = format!("http://{manual_addr}/admin/comfy-unaccepted-recoveries");
        let response = state.http_client.get(&audit_url).query(&[("limit", "1")]).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.headers().get(reqwest::header::CACHE_CONTROL).unwrap(), "private, no-store");
        let page: serde_json::Value = response.json().await.unwrap();
        assert_eq!(page[0]["log_id"], "9223372036854775807");
        assert_eq!(page[0]["source"], "automatic");
        assert_eq!(page[0]["actor"], "");
        assert_eq!(page[0]["charge"], "1.25");
        assert_eq!(page[0]["gift_paid"], "0.25");
        let next: serde_json::Value = state.http_client.get(&audit_url).query(&[("before_id", "9223372036854775807"), ("limit", "1")]).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
        assert_eq!(next[0]["log_id"], "120");
        assert_eq!(next[0]["actor"], "admin");
        assert_eq!(next[0]["source"], "manual");
        let empty: serde_json::Value = state.http_client.get(&audit_url).query(&[("before_id", "120")]).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
        assert!(empty.as_array().unwrap().is_empty());
        assert_eq!(state.http_client.get(&audit_url).query(&[("before_id", "0")]).send().await.unwrap().status(), reqwest::StatusCode::BAD_REQUEST);
        sqlx::query(&format!("INSERT INTO {schema}.mc_comfy_manual_recoveries (log_id, queue_id, merchant_id, actor, charge, gift_paid, source) VALUES (122, 122, 7, 'admin', 1, 0.4, 'manual')")).execute(&pool).await.unwrap();
        let missing_url = format!("http://{manual_addr}/admin/pending-logs/122/recover-unaccepted-comfy");
        assert_eq!(state.http_client.post(&missing_url).json(&serde_json::json!({"queue_id":"122"})).send().await.unwrap().status(), reqwest::StatusCode::OK);
        assert_eq!(state.http_client.post(&missing_url).json(&serde_json::json!({"queue_id":"999"})).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
        let replay_funds: (f64, f64) = sqlx::query_as(&format!("SELECT balance, gift_balance FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
        assert_eq!(replay_funds, (5.7, 0.4));
        let mut revoke = pool.begin().await.unwrap();
        sqlx::query(&format!("UPDATE {schema}.users SET is_active = 0 WHERE id = 'admin'")).execute(&mut *revoke).await.unwrap();
        let audit_client = state.http_client.clone();
        let audit_url_race = audit_url.clone();
        let read = tokio::spawn(async move { audit_client.get(audit_url_race).send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname=current_database() AND wait_event_type='Lock' AND query LIKE 'SELECT role, admin_group_id FROM users%FOR SHARE%')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        revoke.commit().await.unwrap();
        assert_eq!(read.await.unwrap(), reqwest::StatusCode::FORBIDDEN);
        manual_server.abort();
        sqlx::raw_sql(&format!("DELETE FROM {schema}.mc_comfy_manual_recoveries WHERE log_id IN (120,121,9223372036854775807); DELETE FROM {schema}.mc_token_quota_reservations WHERE log_id = 121; DELETE FROM {schema}.comfyui_jobs WHERE log_id IN (120,121); DELETE FROM {schema}.comfyui_request_queue WHERE id IN (120,121); DELETE FROM {schema}.logs WHERE id IN (120,121); UPDATE {schema}.users SET balance = 5.1, gift_balance = 0 WHERE id = 'user'; UPDATE {schema}.plugins SET is_enabled = 0 WHERE name = 'merchant_center'")).execute(&pool).await.unwrap();
    }
    sqlx::query(&format!("INSERT INTO {schema}.mc_task_poll_claims (log_id, attempt_id) VALUES (111, $1)")).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
    let mut claimed_failure = bill();
    claimed_failure.log_id = Some(111); claimed_failure.status_code = 500; claimed_failure.cost = 0.0; claimed_failure.pre_deducted = 1.0; claimed_failure.pre_deduct_gift = 0.4; claimed_failure.features = None;
    assert!(!super::record_and_bill_inner(claimed_failure).await);
    let held: (f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.status_code, l.pre_deduct_gift FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 111")).fetch_one(&pool).await.unwrap();
    assert_eq!(held, (5.1, 0.0, 0, 0.4));
    sqlx::query(&format!("DELETE FROM {schema}.mc_task_poll_claims WHERE log_id = 111")).execute(&pool).await.unwrap();
    let mut failed = bill();
    failed.log_id = Some(111); failed.status_code = 500; failed.cost = 0.0; failed.pre_deducted = 1.0; failed.pre_deduct_gift = 0.4; failed.features = None;
    assert!(super::record_and_bill_inner(failed).await);
    let refunded: (f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.pre_deduct_gift, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 111) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 111")).fetch_one(&pool).await.unwrap();
    assert_eq!(refunded, (5.7, 0.4, 0.0, 0));
    let failed_hold: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = 111")).fetch_one(&pool).await.unwrap();
    assert_eq!(failed_hold, 0);
    let mut invalid_failed = bill();
    invalid_failed.log_id = Some(112); invalid_failed.status_code = 500; invalid_failed.cost = 0.0; invalid_failed.pre_deducted = 1.0; invalid_failed.pre_deduct_gift = 0.4; invalid_failed.features = None;
    assert!(!super::record_and_bill_inner(invalid_failed).await);
    let preserved: (f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.status_code, l.pre_deduct_voucher FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 112")).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved, (5.7, 0.4, 0, 0.2));
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 5.1, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid) VALUES (110, 'user', 'model')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 1000000000000, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 0.000001, Some(110), false, false, 7, Some(&model)).await.is_err());
    let precise: (f64, f64, i64, Option<String>) = sqlx::query_as(&format!("SELECT u.balance, l.cost, l.merchant_id, l.billing_features FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 110")).fetch_one(&pool).await.unwrap();
    assert_eq!(precise, (1_000_000_000_000.0, 0.0, 0, None));
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 5.1 WHERE id = 'user'")).execute(&pool).await.unwrap();
    // Disabled resale pools and suspended merchants must not fall back to platform pricing.
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, model_mid) VALUES (8, 'user', 'model'), (9, 'user', 'model')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_pool_models SET is_enabled = 0 WHERE model_mid = 'model'")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(8), false, false, 7, Some(&model)).await.is_err());
    sqlx::query(&format!("UPDATE {schema}.mc_pool_models SET is_enabled = 1 WHERE model_mid = 'model'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("UPDATE {schema}.mc_merchants SET status = 2 WHERE id = 7")).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "user", "model", 1.0, Some(9), false, false, 7, Some(&model)).await.is_err());
    let blocked: (f64, f64, f64) = sqlx::query_as(&format!("SELECT u.balance, l8.cost, l9.cost FROM {schema}.users u JOIN {schema}.logs l8 ON l8.id = 8 JOIN {schema}.logs l9 ON l9.id = 9 WHERE u.id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(blocked, (5.1, 0.0, 0.0));
    // Partial settlement returns the original cash/gift mix and persists actual gift consumption.
    sqlx::query(&format!("UPDATE {schema}.users SET balance = 8, gift_balance = 0 WHERE id = 'user'")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, billing_features) VALUES (10, 'user', 7, 'model', 3, 1.5, $1)"))
        .bind(&frozen.4).execute(&pool).await.unwrap();
    sqlx::raw_sql(&format!("UPDATE {schema}.logs SET mc_quota_reservation_version = 1 WHERE id = 10; INSERT INTO {schema}.mc_token_quota_reservations VALUES (10, 1, 'user', 7, 3, 'd', 'w', 'm', 'UTC', 0)")).execute(&pool).await.unwrap();
    let mut partial = bill();
    partial.log_id = Some(10);
    partial.cost = 1.5;
    partial.pre_deducted = 3.0;
    partial.pre_deduct_gift = 1.5;
    partial.features.as_mut().unwrap().merchant_settlement_price = Some(crate::relay::usage_extractor::MerchantSettlementPrice { charge: 1.5, base_cost: 1.0, rule_snapshot: features.get("locked_merchant_rule").cloned() });
    super::record_and_bill_inner(partial).await;
    let proportional: (f64, f64, f64, f64, f64, i64) = sqlx::query_as(&format!("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, l.merchant_profit, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 10) FROM {schema}.users u JOIN {schema}.logs l ON l.user_id = u.id WHERE l.id = 10")).fetch_one(&pool).await.unwrap();
    assert_eq!(proportional, (8.75, 0.75, 1.5, 0.75, 0.25, 1));
    let partial_hold: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = 10")).fetch_one(&pool).await.unwrap();
    assert_eq!(partial_hold, 0);
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, pre_deduct_voucher) VALUES (11, 'user', 7, 'model', 'NaN'::double precision, 0, 0), (12, 'user', 7, 'model', 2, 0, 1)")).execute(&pool).await.unwrap();
    assert!(!super::close_pending_and_refund(&state, 11, 500, "error", "退款").await);
    assert!(!super::close_pending_and_refund(&state, 12, 500, "error", "退款").await);
    let unchanged: (i64, f64, f64) = sqlx::query_as(&format!("SELECT (SELECT COUNT(*) FROM {schema}.logs WHERE id IN (11, 12) AND status_code = 0), balance, gift_balance FROM {schema}.users WHERE id = 'user'")).fetch_one(&pool).await.unwrap();
    assert_eq!(unchanged, (2, 8.75, 0.75));
    // The merchant token quota update must not survive a later settlement failure.
    sqlx::query(&format!("INSERT INTO {schema}.api_tokens (id, user_id, quota_used, last_reset_day, last_reset_week, last_reset_month) VALUES (99, 'user', 4.5, '', '', '')")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, token_id, billing_features) VALUES (13, 'user', 7, 'model', 1, 0, 98, $1)")).bind(&frozen.4).execute(&pool).await.unwrap();
    let mut quota_token = token.clone();
    quota_token.id = 99;
    quota_token.quota_limit = 5.0;
    quota_token.quota_used = 4.5;
    quota_token.daily_quota_limit = -1.0;
    quota_token.weekly_quota_limit = -1.0;
    quota_token.monthly_quota_limit = -1.0;
    assert!(state.quota_memory.check_quota(&quota_token, "UTC").is_ok());
    let mut after_commit = quota_token.clone();
    after_commit.quota_used = 7.5;
    assert!(state.quota_memory.check_quota(&after_commit, "UTC").is_ok());
    let mut mismatched_token = bill();
    mismatched_token.ctx = crate::relay::ha::HaBillCtx::new(&state, &quota_token, "model", "/v1/chat/completions").category("聊天").db(Some(&model));
    mismatched_token.log_id = Some(13); mismatched_token.pre_deducted = 1.0; mismatched_token.pre_deduct_gift = 0.0;
    assert!(!super::record_and_bill_inner(mismatched_token).await);
    let preserved_token: (i64, f64, i64) = sqlx::query_as(&format!("SELECT token_id, cost, status_code FROM {schema}.logs WHERE id = 13")).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved_token, (98, 1.0, 0));
    sqlx::query(&format!("UPDATE {schema}.logs SET token_id = 99 WHERE id = 13")).execute(&pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_token_quota_reservations VALUES (13, 99, 'user', 7, 1, 'd', 'w', 'm', 'UTC', 0)")).execute(&pool).await.unwrap();
    let mut invalid_quota_bill = bill();
    invalid_quota_bill.ctx = crate::relay::ha::HaBillCtx::new(&state, &quota_token, "model", "/v1/chat/completions").category("聊天").db(Some(&model));
    invalid_quota_bill.log_id = Some(13);
    invalid_quota_bill.pre_deducted = 1.0;
    invalid_quota_bill.pre_deduct_gift = 0.0;
    invalid_quota_bill.features.as_mut().unwrap().merchant_settlement_price.as_mut().unwrap().base_cost = 4.0;
    super::record_and_bill_inner(invalid_quota_bill).await;
    let quota: f64 = sqlx::query_scalar(&format!("SELECT quota_used FROM {schema}.api_tokens WHERE id = 99")).fetch_one(&pool).await.unwrap();
    assert_eq!(quota, 4.5);
    let preserved_hold: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {schema}.mc_token_quota_reservations WHERE log_id = 13")).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved_hold, 1);
    assert!(state.quota_memory.check_quota(&quota_token, "UTC").is_ok());
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, billing_features) VALUES (15, 'user', 7, 'model', 3, 1, $1)"))
        .bind(&frozen.4).execute(&pool).await.unwrap();
    let before_legacy: f64 = sqlx::query_scalar(&format!("SELECT quota_used FROM {schema}.api_tokens WHERE id = 1")).fetch_one(&pool).await.unwrap();
    let mut legacy_bill = bill();
    legacy_bill.log_id = Some(15);
    assert!(Box::pin(super::record_and_bill_inner(legacy_bill)).await);
    let legacy_settled: (i64, f64, i64) = sqlx::query_as(&format!("SELECT l.status_code, t.quota_used, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 15) FROM {schema}.logs l JOIN {schema}.api_tokens t ON t.id = l.token_id WHERE l.id = 15")).fetch_one(&pool).await.unwrap();
    assert_eq!(legacy_settled, (200, before_legacy + 3.0, 1));
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, token_id, billing_features) VALUES (16, 'user', 7, 'model', 3, 0, NULL, $1)"))
        .bind(&frozen.4).execute(&pool).await.unwrap();
    let mut no_token = token.clone();
    no_token.id = 0;
    let mut legacy_no_token = bill();
    legacy_no_token.ctx = crate::relay::ha::HaBillCtx::new(&state, &no_token, "model", "/v1/chat/completions").category("聊天").db(Some(&model));
    legacy_no_token.log_id = Some(16);
    legacy_no_token.pre_deduct_gift = 0.0;
    assert!(Box::pin(super::record_and_bill_inner(legacy_no_token)).await);
    let status: (i64, i64) = sqlx::query_as(&format!("SELECT status_code, (SELECT COUNT(*) FROM {schema}.mc_profit_events WHERE source_log_id = 16) FROM {schema}.logs WHERE id = 16")).fetch_one(&pool).await.unwrap();
    assert_eq!(status, (200, 1));
    state.db.pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&pool).await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires an isolated PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
async fn merchant_pending_refund_is_atomic_under_race() {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an isolated test database URL");
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).connect(&url).await.unwrap();
    let db = crate::db::Database { pool };
    let schema = format!("merchant_pending_{}", ulid::Ulid::new().to_string().to_lowercase());
    sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_ark_settlements (source_log_id BIGINT NOT NULL)")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_cascade_s1_observations (log_id BIGINT NOT NULL, user_id TEXT NOT NULL)")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.logs (id BIGINT PRIMARY KEY, user_id TEXT NOT NULL, merchant_id BIGINT NOT NULL, model_mid TEXT NOT NULL, cost DOUBLE PRECISION NOT NULL, pre_deduct_gift DOUBLE PRECISION NOT NULL, pre_deduct_voucher DOUBLE PRECISION NOT NULL DEFAULT 0, coupon_deduct DOUBLE PRECISION NOT NULL DEFAULT 0, voucher_count_deduct BIGINT NOT NULL DEFAULT 0, team_id BIGINT NOT NULL DEFAULT 0, merchant_base_cost DOUBLE PRECISION NOT NULL, merchant_profit DOUBLE PRECISION NOT NULL, status_code BIGINT NOT NULL)")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.users (id TEXT PRIMARY KEY, balance DOUBLE PRECISION NOT NULL, gift_balance DOUBLE PRECISION NOT NULL, updated_at TIMESTAMPTZ NOT NULL DEFAULT CURRENT_TIMESTAMP)")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("CREATE TABLE {schema}.mc_profit_events (id BIGSERIAL PRIMARY KEY, merchant_id BIGINT NOT NULL, source_log_id BIGINT NOT NULL, state_version BIGINT NOT NULL, source_user_id TEXT, model_mid TEXT NOT NULL, charge DOUBLE PRECISION NOT NULL, base_cost DOUBLE PRECISION NOT NULL, profit DOUBLE PRECISION NOT NULL, event_type TEXT NOT NULL DEFAULT 'sale', UNIQUE (source_log_id, state_version))")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.logs (id, user_id, merchant_id, model_mid, cost, pre_deduct_gift, pre_deduct_voucher, coupon_deduct, merchant_base_cost, merchant_profit, status_code) VALUES (2, 'user', 1, 'model', 2.0, 0.5, 0.0, 0.0, 1.0, 0.5, 0)")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.users (id, balance, gift_balance) VALUES ('user', 8.0, 0.0)")).execute(&db.pool).await.unwrap();
    sqlx::query(&format!("INSERT INTO {schema}.mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit) VALUES (1, 2, 1, 'model', 2.0, 1.0, 0.5)")).execute(&db.pool).await.unwrap();

    async fn refund(db: &crate::db::Database, schema: &str, rollback: bool) -> Result<bool, sqlx::Error> {
        let mut tx = db.pool.begin().await?;
        sqlx::query(&format!("SET LOCAL search_path TO {schema}")).execute(&mut *tx).await?;
        let Some((user, cost, gift, _, _, _, _, _)) = super::lock_pending_prepay(db, &mut tx, 2).await? else { return Ok(false) };
        sqlx::query("UPDATE logs SET status_code = 500, cost = 0, pre_deduct_gift = 0 WHERE id = 2 AND status_code = 0").execute(&mut *tx).await?;
        crate::api::plugins::merchant_center::profits::reverse_log_profit(&mut tx, 2).await
            .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        super::refund_wallet_sql(&mut *tx, &user, cost, gift, 0.0).await?;
        if rollback { tx.rollback().await?; } else { tx.commit().await?; }
        Ok(true)
    }
    assert!(refund(&db, &schema, true).await.unwrap());
    let before: (i64, f64, i64) = sqlx::query_as(&format!("SELECT status_code, (SELECT balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events) FROM {schema}.logs WHERE id = 2")).fetch_one(&db.pool).await.unwrap();
    assert_eq!(before, (0, 8.0, 1));
    let (a, b) = tokio::join!(refund(&db, &schema, false), refund(&db, &schema, false));
    assert_ne!(a.unwrap(), b.unwrap());
    let after: (i64, f64, f64, f64, i64, f64) = sqlx::query_as(&format!("SELECT status_code, cost, (SELECT balance FROM {schema}.users), (SELECT gift_balance FROM {schema}.users), (SELECT COUNT(*) FROM {schema}.mc_profit_events), (SELECT SUM(profit) FROM {schema}.mc_profit_events) FROM {schema}.logs WHERE id = 2")).fetch_one(&db.pool).await.unwrap();
    assert_eq!(after, (500, 0.0, 9.5, 0.5, 2, 0.0));
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&db.pool).await.unwrap();
}

#[test]
fn test_infer_error_status_code_accuracy() {
    // 1. 素材转换与下载失败（应归为客户端 400 错误，杜绝误判为 429）
    let user_err = "素材转换失败: [Failed to download media] tos: request error: Message=tos: read body err:context deadline exceeded";
    assert_eq!(infer_error_status_code_from_str(user_err), 400);

    // 2. 纯网络超时（应归为 504 网关超时，杜绝误判为 429）
    let timeout_err = "tos: request error: Message=tos: read body err:context deadline exceeded";
    assert_eq!(infer_error_status_code_from_str(timeout_err), 504);

    // 3. 真实限流（必须 100% 保持识别为 429）
    assert_eq!(infer_error_status_code_from_str("rate limit exceeded"), 429);
    assert_eq!(infer_error_status_code_from_str("too many requests"), 429);
    assert_eq!(infer_error_status_code_from_str("触发并发限制，请稍后重试"), 429);
    assert_eq!(infer_error_status_code_from_str("quota exceeded for this model"), 429);
    assert_eq!(infer_error_status_code_from_str("API rate throttled"), 429);

    // 4. 欠费/余额不足（402）
    assert_eq!(infer_error_status_code_from_str("insufficient_quota"), 402);
    assert_eq!(infer_error_status_code_from_str("账户余额不足，请充值"), 402);

    // 5. 鉴权失败（401）
    assert_eq!(infer_error_status_code_from_str("Incorrect API key provided"), 401);

    // 6. 权限不足（403）
    assert_eq!(infer_error_status_code_from_str("Access denied for current resource"), 403);

    // 7. 内容风控（400）
    assert_eq!(infer_error_status_code_from_str("content sensitive policy violation"), 400);
    assert_eq!(infer_error_status_code_from_str("Upstream HTTP error 404"), 404);
    assert_eq!(infer_error_status_code_from_str("渠道返回错误状态码: 404"), 404);

    // 8. 显式带有数字 code 的 JSON（优先采用数字 code）
    let json_400 = serde_json::json!({
        "error": {
            "code": "400",
            "message": "素材转换失败: context deadline exceeded"
        }
    });
    assert_eq!(infer_error_status_code(&json_400), 400);

    let json_429 = serde_json::json!({
        "error": {
            "code": "429",
            "message": "Too Many Requests"
        }
    });
    assert_eq!(infer_error_status_code(&json_429), 429);

    // 9. 阿里百炼/DashScope 异步任务失败与 degenerate 文本（必须为 400，杜绝误判为 429）
    let dashscope_degenerate_json = serde_json::json!({
        "output": {
            "task_id": "0f9774f7",
            "task_status": "FAILED",
            "code": "InvalidParameter",
            "message": "Input Video url https://oss.aliyun.com/sample.mp4 contains degenerate frame timestamps"
        }
    });
    assert_eq!(infer_error_status_code(&dashscope_degenerate_json), 400);

    // 10. 请求尺寸/载荷超限与非限流错误（必须为 400，杜绝单单词 limit 误判为 429）
    let request_size_err = serde_json::json!({
        "error": {
            "code": "RequestSizeLimitExceeded",
            "message": "Your current request size 12617068B exceeds the maximum allowed limit 10485760B.",
            "type": "upstream_error"
        }
    });
    assert_eq!(infer_error_status_code(&request_size_err), 400);
    assert_eq!(
        infer_error_status_code_from_str("Your current request size 12617068B exceeds the maximum allowed limit 10485760B."),
        400
    );
    // 音视频采样率与帧率不支持（必须为 400，杜绝单单词 rate 误判为 429）
    let sample_rate_err = serde_json::json!({
        "error": {
            "code": "UnsupportedSampleRate",
            "message": "Sample rate 96000 is not supported"
        }
    });
    assert_eq!(infer_error_status_code(&sample_rate_err), 400);
    assert_eq!(
        infer_error_status_code_from_str("Input Video url contains degenerate frame timestamps"),
        400
    );

    // 11. 火山方舟标准码 InternalServiceError（即便 message 为中文/已脱敏文本，仍须稳定归类为 500）
    let volc_internal_err = serde_json::json!({
        "status": "failed",
        "error": {
            "code": "InternalServiceError",
            "message": "生成失败"
        }
    });
    assert_eq!(classify_error_code("InternalServiceError"), Some(500));
    assert_eq!(infer_error_status_code(&volc_internal_err), 500);

    // 12. 上游素材接口错误需原值保留真实 HTTP 状态码（优先于上游旧体透出的 code="400"）
    let asset_404 = "创建上游素材组失败: 上游素材接口错误: 404 - The asset service is not available in this group";
    assert_eq!(infer_error_status_code_from_str(asset_404), 404);
    let wrapped_asset_404 = serde_json::json!({
        "status": "failed",
        "error": {
            "code": "400",
            "message": asset_404
        }
    });
    assert_eq!(infer_error_status_code(&wrapped_asset_404), 404);
    assert_eq!(infer_error_status_code_from_str("上游素材接口错误: 502 - bad gateway"), 502);
}

#[test]
fn test_upstream_fail_passthrough() {
    let raw_vidu_err = r#"{"code":40001,"message":"invalid parameters","detail":"image prompt required"}"#;

    // 1. 官方原生路由：原始错误体 100% 原样透传，严禁转为 OpenAI 格式
    let err_official = upstream_fail(400, raw_vidu_err, None, "/ent/v2/img2video");
    match &err_official {
        crate::error::AppError::UpstreamHttpError(status, msg, _) => {
            assert_eq!(*status, 400);
            assert_eq!(msg, raw_vidu_err);
            assert!(!msg.contains("\"type\":\"upstream_error\""));
        }
        _ => panic!("Expected UpstreamHttpError"),
    }
    // 验证进入 IntoResponse 后，输出的 JSON 就是原样 Vidu 错误
    use axum::response::IntoResponse;
    let resp = err_official.into_response();
    assert_eq!(resp.status().as_u16(), 400);

    // 1.1 复合路由测试（含 upstream_path，如 /ent/v2/img2video|/ent/v2/img2video）
    let err_composite = upstream_fail(400, raw_vidu_err, None, "/ent/v2/img2video|/ent/v2/img2video");
    match err_composite {
        crate::error::AppError::UpstreamHttpError(status, msg, _) => {
            assert_eq!(status, 400);
            assert_eq!(msg, raw_vidu_err);
        }
        _ => panic!("Expected UpstreamHttpError"),
    }

    // 2. OpenAI 兼容路由：错误体转换为 OpenAI 标准 {"error": {...}}
    let err_openai = upstream_fail(400, raw_vidu_err, None, "/v1/video/generations");
    match err_openai {
        crate::error::AppError::UpstreamHttpError(status, msg, _) => {
            assert_eq!(status, 400);
            let v: serde_json::Value = serde_json::from_str(&msg).unwrap();
            assert!(v.get("error").is_some());
            assert_eq!(v["error"]["code"], "40001");
            assert_eq!(v["error"]["message"], "image prompt required");
        }
        _ => panic!("Expected UpstreamHttpError"),
    }
}

#[test]
fn test_replace_upstream_model_in_error_precision() {
    // 1. 精确映射 + 带日期版本号剥离：保留 Request id 与其余参数原文
    let err1 = r#"the parameter duration specified in the request is not valid for model doubao-seedance-2-0-fast in t2v; received: "1" Request id: 02170000000000000000000000000000000000000000000000009"#;
    let out1 = replace_upstream_model_in_error(
        err1,
        "custom-video-2-0-pro-261101-c2",
        Some("doubao-seedance-2-0-fast-260128"),
    );
    assert_eq!(
        out1,
        r#"the parameter duration specified in the request is not valid for model custom-video-2-0-pro-261101-c2 in t2v; received: "1" Request id: 02170000000000000000000000000000000000000000000000009"#
    );

    // 1.1 快返任务查询场景：请求 fast-260128，映射 mini-260128，上游报错去日期吐 mini
    let err1_mini = r#"{"id":"cgt-1","model":"doubao-seedance-2-0-fast-260128","status":"failed","error":{"code":"400","message":"the parameter duration specified in the request is not valid for model doubao-seedance-2-0-mini in t2v; received: \"1\""}}"#;
    let out1_mini = replace_upstream_model_in_error(
        err1_mini,
        "doubao-seedance-2-0-fast-260128",
        Some("doubao-seedance-2-0-mini-260128"),
    );
    let v1_mini: serde_json::Value = serde_json::from_str(&out1_mini).unwrap();
    assert_eq!(
        v1_mini["error"]["message"],
        r#"the parameter duration specified in the request is not valid for model doubao-seedance-2-0-fast-260128 in t2v; received: "1""#
    );

    // 2. 紧凑分隔符模式名：由真实 upstream_model 派生，零误伤其它单词
    let err2 = "duration must be 4-30 for seedance2.5flash mode, got 1";
    let out2 = replace_upstream_model_in_error(
        err2,
        "custom-video-2-5-pro-261101-c2",
        Some("doubao-seedance-2-5-flash-260628"),
    );
    assert_eq!(
        out2,
        "duration must be 4-30 for custom-video-2-5-pro-261101-c2 mode, got 1"
    );

    // 3. 未映射 / 同名 / 无关词：严格零改动
    assert_eq!(
        replace_upstream_model_in_error(err2, "custom-video-2-5-pro-261101-c2", None),
        err2
    );
    assert_eq!(
        replace_upstream_model_in_error(err1, "doubao-seedance-2-0-fast", Some("doubao-seedance-2-0-fast")),
        err1
    );
    let no_partial = "invalid parameter for my-gpt-4o-custom or gpt-4o.5 in strict mode";
    assert_eq!(
        replace_upstream_model_in_error(no_partial, "client-model", Some("gpt-4o")),
        no_partial
    );
    // 3.1 常见标点/路径边界（句末句号、冒号、Gemini models/ 前缀）必须正常替换
    assert_eq!(
        replace_upstream_model_in_error(
            "Invalid duration for model doubao-seedance-2-0-fast.",
            "custom-video-2-0-pro",
            Some("doubao-seedance-2-0-fast-260128"),
        ),
        "Invalid duration for model custom-video-2-0-pro."
    );
    assert_eq!(
        replace_upstream_model_in_error(
            "models/gemini-2.5-flash is not found; model:gemini-2.5-flash: unsupported",
            "my-gemini-pro",
            Some("gemini-2.5-flash"),
        ),
        "models/my-gemini-pro is not found; model:my-gemini-pro: unsupported"
    );

    // 4. upstream_fail_with_model：JSON 错误体结构完好，根级 model 与 message 内模型名同步还原
    let raw_json = r#"{"model":"doubao-seedance-2-0-fast","error":{"code":"InvalidParameter","message":"the parameter duration is not valid for model doubao-seedance-2-0-fast"}}"#;
    match upstream_fail_with_model(
        400,
        raw_json,
        None,
        "/api/v3/contents/generations/tasks",
        "artsdance-2-0-pro-261101-c2",
        Some("doubao-seedance-2-0-fast-260128"),
    ) {
        crate::error::AppError::UpstreamHttpError(400, body, _) => {
            let v: serde_json::Value = serde_json::from_str(&body).expect("JSON 结构必须保持合法");
            assert_eq!(v["model"], "artsdance-2-0-pro-261101-c2");
            assert_eq!(
                v["error"]["message"],
                "the parameter duration is not valid for model artsdance-2-0-pro-261101-c2"
            );
        }
        other => panic!("unexpected err: {:?}", other),
    }

    // 5. 从上游请求体零解析提取真实模型 ID
    assert_eq!(
        extract_upstream_model_from_req(r#"{"model":"doubao-seedance-2-0-fast","duration":1}"#).as_deref(),
        Some("doubao-seedance-2-0-fast")
    );
    assert_eq!(
        extract_upstream_model_from_req(r#"{"req_key":"jimeng_t2v_v30"}"#).as_deref(),
        Some("jimeng_t2v_v30")
    );

    // 6. 显式模型语境兜底：关日志(up=None) / 同名上游追加后缀 / 精确映射 / JSON 转义 + 英文词/数字零误伤
    let kling_err = "resolution 480p is only available with draft=true for model kling-4.5-preview-jm";
    assert_eq!(
        replace_upstream_model_in_error(kling_err, "artskling-4.5", None),
        "resolution 480p is only available with draft=true for model artskling-4.5"
    );
    assert_eq!(
        replace_upstream_model_in_error(kling_err, "kling-4.5", Some("kling-4.5")),
        "resolution 480p is only available with draft=true for model kling-4.5"
    );
    assert_eq!(
        replace_upstream_model_in_error(kling_err, "artskling-4.5", Some("kling-4.5-preview-jm")),
        "resolution 480p is only available with draft=true for model artskling-4.5"
    );
    let kling_json = r#"{"model":"kling-4.5-preview-jm","error":{"message":"resolution 480p is only available with draft=true for model \"kling-4.5-preview-jm\""}}"#;
    let out_kling_json = replace_upstream_model_in_error(kling_json, "artskling-4.5", None);
    let vk: serde_json::Value = serde_json::from_str(&out_kling_json).expect("JSON 结构必须保持合法");
    assert_eq!(vk["model"], "artskling-4.5");
    assert_eq!(
        vk["error"]["message"],
        r#"resolution 480p is only available with draft=true for model "artskling-4.5""#
    );
    assert_eq!(
        replace_upstream_model_in_error("unsupported for model flux-pro-ultra", "my-flux", Some("flux-pro")),
        "unsupported for model my-flux"
    );
    assert_eq!(
        replace_upstream_model_in_error("Model kling-4.5-preview-jm is not supported", "artskling-4.5", None),
        "Model artskling-4.5 is not supported"
    );
    let non_model_words = "invalid parameter for model inference; timeout for model 404 or for model 2026-01-01; model is not supported";
    assert_eq!(
        replace_upstream_model_in_error(non_model_words, "artskling-4.5", None),
        non_model_words
    );
}

#[test]
fn test_discount_mask_and_price_floor_clamping() {
    // 1. 兼容旧版枚举与新版位掩码 (16 | mask)
    assert_eq!(normalize_discount_mask(0), DISC_ALL);
    assert_eq!(normalize_discount_mask(1), DISC_USER_MODEL | DISC_GLOBAL);
    assert_eq!(normalize_discount_mask(2), DISC_LEVEL | DISC_USER_MODEL);
    assert_eq!(normalize_discount_mask(DISC_V2_FLAG), 0);
    assert_eq!(
        normalize_discount_mask(DISC_V2_FLAG | DISC_LEVEL | DISC_CHANNEL),
        DISC_LEVEL | DISC_CHANNEL
    );

    // 2. 勾选项最低值匹配与全不选回退 1.0x 原价
    assert_eq!(
        resolve_discount(None, 0.8, Some(0.7), 0.6, DISC_V2_FLAG | DISC_ALL),
        (0.6, "渠道倍率")
    );
    assert_eq!(
        resolve_discount(
            None,
            0.8,
            Some(0.7),
            0.6,
            DISC_V2_FLAG | DISC_LEVEL | DISC_USER_MODEL
        ),
        (0.7, "用户模型折扣")
    );
    assert_eq!(
        resolve_discount(None, 0.8, Some(0.7), 0.6, DISC_V2_FLAG),
        (1.0, "默认倍率")
    );

    // 3. 未建档模型 (None) 默认以 1.0 保底防亏损
    assert_eq!(clamp_discount_floor(0.6, None), Some(1.0));
    assert_eq!(clamp_discount_floor(1.0, None), None);

    // 4. 全站折扣 0 是免费；等级和渠道的 0 仍忽略
    assert_eq!(
        resolve_discount(None, 0.0, None, 0.0, DISC_V2_FLAG | DISC_LEVEL | DISC_CHANNEL),
        (1.0, "默认倍率")
    );
    let free = discount_model(0.0, 1, 0.0, 1);
    assert_eq!(
        resolve_discount(Some(&free), 0.8, Some(0.7), 0.6, DISC_V2_FLAG | DISC_ALL),
        (0.0, "全站折扣")
    );
    assert_eq!(clamp_discount_floor(0.0, Some(&free)), None);
    let floored = discount_model(0.0, 1, 0.5, 1);
    assert_eq!(clamp_discount_floor(0.0, Some(&floored)), Some(0.5));

    // 5. 聊天模型缓存读取独立折扣：默认开关关闭跟随模型对应限价/折扣，单独开启后按独立倍率生效
    let mut cache_m = discount_model(0.6, 1, 0.5, 1);
    assert_eq!(
        resolve_cache_read_discount(Some(&cache_m), 1.0, None, 1.0, DISC_V2_FLAG | DISC_ALL),
        (0.6, "全站折扣")
    );
    assert_eq!(clamp_cache_read_discount_floor(0.4, Some(&cache_m)), Some(0.5));
    assert_eq!(clamp_cache_read_discount_floor(0.55, Some(&cache_m)), None);
    assert_eq!(
        clamp_cache_read_voucher_discount_floor(0.4, Some(&cache_m)),
        Some(0.5)
    );
    // 开启卡券折扣限价但未单独开启缓存读取卡券限价 -> 跟随 voucher_site_discount (0.4)
    cache_m.voucher_site_discount_enabled = 1;
    cache_m.voucher_site_discount = 0.4;
    assert_eq!(
        clamp_cache_read_voucher_discount_floor(0.35, Some(&cache_m)),
        Some(0.4)
    );
    assert_eq!(
        clamp_cache_read_voucher_discount_floor(0.45, Some(&cache_m)),
        None
    );

    // 单独开启三项缓存读取开关 -> 各自按独立缓存读取倍率生效
    cache_m.cache_read_global_discount_enabled = 1;
    cache_m.cache_read_global_discount = 0.85;
    cache_m.cache_read_site_discount_enabled = 1;
    cache_m.cache_read_site_discount = 0.8;
    cache_m.cache_read_voucher_site_discount_enabled = 1;
    cache_m.cache_read_voucher_site_discount = 0.75;
    assert_eq!(
        resolve_cache_read_discount(Some(&cache_m), 1.0, None, 1.0, DISC_V2_FLAG | DISC_ALL),
        (0.85, "全站折扣")
    );
    assert_eq!(clamp_cache_read_discount_floor(0.7, Some(&cache_m)), Some(0.8));
    assert_eq!(clamp_cache_read_discount_floor(0.85, Some(&cache_m)), None);
    assert_eq!(
        clamp_cache_read_voucher_discount_floor(0.6, Some(&cache_m)),
        Some(0.75)
    );
    assert_eq!(
        clamp_cache_read_voucher_discount_floor(0.8, Some(&cache_m)),
        None
    );
    // 用户单独配置的缓存读取模型折扣参与读缓比对
    assert_eq!(
        resolve_cache_read_discount(Some(&cache_m), 1.0, Some(0.72), 1.0, DISC_V2_FLAG | DISC_ALL),
        (0.72, "用户模型折扣")
    );
}

#[test]
fn test_site_floor_exclusive_discount_mode() {
    let dt_floor = DISC_V2_FLAG | DISC_SITE_FLOOR;

    // 1. 位掩码单选互斥：只要包含 DISC_SITE_FLOOR，其余低 4 位强制忽略；落库值同样收敛
    assert_eq!(normalize_discount_mask(dt_floor), DISC_SITE_FLOOR);
    assert_eq!(normalize_discount_mask(dt_floor | DISC_ALL), DISC_SITE_FLOOR);
    assert_eq!(normalize_stored_discount_type(dt_floor | DISC_ALL), dt_floor);
    assert_eq!(normalize_stored_discount_type(0), 0);
    assert_eq!(normalize_stored_discount_type(1), 1);

    // 2. 开启 API 折扣限价：直接按模型 API 折扣限价计费，忽略等级/用户专属/全站/渠道倍率
    let with_floor = discount_model(0.85, 1, 0.6, 1);
    assert_eq!(
        resolve_discount(Some(&with_floor), 0.3, Some(0.2), 0.4, dt_floor),
        (0.6, "站点折扣限价")
    );
    assert_eq!(clamp_discount_floor(0.6, Some(&with_floor)), None);

    // 活动限价允许 0.0（免费）
    let free_floor = discount_model(0.0, 1, 0.0, 1);
    assert_eq!(
        resolve_discount(Some(&free_floor), 0.8, Some(0.7), 0.9, dt_floor),
        (0.0, "站点折扣限价")
    );

    // 3. 未开启 API 折扣限价：按模型刊例价，有全站打折按全站折扣，无打折按 1.0 原价（不吃等级/用户/渠道）
    let no_floor_with_global = discount_model(0.8, 1, 0.5, 0);
    assert_eq!(
        resolve_discount(Some(&no_floor_with_global), 0.3, Some(0.2), 0.4, dt_floor),
        (0.8, "全站折扣")
    );
    let no_floor_no_global = discount_model(0.8, 0, 0.5, 0);
    assert_eq!(
        resolve_discount(Some(&no_floor_no_global), 0.3, Some(0.2), 0.4, dt_floor),
        (1.0, "默认倍率")
    );
    assert_eq!(
        resolve_discount(None, 0.3, Some(0.2), 0.4, dt_floor),
        (1.0, "默认倍率")
    );

    // 4. 聊天模型缓存读取：开启限价跟随/独立按缓存读取限价，未开限价按缓存读取全站折扣或 1.0 原价
    let mut cache_m = discount_model(0.85, 1, 0.6, 1);
    assert_eq!(
        resolve_cache_read_discount(Some(&cache_m), 0.3, Some(0.2), 0.4, dt_floor),
        (0.6, "站点折扣限价")
    );
    cache_m.cache_read_site_discount_enabled = 1;
    cache_m.cache_read_site_discount = 0.9;
    assert_eq!(
        resolve_cache_read_discount(Some(&cache_m), 0.3, Some(0.2), 0.4, dt_floor),
        (0.9, "站点折扣限价")
    );
    // 关闭 API 折扣限价后，缓存读取回退按全站缓存读取折扣
    cache_m.site_discount_enabled = 0;
    cache_m.cache_read_global_discount_enabled = 1;
    cache_m.cache_read_global_discount = 0.95;
    assert_eq!(
        resolve_cache_read_discount(Some(&cache_m), 0.3, Some(0.2), 0.4, dt_floor),
        (0.95, "全站折扣")
    );
    cache_m.global_discount_enabled = 0;
    assert_eq!(
        resolve_cache_read_discount(Some(&cache_m), 0.3, Some(0.2), 0.4, dt_floor),
        (1.0, "默认倍率")
    );

    // 5. Seedance 2 按分辨率活动限价与回退
    let dt = chrono::NaiveDate::from_ymd_opt(2026, 11, 14)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let mut sd2 = discount_model(0.9, 1, 0.8, 1);
    sd2.discount_schedule = r#"{"enabled":false,"limited":{"enabled":true,"end_at":"2026-12-01 00:00:00","resolution_discounts":{"480p":0.5,"720p":0.7},"resolution_site_discounts":{"480p":0.4,"720p":0.65}}}"#.into();
    let snap = sd2.resolution_discount_snapshot_at(dt, chrono::Weekday::Sat);
    for (tier, expected_floor) in [("480p", 0.4), ("720p", 0.65), ("1080p", 0.8)] {
        let mut priced = sd2.clone();
        let (site, global) = snap.pick(tier);
        priced.site_discount = site;
        priced.global_discount = global;
        assert_eq!(
            resolve_discount(Some(&priced), 0.2, Some(0.2), 0.2, dt_floor),
            (expected_floor, "站点折扣限价")
        );
    }
    // 未开 API 折扣限价时，Seedance 2 按对应分辨率全站限时折扣收费
    sd2.site_discount_enabled = 0;
    let snap_no_floor = sd2.resolution_discount_snapshot_at(dt, chrono::Weekday::Sat);
    for (tier, expected_global) in [("480p", 0.5), ("720p", 0.7), ("1080p", 0.9)] {
        let mut priced = sd2.clone();
        let (site, global) = snap_no_floor.pick(tier);
        priced.site_discount = site;
        priced.global_discount = global;
        assert_eq!(
            resolve_discount(Some(&priced), 0.2, Some(0.2), 0.2, dt_floor),
            (expected_global, "全站折扣")
        );
    }
}

fn discount_model(global: f64, global_on: i64, site: f64, site_on: i64) -> crate::models::Model {
    crate::models::Model {
        id: 1,
        mid: "000001".into(),
        name: "t".into(),
        model_id: "t".into(),
        original_id: String::new(),
        model_id_alias: String::new(),
        provider_id: None,
        type_id: None,
        api_provider_id: None,
        billing_rule_id: None,
        pre_deduction: 1.0,
        is_active: 1,
        forward_rule_ids: None,
        enable_log_content: 0,
        site_discount: site,
        site_discount_enabled: site_on,
        voucher_site_discount: 1.0,
        voucher_site_discount_enabled: 0,
        global_discount: global,
        global_discount_enabled: global_on,
        cache_read_site_discount: 1.0,
        cache_read_site_discount_enabled: 0,
        cache_read_voucher_site_discount: 1.0,
        cache_read_voucher_site_discount_enabled: 0,
        cache_read_global_discount: 1.0,
        cache_read_global_discount_enabled: 0,
        discount_schedule: String::new(),
        cache_hit_policy: String::new(),
        logo: None,
        remark: None,
        description: None,
        feature_attributes: None,
        library_mid: None,
        is_listed: 1,
        listed_count: 0,
        library_kind: None,
        sort_order: 0,
        created_at: crate::time_system::DbTs::default(),
        updated_at: crate::time_system::DbTs::default(),
        last_used_at: None,
        type_name: None,
        tkeapi_sources: Vec::new(),
        plugin_source: None,
        has_channel: None,
    }
}

#[test]
fn test_credit_limit_inflight_gate_available_balance() {
    use crate::models::settings::{InflightCategoryLimit, InflightTier};

    let limit = InflightCategoryLimit {
        enabled: true,
        tiers: vec![
            InflightTier {
                max_available: Some(20.0),
                max_inflight: 1,
            },
            InflightTier {
                max_available: Some(50.0),
                max_inflight: 3,
            },
        ],
    };

    // 1. 钱包充值现金为 0 但信控有 50,000 元的大客户：可用额度 50,000，不命中低余额阶梯，并发放开
    let credit_client_available = 50000.0;
    let inflight_opt = limit.max_inflight(credit_client_available);
    assert_eq!(inflight_opt, None); // 不受低余额门禁限制

    // 2. 真实 0 资产用户（充值 0、赠送 0、信控 0）：可用额度 0.0，命中 < 20 档位，且 <= 0 安全收敛为 1
    let zero_user_available = 0.0;
    let inflight_opt = limit.max_inflight(zero_user_available);
    let resolved_max = match inflight_opt {
        Some(m) if zero_user_available <= 0.0 => m.min(1),
        Some(m) => m,
        None if zero_user_available <= 0.0 => 1,
        None => 0,
    };
    assert_eq!(resolved_max, 1);

    // 3. 欠费穿仓透支用户（即使有信控但透支超过信控，可用额度 < 0）
    let arrears_user_available = -50.0;
    let inflight_opt = limit.max_inflight(arrears_user_available);
    let resolved_max = match inflight_opt {
        Some(m) if arrears_user_available <= 0.0 => m.min(1),
        Some(m) => m,
        None if arrears_user_available <= 0.0 => 1,
        None => 0,
    };
    assert_eq!(resolved_max, 1);

    // 4. 钱包余额为 0 或小额度（5元），但持有 200 元有效卡券/会员面值：有效可用额 > 50 元，不受低余额限制
    let zero_wallet_with_coupon_avail = crate::money::round_money(0.0_f64.max(0.0) + 200.0);
    assert_eq!(limit.max_inflight(zero_wallet_with_coupon_avail), None);
    let small_wallet_with_coupon_avail = crate::money::round_money(5.0_f64.max(0.0) + 200.0);
    assert_eq!(limit.max_inflight(small_wallet_with_coupon_avail), None);

    // 5. 钱包余额 5 元 + 卡券剩余 25 元（合计 30 元，处于 20~50 元档位）：命中 3 路限制，不误落入 < 20 元的 1 路档位
    let mid_tier_with_coupon_avail = crate::money::round_money(5.0_f64.max(0.0) + 25.0);
    assert_eq!(limit.max_inflight(mid_tier_with_coupon_avail), Some(3));
}

#[test]
fn test_extract_request_video_urls_priority_and_short_circuit() {
    // 1. 短路与优先级验证：videos 命中后不提取低优先级残留字段
    let body_with_residual = serde_json::json!({
        "videos": ["https://example.com/v_new.mp4"],
        "video_url": "https://example.com/v_old_residual.mp4"
    });
    let urls = extract_request_video_urls(&body_with_residual, false).unwrap();
    assert_eq!(urls, vec!["https://example.com/v_new.mp4"]);

    // 2. 顶层为空时回退扫描 content 数组
    let body_content = serde_json::json!({
        "content": [
            { "type": "base_video", "url": "https://example.com/content_v.mp4" }
        ]
    });
    let urls_content = extract_request_video_urls(&body_content, false).unwrap();
    assert_eq!(urls_content, vec!["https://example.com/content_v.mp4"]);

    // 3. 顶层为空时回退扫描 messages 上下文
    let body_messages = serde_json::json!({
        "messages": [
            {
                "role": "user",
                "content": [
                    { "type": "video_url", "video_url": { "url": "https://example.com/msg_v.mp4" } }
                ]
            }
        ]
    });
    let urls_msg = extract_request_video_urls(&body_messages, false).unwrap();
    assert_eq!(urls_msg, vec!["https://example.com/msg_v.mp4"]);
    let partial = serde_json::json!({"videos": ["https://example.com/v.mp4", {"unexpected": "video"}]});
    assert!(extract_request_video_urls(&partial, true).is_err());
    assert_eq!(extract_request_video_urls(&partial, false).unwrap(), vec!["https://example.com/v.mp4"]);
    let invalid_messages = serde_json::json!({"messages": [{"content": [{"type": "video_url"}]}]});
    assert!(extract_request_video_urls(&invalid_messages, true).is_err());
    let duplicate = serde_json::json!({"reference_video_urls": ["https://example.com/v.mp4", "https://example.com/v.mp4"]});
    assert_eq!(extract_request_video_urls(&duplicate, true).unwrap().len(), 2);
    assert_eq!(extract_request_video_urls(&duplicate, false).unwrap().len(), 1);
}

#[tokio::test]
async fn merchant_media_probe_rejects_unprobeable_urls() {
    let client = reqwest::Client::new();
    let urls = vec!["data:audio/wav;base64,AA==".to_string()];
    assert!(super::sum_remote_media_duration(&client, &urls, true).await.is_err());
    assert_eq!(super::sum_remote_media_duration(&client, &urls, false).await.unwrap(), 0.0);
    assert_eq!(super::sum_remote_media_duration(&client, &[], true).await.unwrap(), 0.0);
}

#[test]
fn test_extract_request_audio_urls_priority_and_short_circuit() {
    // 短路与优先级：audios 命中后不提取低优先级残留字段
    let body = serde_json::json!({
        "audios": ["https://example.com/a_new.mp3"],
        "audio_url": "https://example.com/a_old.mp3"
    });
    let urls = extract_request_audio_urls(&body, false).unwrap();
    assert_eq!(urls, vec!["https://example.com/a_new.mp3"]);

    // 回退 content 数组
    let body_content = serde_json::json!({
        "content": [
            { "type": "reference_audio", "url": "https://example.com/content_a.mp3" }
        ]
    });
    assert_eq!(
        extract_request_audio_urls(&body_content, false).unwrap(),
        vec!["https://example.com/content_a.mp3"]
    );
    let partial = serde_json::json!({"audios": ["https://example.com/a.mp3", {"unexpected": "audio"}]});
    assert!(extract_request_audio_urls(&partial, true).is_err());
    assert_eq!(extract_request_audio_urls(&partial, false).unwrap(), vec!["https://example.com/a.mp3"]);
    assert!(extract_request_audio_urls(&serde_json::json!({"audios": [null], "audio_url": "https://example.com/a.mp3"}), true).is_err());
    let invalid_content = serde_json::json!({"content": [{"type": "reference_audio", "url": "https://example.com/a.mp3"}, {"type": "reference_audio"}]});
    assert!(extract_request_audio_urls(&invalid_content, true).is_err());
    let duplicate = serde_json::json!({"reference_audio_urls": ["https://example.com/a.mp3", "https://example.com/a.mp3"]});
    assert_eq!(extract_request_audio_urls(&duplicate, true).unwrap().len(), 2);
    assert_eq!(extract_request_audio_urls(&duplicate, false).unwrap().len(), 1);
    let messages = serde_json::json!({"messages": [{"content": [{"type": "reference_audio", "url": "https://example.com/msg.mp3"}]}]});
    assert_eq!(extract_request_audio_urls(&messages, true).unwrap(), vec!["https://example.com/msg.mp3"]);
    assert!(extract_request_audio_urls(&messages, false).unwrap().is_empty());
    let invalid_messages = serde_json::json!({"messages": [{"content": [{"type": "audio_url"}]}]});
    assert!(extract_request_audio_urls(&invalid_messages, true).is_err());
    let mixed = serde_json::json!({"audio_url": "https://example.com/a.mp3", "messages": [{"content": [{"type": "audio", "url": "https://example.com/b.mp3"}]}]});
    assert!(extract_request_audio_urls(&mixed, true).is_err());
    assert_eq!(extract_request_audio_urls(&mixed, false).unwrap(), vec!["https://example.com/a.mp3"]);
    assert_eq!(extract_request_audio_urls(&serde_json::json!({"generate_audio": true}), true).unwrap(), Vec::<String>::new());
}

#[test]
fn merchant_pricing_gate_rejects_invalid_or_unsupported_merchant_identity() {
    let mut ctx = UserContext::from_discounts(1.0, 0, None);
    assert!(require_merchant_pricing(&ctx).is_ok());
    ctx.merchant_id = 1;
    #[cfg(feature = "commercial_plugins")]
    assert!(require_merchant_pricing(&ctx).is_ok());
    #[cfg(not(feature = "commercial_plugins"))]
    assert!(matches!(require_merchant_pricing(&ctx), Err(crate::error::AppError::Forbidden(_))));
    ctx.merchant_id = -1;
    assert!(matches!(require_merchant_pricing(&ctx), Err(crate::error::AppError::Forbidden(_))));
}

#[test]
fn merchant_card_flags_do_not_use_platform_cards() {
    assert_eq!(context::merchant_card_flags(0, true, true), (true, true));
    assert_eq!(context::merchant_card_flags(0, false, true), (false, true));
    assert_eq!(context::merchant_card_flags(7, true, true), (false, false));
    assert_eq!(context::merchant_card_flags(-1, true, true), (false, false));
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_prepayment_reuses_only_valid_owned_snapshots() {
    let features = serde_json::json!({"locked_merchant": {"merchant_id": 7, "ratio": 1.5, "cost_discount": 1.0}});
    let frozen = super::prepay::frozen_merchant_snapshot(&features, 7).unwrap().unwrap();
    assert_eq!(frozen.pre_deduction(10.0).unwrap(), 15.0);
    assert!(super::prepay::frozen_merchant_snapshot(&features, 8).is_err());
    assert!(super::prepay::frozen_merchant_snapshot(&serde_json::json!({}), 7).unwrap().is_none());
    assert!(super::prepay::frozen_merchant_snapshot(&serde_json::json!({"locked_merchant": {"merchant_id": 7, "ratio": 0.5, "cost_discount": 1.0}}), 7).is_err());
    assert!(super::prepay::frozen_merchant_snapshot(&serde_json::json!({"locked_merchant": {"merchant_id": 7}}), 7).is_err());
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn merchant_prepayment_rejects_invalid_frozen_wallet_amounts() {
    use super::prepay::validate_merchant_prepayment;
    assert!(validate_merchant_prepayment(0.0, 0.0).is_ok());
    assert!(validate_merchant_prepayment(2.0, 1.0).is_ok());
    // Normalizing NaN first would turn it into a valid-looking zero prepayment.
    assert_eq!(crate::money::round_money(f64::NAN), 0.0);
    assert!(validate_merchant_prepayment(f64::NAN, 0.0).is_err());
    for (cost, gift) in [(1.0, 2.0), (-1.0, 0.0), (1.0, -1.0), (f64::NAN, 0.0), (1.0, f64::INFINITY), (1e303, 0.0), (1.0000004, 0.0), (1.0, 0.0000004)] {
        assert!(validate_merchant_prepayment(cost, gift).is_err());
    }
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_prepayment_reserves_quota_in_wallet_transaction() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 3) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let second: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    // Pricing is open for positive merchant identities. These route aliases
    // must still enforce the real API-key IP policy before any prepayment.
    let original_ips: String = sqlx::query_scalar("SELECT allowed_ips FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE api_tokens SET last_used_at = now(), allowed_ips = '192.0.2.1' WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    crate::relay::relay_settings::invalidate_api_token_key("reserve-token");
    let app = crate::api::build_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    for (path, body) in [
        ("/v1/chat/completions", serde_json::json!({"model":"reserve-model","messages":[{"role":"user","content":"hello"}]})),
        ("/v1/embeddings", serde_json::json!({"model":"reserve-model","input":"hello"})),
        ("/v1/images/generations", serde_json::json!({"model":"reserve-model","prompt":"hello"})),
        ("/v1/audio/speech", serde_json::json!({"model":"reserve-model","input":"hello","voice":"alloy"})),
        ("/v1/videos", serde_json::json!({"model":"reserve-model","prompt":"hello"})),
    ] {
        let response = client.post(format!("{base}{path}")).bearer_auth("reserve-token").json(&body).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
        let body = response.text().await.unwrap();
        assert!(body.contains("not whitelisted"), "{path}: {body}");
        assert!(!body.contains("商户计费暂不可用"), "{path}: {body}");
    }
    for path in [
        "/v1/messages", "/v1/responses", "/v1/images/edits", "/v1/video/generations", "/v1/videos/generations",
        "/anthropic/v1/messages", "/api/v3/chat/completions", "/api/v3/responses", "/api/compatible/v1/messages",
        "/api/v3/images/generations", "/api/v3/tts/unidirectional/sse", "/api/v3/tts/unidirectional", "/api/v3/embeddings/multimodal",
        "/compatible-mode/v1/embeddings", "/compatible-api/v1/reranks", "/api/v1/services/rerank/text-rerank/text-rerank",
        "/api/v1/services/aigc/multimodal-generation/generation", "/v1beta/models/reserve-model:generateContent", "/v1beta/interactions",
        "/api/v1/services/aigc/video-generation/video-synthesis", "/v2/video_generation",
        "/text-to-video/reserve-model", "/image-to-video/reserve-model", "/omni-video/reserve-model",
        "/ent/v2/text2video", "/ent/v2/img2video", "/ent/v2/start-end2video", "/ent/v2/reference2video",
        "/v1/images/omni-image", "/v1/images/multi-image2image", "/v1/wand/hunyuan-image/v3-generation", "/v1/wand/hunyuan-image/v35-generation",
        "/api/v1/tools/enhance-video", "/api/v1/tools/enhance-video-fast", "/api/v1/tools/enhance-video-generative",
        "/api/v1/tools/erase-video-subtitle-pro", "/api/v1/tools/erase-video-subtitle", "/api/v1/tools-sync/enhance-image", "/api/v1/tools-sync/remove-image-background",
    ] {
        let response = client.post(format!("{base}{path}")).bearer_auth("reserve-token").json(&serde_json::json!({"model":"reserve-model","messages":[{"role":"user","content":"hello"}],"input":"hello","prompt":"hello"})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN, "{path}");
        let body = response.text().await.unwrap();
        assert!(body.contains("not whitelisted"), "{path}: {body}");
        assert!(!body.contains("商户计费暂不可用"), "{path}: {body}");
    }
    sqlx::query("UPDATE api_tokens SET allowed_ips = $2 WHERE id = $1").bind(token).bind(&original_ips).execute(&pool).await.unwrap();
    crate::relay::relay_settings::invalidate_api_token_key("reserve-token");
    // With valid auth, a positive merchant reaches routing on the same endpoint.
    let response = client.post(format!("{base}/v1/chat/completions")).bearer_auth("reserve-token").json(&serde_json::json!({"model":"reserve-model","messages":[{"role":"user","content":"hello"}]})).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::NOT_FOUND);
    let body = response.text().await.unwrap();
    assert!(body.contains("模型未配置渠道: reserve-model"), "{body}");
    let gated: (f64, f64, i64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT count(*) FROM mc_token_quota_reservations), (SELECT count(*) FROM mc_profit_events) FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(gated, (10.0, 1.0, 0, 0));
    server.abort();
    let original_plugin_enabled: i64 = sqlx::query_scalar("SELECT is_enabled FROM plugins WHERE name = 'merchant_center'").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE plugins SET is_enabled = 0 WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    let disabled_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(disabled_log), false, false, merchant, Some(&model)).await.unwrap(), (1.0, 1.5));
    let disabled: (f64, f64, f64, i64, bool) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT count(*) FROM mc_token_quota_reservations WHERE log_id = l.id), COALESCE(l.billing_features, '') LIKE '%locked_merchant%' FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(disabled_log).fetch_one(&pool).await.unwrap();
    assert_eq!(disabled, (9.5, 0.0, 1.5, 1, true));
    super::close_disconnected_protected(&state, disabled_log, 502, "connection outcome unknown", crate::relay::ha::DispatchEvidence::Unknown).await;
    let retained: (i64, f64) = sqlx::query_as("SELECT status_code, cost FROM logs WHERE id = $1").bind(disabled_log).fetch_one(&pool).await.unwrap();
    assert_eq!(retained, (0, 1.5));
    super::close_disconnected_protected(&state, disabled_log, 502, "request was never sent", crate::relay::ha::DispatchEvidence::NotSent).await;
    super::close_disconnected_protected(&state, disabled_log, 502, "request was never sent", crate::relay::ha::DispatchEvidence::NotSent).await;
    let completed: (i64, f64) = sqlx::query_as("SELECT status_code, cost FROM logs WHERE id = $1").bind(disabled_log).fetch_one(&pool).await.unwrap();
    assert_eq!(completed, (502, 0.0));
    let restored: (f64, f64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT count(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM users WHERE id = 'reserve-user'").bind(disabled_log).fetch_one(&pool).await.unwrap();
    assert_eq!(restored, (10.0, 1.0, 0));
    sqlx::query("UPDATE plugins SET is_enabled = $1 WHERE name = 'merchant_center'").bind(original_plugin_enabled).execute(&pool).await.unwrap();
    async fn check_primary(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, model: &crate::models::Model, merchant: i64, token: i64, first: i64, second: i64) {
    let (a, b) = tokio::join!(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 2.0, Some(first), false, false, merchant, Some(model)), super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 2.0, Some(second), false, false, merchant, Some(model)));
    assert_ne!(a.is_ok(), b.is_ok());
    let winner = if a.is_ok() { first } else { second };
    let retry = super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 2.0, Some(winner), false, false, merchant, Some(model)).await.unwrap();
    assert_eq!(retry, (1.0, 3.0));
    let state_after: (f64, f64, i64) = sqlx::query_as("SELECT balance, gift_balance, (SELECT COUNT(*) FROM mc_token_quota_reservations) FROM users WHERE id = 'reserve-user'").fetch_one(pool).await.unwrap();
    assert_eq!(state_after, (8.0, 0.0, 1));
    sqlx::query("UPDATE api_tokens SET quota_limit = -1 WHERE id = $1").bind(token).execute(pool).await.unwrap();
    let failed_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0) RETURNING id").bind(token).fetch_one(pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION test_reject_prepay_wallet() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected wallet failure'; END $$; CREATE TRIGGER test_reject_prepay_wallet BEFORE UPDATE OF balance ON users FOR EACH ROW EXECUTE FUNCTION test_reject_prepay_wallet()").execute(pool).await.unwrap();
    assert!(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 1.0, Some(failed_log), false, false, merchant, Some(model)).await.is_err());
    let rollback: (i64, f64, i64) = sqlx::query_as("SELECT merchant_id, cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM logs WHERE id = $1").bind(failed_log).fetch_one(pool).await.unwrap();
    assert_eq!(rollback, (0, 0.0, 0));
    sqlx::raw_sql("DROP TRIGGER test_reject_prepay_wallet ON users; DROP FUNCTION test_reject_prepay_wallet()").execute(pool).await.unwrap();
    // A local cascade task ID exists before upstream submission and must not prevent a confirmed pre-submit refund.
    sqlx::query("UPDATE logs SET task_id = 'local-task', plugin_tag = '{\"cascade\":{}}' WHERE id = $1").bind(winner).execute(pool).await.unwrap();
    let (a, b) = tokio::join!(super::close_pending_and_refund(state, winner, 500, "failure", "refund"), super::close_pending_and_refund(state, winner, 500, "failure", "refund"));
    assert_ne!(a, b);
    let refunded: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM users u JOIN logs l ON l.user_id = u.id WHERE l.id = $1").bind(winner).fetch_one(pool).await.unwrap();
    assert_eq!(refunded, (10.0, 1.0, 0.0, 0));
    let zero: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 0.0, Some(zero), false, false, merchant, Some(model)).await.unwrap(), (0.0, 0.0));
    assert!(super::close_pending_and_refund(state, zero, 500, "failure", "refund").await);
    let zero_holds: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1").bind(zero).fetch_one(pool).await.unwrap();
    assert_eq!(zero_holds, 0);
    let missing: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(pool).await.unwrap();
    super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 1.0, Some(missing), false, false, merchant, Some(model)).await.unwrap();
    sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1").bind(missing).execute(pool).await.unwrap();
    assert!(!super::close_pending_and_refund(state, missing, 500, "failure", "refund").await);
    let preserved: (i64, f64) = sqlx::query_as("SELECT status_code, cost FROM logs WHERE id = $1").bind(missing).fetch_one(pool).await.unwrap();
    assert_eq!(preserved, (0, 1.5));
    let version: i64 = sqlx::query_scalar("SELECT mc_quota_reservation_version FROM logs WHERE id = $1").bind(missing).fetch_one(pool).await.unwrap();
    assert_eq!(version, 1);
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 2 WHERE id = $1").bind(missing).execute(pool).await.unwrap();
    assert!(!super::close_pending_and_refund(state, missing, 500, "failure", "unsupported version").await);
    }
    Box::pin(check_primary(&pool, &state, &model, merchant, token, first, second)).await;
    async fn check_legacy(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, model: &crate::models::Model, merchant: i64, token: i64) {
    let legacy: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(pool).await.unwrap();
    Box::pin(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 1.0, Some(legacy), false, false, merchant, Some(model))).await.unwrap();
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 0 WHERE id = $1").bind(legacy).execute(pool).await.unwrap();
    assert!(Box::pin(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 1.0, Some(legacy), false, false, merchant, Some(model))).await.is_err());
    assert!(!Box::pin(super::close_pending_and_refund(state, legacy, 500, "failure", "contradictory legacy")).await);
    sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1").bind(legacy).execute(pool).await.unwrap();
    async fn check_completed_retry(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, model: &crate::models::Model, merchant: i64, legacy: i64) {
        sqlx::query("UPDATE logs SET is_completed = 1 WHERE id = $1").bind(legacy).execute(pool).await.unwrap();
        let before: (f64, f64, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost FROM users u JOIN logs l ON l.user_id = u.id WHERE l.id = $1").bind(legacy).fetch_one(pool).await.unwrap();
        assert!(Box::pin(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 1.0, Some(legacy), false, false, merchant, Some(model))).await.is_err());
        let after: (f64, f64, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost FROM users u JOIN logs l ON l.user_id = u.id WHERE l.id = $1").bind(legacy).fetch_one(pool).await.unwrap();
        assert_eq!(before, after);
        sqlx::query("UPDATE logs SET is_completed = 0 WHERE id = $1").bind(legacy).execute(pool).await.unwrap();
    }
    Box::pin(check_completed_retry(pool, state, model, merchant, legacy)).await;
    assert_eq!(Box::pin(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 1.0, Some(legacy), false, false, merchant, Some(model))).await.unwrap().1, 1.5);
    assert!(Box::pin(super::close_pending_and_refund(state, legacy, 500, "failure", "legacy refund")).await);
    let legacy_status: (i64, f64) = sqlx::query_as("SELECT status_code, cost FROM logs WHERE id = $1").bind(legacy).fetch_one(pool).await.unwrap();
    assert_eq!(legacy_status, (500, 0.0));

    }
    Box::pin(check_legacy(&pool, &state, &model, merchant, token)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_reservation_archive_preserves_version() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id) VALUES ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused', 7)").execute(&pool).await.unwrap();
    let merchant = 7_i64;
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key) VALUES ('reserve-user', 'archive-token') RETURNING id").fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let archive: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model, model_mid, status_code, is_completed, mc_quota_reservation_version, mc_image_ref_conflict, created_at) VALUES ('reserve-user', $1, $2, 'reserve-model', 'rsv001', 200, 1, 1, 1, NOW() - INTERVAL '20 days') RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let pending: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model, model_mid, status_code, is_completed, mc_quota_reservation_version, created_at) VALUES ('reserve-user', $1, $2, 'reserve-model', 'rsv001', 0, 0, 1, NOW() - INTERVAL '20 days') RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id) VALUES ('archive-direct', '905003', 'archive_direct', 'direct@reserve.test', 'unused', 0)").execute(&pool).await.unwrap();
    let conflicts: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model, model_mid, status_code, is_completed, mc_image_ref_conflict, request_content, created_at) VALUES ('archive-direct', 0, 'model', 'rsv001', 0, 0, 1, 'evidence', NOW() - INTERVAL '20 days'), ('archive-direct', 0, 'model', 'rsv001', 500, 1, 1, 'evidence', NOW() - INTERVAL '20 days') RETURNING id").fetch_all(&pool).await.unwrap();
    let event_merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('archive-direct', 'ARCHIVE', 'Archive', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let direct: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model, model_mid, status_code, is_completed, mc_quota_reservation_version, billing_features, created_at) SELECT 'archive-direct', 0, $1, 'reserve-model', 'rsv001', CASE WHEN n = 6 THEN 500 ELSE 0 END, CASE WHEN n = 6 THEN 1 ELSE 0 END, CASE WHEN n = 2 THEN 1 ELSE 0 END, CASE WHEN n = 3 THEN '{\"locked_merchant\":{\"merchant_id\":7}}' ELSE NULL END, NOW() - INTERVAL '20 days' FROM generate_series(1, 8) n RETURNING id").bind(token).fetch_all(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit, event_type, source_user_id) VALUES ($1, $2, 1, 'rsv001', 1, 0, 0, 'sale', 'archive-direct')").bind(event_merchant).bind(direct[3]).execute(&pool).await.unwrap();
    let review: i64 = sqlx::query_scalar("INSERT INTO mc_ark_task_review (binding_id, account_id, endpoint_id, task_id, model, task_status, split_amount, is_estimated, task_created_time, total_tokens, merchant_id, user_id, reason) VALUES (1, 1, 'ep', 'task', 'rsv001', 'success', 0, false, '', 0, $1, 'archive-direct', 'ownership_unverified') RETURNING id").bind(event_merchant).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_ark_settlements (review_id, source_log_id) VALUES ($1, $2)").bind(review).bind(direct[7]).execute(&pool).await.unwrap();
    for id in [direct[4], direct[5]] {
        sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, $2, 'archive-direct', 7, 1, 'd', 'w', 'm', 'UTC', 0)").bind(id).bind(token).execute(&pool).await.unwrap();
    }
    sqlx::query("UPDATE logs SET request_content = 'evidence' WHERE id = ANY($1)").bind(&direct).execute(&pool).await.unwrap();
    Box::pin(crate::workers::maintenance::cleanup_log_content(&state, 1, 0)).await;
    let pending_evidence: String = sqlx::query_scalar("SELECT request_content FROM logs WHERE id = $1").bind(conflicts[0]).fetch_one(&pool).await.unwrap();
    assert_eq!(pending_evidence, "evidence");
    let content_kept: Vec<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = ANY($1) AND request_content IS NOT NULL ORDER BY id").bind(&direct).fetch_all(&pool).await.unwrap();
    assert_eq!(content_kept, [direct[1..6].to_vec(), vec![direct[7]]].concat());
    let mut locked = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(direct[6]).execute(&mut *locked).await.unwrap();
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, $2, 'archive-direct', 7, 1, 'd', 'w', 'm', 'UTC', 0)").bind(direct[6]).bind(token).execute(&mut *locked).await.unwrap();
    Box::pin(crate::archive_old_logs(&state, 1)).await;
    let archived_version: Option<(i64, i64)> = sqlx::query_as("SELECT mc_quota_reservation_version, mc_image_ref_conflict FROM logs_archive WHERE id = $1").bind(archive).fetch_optional(&pool).await.unwrap();
    let hot_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE id = $1").bind(archive).fetch_one(&pool).await.unwrap();
    let pending_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE id = $1").bind(pending).fetch_one(&pool).await.unwrap();
    assert_eq!((archived_version, hot_count, pending_count), (Some((1, 1)), 0, 1));
    let pending_conflict: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE id = $1 AND mc_image_ref_conflict = 1").bind(conflicts[0]).fetch_one(&pool).await.unwrap();
    assert_eq!(pending_conflict, 1);
    crate::workers::maintenance::delete_expired_error_logs(&state.db, "logs_archive", chrono::Utc::now() - chrono::Duration::days(1)).await;
    let archived_conflict: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs_archive WHERE id = $1 AND mc_image_ref_conflict = 1").bind(conflicts[1]).fetch_one(&pool).await.unwrap();
    assert_eq!(archived_conflict, 1);
    let hot: Vec<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = ANY($1) ORDER BY id").bind(&direct).fetch_all(&pool).await.unwrap();
    assert_eq!(hot, direct[1..].to_vec());
    let direct_archived: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs_archive WHERE id = $1").bind(direct[0]).fetch_one(&pool).await.unwrap();
    assert_eq!(direct_archived, 1);
    locked.commit().await.unwrap();
    Box::pin(crate::archive_old_logs(&state, 1)).await;
    let reserved_hot: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE id = $1").bind(direct[6]).fetch_one(&pool).await.unwrap();
    assert_eq!(reserved_hot, 1);
    sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1").bind(direct[6]).execute(&pool).await.unwrap();
    Box::pin(crate::archive_old_logs(&state, 1)).await;
    let unlocked_archived: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs_archive WHERE id = $1").bind(direct[6]).fetch_one(&pool).await.unwrap();
    assert_eq!(unlocked_archived, 1);
    async fn check_maintenance_and_backfill(state: &crate::AppState, pool: &sqlx::PgPool) {
        crate::relay::usage_stats::sync_daily_stats_force(state).await.unwrap();
        let duplicate: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, model, status_code, is_completed, created_at) VALUES ('archive-direct', 'conflict-model', 200, 1, NOW() - INTERVAL '1 day') RETURNING id").fetch_one(pool).await.unwrap();
        let columns = "id, user_id, channel_id, token_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, latency_ms, status_code, endpoint, error_message, upstream_url, request_content, response_content, upstream_req_content, is_stream, billing_detail, billing_pid, forward_eid, created_at, log_id, task_id, is_completed, pre_deduct_gift, action_type, channel_config_id, post_response, plugin_tag, is_ha, upstream_request_id, billing_features, has_video, commission_posted, coupon_deduct, pre_deduct_voucher, merchant_id, merchant_base_cost, merchant_profit, model_mid, mc_quota_reservation_version";
        sqlx::query(&format!("INSERT INTO logs_archive ({columns}, archived_at) SELECT {columns}, now() FROM logs WHERE id = $1")).bind(duplicate).execute(pool).await.unwrap();
        let old: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, model, status_code, is_completed, created_at) VALUES ('archive-direct', 'old-error', 500, 1, NOW() - INTERVAL '20 days') RETURNING id").fetch_one(pool).await.unwrap();
        sqlx::query("INSERT INTO settings (key, value) VALUES ('log_cleanup_settings', '{\"log_row_retention_days\":1,\"error_log_retention_days\":1}') ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value").execute(pool).await.unwrap();
        let settings = crate::api::settings::load_log_cleanup_settings(state).await.unwrap();
        assert_eq!((settings.log_row_retention_days, settings.error_log_retention_days), (1, 1));
        crate::archive_old_logs(state, 1).await;
        crate::workers::maintenance::cleanup_error_logs_after_sync(state, 1, 1).await;
        crate::run_daily_maintenance_job(state).await;
        let remaining: i64 = sqlx::query_scalar("SELECT count(*) FROM logs WHERE id = $1").bind(old).fetch_one(pool).await.unwrap();
        let archived: i64 = sqlx::query_scalar("SELECT count(*) FROM logs_archive WHERE id = $1").bind(old).fetch_one(pool).await.unwrap();
        assert_eq!((remaining, archived), (1, 0));
        sqlx::query("DELETE FROM logs").execute(pool).await.unwrap();
        sqlx::query("DELETE FROM usage_daily_stats").execute(pool).await.unwrap();
        sqlx::query("DELETE FROM mc_usage_daily_contributions").execute(pool).await.unwrap();
        crate::relay::usage_stats::backfill_usage_daily_stats_on_startup(state).await.unwrap();
        let backfilled: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(total_requests), 0)::bigint FROM usage_daily_stats WHERE model = 'reserve-model'").fetch_one(pool).await.unwrap();
        assert!(backfilled > 0);
    }
    Box::pin(check_maintenance_and_backfill(&state, &pool)).await;
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_reservation_async_acceptance_is_atomic() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 3) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let second: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let (gift, held) = Box::pin(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(first), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((gift, held), (1.0, 3.0));
    let bill = |id, held, gift| super::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(id), usage: Default::default(), cost: held, pre_deducted: held, pre_deduct_gift: gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: Some(r#"{"id":"task-accept"}"#.into()), upstream_req: None,
        detail: Some("任务冻结".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    let (a, b) = tokio::join!(Box::pin(super::record_and_bill_inner(bill(first, held, gift))), Box::pin(super::record_and_bill_inner(bill(first, held, gift))));
    assert_ne!(a, b);
    let accepted: (i64, i64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1), (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(accepted, (200, 0, 3.0, 3.0, 0, 1));
    let wallet: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(wallet, (8.0, 0.0));
    sqlx::query("UPDATE api_tokens SET quota_limit = -1 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let (legacy_gift, legacy_held) = Box::pin(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(second), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((legacy_gift, legacy_held), (0.0, 3.0));
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 0 WHERE id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1").bind(second).execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION test_reject_snapshot() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected snapshot failure'; END $$; CREATE TRIGGER test_reject_snapshot BEFORE INSERT ON mc_task_quota_period_snapshots FOR EACH ROW EXECUTE FUNCTION test_reject_snapshot()").execute(&pool).await.unwrap();
    assert!(!Box::pin(super::record_and_bill_inner(bill(second, legacy_held, legacy_gift))).await);
    let rolled_back: (i64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(rolled_back, (0, 3.0, 3.0, 0));
    sqlx::raw_sql("DROP TRIGGER test_reject_snapshot ON mc_task_quota_period_snapshots; DROP FUNCTION test_reject_snapshot()").execute(&pool).await.unwrap();
    assert!(Box::pin(super::record_and_bill_inner(bill(second, legacy_held, legacy_gift))).await);
    let legacy_accepted: (i64, i64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, t.quota_used, (SELECT COUNT(*) FROM mc_task_quota_period_snapshots WHERE log_id = $1) FROM logs l JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(legacy_accepted, (200, 0, 6.0, 1));
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_legacy_zero_orphan_can_close_without_releasing_new_hold() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    let merchant = 7_i64;
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let orphan: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed) VALUES ('deleted-user', $1, 'rsv001', 0, 0) RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    assert!(Box::pin(super::close_pending_and_refund(&state, orphan, 500, "failure", "legacy zero refund")).await);
    let guarded: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed, mc_quota_reservation_version) VALUES ('deleted-user', $1, 'rsv001', 0, 0, 1) RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    assert!(!Box::pin(super::close_pending_and_refund(&state, guarded, 500, "failure", "missing hold")).await);
    let orphan_status: (i64, i64) = sqlx::query_as("SELECT (SELECT status_code FROM logs WHERE id = $1), (SELECT status_code FROM logs WHERE id = $2)").bind(orphan).bind(guarded).fetch_one(&pool).await.unwrap();
    assert_eq!(orphan_status, (500, 0));

}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_reservation_exhaustion_closes_unfunded_log_as_forbidden() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 3) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let second: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    assert_eq!(Box::pin(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(first), false, false, merchant, Some(&model))).await.unwrap(), (1.0, 3.0));
    let denied = Box::pin(super::prepay::pre_deduct_or_intercept(&state, &token_row, &channel, "reserve-model", 2.0, "/v1/videos", std::time::Instant::now(), 0, "", "", None, Some(second), Some(&model), Some("视频"), merchant)).await;
    assert!(matches!(denied, Err(crate::error::AppError::Forbidden(_))));
    let checked: (i64, i64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.cost, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $2) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $2").bind(first).bind(second).fetch_one(&pool).await.unwrap();
    assert_eq!(checked, (403, 1, 0.0, 8.0, 0.0, 1, 0));
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn merchant_failed_upstream_refunds_after_token_deleted() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 3) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let second: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    Box::pin(exercise_merchant_profit_lifecycle(&pool, &state, &model, &token_row, &channel, merchant)).await;
    sqlx::query("UPDATE users SET balance = 10, gift_balance = 1 WHERE id = 'reserve-user'").execute(&pool).await.unwrap();
    sqlx::query("UPDATE api_tokens SET quota_used = 0, daily_quota_used = 0, weekly_quota_used = 0, monthly_quota_used = 0 WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let (gift, held) = Box::pin(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 2.0, Some(first), false, false, merchant, Some(&model))).await.unwrap();
    assert_eq!((gift, held), (1.0, 3.0));
    sqlx::query("DELETE FROM api_tokens WHERE id = $1").bind(token).execute(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(crate::relay::merchant_reservation::convert(&mut tx, first, "reserve-user", merchant, token, held, 1.5, "UTC").await.is_err());
    tx.rollback().await.unwrap();
    let bill = || super::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(first), usage: Default::default(), cost: 0.0, pre_deducted: held, pre_deduct_gift: gift,
        latency_ms: 1, is_stream: 0, status_code: 500, error_msg: Some("upstream failed"), request: None, response: None, upstream_req: None,
        detail: Some("上游失败".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    sqlx::raw_sql("CREATE FUNCTION test_reject_deleted_token_refund() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected wallet failure'; END $$; CREATE TRIGGER test_reject_deleted_token_refund BEFORE UPDATE OF balance ON users FOR EACH ROW EXECUTE FUNCTION test_reject_deleted_token_refund()").execute(&pool).await.unwrap();
    assert!(!Box::pin(super::record_and_bill_inner(bill())).await);
    let preserved: (i64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.cost, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved, (0, 3.0, 8.0, 0.0, 1));
    sqlx::raw_sql("DROP TRIGGER test_reject_deleted_token_refund ON users; DROP FUNCTION test_reject_deleted_token_refund()").execute(&pool).await.unwrap();
    assert!(Box::pin(super::record_and_bill_inner(bill())).await);
    let refunded: (i64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.cost, u.balance, u.gift_balance, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(first).fetch_one(&pool).await.unwrap();
    assert_eq!(refunded, (500, 0.0, 10.0, 1.0, 0));
    let _ = second;
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_merchant_profit_lifecycle(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, model: &crate::models::Model, token: &crate::models::ApiToken, channel: &crate::models::Channel, merchant: i64) {
    sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'merchant_center'").execute(pool).await.unwrap();
    sqlx::query("INSERT INTO plugin_configs (plugin_name, config_key, config_value) VALUES ('merchant_center', 'merchant_settings', '{\"freeze_days\":0}') ON CONFLICT (plugin_name, config_key) DO UPDATE SET config_value = EXCLUDED.config_value").execute(pool).await.unwrap();
    let id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token.id).fetch_one(pool).await.unwrap();
    let (gift, held) = Box::pin(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 2.0, Some(id), false, false, merchant, Some(model))).await.unwrap();
    assert_eq!((gift, held), (1.0, 3.0));
    let stored: String = sqlx::query_scalar("SELECT billing_features FROM logs WHERE id = $1").bind(id).fetch_one(pool).await.unwrap();
    let stored: serde_json::Value = serde_json::from_str(&stored).unwrap();
    sqlx::query("UPDATE mc_merchant_models SET ratio = 2 WHERE merchant_id = $1 AND model_mid = 'rsv001'").bind(merchant).execute(pool).await.unwrap();
    let mut rule = super::prepay::frozen_merchant_rule(&stored, "rsv001").unwrap().rule;
    let mut ctx = UserContext::from_discounts(1.0, 0, None);
    ctx.user_id = "reserve-user".into(); ctx.merchant_id = merchant;
    let usage = crate::relay::usage_extractor::UsageTokens { prompt: 2_000_000, ..Default::default() };
    let mut features = crate::relay::usage_extractor::ExtractedFeatures::default();
    let (cost, _) = crate::relay::calculate_relay_cost(state, Some(model), Some(&mut rule), channel, &ctx, &usage, &mut features, None, "reserve-model", "reserve-model", Some(id)).await;
    assert_eq!(cost, 3.0);
    let bill = || super::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(state, token, "reserve-model", "/v1/chat/completions").category("聊天").db(Some(model)),
        channel, log_id: Some(id), usage: usage.clone(), cost, pre_deducted: held, pre_deduct_gift: gift,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: None, upstream_req: None,
        detail: Some("商户结算".into()), features: Some(features.clone()), time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    sqlx::raw_sql("CREATE FUNCTION reject_sync_period_test() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'injected period failure'; END $$ LANGUAGE plpgsql; CREATE TRIGGER reject_sync_period_test BEFORE INSERT ON mc_task_quota_period_snapshots FOR EACH ROW EXECUTE FUNCTION reject_sync_period_test()").execute(pool).await.unwrap();
    assert!(!Box::pin(super::record_and_bill_inner(bill())).await);
    let rolled_back: (i64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.status_code, u.balance, u.gift_balance, t.quota_used, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT count(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(rolled_back, (0, 8.0, 0.0, 0.0, 0, 1));
    sqlx::raw_sql("DROP TRIGGER reject_sync_period_test ON mc_task_quota_period_snapshots; DROP FUNCTION reject_sync_period_test()").execute(pool).await.unwrap();
    assert!(Box::pin(super::record_and_bill_inner(bill())).await);
    let period: (i64, Option<String>, Option<String>, Option<String>) = sqlx::query_as("SELECT token_id, token_day, token_week, token_month FROM mc_task_quota_period_snapshots WHERE log_id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(period.0, token.id);
    assert!(period.1.is_some() && period.2.is_some() && period.3.is_some());
    sqlx::query("UPDATE mc_merchant_models SET ratio = 1.5 WHERE merchant_id = $1 AND model_mid = 'rsv001'").bind(merchant).execute(pool).await.unwrap();
    let row: (f64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.merchant_profit, (SELECT count(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(row, (8.0, 0.0, 3.0, 2.0, 0.666667, 0));
    mutate_immutable_profit_fixture(pool, "UPDATE mc_profit_events SET occurred_at = CURRENT_TIMESTAMP - INTERVAL '2 days' WHERE source_log_id = $1", id).await;
    let timezone = crate::time_system::DEFAULT_TIMEDISPLAY;
    assert!(crate::api::plugins::merchant_center::profits::consumer::consume_one(pool, timezone).await.unwrap());
    let pending: (f64, f64) = sqlx::query_as("SELECT profit_pending, profit_available FROM mc_merchants WHERE id = $1").bind(merchant).fetch_one(pool).await.unwrap();
    assert_eq!(pending, (0.666667, 0.0));
    assert!(crate::api::plugins::merchant_center::profits::consumer::release_one(pool, timezone).await.unwrap());
    let available: (f64, f64) = sqlx::query_as("SELECT profit_pending, profit_available FROM mc_merchants WHERE id = $1").bind(merchant).fetch_one(pool).await.unwrap();
    assert_eq!(available, (0.0, 0.666667));
    let withdrawal = crate::api::plugins::merchant_center::profits::withdrawals::request(pool, "reserve-owner", "lifecycle", 0.5, "test-account").await.unwrap();
    assert_eq!(withdrawal, crate::api::plugins::merchant_center::profits::withdrawals::request(pool, "reserve-owner", "lifecycle", 0.5, "test-account").await.unwrap());
    let final_amounts: (f64, i64) = sqlx::query_as("SELECT profit_available, (SELECT count(*) FROM mc_withdrawals WHERE merchant_id = $1) FROM mc_merchants WHERE id = $1").bind(merchant).fetch_one(pool).await.unwrap();
    assert_eq!(final_amounts, (0.166667, 1));
    Box::pin(exercise_manual_refund_http(pool, state, id)).await;
    assert!(crate::api::plugins::merchant_center::profits::consumer::consume_one(pool, timezone).await.unwrap());
    let debt: (f64, f64) = sqlx::query_as("SELECT profit_available, profit_debt FROM mc_merchants WHERE id = $1").bind(merchant).fetch_one(pool).await.unwrap();
    assert_eq!(debt, (0.0, 0.5));
    assert!(crate::api::plugins::merchant_center::profits::withdrawals::request(pool, "reserve-owner", "debt", 0.1, "test-account").await.is_err());
    crate::api::plugins::merchant_center::profits::withdrawals::resolve(pool, "reserve-admin", withdrawal, 2, "rejected").await.unwrap();
    let reconciled: (f64, f64, i64) = sqlx::query_as("SELECT profit_available, profit_debt, (SELECT status FROM mc_withdrawals WHERE id = $2) FROM mc_merchants WHERE id = $1").bind(merchant).bind(withdrawal).fetch_one(pool).await.unwrap();
    assert_eq!(reconciled, (0.0, 0.0, 2));
    Box::pin(exercise_archived_manual_refund(pool, state, model, token, channel, merchant)).await;
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_archived_manual_refund(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, model: &crate::models::Model, token: &crate::models::ApiToken, channel: &crate::models::Channel, merchant: i64) {
    let id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token.id).fetch_one(pool).await.unwrap();
    let (gift, held) = Box::pin(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 2.0, Some(id), false, false, merchant, Some(model))).await.unwrap();
    let stored: String = sqlx::query_scalar("SELECT billing_features FROM logs WHERE id = $1").bind(id).fetch_one(pool).await.unwrap();
    let stored: serde_json::Value = serde_json::from_str(&stored).unwrap();
    let mut rule = super::prepay::frozen_merchant_rule(&stored, "rsv001").unwrap().rule;
    let mut ctx = UserContext::from_discounts(1.0, 0, None);
    ctx.user_id = "reserve-user".into(); ctx.merchant_id = merchant;
    let usage = crate::relay::usage_extractor::UsageTokens { prompt: 2_000_000, ..Default::default() };
    let mut features = crate::relay::usage_extractor::ExtractedFeatures::default();
    let (cost, _) = crate::relay::calculate_relay_cost(state, Some(model), Some(&mut rule), channel, &ctx, &usage, &mut features, None, "reserve-model", "reserve-model", Some(id)).await;
    assert_eq!((cost, gift, held), (3.0, 1.0, 3.0));
    let bill = super::BillRecord {
        db_rule: None, ctx: crate::relay::ha::HaBillCtx::new(state, token, "reserve-model", "/v1/chat/completions").category("聊天").db(Some(model)),
        channel, log_id: Some(id), usage, cost, pre_deducted: held, pre_deduct_gift: gift, latency_ms: 1, is_stream: 0, status_code: 200,
        error_msg: None, request: None, response: None, upstream_req: None, detail: Some("商户结算".into()), features: Some(features), time_multiplier: None, plugin_tag: None, upstream_request_id: None };
    assert!(Box::pin(super::record_and_bill_inner(bill)).await);
    sqlx::query("UPDATE logs SET created_at = '2002-01-01T12:00:00Z' WHERE id = $1").bind(id).execute(pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *tx).await.unwrap();
    sqlx::query_as::<_, (i64, i64, i64, i64)>(crate::relay::usage_stats::stats_with_merchant_contributions_sql()).bind("2002-01-01T00:00:00Z").bind("2002-01-02T00:00:00Z").bind(chrono::NaiveDate::from_ymd_opt(2002, 1, 1).unwrap()).bind("UTC").fetch_one(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    let columns = "id, user_id, channel_id, token_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, latency_ms, status_code, endpoint, error_message, upstream_url, request_content, response_content, upstream_req_content, is_stream, billing_detail, billing_pid, forward_eid, created_at, log_id, task_id, is_completed, pre_deduct_gift, action_type, channel_config_id, post_response, plugin_tag, is_ha, upstream_request_id, billing_features, has_video, commission_posted, coupon_deduct, pre_deduct_voucher, merchant_id, merchant_base_cost, merchant_profit, model_mid, mc_quota_reservation_version";
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}{}/merchant-center/admin/settled-logs/{id}", listener.local_addr().unwrap(), state.config.admin_api_prefix);
    let app = crate::api::build_router(state.clone());
    let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let admin = crate::auth::create_token("reserve-admin", "reserve_admin", "admin", &state.config.jwt_secret).unwrap();
    let context: serde_json::Value = client.get(&url).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(context["archived"], false);
    let body = serde_json::json!({"request_key":"archive-refund", "reason":"archived refund", "expected_user_id":context["user_id"], "expected_merchant_id":context["merchant_id"], "expected_charge":context["charge"], "expected_gift_paid":context["gift_paid"]});
    sqlx::raw_sql("CREATE FUNCTION reject_archive_refund() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected'; END $$; CREATE TRIGGER reject_archive_refund BEFORE INSERT ON mc_manual_refunds FOR EACH ROW EXECUTE FUNCTION reject_archive_refund()").execute(pool).await.unwrap();
    Box::pin(exercise_archive_refund_race(pool, &client, &url, &admin, &body, id, columns)).await;
    let context: serde_json::Value = client.get(&url).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(context["archived"], true);
    let before: (f64, f64, f64, i64) = sqlx::query_as("SELECT a.cost, u.balance, u.gift_balance, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = $1) FROM logs_archive a JOIN users u ON u.id = a.user_id WHERE a.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(before, (3.0, 8.0, 0.0, 1));
    let quota_before: f64 = sqlx::query_scalar("SELECT quota_used FROM api_tokens WHERE id = $1").bind(token.id).fetch_one(pool).await.unwrap();
    assert_eq!(quota_before, 3.0);
    sqlx::raw_sql("DROP TRIGGER reject_archive_refund ON mc_manual_refunds; DROP FUNCTION reject_archive_refund()").execute(pool).await.unwrap();
    let (a, b) = tokio::join!(client.post(format!("{url}/refund")).bearer_auth(&admin).json(&body).send(), client.post(format!("{url}/refund")).bearer_auth(&admin).json(&body).send());
    assert_eq!(a.unwrap().status(), reqwest::StatusCode::OK); assert_eq!(b.unwrap().status(), reqwest::StatusCode::OK);
    let after: (f64, f64, f64, f64, f64, i64, String) = sqlx::query_as("SELECT a.cost, a.merchant_profit, u.balance, u.gift_balance, s.total_cost, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = $1), r.usage_reconciliation FROM logs_archive a JOIN users u ON u.id = a.user_id JOIN mc_manual_refunds r ON r.log_id = a.id JOIN mc_usage_daily_contributions c ON c.log_id = a.id JOIN usage_daily_stats s ON s.stat_date = c.stat_date AND s.user_id = c.user_id AND s.model = c.model WHERE a.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(after, (0.0, 0.0, 10.0, 1.0, 0.0, 2, "applied".into()));
    let quota_after: f64 = sqlx::query_scalar("SELECT quota_used FROM api_tokens WHERE id = $1").bind(token.id).fetch_one(pool).await.unwrap();
    assert_eq!(quota_after, 0.0);
    server.abort();
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_archive_refund_race(pool: &sqlx::PgPool, client: &reqwest::Client, url: &str, admin: &str, body: &serde_json::Value, id: i64, columns: &str) {
    let mut archiver = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *archiver).await.unwrap();
    sqlx::query(&format!("INSERT INTO logs_archive ({columns}, archived_at) SELECT {columns}, now() FROM logs WHERE id = $1")).bind(id).execute(&mut *archiver).await.unwrap();
    let request = client.post(format!("{url}/refund")).bearer_auth(admin).json(body);
    let refund = tokio::spawn(async move { request.send().await.unwrap().status() });
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%FROM logs WHERE id = $1 FOR UPDATE%')").fetch_one(pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    sqlx::query("DELETE FROM logs WHERE id = $1").bind(id).execute(&mut *archiver).await.unwrap();
    archiver.commit().await.unwrap();
    assert_eq!(refund.await.unwrap(), reqwest::StatusCode::INTERNAL_SERVER_ERROR);
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_manual_refund_http(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, id: i64) {
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role) VALUES ('reserve-admin', '905003', 'reserve_admin', 'admin@reserve.test', 'unused', 'admin')").execute(pool).await.unwrap();
    sqlx::query("UPDATE logs SET created_at = '2001-01-01T12:00:00Z' WHERE id = $1").bind(id).execute(pool).await.unwrap();
    let mut stats_tx = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *stats_tx).await.unwrap();
    sqlx::query_as::<_, (i64, i64, i64, i64)>(crate::relay::usage_stats::stats_with_merchant_contributions_sql())
        .bind("2001-01-01T00:00:00Z").bind("2001-01-02T00:00:00Z").bind(chrono::NaiveDate::from_ymd_opt(2001, 1, 1).unwrap()).bind("UTC")
        .fetch_one(&mut *stats_tx).await.unwrap();
    stats_tx.commit().await.unwrap();
    let app = crate::api::build_router(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}{}/merchant-center/admin/settled-logs/{id}/refund", listener.local_addr().unwrap(), state.config.admin_api_prefix);
    let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let admin = crate::auth::create_token("reserve-admin", "reserve_admin", "admin", &state.config.jwt_secret).unwrap();
    let user = crate::auth::create_token("reserve-user", "reserve_user", "user", &state.config.jwt_secret).unwrap();
    let context_url = url.trim_end_matches("/refund");
    assert_eq!(client.get(context_url).send().await.unwrap().status(), reqwest::StatusCode::UNAUTHORIZED);
    assert_eq!(client.get(context_url).bearer_auth(&user).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
    let context: serde_json::Value = client.get(context_url).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(context["log_id"], id.to_string());
    assert_eq!(context["user_id"], "reserve-user");
    assert_eq!(context["charge"], "3");
    assert_eq!(context["gift_paid"], "1");
    assert_eq!(context["settlement_origin"], "sync");
    assert_eq!(context["refunded"], false);
    let body = serde_json::json!({"request_key":"refund-once", "reason":"customer refund", "expected_user_id":context["user_id"], "expected_merchant_id":context["merchant_id"], "expected_charge":context["charge"], "expected_gift_paid":context["gift_paid"]});
    let claim_attempt = uuid::Uuid::new_v4();
    let claim_merchant = context["merchant_id"].as_str().unwrap().parse::<i64>().unwrap();
    sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id, log_id, merchant_id, user_id, gateway_task_id, upstream_task_id, model_mid, channel_id, stage, source, snapshot_sha256) VALUES ($1,$2,$3,'reserve-user','gateway','upstream','model',1,0,'task_status',$4)")
        .bind(claim_attempt).bind(id).bind(claim_merchant).bind("a".repeat(64)).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO mc_task_poll_claims (log_id, attempt_id) VALUES ($1,$2)").bind(id).bind(claim_attempt).execute(pool).await.unwrap();
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let claimed: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT count(*) FROM mc_manual_refunds WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(claimed, (8.0, 0.0, 3.0, 1, 0));
    sqlx::query("DELETE FROM mc_task_poll_claims WHERE log_id = $1").bind(id).execute(pool).await.unwrap();
    let mut stale = body.clone();
    stale["expected_charge"] = serde_json::json!("4");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&stale).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let mut lifecycle = pool.begin().await.unwrap();
    crate::api::users::lock_user_lifecycle(&mut lifecycle, "reserve-user", false).await.unwrap();
    let waiting_client = client.clone();
    let waiting_url = url.clone();
    let waiting_admin = admin.clone();
    let waiting_body = body.clone();
    let waiting_refund = tokio::spawn(async move { waiting_client.post(waiting_url).bearer_auth(waiting_admin).json(&waiting_body).send().await.unwrap().status() });
    tokio::time::timeout(std::time::Duration::from_secs(3), async { loop {
        let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared%merchant_user_lifecycle%')").fetch_one(pool).await.unwrap();
        if waiting { break; } tokio::task::yield_now().await;
    }}).await.unwrap();
    sqlx::query("UPDATE logs SET user_id = 'reserve-owner' WHERE id = $1").bind(id).execute(&mut *lifecycle).await.unwrap();
    lifecycle.commit().await.unwrap();
    assert_eq!(waiting_refund.await.unwrap(), reqwest::StatusCode::CONFLICT);
    let locked_funds: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, (SELECT count(*) FROM mc_manual_refunds WHERE log_id = $1) FROM users u JOIN logs l ON l.id = $1 WHERE u.id = 'reserve-user'").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(locked_funds, (8.0, 0.0, 3.0, 0));
    sqlx::query("UPDATE logs SET user_id = 'reserve-user' WHERE id = $1").bind(id).execute(pool).await.unwrap();
    let archive_columns = "id, user_id, channel_id, token_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, latency_ms, status_code, endpoint, error_message, upstream_url, request_content, response_content, upstream_req_content, is_stream, billing_detail, billing_pid, forward_eid, created_at, log_id, task_id, is_completed, pre_deduct_gift, action_type, channel_config_id, post_response, plugin_tag, is_ha, upstream_request_id, billing_features, has_video, commission_posted, coupon_deduct, pre_deduct_voucher, merchant_id, merchant_base_cost, merchant_profit, model_mid, mc_quota_reservation_version";
    let mut archiver = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *archiver).await.unwrap();
    sqlx::query(&format!("INSERT INTO logs_archive ({archive_columns}, archived_at) SELECT {archive_columns}, NOW() FROM logs WHERE id = $1")).bind(id).execute(&mut *archiver).await.unwrap();
    let racing_client = client.clone();
    let racing_url = url.clone();
    let racing_admin = admin.clone();
    let racing_body = body.clone();
    let racing_refund = tokio::spawn(async move { racing_client.post(racing_url).bearer_auth(racing_admin).json(&racing_body).send().await.unwrap().status() });
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%FROM logs WHERE id = $1 FOR UPDATE%'")
                .fetch_one(pool).await.unwrap();
            if count > 0 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    archiver.commit().await.unwrap();
    assert_eq!(racing_refund.await.unwrap(), reqwest::StatusCode::CONFLICT);
    let duplicate_context: serde_json::Value = client.get(context_url).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(duplicate_context["archive_conflict"], true);
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let conflict_state: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT l.cost, u.balance, u.gift_balance, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT count(*) FROM mc_manual_refunds WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(conflict_state, (3.0, 8.0, 0.0, 1, 0));
    sqlx::query("DELETE FROM logs_archive WHERE id = $1").bind(id).execute(pool).await.unwrap();
    let group: i64 = sqlx::query_scalar("INSERT INTO admin_groups (name, permissions) VALUES ('refund-edit', $1) RETURNING id")
        .bind(r#"{"view":["plugin:merchant_center"],"edit":["plugin:merchant_center"]}"#).fetch_one(pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role, admin_group_id) VALUES ('refund-editor', '905004', 'refund_editor', 'editor@reserve.test', 'unused', 'admin', $1)")
        .bind(group).execute(pool).await.unwrap();
    let editor = crate::auth::create_token("refund-editor", "refund_editor", "admin", &state.config.jwt_secret).unwrap();
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *blocker).await.unwrap();
    let waiting_client = client.clone();
    let waiting_url = url.clone();
    let waiting_body = body.clone();
    let waiting_editor = editor.clone();
    let waiting = tokio::spawn(async move { waiting_client.post(waiting_url).bearer_auth(waiting_editor).json(&waiting_body).send().await.unwrap().status() });
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let count: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%FROM logs WHERE id = $1 FOR UPDATE%'")
                .fetch_one(pool).await.unwrap();
            if count > 0 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    sqlx::query("UPDATE admin_groups SET permissions = $1 WHERE id = $2")
        .bind(r#"{"view":["plugin:merchant_center"],"edit":[]}"#).bind(group).execute(pool).await.unwrap();
    blocker.commit().await.unwrap();
    assert_eq!(waiting.await.unwrap(), reqwest::StatusCode::FORBIDDEN);
    assert_eq!(client.get(context_url).bearer_auth(&editor).send().await.unwrap().status(), reqwest::StatusCode::OK);
    assert_eq!(client.post(&url).bearer_auth(&editor).json(&body).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
    assert_eq!(client.post(&url).json(&body).send().await.unwrap().status(), reqwest::StatusCode::UNAUTHORIZED);
    assert_eq!(client.post(&url).bearer_auth(&user).json(&body).send().await.unwrap().status(), reqwest::StatusCode::FORBIDDEN);
    let origin: String = sqlx::query_scalar("SELECT settlement_origin FROM mc_task_quota_period_snapshots WHERE log_id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(origin, "sync");
    for origin in ["async", "legacy"] {
        sqlx::query("UPDATE mc_task_quota_period_snapshots SET settlement_origin = $2 WHERE log_id = $1").bind(id).bind(origin).execute(pool).await.unwrap();
        assert_eq!(client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    }
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET settlement_origin = 'sync' WHERE log_id = $1").bind(id).execute(pool).await.unwrap();
    mutate_immutable_profit_fixture(pool, "UPDATE mc_profit_events SET source_user_id = NULL WHERE source_log_id = $1", id).await;
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    sqlx::query("UPDATE mc_profit_events SET source_user_id = 'reserve-user' WHERE source_log_id = $1").bind(id).execute(pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION reject_manual_refund_test() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'injected refund failure'; END $$ LANGUAGE plpgsql; CREATE TRIGGER reject_manual_refund_test BEFORE INSERT ON mc_manual_refunds FOR EACH ROW EXECUTE FUNCTION reject_manual_refund_test()").execute(pool).await.unwrap();
    assert!(!client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status().is_success());
    let before: (f64, f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, u.used_quota, u.gift_used_quota, l.cost, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT count(*) FROM mc_manual_refunds WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(before, (8.0, 0.0, 3.0, 1.0, 3.0, 1, 0));
    let stats_before: (f64, f64, f64) = sqlx::query_as("SELECT s.total_cost, s.total_pre_deduct_gift, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(stats_before, (3.0, 1.0, 3.0));
    sqlx::raw_sql("DROP TRIGGER reject_manual_refund_test ON mc_manual_refunds; DROP FUNCTION reject_manual_refund_test()").execute(pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION pause_manual_refund_stats_test() RETURNS trigger AS $$ BEGIN PERFORM pg_advisory_xact_lock(90173159); RETURN NEW; END $$ LANGUAGE plpgsql; CREATE TRIGGER pause_manual_refund_stats_test BEFORE INSERT ON mc_manual_refunds FOR EACH ROW EXECUTE FUNCTION pause_manual_refund_stats_test()").execute(pool).await.unwrap();
    let mut refund_barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(90173159)").execute(&mut *refund_barrier).await.unwrap();
    let first_request = client.post(&url).bearer_auth(&admin).json(&body);
    let retry_request = client.post(&url).bearer_auth(&admin).json(&body);
    let first = tokio::spawn(async move { first_request.send().await.unwrap().status() });
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'INSERT INTO mc_manual_refunds%')").fetch_one(pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    let stats_pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).after_connect(|conn, _| Box::pin(async move {
        sqlx::query("SET default_transaction_isolation TO 'repeatable read'").execute(conn).await?; Ok(())
    })).connect(&std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap()).await.unwrap();
    let stats_state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: stats_pool.clone() }, config: state.config.clone(),
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let sync_state = stats_state.clone();
    let sync = tokio::spawn(async move { crate::relay::usage_stats::test_batch_sync(&sync_state, chrono::NaiveDate::from_ymd_opt(2001, 1, 1).unwrap()).await });
    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock(46341290210451)%')").fetch_one(pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }).await.unwrap();
    let retry = tokio::spawn(async move { retry_request.send().await.unwrap().status() });
    refund_barrier.commit().await.unwrap();
    assert_eq!(first.await.unwrap(), reqwest::StatusCode::OK);
    assert_eq!(retry.await.unwrap(), reqwest::StatusCode::OK);
    sqlx::query("INSERT INTO mc_task_poll_claims (log_id, attempt_id) VALUES ($1,$2)").bind(id).bind(claim_attempt).execute(pool).await.unwrap();
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&body).send().await.unwrap().status(), reqwest::StatusCode::OK);
    sqlx::query("DELETE FROM mc_task_poll_claims WHERE log_id = $1").bind(id).execute(pool).await.unwrap();
    sync.await.unwrap().unwrap();
    sqlx::raw_sql("DROP TRIGGER pause_manual_refund_stats_test ON mc_manual_refunds; DROP FUNCTION pause_manual_refund_stats_test()").execute(pool).await.unwrap();
    let mut changed = body.clone();
    changed["request_key"] = serde_json::json!("different");
    assert_eq!(client.post(&url).bearer_auth(&admin).json(&changed).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    let after: (f64, f64, f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, u.used_quota, u.gift_used_quota, l.cost, t.quota_used, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = $1), (SELECT count(*) FROM mc_manual_refunds WHERE log_id = $1) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(after, (10.0, 1.0, 0.0, 0.0, 0.0, 0.0, 2, 1));
    let stats_after: (f64, f64, f64, String) = sqlx::query_as("SELECT s.total_cost, s.total_pre_deduct_gift, c.charge, r.usage_reconciliation FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date JOIN mc_manual_refunds r ON r.log_id = c.log_id WHERE c.log_id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(stats_after, (0.0, 0.0, 0.0, "applied".into()));
    let mut refresh = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *refresh).await.unwrap();
    sqlx::query_as::<_, (i64, i64, i64, i64)>(crate::relay::usage_stats::stats_with_merchant_contributions_sql())
        .bind("2001-01-01T00:00:00Z").bind("2001-01-02T00:00:00Z").bind(chrono::NaiveDate::from_ymd_opt(2001, 1, 1).unwrap()).bind("UTC")
        .fetch_one(&mut *refresh).await.unwrap();
    refresh.commit().await.unwrap();
    let refreshed: (f64, f64) = sqlx::query_as("SELECT s.total_cost, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert_eq!(refreshed, (0.0, 0.0));
    let source_matches: bool = sqlx::query_scalar("SELECT r.source_created_at = l.created_at AND r.source_model IS NOT DISTINCT FROM l.model AND r.source_token_id IS NOT DISTINCT FROM l.token_id AND r.source_channel_id IS NOT DISTINCT FROM l.channel_id AND r.source_action_type IS NOT DISTINCT FROM l.action_type FROM mc_manual_refunds r JOIN logs l ON l.id = r.log_id WHERE r.log_id = $1")
        .bind(id).fetch_one(pool).await.unwrap();
    assert!(source_matches);
    let context: serde_json::Value = client.get(context_url).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(context["refunded"], true);
    assert_eq!(context["charge"], "3");
    assert_eq!(context["gift_paid"], "1");
    assert_eq!(context["actor"], "reserve-admin");
    assert_eq!(context["reason"], "customer refund");
    let archived_id = i64::MAX;
    sqlx::query("INSERT INTO mc_manual_refunds (log_id, merchant_id, user_id, actor, request_key, reason, charge, gift_paid, source_created_at, source_model, source_token_id, source_channel_id, source_action_type) SELECT $1, merchant_id, user_id, actor, request_key, reason, charge, gift_paid, source_created_at, source_model, source_token_id, source_channel_id, source_action_type FROM mc_manual_refunds WHERE log_id = $2")
        .bind(archived_id).bind(id).execute(pool).await.unwrap();
    let archived_url = url.replace(&format!("/{id}/refund"), &format!("/{archived_id}"));
    let archived: serde_json::Value = client.get(archived_url).bearer_auth(&admin).send().await.unwrap().json().await.unwrap();
    assert_eq!(archived["refunded"], true);
    assert_eq!(archived["charge"], "3");
    assert!(archived["status_code"].is_null());
    let retained_source: (bool, Option<i64>) = sqlx::query_as("SELECT source_created_at IS NOT NULL, source_token_id FROM mc_manual_refunds WHERE log_id = $1").bind(archived_id).fetch_one(pool).await.unwrap();
    let original_token: Option<i64> = sqlx::query_scalar("SELECT source_token_id FROM mc_manual_refunds WHERE log_id = $1").bind(id).fetch_one(pool).await.unwrap();
    assert!(retained_source.0 && retained_source.1.is_some());
    assert_eq!(retained_source.1, original_token);
    let missing_id = i64::MAX - 1;
    sqlx::query("INSERT INTO mc_manual_refunds (log_id, merchant_id, user_id, actor, request_key, reason, charge, gift_paid) VALUES ($1, $2, 'missing-refund-user', 'reserve-admin', 'missing-replay', 'historical', 3, 1)")
        .bind(missing_id).bind(context["merchant_id"].as_str().unwrap().parse::<i64>().unwrap()).execute(pool).await.unwrap();
    let missing_url = url.replace(&format!("/{id}/refund"), &format!("/{missing_id}/refund"));
    let missing_body = serde_json::json!({"request_key":"missing-replay", "reason":"historical", "expected_user_id":"missing-refund-user", "expected_merchant_id":context["merchant_id"], "expected_charge":"3", "expected_gift_paid":"1"});
    assert_eq!(client.post(&missing_url).bearer_auth(&admin).json(&missing_body).send().await.unwrap().status(), reqwest::StatusCode::OK);
    let mut wrong_user = missing_body.clone();
    wrong_user["expected_user_id"] = serde_json::json!("another-user");
    assert_eq!(client.post(&missing_url).bearer_auth(&admin).json(&wrong_user).send().await.unwrap().status(), reqwest::StatusCode::CONFLICT);
    sqlx::query("DELETE FROM mc_manual_refunds WHERE log_id = $1").bind(missing_id).execute(pool).await.unwrap();
    sqlx::query("DELETE FROM mc_manual_refunds WHERE log_id = $1").bind(archived_id).execute(pool).await.unwrap();
    server.abort();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn pending_close_preserves_merchant_reservation_evidence() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).after_connect(|conn, _| Box::pin(async move {
        sqlx::query("SET default_transaction_isolation = 'repeatable read'").execute(conn).await?;
        Ok(())
    })).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, merchant_id) VALUES ('evidence-user', '905401', 'evidence_user', 'evidence@test.invalid', 'unused', 0)").execute(&pool).await.unwrap();
    let ids: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed, mc_quota_reservation_version) SELECT 'evidence-user', 0, 'model', 0, 0, CASE WHEN n IN (1, 3) THEN 1 ELSE 0 END FROM generate_series(1, 6) n RETURNING id").fetch_all(&pool).await.unwrap();
    let claim_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed) VALUES ('evidence-user', 0, 'model', 0, 0) RETURNING id").fetch_one(&pool).await.unwrap();
    let attempt = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id, log_id, merchant_id, user_id, gateway_task_id, upstream_task_id, model_mid, channel_id, stage, source, snapshot_sha256) VALUES ($1,$2,7,'evidence-user','gateway','upstream','model',1,0,'image_sync',$3)")
        .bind(attempt).bind(claim_log).bind("a".repeat(64)).execute(&pool).await.unwrap();
    let mut claimant = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(claim_log).execute(&mut *claimant).await.unwrap();
    sqlx::query("INSERT INTO mc_task_poll_claims (log_id, attempt_id) VALUES ($1,$2)").bind(claim_log).bind(attempt).execute(&mut *claimant).await.unwrap();
    let race_state = state.clone();
    let mut closer = tokio::spawn(async move { super::log::close_pending_and_refund_inner(&race_state, claim_log, 408, "timeout", "refund", true).await });
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut closer).await.is_err());
    claimant.commit().await.unwrap();
    assert!(!closer.await.unwrap());
    let frozen: (i64, i64) = sqlx::query_as("SELECT status_code, is_completed FROM logs WHERE id = $1").bind(claim_log).fetch_one(&pool).await.unwrap();
    assert_eq!(frozen, (0, 0));
    sqlx::query("DELETE FROM mc_task_poll_claims WHERE log_id = $1").bind(claim_log).execute(&pool).await.unwrap();
    assert!(super::log::close_pending_and_refund_inner(&state, claim_log, 408, "timeout", "refund", true).await);
    let review: i64 = sqlx::query_scalar("INSERT INTO mc_ark_task_review (binding_id, account_id, endpoint_id, task_id, model, task_status, split_amount, is_estimated, task_created_time, total_tokens, merchant_id, user_id, reason) VALUES (1, 1, 'ep', 'task', 'model', 'success', 0, false, '', 0, 7, 'evidence-user', 'ownership_unverified') RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_ark_settlements (review_id, source_log_id) VALUES ($1, $2)").bind(review).bind(ids[5]).execute(&pool).await.unwrap();
    for id in [ids[0], ids[1]] {
        sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'evidence-user', 7, 0, 'd', 'w', 'm', 'UTC', 0)").bind(id).execute(&pool).await.unwrap();
    }
    let identity: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed) VALUES ('evidence-user', 0, 'model', 0, 0) RETURNING id").fetch_one(&pool).await.unwrap();
    let mut lifecycle = pool.begin().await.unwrap();
    crate::api::users::lock_user_lifecycle(&mut lifecycle, "evidence-user", false).await.unwrap();
    let mut close = Box::pin(super::log::close_pending_and_refund_inner(&state, identity, 500, "failure", "refund", false));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut close).await.is_err());
    let lifecycle_waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared%merchant_user_lifecycle%'").fetch_one(&pool).await.unwrap();
    assert_eq!(lifecycle_waiting, 1);
    sqlx::query("UPDATE logs SET user_id = 'other-evidence' WHERE id = $1").bind(identity).execute(&mut *lifecycle).await.unwrap();
    lifecycle.commit().await.unwrap();
    assert!(!close.await);
    assert_eq!(sqlx::query_as::<_, (String, i64)>("SELECT user_id, status_code FROM logs WHERE id = $1").bind(identity).fetch_one(&pool).await.unwrap(), ("other-evidence".into(), 0));
    for id in &ids[..3] {
        assert!(!super::log::close_pending_and_refund_inner(&state, *id, 500, "failure", "refund", false).await);
        assert!(!super::log::close_pending_and_refund_inner(&state, *id, 408, "timeout", "recovery", true).await);
    }
    assert!(!super::log::close_pending_and_refund_inner(&state, ids[5], 500, "failure", "refund", false).await);
    assert!(!super::log::close_pending_and_refund_inner(&state, ids[5], 408, "timeout", "recovery", true).await);
    assert!(super::log::close_pending_and_refund_inner(&state, ids[3], 500, "failure", "refund", false).await);
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(ids[4]).execute(&mut *writer).await.unwrap();
    sqlx::query("UPDATE logs SET mc_quota_reservation_version = 1 WHERE id = $1").bind(ids[4]).execute(&mut *writer).await.unwrap();
    let task_state = state.clone();
    let race_id = ids[4];
    let mut closer = tokio::spawn(async move { super::log::close_pending_and_refund_inner(&task_state, race_id, 408, "timeout", "recovery", true).await });
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut closer).await.is_err());
    writer.commit().await.unwrap();
    assert!(!closer.await.unwrap());
    let statuses: Vec<i64> = sqlx::query_scalar("SELECT status_code FROM logs WHERE id = ANY($1) ORDER BY id").bind(&ids).fetch_all(&pool).await.unwrap();
    assert_eq!(statuses, vec![0, 0, 0, 500, 0, 0]);
    let conflict: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed, mc_image_ref_conflict) VALUES ('evidence-user', 0, 'model', 0, 0, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    assert!(!super::log::close_pending_and_refund_inner(&state, conflict, 500, "failure", "refund", false).await);
    assert!(!super::log::close_pending_and_refund_inner(&state, conflict, 408, "timeout", "recovery", true).await);
    assert_eq!(sqlx::query_scalar::<_, i64>("SELECT status_code FROM logs WHERE id = $1").bind(conflict).fetch_one(&pool).await.unwrap(), 0);
    let orphan: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed, mc_quota_reservation_version) VALUES ('missing-evidence-user', 0, 'model', 0, 0, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    assert!(!super::log::close_pending_and_refund_inner(&state, orphan, 408, "timeout", "recovery", true).await);
    let orphan_status: i64 = sqlx::query_scalar("SELECT status_code FROM logs WHERE id = $1").bind(orphan).fetch_one(&pool).await.unwrap();
    assert_eq!(orphan_status, 0);
    Box::pin(exercise_pending_close_race(&pool, &state)).await;
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_pending_close_race(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>) {
    for protect in [false, true] {
        let id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed) VALUES ('evidence-user', 0, 'model', 0, 0) RETURNING id").fetch_one(pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *writer).await.unwrap();
        sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, 1, 'evidence-user', 7, 0, 'd', 'w', 'm', 'UTC', 0)").bind(id).execute(&mut *writer).await.unwrap();
        let mut close = Box::pin(super::log::close_pending_and_refund_inner(state, id, 500, "failure", "refund", protect));
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut close).await.is_err());
        let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%SELECT user_id, cost, pre_deduct_gift%FROM logs%FOR UPDATE%'").fetch_one(pool).await.unwrap();
        assert_eq!(waiting, 1);
        writer.commit().await.unwrap();
        assert!(!close.await);
        let row: (i64, i64) = sqlx::query_as("SELECT status_code, (SELECT count(*) FROM mc_token_quota_reservations WHERE log_id = $1) FROM logs WHERE id = $1").bind(id).fetch_one(pool).await.unwrap();
        assert_eq!(row, (0, 1));
    }
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
async fn synchronous_settlement_preserves_merchant_evidence_on_zero_ownership() {
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
    assert!(name.starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(8).after_connect(|conn, _| Box::pin(async move {
        sqlx::query("SET default_transaction_isolation = 'repeatable read'").execute(conn).await?;
        Ok(())
    })).connect(&url).await.unwrap();
    crate::db::migrations::run_pg(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('reserve-owner', '905001', 'reserve_owner', 'owner@reserve.test', 'unused'), ('reserve-user', '905002', 'reserve_user', 'user@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('reserve-owner', 'RSVTEST', 'Reserve test', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1, balance = 10, gift_balance = 1, timezone = 'UTC' WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('reserve-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let model_id: i64 = sqlx::query_scalar("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('rsv001', 'reserve model', 'reserve-model', $1, 1, 1, 1) RETURNING id").bind(rule).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('rsv001', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'rsv001', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE id = $1").bind(model_id).fetch_one(&pool).await.unwrap();
    let token: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, token_key, quota_limit) VALUES ('reserve-user', 'reserve-token', 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let second: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });

    let token_row: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE id = $1").bind(token).fetch_one(&pool).await.unwrap();
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let prepay_wait: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, 'rsv001', 0, 0) RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let funds_before: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    let mut deletion_barrier = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *deletion_barrier).await.unwrap();
    crate::api::users::lock_user_lifecycle(&mut deletion_barrier, "reserve-user", false).await.unwrap();
    sqlx::query("UPDATE logs SET is_completed = 1 WHERE id = $1").bind(prepay_wait).execute(&mut *deletion_barrier).await.unwrap();
    let mut delayed_prepay = Box::pin(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(prepay_wait), false, false, merchant, Some(&model)));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut delayed_prepay).await.is_err());
    let prepay_waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared%merchant_user_lifecycle%'").fetch_one(&pool).await.unwrap();
    assert_eq!(prepay_waiting, 1);
    deletion_barrier.commit().await.unwrap();
    assert!(delayed_prepay.await.is_err());
    let funds_after: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(funds_after, funds_before);
    assert_eq!(sqlx::query_scalar::<_, f64>("SELECT cost FROM logs WHERE id = $1").bind(prepay_wait).fetch_one(&pool).await.unwrap(), 0.0);
    let prepay_first: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', $1, $2, 'rsv001', 0, 0) RETURNING id").bind(merchant).bind(token).fetch_one(&pool).await.unwrap();
    let mut log_block = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(prepay_first).execute(&mut *log_block).await.unwrap();
    let mut first_prepay = Box::pin(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 0.0, Some(prepay_first), false, false, merchant, Some(&model)));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut first_prepay).await.is_err());
    let mut deletion = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *deletion).await.unwrap();
    let mut exclusive = Box::pin(crate::api::users::lock_user_lifecycle(&mut deletion, "reserve-user", false));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut exclusive).await.is_err());
    let delete_waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock(%merchant_user_lifecycle%'").fetch_one(&pool).await.unwrap();
    assert_eq!(delete_waiting, 1);
    log_block.commit().await.unwrap();
    assert_eq!(first_prepay.await.unwrap(), (0.0, 0.0));
    exclusive.await.unwrap();
    assert!(matches!(crate::api::users::reject_known_merchant_user_deletion(&mut *deletion, "reserve-user").await, Err(crate::error::AppError::Conflict(_))));
    deletion.rollback().await.unwrap();
    sqlx::query("DELETE FROM mc_token_quota_reservations WHERE log_id = $1 AND amount = 0").bind(prepay_first).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM logs WHERE id = ANY($1)").bind(vec![prepay_wait, prepay_first]).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('inflight-user', '905099', 'inflight_user', 'inflight@reserve.test', 'unused')").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('lifecycle-user', '905098', 'lifecycle_user', 'lifecycle@reserve.test', 'unused')").execute(&pool).await.unwrap();
    let mut deleted_token = token_row.clone();
    deleted_token.user_id = "lifecycle-user".into();
    let mut deleting = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *deleting).await.unwrap();
    crate::api::users::lock_user_lifecycle(&mut deleting, "lifecycle-user", false).await.unwrap();
    sqlx::query("DELETE FROM users WHERE id = 'lifecycle-user'").execute(&mut *deleting).await.unwrap();
    let mut delayed_log = Box::pin(super::record_pending_log(super::PendingLog {
        state: &state, token: &deleted_token, model: "reserve-model", endpoint: "/v1/chat/completions", is_stream: 0,
        request_content: None, upstream_url: None, channel: &channel, plugin_tag: None, category: Some("聊天"), db_model: Some(&model),
        billing_rule: None, forward_eid: None, requested_log_id: None, task_id: None, inflight_seq: Default::default(),
    }));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut delayed_log).await.is_err());
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared%merchant_user_lifecycle%'").fetch_one(&pool).await.unwrap();
    assert_eq!(waiting, 1);
    deleting.commit().await.unwrap();
    assert!(matches!(delayed_log.await, Err(crate::error::AppError::Unauthorized)));
    let orphaned: i64 = sqlx::query_scalar("SELECT count(*) FROM logs WHERE user_id = 'lifecycle-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(orphaned, 0);
    let mut inflight_token = token_row.clone();
    inflight_token.user_id = "inflight-user".into();
    let pending = |seq| super::PendingLog {
        state: &state, token: &inflight_token, model: "reserve-model", endpoint: "/v1/chat/completions", is_stream: 0,
        request_content: None, upstream_url: None, channel: &channel, plugin_tag: None, category: Some("聊天"), db_model: Some(&model),
        billing_rule: None, forward_eid: None, requested_log_id: None, task_id: None,
        inflight_seq: super::PreLogHold { inflight_seq: Some(("inflight-user".into(), crate::models::InflightCat::Chat, seq, 1, false)), ..Default::default() },
    };
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('relay_inflight:' || $1, 0))")
        .bind("inflight-user").execute(&mut *blocker).await.unwrap();
    let release = async {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock(hashtextextended(''relay_inflight:%'").fetch_one(&pool).await.unwrap();
                if waiting >= 2 { break; }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        blocker.commit().await.unwrap();
    };
    let (first_pending, second_pending, ()) = tokio::join!(super::record_pending_log(pending(1)), super::record_pending_log(pending(2)), release);
    assert_ne!(first_pending.is_ok(), second_pending.is_ok());
    assert!(matches!(first_pending.err().or_else(|| second_pending.err()), Some(crate::error::AppError::TooManyRequests(_))));
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE user_id = 'inflight-user' AND status_code = 0 AND is_completed = 0").fetch_one(&pool).await.unwrap();
    assert_eq!(count, 1);
    sqlx::query("DELETE FROM logs WHERE user_id = 'inflight-user'").execute(&pool).await.unwrap();
    sqlx::query("CREATE TABLE inflight_process_results (result TEXT NOT NULL)").execute(&pool).await.unwrap();
    struct ChildGuard(std::process::Child);
    impl Drop for ChildGuard { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('relay_inflight:' || $1, 0))")
        .bind("inflight-user").execute(&mut *blocker).await.unwrap();
    let spawn = |category: &str| ChildGuard(std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "relay::proxy::tests::inflight_external_worker"])
        .env("MERCHANT_RESERVATION_TEST_URL", &url).env("MERCHANT_INFLIGHT_PROCESS_WORKER", category).env("RUST_MIN_STACK", "16777216")
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().unwrap());
    let mut workers = [spawn("chat"), spawn("image")];
    tokio::time::timeout(std::time::Duration::from_secs(10), async { loop {
        let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock(hashtextextended(''relay_inflight:%'").fetch_one(&pool).await.unwrap();
        if waiting >= 2 { break; }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }}).await.unwrap();
    blocker.commit().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), async { loop {
        if workers.iter_mut().all(|worker| worker.0.try_wait().unwrap().is_some_and(|status| status.success())) { break; }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }}).await.unwrap();
    let results: Vec<String> = sqlx::query_scalar("SELECT result FROM inflight_process_results ORDER BY result").fetch_all(&pool).await.unwrap();
    assert_eq!(results, ["accepted", "limited"]);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE user_id = 'inflight-user' AND status_code = 0 AND is_completed = 0").fetch_one(&pool).await.unwrap();
    assert_eq!(count, 1);
    let existing_category: String = sqlx::query_scalar("SELECT action_type FROM logs WHERE user_id = 'inflight-user' AND is_completed = 0").fetch_one(&pool).await.unwrap();
    let other_category = if existing_category == "聊天" { "图片" } else { "聊天" };
    assert!(matches!(crate::relay::relay_settings::enforce_inflight_gate_scoped(&state.db, &inflight_token, 0.0, other_category).await, Err(crate::error::AppError::TooManyRequests(_))));
    sqlx::query("DELETE FROM logs WHERE user_id = 'inflight-user'").execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM inflight_process_results").execute(&pool).await.unwrap();
    let mut blocker = pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('relay_inflight:' || $1, 0))")
        .bind("inflight-user").execute(&mut *blocker).await.unwrap();
    let mut workers = [spawn("chat"), spawn("unlimited")];
    tokio::time::timeout(std::time::Duration::from_secs(10), async { loop {
        let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock(hashtextextended(''relay_inflight:%'").fetch_one(&pool).await.unwrap();
        if waiting >= 2 { break; }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }}).await.unwrap();
    blocker.commit().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), async { loop {
        if workers.iter_mut().all(|worker| worker.0.try_wait().unwrap().is_some_and(|status| status.success())) { break; }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }}).await.unwrap();
    let results: Vec<String> = sqlx::query_scalar("SELECT result FROM inflight_process_results ORDER BY result").fetch_all(&pool).await.unwrap();
    assert_eq!(results, ["accepted", "limited"]);
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE user_id = 'inflight-user' AND status_code = 0 AND is_completed = 0").fetch_one(&pool).await.unwrap();
    assert_eq!(count, 1);
    sqlx::query("DELETE FROM logs WHERE user_id = 'inflight-user'").execute(&pool).await.unwrap();
    let global = || super::PendingLog { category: Some("图片"), inflight_seq: super::PreLogHold { inflight_seq: Some(("inflight-user".into(), crate::models::InflightCat::Image, 3, 1, true)), ..Default::default() }, ..pending(3) };
    let unlimited = || super::PendingLog { inflight_seq: Default::default(), ..pending(4) };
    let global_id = super::record_pending_log(global()).await.unwrap();
    assert!(matches!(super::record_pending_log(unlimited()).await, Err(crate::error::AppError::TooManyRequests(_))));
    sqlx::query("UPDATE logs SET is_completed = 1 WHERE id = $1").bind(global_id).execute(&pool).await.unwrap();
    let unlimited_id = super::record_pending_log(unlimited()).await.unwrap();
    assert!(matches!(super::record_pending_log(global()).await, Err(crate::error::AppError::TooManyRequests(_))));
    sqlx::query("UPDATE logs SET is_completed = 1 WHERE id = $1").bind(unlimited_id).execute(&pool).await.unwrap();
    assert!(super::record_pending_log(global()).await.is_ok());
    sqlx::query("UPDATE users SET merchant_id = 0 WHERE id = 'reserve-user'").execute(&pool).await.unwrap();
    // The lifecycle lock timing out must not turn a successful upstream call into a refund.
    let timeout_pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(|conn, _| Box::pin(async move {
        sqlx::query("SET lock_timeout = '3s'").execute(conn).await?;
        Ok(())
    })).connect(&url).await.unwrap();
    let timeout_state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: timeout_pool },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let protected_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed, cost, pre_deduct_gift, billing_detail) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0, 2, 1, '预扣冻结') RETURNING id").bind(token).fetch_one(&pool).await.unwrap();
    let wallet_before: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    let logs_before: i64 = sqlx::query_scalar("SELECT count(*) FROM logs WHERE user_id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    let timeout_bill = |id| super::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&timeout_state, &token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: id, usage: Default::default(), cost: 2.0, pre_deducted: 2.0, pre_deduct_gift: 1.0,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: None, upstream_req: None,
        detail: Some("结算".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    let mut lifecycle_block = pool.begin().await.unwrap();
    crate::api::users::lock_user_lifecycle(&mut lifecycle_block, "reserve-user", false).await.unwrap();
    for id in [Some(protected_log), None] {
        let mut billing = Box::pin(super::record_and_bill_inner(timeout_bill(id)));
        assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut billing).await.is_err());
        let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock_shared%merchant_user_lifecycle%'").fetch_one(&pool).await.unwrap();
        assert_eq!(waiting, 1);
        assert!(!billing.await);
    }
    lifecycle_block.rollback().await.unwrap();
    let wallet_after: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(wallet_after, wallet_before);
    let protected_after: (i64, i64, f64, f64, String) = sqlx::query_as("SELECT status_code, is_completed, cost, pre_deduct_gift, billing_detail FROM logs WHERE id = $1").bind(protected_log).fetch_one(&pool).await.unwrap();
    assert_eq!(protected_after, (0, 0, 2.0, 1.0, "预扣冻结".into()));
    let logs_after: i64 = sqlx::query_scalar("SELECT count(*) FROM logs WHERE user_id = 'reserve-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(logs_after, logs_before);
    let ids: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed, mc_quota_reservation_version, billing_features) SELECT 'reserve-user', 0, $1, 'rsv001', 0, 0, CASE WHEN n = 1 THEN 1 ELSE 0 END, CASE WHEN n = 3 THEN '{\"locked_merchant\":{\"merchant_id\":7}}' ELSE NULL END FROM generate_series(1, 6) n RETURNING id").bind(token).fetch_all(&pool).await.unwrap();
    let review: i64 = sqlx::query_scalar("INSERT INTO mc_ark_task_review (binding_id, account_id, endpoint_id, task_id, model, task_status, split_amount, is_estimated, task_created_time, total_tokens, merchant_id, user_id, reason) VALUES (1, 1, 'ep', 'task', 'rsv001', 'success', 0, false, '', 0, $1, 'reserve-user', 'ownership_unverified') RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_ark_settlements (review_id, source_log_id) VALUES ($1, $2)").bind(review).bind(ids[5]).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, $2, 'reserve-user', $3, 0, 'd', 'w', 'm', 'UTC', 0)").bind(ids[1]).bind(token).bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_profit_events (merchant_id, source_log_id, state_version, model_mid, charge, base_cost, profit, event_type, source_user_id) VALUES ($1, $2, 1, 'rsv001', 1, 0, 0, 'sale', 'reserve-user')").bind(merchant).bind(ids[3]).execute(&pool).await.unwrap();
    for id in [ids[0], ids[1], ids[2], ids[3], ids[5]] {
        assert!(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(id), false, false, 0, Some(&model)).await.is_err());
        assert!(Box::pin(super::prepay::pre_deduct_or_intercept(&state, &token_row, &channel, "reserve-model", 0.0, "/v1/videos", std::time::Instant::now(), 0, "", "", None, Some(id), Some(&model), None, 0)).await.is_err());
    }
    assert_eq!(Box::pin(super::prepay::pre_deduct_or_intercept(&state, &token_row, &channel, "reserve-model", 0.0, "/v1/videos", std::time::Instant::now(), 0, "", "", None, Some(ids[4]), Some(&model), None, 0)).await.unwrap(), (0.0, 0.0));
    let direct_retry: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed, cost) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0, 1) RETURNING id").bind(token).fetch_one(&pool).await.unwrap();
    assert_eq!(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(direct_retry), false, false, 0, Some(&model)).await.unwrap(), (0.0, 1.0));
    sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'reserve-user'").bind(merchant).execute(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(direct_retry), false, false, 0, Some(&model)).await.is_err());
    sqlx::query("UPDATE users SET merchant_id = 0 WHERE id = 'reserve-user'").execute(&pool).await.unwrap();
    Box::pin(exercise_prepay_isolation(&pool, &state, &model, token, merchant)).await;
    let bill = |id| super::BillRecord {
        db_rule: None,
        ctx: crate::relay::ha::HaBillCtx::new(&state, &token_row, "reserve-model", "/v1/videos").category("视频").db(Some(&model)),
        channel: &channel, log_id: Some(id), usage: Default::default(), cost: 0.0, pre_deducted: 0.0, pre_deduct_gift: 0.0,
        latency_ms: 1, is_stream: 0, status_code: 200, error_msg: None, request: None, response: None, upstream_req: None,
        detail: Some("结算".into()), features: None, time_multiplier: None, plugin_tag: None, upstream_request_id: None,
    };
    let conflict: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed, mc_image_ref_conflict) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0, 1) RETURNING id").bind(token).fetch_one(&pool).await.unwrap();
    assert!(super::prepay::pre_deduct(&state, "reserve-user", "reserve-model", 1.0, Some(conflict), false, false, 0, Some(&model)).await.is_err());
    assert!(Box::pin(super::prepay::pre_deduct_or_intercept(&state, &token_row, &channel, "reserve-model", 0.0, "/v1/videos", std::time::Instant::now(), 0, "", "", None, Some(conflict), Some(&model), None, 0)).await.is_err());
    assert!(!Box::pin(super::record_and_bill_inner(bill(conflict))).await);
    assert_eq!(sqlx::query_as::<_, (i64, i64)>("SELECT status_code, is_completed FROM logs WHERE id = $1").bind(conflict).fetch_one(&pool).await.unwrap(), (0, 0));
    Box::pin(exercise_sync_owner_conflicts(&pool, token, merchant, &bill)).await;
    let race: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0) RETURNING id").bind(token).fetch_one(&pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(race).execute(&mut *writer).await.unwrap();
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, $2, 'reserve-user', $3, 0, 'd', 'w', 'm', 'UTC', 0)").bind(race).bind(token).bind(merchant).execute(&mut *writer).await.unwrap();
    let mut settlement = Box::pin(super::record_and_bill_inner(bill(race)));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut settlement).await.is_err());
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%FOR UPDATE OF l%'").fetch_one(&pool).await.unwrap();
    assert_eq!(waiting, 1);
    writer.commit().await.unwrap();
    assert!(!settlement.await);
    let status: (i64, i64) = sqlx::query_as("SELECT status_code, is_completed FROM logs WHERE id = $1").bind(race).fetch_one(&pool).await.unwrap();
    assert_eq!(status, (0, 0));
    for id in &ids[..4] { assert!(!Box::pin(super::record_and_bill_inner(bill(*id))).await); }
    assert!(!Box::pin(super::record_and_bill_inner(bill(ids[5]))).await);
    assert!(Box::pin(super::record_and_bill_inner(bill(ids[4]))).await);
    let rows: Vec<(i64, i64)> = sqlx::query_as("SELECT status_code, is_completed FROM logs WHERE id = ANY($1) ORDER BY id").bind(&ids).fetch_all(&pool).await.unwrap();
    assert_eq!(rows, vec![(0, 0), (0, 0), (0, 0), (0, 0), (200, 1), (0, 0)]);
    let _ = (first, second);
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "worker for isolated cross-process inflight test"]
async fn inflight_external_worker() {
    let category = match std::env::var("MERCHANT_INFLIGHT_PROCESS_WORKER").as_deref() {
        Ok("chat") => (crate::models::InflightCat::Chat, "聊天", true),
        Ok("image") => (crate::models::InflightCat::Image, "图片", true),
        Ok("unlimited") => (crate::models::InflightCat::Image, "图片", false),
        _ => return,
    };
    let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
    assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).after_connect(|conn, _| Box::pin(async move {
        sqlx::query("SET default_transaction_isolation = 'repeatable read'").execute(conn).await?;
        Ok(())
    })).connect(&url).await.unwrap();
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let channel: crate::models::Channel = serde_json::from_value(serde_json::json!({
        "id": 0, "name": "test", "provider_type": "test", "base_url": "https://example.test", "api_key": "", "models": "[]", "model_mapping": "{}",
        "user_groups": "[]", "exclude_user_groups": "[]", "sort_order": 0, "priority": 0, "weight": 1, "status": 1,
        "quota_limit": -1, "quota_used": 0, "daily_quota_limit": 0, "daily_quota_used": 0, "weekly_quota_limit": 0, "weekly_quota_used": 0,
        "monthly_quota_limit": 0, "monthly_quota_used": 0, "last_reset_day": "", "last_reset_week": "", "last_reset_month": "", "config": "{}", "rate": 1,
        "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z"
    })).unwrap();
    let mut token: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE token_key = 'reserve-token'").fetch_one(&pool).await.unwrap();
    token.user_id = "inflight-user".into();
    let model: crate::models::Model = sqlx::query_as("SELECT * FROM models WHERE mid = 'rsv001'").fetch_one(&pool).await.unwrap();
    let result = super::record_pending_log(super::PendingLog {
        state: &state, token: &token, model: "reserve-model", endpoint: "/v1/chat/completions", is_stream: 0,
        request_content: None, upstream_url: None, channel: &channel, plugin_tag: None, category: Some(category.1), db_model: Some(&model),
        billing_rule: None, forward_eid: None, requested_log_id: None, task_id: None,
        inflight_seq: super::PreLogHold { inflight_seq: category.2.then_some(("inflight-user".into(), category.0, 1, 1, true)), ..Default::default() },
    }).await;
    let label = match result { Ok(_) => "accepted", Err(crate::error::AppError::TooManyRequests(_)) => "limited", Err(e) => panic!("unexpected inflight result: {e:?}") };
    sqlx::query("INSERT INTO inflight_process_results (result) VALUES ($1)").bind(label).execute(&pool).await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_sync_owner_conflicts<'a>(pool: &sqlx::PgPool, token: i64, merchant: i64, bill: &impl Fn(i64) -> super::BillRecord<'a>) {
    let damaged: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed, billing_features) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0, $2) RETURNING id").bind(token).bind(r#"{"locked_merchant":{"merchant_id":7"#).fetch_one(pool).await.unwrap();
    assert!(!Box::pin(super::record_and_bill_inner(bill(damaged))).await);
    let stored: (i64, Option<String>) = sqlx::query_as("SELECT status_code, billing_features FROM logs WHERE id = $1").bind(damaged).fetch_one(pool).await.unwrap();
    assert_eq!(stored, (0, Some(r#"{"locked_merchant":{"merchant_id":7"#.into())));
    let wrong_user: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-owner', 0, $1, 'rsv001', 0, 0) RETURNING id").bind(token).fetch_one(pool).await.unwrap();
    assert!(!Box::pin(super::record_and_bill_inner(bill(wrong_user))).await);
    let owner_race: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0) RETURNING id").bind(token).fetch_one(pool).await.unwrap();
    let mut owner_writer = pool.begin().await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'reserve-user'").bind(merchant).execute(&mut *owner_writer).await.unwrap();
    let mut owner_settlement = Box::pin(super::record_and_bill_inner(bill(owner_race)));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut owner_settlement).await.is_err());
    let owner_waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%SELECT merchant_id FROM users%FOR UPDATE%'").fetch_one(pool).await.unwrap();
    assert_eq!(owner_waiting, 1);
    owner_writer.commit().await.unwrap();
    assert!(!owner_settlement.await);
    let owner_status: (i64, i64) = sqlx::query_as("SELECT status_code, is_completed FROM logs WHERE id = $1").bind(owner_race).fetch_one(pool).await.unwrap();
    assert_eq!(owner_status, (0, 0));
    sqlx::query("UPDATE users SET merchant_id = 0 WHERE id = 'reserve-user'").execute(pool).await.unwrap();
}

#[cfg(feature = "commercial_plugins")]
async fn exercise_prepay_isolation(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, model: &crate::models::Model, token: i64, merchant: i64) {
    let id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, token_id, model_mid, status_code, is_completed) VALUES ('reserve-user', 0, $1, 'rsv001', 0, 0) RETURNING id").bind(token).fetch_one(pool).await.unwrap();
    let before: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(pool).await.unwrap();
    let mut writer = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *writer).await.unwrap();
    sqlx::query("INSERT INTO mc_token_quota_reservations (log_id, token_id, user_id, merchant_id, amount, day, week, month, token_timezone, timezone_revision) VALUES ($1, $2, 'reserve-user', $3, 0, 'd', 'w', 'm', 'UTC', 0)").bind(id).bind(token).bind(merchant).execute(&mut *writer).await.unwrap();
    let mut prepay = Box::pin(super::prepay::pre_deduct(state, "reserve-user", "reserve-model", 1.0, Some(id), false, false, 0, Some(model)));
    assert!(tokio::time::timeout(std::time::Duration::from_millis(100), &mut prepay).await.is_err());
    let waiting: i64 = sqlx::query_scalar("SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE '%SELECT cost, pre_deduct_gift%'").fetch_one(pool).await.unwrap();
    assert_eq!(waiting, 1);
    writer.commit().await.unwrap();
    assert!(prepay.await.is_err());
    let after: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'reserve-user'").fetch_one(pool).await.unwrap();
    assert_eq!(before, after);
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "run via isolated merchant embedding test script with disposable PostgreSQL"]
async fn merchant_mock_embedding_e2e_isolated() {
    let _ = tracing_subscriber::fmt().with_max_level(tracing::Level::WARN).try_init();
    let url = std::env::var("MERCHANT_E2E_TEST_URL").unwrap();
    let parsed = reqwest::Url::parse(&url).unwrap();
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert_eq!(parsed.path(), "/merchant_goal_e2e_mock");
    assert!(parsed.query().is_none());
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(10).connect(&url).await.unwrap();
    let schema: String = sqlx::query_scalar("SELECT current_schema()").fetch_one(&pool).await.unwrap();
    assert_eq!(schema, "public");
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p', 'v', 'm', 'f')").fetch_one(&pool).await.unwrap();
    assert_eq!(tables, 0, "the isolated merchant test database must be empty");
    let p = pool.clone(); tokio::spawn(async move { Box::pin(crate::db::migrations::run_pg(&p)).await }).await.unwrap().unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance) VALUES ('e2e-owner', '971001', 'e2e_owner', 'owner@e2e.invalid', 'unused', 0, 0)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO user_levels (name, group_key, commission_ratio, commission_basis, marketing_enabled) VALUES ('E2E affiliate', 'e2e-affiliate', 0.1, 'consumption', 1)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, user_group, balance, gift_balance, referred_by) VALUES ('e2e-inviter', '971003', 'e2e_inviter', 'inviter@e2e.invalid', 'unused', 'e2e-affiliate', 0, 0, NULL), ('e2e-direct', '971004', 'e2e_direct', 'direct@e2e.invalid', 'unused', 'default', 10, 1, 'e2e-inviter')").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, role) VALUES ('e2e-admin', '971005', 'e2e_admin', 'admin@e2e.invalid', 'unused', 'admin')").execute(&pool).await.unwrap();
    sqlx::query("UPDATE plugins SET is_enabled = 1, allowed_levels = 'all' WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    sqlx::query("UPDATE plugins SET is_enabled = 1, allowed_levels = 'all' WHERE name = 'model_marketplace'").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO plugin_configs (plugin_name, config_key, config_value) VALUES ('model_marketplace', 'mp_allow_guest', 'true') ON CONFLICT (plugin_name, config_key) DO UPDATE SET config_value = EXCLUDED.config_value").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO settings (key, value) VALUES ('registration_settings', $1) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value")
        .bind(r#"{"enable_username_registration":true,"ip_rate_limit_enabled":false}"#).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('e2e-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let near_one = std::env::var("MERCHANT_E2E_NEAR_ONE").is_ok();
    if near_one {
        sqlx::query("UPDATE billing_rules SET extended_config = $1 WHERE id = $2")
            .bind(r#"{"enable_time_multipliers":true,"time_multipliers":[{"all_day":true,"days":[1,2,3,4,5,6,7],"multiplier":1.000009}]}"#).bind(rule).execute(&pool).await.unwrap();
    }
    sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('e2emid', 'e2e model', 'e2emodel', $1, 1, 1, 1)").bind(rule).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('e2e-hidden', 'hidden model', 'hidden-model', $1, 1, 1, 1)").bind(rule).execute(&pool).await.unwrap();
    let released_refund_recovery = std::env::var_os("MERCHANT_E2E_RELEASED_REFUND_RECOVERY").is_some();
    let fixed_null_usage = std::env::var_os("MERCHANT_E2E_FIXED_NULL_USAGE").is_some();
    if fixed_null_usage {
        sqlx::query("UPDATE billing_rules SET billing_type='requests', billing_rule='fixed', fixed_rate=1 WHERE id=$1")
            .bind(rule).execute(&pool).await.unwrap();
    }
    let failure = std::env::var("MERCHANT_EMBED_FAILURE").is_ok() || released_refund_recovery;
    let disconnect = std::env::var("MERCHANT_E2E_DISCONNECT").is_ok();
    let protected_panic = std::env::var("MERCHANT_E2E_PROTECTED_PANIC").is_ok();
    let ha_panic = std::env::var("MERCHANT_E2E_HA_PANIC").is_ok();
    // Run only in the isolated source copy whose merchant relay gate is bypassed by the test script.
    let gateway_unknown = std::env::var_os("MERCHANT_E2E_AMBIGUOUS_GATEWAY").is_some();
    let ha_review = std::env::var("MERCHANT_E2E_HA_REVIEW").is_ok() || gateway_unknown;
    // HA cache is process-global: run this comparison in a single-test isolated process.
    let ha_success = std::env::var("MERCHANT_E2E_HA_SUCCESS").is_ok();
    assert!(!ha_review || (!ha_panic && !disconnect && !protected_panic));
    let direct_panic = std::env::var("MERCHANT_E2E_DIRECT_PANIC").is_ok();
    let ownership_change = std::env::var("MERCHANT_E2E_OWNER_CHANGE").is_ok();
    let delist_in_flight = std::env::var("MERCHANT_E2E_DELIST_IN_FLIGHT").is_ok();
    let mcp_scope = std::env::var("MERCHANT_E2E_MCP_SCOPE").is_ok();
    let mobile_scope = std::env::var("MERCHANT_E2E_MOBILE_SCOPE").is_ok();
    assert!(!(mcp_scope && mobile_scope));
    assert!(!ha_review || !(failure || near_one || direct_panic || ownership_change || delist_in_flight || mcp_scope || mobile_scope));
    assert!(!ha_success || !(ha_review || ha_panic || disconnect || protected_panic || failure || near_one || direct_panic || ownership_change || delist_in_flight || mcp_scope || mobile_scope || std::env::var("MERCHANT_E2E_DIRECT_ONLY").is_ok() || std::env::var("MERCHANT_E2E_RATE_CHANGE").is_ok()));
    let upstream_calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mock_calls = upstream_calls.clone();
    let entered = std::sync::Arc::new(tokio::sync::Notify::new());
    let resume = std::sync::Arc::new(tokio::sync::Notify::new());
    let mock_entered = entered.clone(); let mock_resume = resume.clone();
    let mock_pool = pool.clone();
    let upstream = axum::Router::new().route("/v1/embeddings", axum::routing::post(move |axum::Json(body): axum::Json<serde_json::Value>| { let pool = mock_pool.clone(); let calls = mock_calls.clone(); let entered = mock_entered.clone(); let resume = mock_resume.clone(); async move {
        let call = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if body["input"] == "direct-only" { return (axum::http::StatusCode::OK, axum::Json(serde_json::json!({"object":"list","data":[{"object":"embedding","index":0,"embedding":[0.1,0.2]}],"model":"e2emodel","usage":{"prompt_tokens":1000000,"total_tokens":1000000}}))); }
        if direct_panic && body["input"] == "direct-panic" { return (axum::http::StatusCode::OK, axum::Json(serde_json::json!({"data":[],"usage":{"prompt_tokens":1}}))); }
        if gateway_unknown { return (axum::http::StatusCode::BAD_GATEWAY, axum::Json(serde_json::json!({"error":"upstream response lost"}))); }
        if disconnect || ha_review { panic!("simulated disconnect after accepting embedding"); }
        if ha_panic && call == 0 { return (axum::http::StatusCode::UNAUTHORIZED, axum::Json(serde_json::json!({"error":{"code":"invalid_api_key"}}))); }
        if delist_in_flight && call == 0 { entered.notify_one(); tokio::time::timeout(std::time::Duration::from_secs(5), resume.notified()).await.unwrap(); }
        sqlx::query("UPDATE mc_merchant_models SET ratio = 2 WHERE model_mid = 'e2emid'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE billing_rules SET prompt_rate = 4 WHERE name = 'e2e-rule'").execute(&pool).await.unwrap();
        if ownership_change { sqlx::query("UPDATE users SET merchant_id = 0 WHERE username = 'e2e_user'").execute(&pool).await.unwrap(); }
        if failure { return (axum::http::StatusCode::UNAUTHORIZED, axum::Json(serde_json::json!({"error":{"code":"invalid_api_key"}}))); }
        let usage = if fixed_null_usage { serde_json::Value::Null } else { serde_json::json!({"prompt_tokens":1000000,"total_tokens":1000000}) };
        (axum::http::StatusCode::OK, axum::Json(serde_json::json!({"object":"list","data":[{"object":"embedding","index":0,"embedding":[0.1,0.2]}],"model":"e2emodel","usage":usage})))
    }}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let upstream_url = format!("http://{}", listener.local_addr().unwrap());
    let upstream_task = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    if ha_panic || ha_review || ha_success {
        let first: i64 = sqlx::query_scalar("INSERT INTO channel_configs (name, provider_type, base_url, api_key, priority, status, yid) VALUES ('ha-first', 'openai', $1, 'unused', 2, 1, 'ha-first') RETURNING id").bind(&upstream_url).fetch_one(&pool).await.unwrap();
        let second: i64 = sqlx::query_scalar("INSERT INTO channel_configs (name, provider_type, base_url, api_key, priority, status, yid) VALUES ('ha-second', 'openai', $1, 'unused', 1, 1, 'ha-second') RETURNING id").bind(&upstream_url).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO channels (name, provider_type, base_url, api_key, models, status, config) VALUES ('e2e-ha', 'high_availability_group', '', 'unused', '[\"e2emodel\",\"hidden-model\"]', 1, $1)").bind(serde_json::json!({"sub_channels":[first, second]}).to_string()).execute(&pool).await.unwrap();
    } else {
        sqlx::query("INSERT INTO channels (name, provider_type, base_url, api_key, models, status) VALUES ('e2e-channel', 'openai', $1, 'unused', '[\"e2emodel\",\"hidden-model\"]', 1)").bind(upstream_url).execute(&pool).await.unwrap();
    }
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: "merchant-e2e".into(), encryption_key: "merchant-e2e-test-receipts".into(), default_user_quota: 0.0, register_enabled: true, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let signup_app = crate::api::build_router(state.clone());
    let signup_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let admin_base = format!("http://{}{}", signup_listener.local_addr().unwrap(), state.config.admin_api_prefix);
    let public_base = format!("http://{}/api/v1", signup_listener.local_addr().unwrap());
    let signup_url = format!("{public_base}/auth/register");
    let signup_server = tokio::spawn(async move { axum::serve(signup_listener, signup_app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap() });
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let owner_token = crate::auth::create_token("e2e-owner", "e2e_owner", "user", "merchant-e2e").unwrap();
    let admin_token = crate::auth::create_token("e2e-admin", "e2e_admin", "admin", "merchant-e2e").unwrap();
    let eligibility_url = format!("{public_base}/merchant-center/eligibility");
    let eligibility: serde_json::Value = client.get(&eligibility_url).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_eq!(eligibility, serde_json::json!({"can_apply":true,"has_application":false}));
    let profile: serde_json::Value = client.get(format!("{public_base}/merchant-center/me")).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert!(profile.is_null());
    sqlx::query("UPDATE plugins SET allowed_levels = 'e2e-affiliate' WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    let eligibility: serde_json::Value = client.get(&eligibility_url).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_eq!(eligibility, serde_json::json!({"can_apply":false,"has_application":false}));
    let eligibility: serde_json::Value = client.get(&eligibility_url).bearer_auth(&admin_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_eq!(eligibility, serde_json::json!({"can_apply":true,"has_application":false}));
    let response = client.post(format!("{public_base}/merchant-center/apply")).bearer_auth(&owner_token)
        .json(&serde_json::json!({"name":"e2e", "contact":{"email":"owner@e2e.invalid"}, "note":"test"})).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
    sqlx::query("UPDATE plugins SET is_enabled = 0 WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    let eligibility: serde_json::Value = client.get(&eligibility_url).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_eq!(eligibility, serde_json::json!({"can_apply":false,"has_application":false}));
    sqlx::query("UPDATE plugins SET is_enabled = 1, allowed_levels = 'all' WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    let response = client.post(format!("{public_base}/merchant-center/apply")).bearer_auth(&owner_token)
        .json(&serde_json::json!({"name":"e2e", "contact":{"email":"owner@e2e.invalid"}, "note":"test"})).send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::CREATED, "{body}");
    let (merchant, pending): (i64, i64) = sqlx::query_as("SELECT id, status FROM mc_merchants WHERE owner_user_id = 'e2e-owner'").fetch_one(&pool).await.unwrap();
    assert_eq!(pending, 0);
    sqlx::query("UPDATE plugins SET allowed_levels = 'e2e-affiliate' WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    let eligibility: serde_json::Value = client.get(&eligibility_url).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_eq!(eligibility, serde_json::json!({"can_apply":false,"has_application":true}));
    let profile: serde_json::Value = client.get(format!("{public_base}/merchant-center/me")).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_eq!(profile["status"], 0);
    sqlx::query("UPDATE plugins SET allowed_levels = 'all' WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
    let response = client.post(format!("{public_base}/merchant-center/apply")).bearer_auth(&owner_token)
        .json(&serde_json::json!({"name":"e2e", "contact":{"email":"owner@e2e.invalid"}, "note":"test"})).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
    let response = client.put(format!("{admin_base}/merchant-center/admin/merchants/{merchant}")).bearer_auth(&admin_token)
        .json(&serde_json::json!({"expected_status":0,"status":1,"cost_discount":1,"admin_remark":"approved"})).send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::NO_CONTENT, "{body}");
    for merchant_status in [1_i64, 2_i64, 3_i64] {
        sqlx::query("UPDATE mc_merchants SET status = $1 WHERE id = $2").bind(merchant_status).bind(merchant).execute(&pool).await.unwrap();
        let eligibility: serde_json::Value = client.get(&eligibility_url).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
        assert_eq!(eligibility, serde_json::json!({"can_apply":false,"has_application":true}));
        let profile: serde_json::Value = client.get(format!("{public_base}/merchant-center/me")).bearer_auth(&owner_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
        assert_eq!(profile["status"], merchant_status);
    }
    sqlx::query("UPDATE mc_merchants SET status = 1 WHERE id = $1").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("UPDATE users SET is_active = 0 WHERE id = 'e2e-owner'").execute(&pool).await.unwrap();
    let response = client.get(&eligibility_url).bearer_auth(&owner_token).send().await.unwrap();
    if response.status().is_success() {
        let eligibility: serde_json::Value = response.json().await.unwrap();
        assert_eq!(eligibility, serde_json::json!({"can_apply":false,"has_application":false}));
    } else {
        assert!(matches!(response.status(), reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN));
    }
    sqlx::query("UPDATE users SET is_active = 1 WHERE id = 'e2e-owner'").execute(&pool).await.unwrap();
    let response = client.put(format!("{public_base}/merchant-center/profile")).bearer_auth(&owner_token)
        .json(&serde_json::json!({"name":"e2e", "site_name":"E2E Merchant", "logo_url":"/merchant-logo.svg", "favicon_url":"", "site_description":"merchant test", "footer_text":"merchant footer", "contact":{}, "public_contact":"test support"})).send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::NO_CONTENT, "{body}");
    let response = client.put(format!("{admin_base}/merchant-center/admin/pool-models")).bearer_auth(&admin_token)
        .json(&serde_json::json!([{ "model_mid":"e2emid", "is_enabled":1, "min_ratio":1, "max_ratio":3, "default_ratio":1.5, "sort_order":"0" }])).send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::NO_CONTENT, "{body}");
    let response = client.post(format!("{public_base}/merchant-center/domains")).bearer_auth(&owner_token)
        .json(&serde_json::json!({"domain":"merchant-e2e.test"})).send().await.unwrap();
    let status = response.status(); let body: serde_json::Value = response.json().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
    let domain_id = body["id"].as_str().unwrap().parse::<i64>().unwrap();
    assert_eq!(body["domain"], "merchant-e2e.test");
    assert_eq!(body["verify_token"].as_str().unwrap().len(), 64);
    let unverified = client.get(format!("{public_base}/merchant-center/public/tls-ask")).query(&[("domain", "merchant-e2e.test")]).send().await.unwrap();
    assert_eq!(unverified.status(), reqwest::StatusCode::FORBIDDEN);
    // DNS ownership is outside this isolated test; simulate a completed verification.
    sqlx::query("UPDATE mc_domains SET status = 1, verified_at = CURRENT_TIMESTAMP WHERE id = $1 AND merchant_id = $2").bind(domain_id).bind(merchant).execute(&pool).await.unwrap();
    let response = client.put(format!("{public_base}/merchant-center/models")).bearer_auth(&owner_token)
        .json(&serde_json::json!([{ "model_mid":"e2emid", "ratio":3.1, "is_listed":1, "sort_order":"0" }])).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::BAD_REQUEST);
    let response = client.put(format!("{public_base}/merchant-center/models")).bearer_auth(&owner_token)
        .json(&serde_json::json!([{ "model_mid":"e2emid", "ratio":1.5, "is_listed":1, "sort_order":"0" }])).send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::NO_CONTENT, "{body}");
    for (domain, expected) in [("merchant-e2e.test", reqwest::StatusCode::OK), ("unknown-e2e.test", reqwest::StatusCode::FORBIDDEN)] {
        let response = client.get(format!("{public_base}/merchant-center/public/tls-ask")).query(&[("domain", domain)]).send().await.unwrap();
        assert_eq!(response.status(), expected);
        assert_eq!(response.headers().get(reqwest::header::CACHE_CONTROL).unwrap(), "private, no-store");
    }
    let settings: serde_json::Value = client.get(format!("{public_base}/settings")).header(reqwest::header::HOST, "merchant-e2e.test").send().await.unwrap().json().await.unwrap();
    assert_eq!(settings["merchant_domain"], true);
    assert_eq!(settings["site"]["name"], "E2E Merchant");
    assert_eq!(settings["site"]["logo"], "/merchant-logo.svg");
    let response = reqwest::Client::builder().no_proxy().build().unwrap().post(&signup_url).header(reqwest::header::HOST, "merchant-e2e.test")
        .json(&serde_json::json!({"username":"e2e_user", "password":"validpassword", "aff":"971003"})).send().await.unwrap();
    let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
    let user: (String, i64, Option<String>) = sqlx::query_as("SELECT id, merchant_id, referred_by FROM users WHERE username = 'e2e_user'").fetch_one(&pool).await.unwrap();
    assert_eq!(user.1, merchant); assert_eq!(user.2.as_deref(), Some("e2e-inviter"));
    let (uid, code): (String, String) = sqlx::query_as("SELECT u.uid, m.code FROM users u JOIN mc_merchants m ON m.id = u.merchant_id WHERE u.id = $1").bind(&user.0).fetch_one(&pool).await.unwrap();
    for (username, body) in [
        ("e2e_code_buyer", serde_json::json!({"username":"e2e_code_buyer", "password":"validpassword", "merchant_code":code})),
        ("e2e_invited_buyer", serde_json::json!({"username":"e2e_invited_buyer", "password":"validpassword", "aff":uid})),
    ] {
        let response = client.post(&signup_url).header(reqwest::header::HOST, "platform.test").json(&body).send().await.unwrap();
        let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        let registered: (i64, Option<String>) = sqlx::query_as("SELECT merchant_id, referred_by FROM users WHERE username = $1").bind(username).fetch_one(&pool).await.unwrap();
        assert_eq!(registered.0, merchant);
        if username == "e2e_invited_buyer" { assert_eq!(registered.1.as_deref(), Some(user.0.as_str())); }
    }
    let user_token = crate::auth::create_token(&user.0, "e2e_user", "user", "merchant-e2e").unwrap();
    let eligibility: serde_json::Value = client.get(&eligibility_url).bearer_auth(&user_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert_eq!(eligibility, serde_json::json!({"can_apply":false,"has_application":false}));
    let profile: serde_json::Value = client.get(format!("{public_base}/merchant-center/me")).bearer_auth(&user_token).send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
    assert!(profile.is_null());
    let response = client.post(format!("{public_base}/merchant-center/apply")).bearer_auth(&user_token)
        .json(&serde_json::json!({"name":"e2e buyer", "contact":{"email":"buyer@e2e.invalid"}, "note":"test"})).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::FORBIDDEN);
    let settings: serde_json::Value = client.get(format!("{public_base}/settings")).header(reqwest::header::HOST, "platform.test").bearer_auth(&user_token).send().await.unwrap().json().await.unwrap();
    assert_eq!(settings["merchant_domain"], false);
    assert_eq!(settings["site"]["name"], "E2E Merchant");
    assert_eq!(settings["site"]["logo"], "/merchant-logo.svg");
    for (host, token) in [("merchant-e2e.test", None), ("platform.test", Some(&user_token))] {
        let mut request = client.get(format!("{public_base}/marketplace/public")).header(reqwest::header::HOST, host);
        if let Some(token) = token { request = request.bearer_auth(token); }
        let response = request.send().await.unwrap();
        let status = response.status(); let body: serde_json::Value = response.json().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        let models = body["models"].as_array().unwrap();
        assert_eq!(models.len(), 1, "{body}");
        assert_eq!(models[0]["mid"], "e2emid");
        assert_eq!(models[0]["price_factor"], 1.5);
    }
    sqlx::query("UPDATE billing_rules SET prompt_rate = 7 WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    for (host, token) in [("merchant-e2e.test", None), ("platform.test", Some(&user_token))] {
        let mut request = client.get(format!("{public_base}/marketplace/public")).header(reqwest::header::HOST, host);
        if let Some(token) = token { request = request.bearer_auth(token); }
        let body: serde_json::Value = request.send().await.unwrap().json().await.unwrap();
        let model = body["models"].as_array().unwrap().iter().find(|model| model["mid"] == "e2emid").unwrap();
        assert_eq!(model["billing"]["prompt_rate"], 7.0);
        assert_eq!(model["price_factor"], 1.5);
    }
    sqlx::query("UPDATE billing_rules SET prompt_rate = 1 WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    sqlx::query("UPDATE users SET balance = 10, gift_balance = 1 WHERE id = $1").bind(&user.0).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ($1, 'merchant-e2e-key', now())").bind(&user.0).execute(&pool).await.unwrap();
    let previous_ha_enabled = if ha_review || ha_success {
        let previous = crate::relay::relay_settings::get_cached_ha_enabled(&state.db).await;
        sqlx::query("UPDATE api_tokens SET high_availability = 1 WHERE token_key = 'merchant-e2e-key'").execute(&pool).await.unwrap();
        crate::relay::relay_settings::put_cached_ha_enabled(true);
        Some(previous)
    } else { None };
    let mobile_key = if mobile_scope {
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'mobile_app'").execute(&pool).await.unwrap();
        let response = client.post(format!("{public_base}/plugins/mobile_app/token")).bearer_auth(&user_token).send().await.unwrap();
        let status = response.status(); let body: serde_json::Value = response.json().await.unwrap();
        assert_eq!(status, reqwest::StatusCode::OK, "mobile token creation failed");
        Some(body["token_key"].as_str().unwrap().to_string())
    } else { None };
    if mcp_scope {
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'mcp_service'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO plugin_configs (plugin_name, config_key, config_value) VALUES ('mcp_service', 'allowed_model_ids', '[\"e2emodel\"]') ON CONFLICT (plugin_name, config_key) DO UPDATE SET config_value = EXCLUDED.config_value").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO model_types (name) VALUES ('向量') ON CONFLICT (name) DO NOTHING").execute(&pool).await.unwrap();
        sqlx::query("UPDATE models SET type_id = (SELECT id FROM model_types WHERE name = '向量') WHERE mid = 'e2emid'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, name, last_used_at) VALUES ($1, 'merchant-e2e-mcp-key', 'MCP服务', now())").bind(&user.0).execute(&pool).await.unwrap();
    }
    let app = axum::Router::new().route("/v1/embeddings", axum::routing::post(crate::relay::generic::generic_relay)).route("/mcp", axum::routing::post(crate::api::plugins::mcp_service::mcp_post)).layer(axum::middleware::from_fn_with_state(state.clone(), crate::middleware::api_key_middleware)).with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    if std::env::var("MERCHANT_E2E_DIRECT_ONLY").is_ok() {
        let request = |key: &str| client.post(format!("{base}/v1/embeddings")).bearer_auth(key).json(&serde_json::json!({"model":"e2emodel","input":"direct-only"}));
        let denied = request("merchant-e2e-key").send().await.unwrap();
        assert_eq!(denied.status(), reqwest::StatusCode::FORBIDDEN);
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-direct', 'direct-only-key', now())").execute(&pool).await.unwrap();
        let response = request("direct-only-key").send().await.unwrap();
        let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        let direct: (f64, f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.cost, l.is_completed, l.status_code, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = 'direct-only-key' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(direct, (10.0, 0.0, 1.0, 1.0, 1, 200, 0));
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        signup_server.abort(); server.abort(); upstream_task.abort();
        return;
    }
    if let Some(mobile_key) = mobile_key {
        let mut change = pool.begin().await.unwrap();
        sqlx::query("UPDATE api_tokens SET only_playground_2026 = 0 WHERE token_key = $1").bind(&mobile_key).execute(&mut *change).await.unwrap();
        let request = client.post(format!("{base}/v1/embeddings")).bearer_auth(&mobile_key).header("x-playground-2026", "1").header("user-agent", "TokensByteMobile/1.0").json(&serde_json::json!({"model":"e2emodel","input":"hello"}));
        let request = tokio::spawn(async move { request.send().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM api_tokens WHERE id = %FOR UPDATE')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.expect("mobile prepayment did not wait for token scope change");
        change.commit().await.unwrap();
        let response = request.await.unwrap(); let status = response.status(); let body = response.text().await.unwrap();
        assert_eq!(status, reqwest::StatusCode::FORBIDDEN, "{body}"); assert!(body.contains("令牌访问范围已变更"), "{body}");
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        let observed: (f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.status_code, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = $1 ORDER BY l.id DESC LIMIT 1").bind(&mobile_key).fetch_one(&pool).await.unwrap();
        assert_eq!(observed, (10.0, 1.0, 0.0, 403, 1, 0.0, 0));
        sqlx::query("UPDATE api_tokens SET only_playground_2026 = 1 WHERE token_key = $1").bind(&mobile_key).execute(&pool).await.unwrap();
        let response = client.post(format!("{base}/v1/embeddings")).bearer_auth(&mobile_key).header("x-playground-2026", "1").header("user-agent", "TokensByteMobile/1.0").json(&serde_json::json!({"model":"e2emodel","input":"hello"})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let settled: (f64, f64, f64, i64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id), (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = $1 ORDER BY l.id DESC LIMIT 1").bind(&mobile_key).fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (9.5, 0.0, 1.5, 1, 1.5, 0, 1));
        signup_server.abort(); server.abort(); upstream_task.abort(); return;
    }
    if mcp_scope {
        let init = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}});
        assert_eq!(client.post(format!("{base}/mcp")).bearer_auth("merchant-e2e-mcp-key").json(&init).send().await.unwrap().status(), reqwest::StatusCode::OK);
        let mut change = pool.begin().await.unwrap();
        sqlx::query("UPDATE api_tokens SET name = '普通令牌' WHERE token_key = 'merchant-e2e-mcp-key'").execute(&mut *change).await.unwrap();
        let rpc = serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"embed","arguments":{"model":"e2emodel","input":"hello"}}});
        let request = client.post(format!("{base}/mcp")).bearer_auth("merchant-e2e-mcp-key").json(&rpc);
        let request = tokio::spawn(async move { request.send().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM api_tokens WHERE id = %FOR UPDATE')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.expect("MCP prepayment did not wait for token scope change");
        change.commit().await.unwrap();
        let response = request.await.unwrap(); assert_eq!(response.status(), reqwest::StatusCode::OK);
        let payload: serde_json::Value = response.json().await.unwrap();
        assert_eq!(payload["result"]["isError"], true, "{payload}");
        assert!(payload.to_string().contains("令牌访问范围已变更"), "{payload}");
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        let observed: (f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.status_code, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = 'merchant-e2e-mcp-key' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(observed, (10.0, 1.0, 0.0, 403, 1, 0.0, 0));
        sqlx::query("UPDATE api_tokens SET name = 'MCP服务' WHERE token_key = 'merchant-e2e-mcp-key'").execute(&pool).await.unwrap();
        let response = client.post(format!("{base}/mcp")).bearer_auth("merchant-e2e-mcp-key").json(&rpc).send().await.unwrap();
        let payload: serde_json::Value = response.json().await.unwrap();
        assert_eq!(payload["result"]["isError"], false, "{payload}");
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let settled: (f64, f64, f64, i64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id), (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = 'merchant-e2e-mcp-key' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (9.5, 0.0, 1.5, 1, 1.5, 0, 1));
        signup_server.abort(); server.abort(); upstream_task.abort(); return;
    }
    if std::env::var("MERCHANT_E2E_RATE_CHANGE").is_ok() {
        let mut change = pool.begin().await.unwrap();
        sqlx::query("UPDATE billing_rules SET prompt_rate = 'NaN'::float8 WHERE id = $1").bind(rule).execute(&mut *change).await.unwrap();
        let request = client.post(format!("{base}/v1/embeddings")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","input":"hello"}));
        let request = tokio::spawn(async move { request.send().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM billing_rules WHERE id = %FOR SHARE')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.expect("merchant prepayment did not wait for billing rule change");
        change.commit().await.unwrap();
        let response = request.await.unwrap(); assert_eq!(response.status(), reqwest::StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        let observed: (f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.status_code, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = 'merchant-e2e-key' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(observed, (10.0, 1.0, 0.0, 500, 1, 0.0, 0));
        sqlx::query("UPDATE billing_rules SET prompt_rate = 1 WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    }
    if direct_panic {
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-direct', 'direct-panic-key', now())").execute(&pool).await.unwrap();
        let response = client.post(format!("{base}/v1/embeddings")).bearer_auth("direct-panic-key").json(&serde_json::json!({"model":"e2emodel","input":"direct-panic"})).send().await.unwrap();
        let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::INTERNAL_SERVER_ERROR, "{body}");
        let direct: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, l.status_code FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-direct' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(direct, (10.0, 1.0, 0.0, 1, 500));
        assert_eq!(upstream_calls.swap(0, std::sync::atomic::Ordering::SeqCst), 1);
    }
    let denied = client.post(format!("{base}/v1/embeddings")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"hidden-model","input":"hello"})).send().await.unwrap();
    let status = denied.status(); let body = denied.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("商户模型未开放或商户已停用"), "{body}");
    assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    let before: (f64, f64, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used FROM users u JOIN api_tokens t ON t.user_id = u.id WHERE u.id = $1 AND t.token_key = 'merchant-e2e-key'").bind(&user.0).fetch_one(&pool).await.unwrap();
    assert_eq!(before, (10.0, 1.0, 0.0));
    let denied_log: (i64, i64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.cost, l.pre_deduct_gift, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l WHERE l.user_id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
    assert_eq!(denied_log, (403, 1, 0.0, 0.0, 0));
    for billing_rule in ["tiered", "doubao_chat"] {
        sqlx::query("UPDATE billing_rules SET billing_rule = $1, pricing_tiers = $2 WHERE id = $3")
            .bind(billing_rule).bind(r#"[{"max_prompt_tokens":8,"prompt_rate":1,"completion_rate":2},{"max_prompt_tokens":8,"max_completion_tokens":4,"prompt_rate":9,"completion_rate":2}]"#).bind(rule).execute(&pool).await.unwrap();
        let response = client.post(format!("{base}/v1/embeddings")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","input":"hello"})).send().await.unwrap();
        assert!(!response.status().is_success());
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        let unchanged: (f64, f64, f64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = 'merchant-e2e-key' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(unchanged, (10.0, 1.0, 0.0, 1, 0.0, 0));
    }
    sqlx::query("UPDATE billing_rules SET billing_rule = 'standard', pricing_tiers = '[]' WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
    for (update, status, message) in [
        ("UPDATE api_tokens SET allowed_models = '[\"different-model\"]' WHERE token_key = 'merchant-e2e-key'", reqwest::StatusCode::NOT_FOUND, "not allowed to use model"),
        ("UPDATE api_tokens SET allowed_models = 'invalid-json' WHERE token_key = 'merchant-e2e-key'", reqwest::StatusCode::INTERNAL_SERVER_ERROR, "令牌模型权限配置无效"),
        ("UPDATE api_tokens SET is_active = 0 WHERE token_key = 'merchant-e2e-key'", reqwest::StatusCode::FORBIDDEN, "令牌已停用或过期"),
        ("UPDATE api_tokens SET allowed_ips = '203.0.113.1' WHERE token_key = 'merchant-e2e-key'", reqwest::StatusCode::FORBIDDEN, "令牌 IP 白名单已变更"),
        ("UPDATE api_tokens SET only_playground = 1 WHERE token_key = 'merchant-e2e-key'", reqwest::StatusCode::FORBIDDEN, "令牌访问范围已变更"),
    ] {
        let mut change = pool.begin().await.unwrap();
        sqlx::query(update).execute(&mut *change).await.unwrap();
        let request = client.post(format!("{base}/v1/embeddings")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","input":"hello"}));
        let request = tokio::spawn(async move { request.send().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM api_tokens WHERE id = %FOR UPDATE')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.expect("merchant prepayment did not wait for token change");
        change.commit().await.unwrap();
        let response = request.await.unwrap(); let observed_status = response.status(); let body = response.text().await.unwrap();
        assert_eq!(observed_status, status, "{body}"); assert!(body.contains(message), "{body}");
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        let observed: (f64, f64, f64, i64, i64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.status_code, l.is_completed, l.cost, l.pre_deduct_gift, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.user_id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
        assert_eq!(observed, (10.0, 1.0, 0.0, status.as_u16() as i64, 1, 0.0, 0.0, 0));
        sqlx::query("UPDATE api_tokens SET is_active = 1, allowed_models = '[]', allowed_ips = '', only_playground = 0 WHERE token_key = 'merchant-e2e-key'").execute(&pool).await.unwrap();
    }
    let mut disable_user = pool.begin().await.unwrap();
    sqlx::query("UPDATE users SET is_active = 0 WHERE id = $1").bind(&user.0).execute(&mut *disable_user).await.unwrap();
    let request = client.post(format!("{base}/v1/embeddings")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","input":"hello"}));
    let request = tokio::spawn(async move { request.send().await.unwrap() });
    tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
        let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT balance, gift_balance, credit_limit, merchant_id FROM users WHERE id = % FOR UPDATE')").fetch_one(&pool).await.unwrap();
        if waiting { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }}).await.expect("merchant prepayment did not wait for user deactivation");
    disable_user.commit().await.unwrap();
    let response = request.await.unwrap(); let status = response.status(); let body = response.text().await.unwrap();
    assert_eq!(status, reqwest::StatusCode::FORBIDDEN, "{body}"); assert!(body.contains("用户已停用"), "{body}");
    assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    let observed: (f64, f64, f64, i64, i64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.status_code, l.is_completed, l.cost, l.pre_deduct_gift, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.user_id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
    assert_eq!(observed, (10.0, 1.0, 0.0, 403, 1, 0.0, 0.0, 0));
    sqlx::query("UPDATE users SET is_active = 1 WHERE id = $1").bind(&user.0).execute(&pool).await.unwrap();
    let mut listing_barrier = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM mc_merchants WHERE id = $1 FOR UPDATE").bind(merchant).fetch_one(&mut *listing_barrier).await.unwrap();
    let request = client.post(format!("{base}/v1/embeddings")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","input":"hello"}));
    let request = tokio::spawn(async move { request.send().await.unwrap() });
    tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
        let waiting: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT status FROM mc_merchants WHERE id = % FOR SHARE')").fetch_one(&pool).await.unwrap();
        if waiting { break; }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }}).await.unwrap();
    sqlx::query("UPDATE mc_merchant_models SET is_listed = 0 WHERE merchant_id = $1 AND model_mid = 'e2emid'").bind(merchant).execute(&mut *listing_barrier).await.unwrap();
    listing_barrier.commit().await.unwrap();
    let response = request.await.unwrap(); let status = response.status(); let body = response.text().await.unwrap();
    assert_eq!(status, reqwest::StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("商户模型未开放或商户已停用"), "{body}");
    assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
    let balance: (f64, f64, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used FROM users u JOIN api_tokens t ON t.user_id = u.id WHERE u.id = $1 AND t.token_key = 'merchant-e2e-key'").bind(&user.0).fetch_one(&pool).await.unwrap();
    assert_eq!(balance, (10.0, 1.0, 0.0));
    let response = client.put(format!("{public_base}/merchant-center/models")).bearer_auth(&owner_token)
        .json(&serde_json::json!([{ "model_mid":"e2emid", "ratio":1.5, "is_listed":1, "sort_order":"0" }])).send().await.unwrap();
    assert_eq!(response.status(), reqwest::StatusCode::NO_CONTENT);
    let ha_review_key = if ha_review || ha_success {
        let group: i64 = sqlx::query_scalar("SELECT id FROM channels WHERE name = 'e2e-ha'").fetch_one(&pool).await.unwrap();
        let config: i64 = sqlx::query_scalar("SELECT id FROM channel_configs WHERE name = 'ha-first'").fetch_one(&pool).await.unwrap();
        let key = crate::relay::ha::ha_sub_channel_key(group, config);
        state.failed_channels.insert(key.clone(), crate::relay::ha::HaNodeState {
            kind: crate::relay::ha::HaNodeKind::Demoted,
            until: std::time::Instant::now() - std::time::Duration::from_secs(1),
            demote_level: 1, probe_started_at: None, recovery_successes: 1, generation: 1,
        });
        Some((key, config))
    } else { None };
    if released_refund_recovery {
        sqlx::query("ALTER TABLE logs ADD CONSTRAINT e2e_no_close CHECK (status_code=0 OR user_id<>'e2e-user') NOT VALID").execute(&pool).await.unwrap();
    }
    let receipt_recovery = std::env::var_os("MERCHANT_E2E_RECEIPT_RECOVERY").is_some();
    if receipt_recovery {
        assert!(!(failure || disconnect || protected_panic || ha_panic || ha_review || ownership_change || ha_success));
        sqlx::query("ALTER TABLE mc_billing_receipts ADD CONSTRAINT e2e_no_ack CHECK (state = 0) NOT VALID").execute(&pool).await.unwrap();
    }
    let request = client.post(format!("{base}/v1/embeddings")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","input":"hello"}));
    let request = tokio::spawn(async move { request.send().await.unwrap() });
    if delist_in_flight {
        tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified()).await.unwrap();
        let frozen: (f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.is_completed FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
        assert_eq!(frozen, (9.5, 0.0, 0));
        let response = client.put(format!("{public_base}/merchant-center/models")).bearer_auth(&owner_token)
            .json(&serde_json::json!([{ "model_mid":"e2emid", "ratio":1.5, "is_listed":0, "sort_order":"0" }])).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::NO_CONTENT);
        resume.notify_one();
    }
    let resp = request.await.unwrap();
    if disconnect || protected_panic || ha_review {
        let status = resp.status();
        let body = resp.text().await.unwrap();
        assert_eq!(status, reqwest::StatusCode::CONFLICT, "{body}");
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), if ha_panic { 2 } else { 1 });
        let held: (f64, f64, i64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
        assert_eq!(held, (9.5, 0.0, 0, 1.5, 0, 1));
        if let Some((key, config)) = ha_review_key {
            let used: Option<i64> = sqlx::query_scalar("SELECT channel_config_id FROM logs WHERE user_id = $1 ORDER BY id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
            assert_eq!(used, Some(config));
            let node = state.failed_channels.get(&key).expect("uncertain submission must not restore the HA node");
            assert_eq!(node.kind, crate::relay::ha::HaNodeKind::Demoted);
            assert_eq!(node.recovery_successes, 1);
        }
        let reason: String = sqlx::query_scalar("SELECT error_message FROM logs WHERE user_id = $1 ORDER BY id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
        if gateway_unknown {
            assert_eq!(reason, "上游失败未能证明请求未受理，预扣保留待核对");
            let attempt: (i64, Option<i64>) = sqlx::query_as("SELECT state,merchant_failure_status FROM channel_quota_reservation_attempts WHERE user_id=$1").bind(&user.0).fetch_one(&pool).await.unwrap();
            assert_eq!(attempt, (1, None));
        } else {
            assert_eq!(reason, if protected_panic { "请求处理异常终止，请核对上游后处理" } else { "上游提交结果不确定，请核对上游后处理" });
        }
        if ha_panic {
            let attempts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM ha_usage_logs WHERE log_id = (SELECT id FROM logs WHERE user_id = $1 ORDER BY id DESC LIMIT 1)").bind(&user.0).fetch_one(&pool).await.unwrap();
            assert_eq!(attempts, 1);
        }
        if let Some(previous) = previous_ha_enabled { crate::relay::relay_settings::put_cached_ha_enabled(previous); }
        signup_server.abort(); server.abort(); upstream_task.abort(); return;
    }
    if ownership_change {
        assert!(!resp.status().is_success());
        let held: (i64, f64, f64, i64, f64, i64, i64) = sqlx::query_as("SELECT u.merchant_id, u.balance, u.gift_balance, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
        assert_eq!(held, (0, 9.5, 0.0, 0, 1.5, 0, 1));
        signup_server.abort(); server.abort(); upstream_task.abort(); return;
    }
    let status = resp.status();
    let body = resp.text().await.unwrap();
    if receipt_recovery {
        assert_eq!(status, reqwest::StatusCode::CONFLICT, "{body}");
        let pending: (i64, i64, bool, i64) = sqlx::query_as("SELECT l.status_code, r.state, r.encrypted_payload IS NOT NULL,
            (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id=l.id)
            FROM logs l JOIN mc_billing_receipts r ON r.log_id=l.id WHERE l.user_id=$1")
            .bind(&user.0).fetch_one(&pool).await.unwrap();
        assert_eq!(pending, (0, 0, true, 0));
        sqlx::query("ALTER TABLE mc_billing_receipts DROP CONSTRAINT e2e_no_ack").execute(&pool).await.unwrap();
        let corrupt_log = i64::MAX - 1;
        sqlx::query("INSERT INTO mc_billing_receipts(log_id,receipt_id,merchant_id,source_sha256,encrypted_payload,next_attempt_at)
            SELECT $1,$2,merchant_id,repeat('0',64),decode(repeat('00',29),'hex'),now()-interval '1 minute'
            FROM mc_billing_receipts LIMIT 1")
            .bind(corrupt_log).bind(uuid::Uuid::new_v4()).execute(&pool).await.unwrap();
        assert!(super::recover_billing_receipt(&state).await.unwrap());
        let corrupt_in_review: bool = sqlx::query_scalar("SELECT state=0 AND encrypted_payload IS NOT NULL
            AND next_attempt_at > now() FROM mc_billing_receipts WHERE log_id=$1")
            .bind(corrupt_log).fetch_one(&pool).await.unwrap();
        assert!(corrupt_in_review);
        let (a, b) = tokio::join!(super::recover_billing_receipt(&state), super::recover_billing_receipt(&state));
        assert_ne!(a.unwrap(), b.unwrap());
        assert!(!super::recover_billing_receipt(&state).await.unwrap());
        let applied: (i64, bool) = sqlx::query_as("SELECT state, encrypted_payload IS NULL FROM mc_billing_receipts WHERE log_id<>$1")
            .bind(corrupt_log).fetch_one(&pool).await.unwrap();
        assert_eq!(applied, (1, true));
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    } else if failure {
        assert!(!status.is_success(), "{body}");
        if released_refund_recovery {
            let held: (i64, i64, Option<i64>, f64, f64) = sqlx::query_as("SELECT l.status_code,a.state,a.merchant_failure_status,u.balance,u.gift_balance
                FROM logs l JOIN channel_quota_reservation_attempts a ON a.log_id=l.id JOIN users u ON u.id=l.user_id
                WHERE l.user_id=$1 AND a.merchant_failure_status IS NOT NULL").bind(&user.0).fetch_one(&pool).await.unwrap();
            assert_eq!(held, (0, 3, Some(401), 9.5, 0.0));
            sqlx::query("ALTER TABLE logs DROP CONSTRAINT e2e_no_close").execute(&pool).await.unwrap();
            sqlx::query("UPDATE channel_quota_reservation_attempts SET updated_at=now()-interval '2 hours' WHERE user_id=$1 AND merchant_failure_status IS NOT NULL")
                .bind(&user.0).execute(&pool).await.unwrap();
            super::cleanup_orphan_pending_logs(&state).await;
            assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        }
    } else {
        assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        if fixed_null_usage {
            let response: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert!(response.get("usage").is_some_and(serde_json::Value::is_null));
            let applied: (i64, bool) = sqlx::query_as("SELECT r.state,r.encrypted_payload IS NULL FROM logs l JOIN mc_billing_receipts r ON r.log_id=l.id WHERE l.user_id=$1")
                .bind(&user.0).fetch_one(&pool).await.unwrap();
            assert_eq!(applied, (1, true));
        }
    }
    let row: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.is_completed, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
    if failure { assert_eq!(row, (10.0, 1.0, 0.0, 0.0, 1, 0)); } else if near_one { assert_eq!(row, (9.499986, 0.0, 1.500014, 1.000009, 1, 1)); } else { assert_eq!(row, (9.5, 0.0, 1.5, 1.0, 1, 1)); }
    let quota: (f64, i64) = sqlx::query_as("SELECT quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations) FROM api_tokens WHERE token_key = 'merchant-e2e-key'").fetch_one(&pool).await.unwrap();
    if failure { assert_eq!(quota, (0.0, 0)); } else { assert_eq!(quota, (if near_one { 1.500014 } else { 1.5 }, 0)); }
    let profit: (f64, f64, Option<f64>) = sqlx::query_as("SELECT l.pre_deduct_gift, l.merchant_profit, (SELECT SUM(profit) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l WHERE l.user_id = $1 ORDER BY l.id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
    let expected_profit = if near_one { 0.166671 } else { 0.166667 };
    if failure { assert_eq!(profit, (0.0, 0.0, None)); } else { assert_eq!(profit, (1.0, expected_profit, Some(expected_profit))); }
    if ha_success {
        let (key, config) = ha_review_key.as_ref().expect("HA success fixture");
        let used: Option<i64> = sqlx::query_scalar("SELECT channel_config_id FROM logs WHERE user_id = $1 ORDER BY id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
        assert_eq!(used, Some(*config));
        assert_eq!(upstream_calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let restored = match state.failed_channels.get(key) {
            None => true,
            Some(node) => node.kind == crate::relay::ha::HaNodeKind::Retired,
        };
        assert!(restored, "successful probe must restore the HA node");
        if let Some(previous) = previous_ha_enabled { crate::relay::relay_settings::put_cached_ha_enabled(previous); }
        signup_server.abort(); server.abort(); upstream_task.abort(); return;
    }
    let merchant_commissions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM commissions WHERE from_user_id = $1").bind(&user.0).fetch_one(&pool).await.unwrap();
    assert_eq!(merchant_commissions, 0);
    if !failure {
        let timezone = crate::time_system::DEFAULT_TIMEDISPLAY;
        assert!(crate::api::plugins::merchant_center::profits::consumer::consume_one(&pool, timezone).await.unwrap());
        assert!(!crate::api::plugins::merchant_center::profits::consumer::consume_one(&pool, timezone).await.unwrap());
        assert!(!crate::api::plugins::merchant_center::profits::consumer::release_one(&pool, timezone).await.unwrap());
        let balances: (f64, f64, f64) = sqlx::query_as("SELECT profit_pending, profit_available, profit_debt FROM mc_merchants WHERE id = $1").bind(merchant).fetch_one(&pool).await.unwrap();
        assert_eq!(balances, (expected_profit, 0.0, 0.0));
        let daily: (i64, f64, f64, f64) = sqlx::query_as("SELECT calls, charge, base_cost, profit FROM mc_profit_daily WHERE merchant_id = $1 AND model_mid = 'e2emid'").bind(merchant).fetch_one(&pool).await.unwrap();
        assert_eq!(daily, (1, if near_one { 1.500014 } else { 1.5 }, if near_one { 1.000009 } else { 1.0 }, expected_profit));
        let withdrawal_url = format!("{public_base}/merchant-center/withdrawals");
        let withdrawal_body = serde_json::json!({"request_key":"e2e-withdrawal", "amount":expected_profit, "account_info":"test account"});
        let response = client.post(&withdrawal_url).bearer_auth(&owner_token).json(&withdrawal_body).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
        // Move the event and its frozen release deadline together to simulate elapsed time.
        mutate_immutable_profit_fixture(&pool, "UPDATE mc_profit_events SET occurred_at = occurred_at - INTERVAL '8 days' WHERE merchant_id = $1", merchant).await;
        sqlx::query("UPDATE mc_profit_allocations SET release_at = release_at - INTERVAL '8 days' WHERE merchant_id = $1").bind(merchant).execute(&pool).await.unwrap();
        assert!(crate::api::plugins::merchant_center::profits::consumer::release_one(&pool, timezone).await.unwrap());
        assert!(!crate::api::plugins::merchant_center::profits::consumer::release_one(&pool, timezone).await.unwrap());
        let balances: (f64, f64) = sqlx::query_as("SELECT profit_pending, profit_available FROM mc_merchants WHERE id = $1").bind(merchant).fetch_one(&pool).await.unwrap();
        assert_eq!(balances, (0.0, expected_profit));
        let mut withdrawal_barrier = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM mc_merchants WHERE id = $1 FOR UPDATE").bind(merchant).fetch_one(&mut *withdrawal_barrier).await.unwrap();
        let first_request = client.post(&withdrawal_url).bearer_auth(&owner_token).json(&withdrawal_body);
        let first_request = tokio::spawn(async move { first_request.send().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT m.id, m.profit_available%')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.unwrap();
        let blocked = client.post(&withdrawal_url).bearer_auth(&owner_token).json(&withdrawal_body).send().await.unwrap();
        assert_eq!(blocked.status(), reqwest::StatusCode::CONFLICT);
        withdrawal_barrier.commit().await.unwrap();
        let response = first_request.await.unwrap();
        let status = response.status(); let body: serde_json::Value = response.json().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        let withdrawal = body["id"].as_str().unwrap();
        let response = client.post(&withdrawal_url).bearer_auth(&owner_token).json(&withdrawal_body).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.json::<serde_json::Value>().await.unwrap()["id"], withdrawal);
        let response = client.post(&withdrawal_url).bearer_auth(&owner_token).json(&serde_json::json!({"request_key":"e2e-withdrawal", "amount":0.1, "account_info":"test account"})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
        let reserved: (f64, i64) = sqlx::query_as("SELECT profit_available, (SELECT COUNT(*) FROM mc_withdrawals WHERE merchant_id = $1) FROM mc_merchants WHERE id = $1").bind(merchant).fetch_one(&pool).await.unwrap();
        assert_eq!(reserved, (0.0, 1));
        let response = client.put(format!("{admin_base}/merchant-center/admin/withdrawals/{withdrawal}")).bearer_auth(&admin_token)
            .json(&serde_json::json!({"status":1,"admin_remark":"paid offline"})).send().await.unwrap();
        let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        let log_id: i64 = sqlx::query_scalar("SELECT id FROM logs WHERE user_id = $1 ORDER BY id DESC LIMIT 1").bind(&user.0).fetch_one(&pool).await.unwrap();
        let amount = if near_one { "1.500014" } else { "1.5" };
        let refund_url = format!("{admin_base}/merchant-center/admin/settled-logs/{log_id}/refund");
        let refund = serde_json::json!({"request_key":"e2e-refund", "reason":"test refund", "expected_user_id":user.0, "expected_merchant_id":merchant.to_string(), "expected_charge":amount, "expected_gift_paid":"1"});
        let mut barrier = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *barrier).await.unwrap();
        let first_request = client.post(&refund_url).bearer_auth(&admin_token).json(&refund);
        let second_request = client.post(&refund_url).bearer_auth(&admin_token).json(&refund);
        let first = tokio::spawn(async move { first_request.send().await.unwrap() });
        let second = tokio::spawn(async move { second_request.send().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT pg_advisory_xact_lock(46341290210451)'").fetch_one(&pool).await.unwrap();
            if waiting >= 2 { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.unwrap();
        barrier.commit().await.unwrap();
        for response in [first.await.unwrap(), second.await.unwrap()] {
            let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        }
        let response = client.post(&refund_url).bearer_auth(&admin_token).json(&refund).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert!(crate::api::plugins::merchant_center::profits::consumer::consume_one(&pool, timezone).await.unwrap());
        assert!(!crate::api::plugins::merchant_center::profits::consumer::consume_one(&pool, timezone).await.unwrap());
        let after_refund: (f64, f64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, u.used_quota, m.profit_available, m.profit_debt, m.profit_withdrawn, (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = $3) FROM users u JOIN mc_merchants m ON m.id = $2 WHERE u.id = $1").bind(&user.0).bind(merchant).bind(log_id).fetch_one(&pool).await.unwrap();
        assert_eq!(after_refund, (10.0, 1.0, 0.0, 0.0, expected_profit, expected_profit, 1));
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-direct', 'direct-e2e-key', now())").execute(&pool).await.unwrap();
        let response = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/embeddings")).bearer_auth("direct-e2e-key").json(&serde_json::json!({"model":"e2emodel","input":"hello"})).send().await.unwrap();
        let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        let (count, amount): (i64, f64) = sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(amount), 0)::float8 FROM commissions WHERE from_user_id = 'e2e-direct' AND user_id = 'e2e-inviter'").fetch_one(&pool).await.unwrap();
        assert_eq!(count, 1);
        assert!(amount > 0.0);
    }
    signup_server.abort(); server.abort(); upstream_task.abort();
}

#[cfg(feature = "commercial_plugins")]
#[tokio::test]
#[ignore = "run via isolated merchant test script with disposable PostgreSQL"]
async fn merchant_mock_async_image_repeat_isolated() {
    use axum::response::IntoResponse;
    let _ = tracing_subscriber::fmt().with_max_level(tracing::Level::WARN).try_init();
    let url = std::env::var("MERCHANT_E2E_TEST_URL").unwrap();
    let parsed = reqwest::Url::parse(&url).unwrap();
    assert_eq!(parsed.host_str(), Some("127.0.0.1"));
    assert_eq!(parsed.path(), "/merchant_goal_e2e_mock");
    assert!(parsed.query().is_none());
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(10).connect(&url).await.unwrap();
    let schema: String = sqlx::query_scalar("SELECT current_schema()").fetch_one(&pool).await.unwrap();
    assert_eq!(schema, "public");
    let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p', 'v', 'm', 'f')").fetch_one(&pool).await.unwrap();
    assert_eq!(tables, 0, "the isolated merchant test database must be empty");
    let p = pool.clone(); tokio::spawn(async move { Box::pin(crate::db::migrations::run_pg(&p)).await }).await.unwrap().unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance) VALUES ('e2e-owner', '971001', 'e2e_owner', 'owner@e2e.invalid', 'unused', 0, 0), ('e2e-user', '971002', 'e2e_user', 'user@e2e.invalid', 'unused', 10, 1)").execute(&pool).await.unwrap();
    let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status, cost_discount) VALUES ('e2e-owner', 'E2E', 'e2e', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'e2e-user'").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-denied', '971003', 'e2e_denied', 'denied@e2e.invalid', 'unused', 10, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-audio', '971004', 'e2e_audio', 'audio@e2e.invalid', 'unused', 10, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-image-drop', '971005', 'e2e_image_drop', 'image-drop@e2e.invalid', 'unused', 10, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-chat-drop', '971006', 'e2e_chat_drop', 'chat-drop@e2e.invalid', 'unused', 10, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-chat-stream', '971008', 'e2e_chat_stream', 'chat-stream@e2e.invalid', 'unused', 10, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-video-drop', '971007', 'e2e_video_drop', 'video-drop@e2e.invalid', 'unused', 20, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
    let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, fixed_rate) VALUES ('e2e-rule', 'requests', 'per_image', 1) RETURNING id").fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('e2emid', 'e2e model', 'e2emodel', $1, 1, 1, 1)").bind(rule).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed) VALUES ('e2e-hidden', 'hidden model', 'hidden-model', $1, 1, 1, 1)").bind(rule).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('e2emid', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'e2emid', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-user', 'merchant-e2e-key', now())").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-denied', 'merchant-denied-key', now())").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-audio', 'merchant-audio-key', now())").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-image-drop', 'merchant-image-drop-key', now())").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-chat-drop', 'merchant-chat-drop-key', now())").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-chat-stream', 'merchant-chat-stream-key', now())").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-video-drop', 'merchant-video-drop-key', now())").execute(&pool).await.unwrap();
    let forward: i64 = sqlx::query_scalar("INSERT INTO forward_rules (name, rule_type, category, eid, config_json) VALUES ('e2e-forward', 'custom', '图片', 'e2e-forward', $1) RETURNING id")
        .bind(serde_json::json!({"target_type":"openai", "path_rewrite":{"old":"/v1/images/generations", "new":"/v1/images/generations"}, "poll_path":"/v1/tasks/${task_id}"}).to_string()).fetch_one(&pool).await.unwrap();
    sqlx::query("UPDATE models SET forward_rule_ids = $1 WHERE mid IN ('e2emid', 'e2e-hidden')").bind(serde_json::json!([forward]).to_string()).execute(&pool).await.unwrap();
    let audio_forward: i64 = sqlx::query_scalar("INSERT INTO forward_rules (name, rule_type, category, eid, config_json) VALUES ('audio-forward', 'custom', '音频', 'audio-forward', $1) RETURNING id").bind(serde_json::json!({"target_type":"openai", "path_rewrite":{"old":"/v1/audio/speech", "new":"/v1/audio/speech"}}).to_string()).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed, forward_rule_ids) VALUES ('e2e-audio', 'audio model', 'audio-model', $1, 1, 1, 1, $2)").bind(rule).bind(serde_json::json!([audio_forward]).to_string()).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('e2e-audio', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'e2e-audio', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let chat_rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('chat-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
    let chat_forward: i64 = sqlx::query_scalar("INSERT INTO forward_rules (name, rule_type, category, eid, config_json) VALUES ('chat-forward', 'custom', '聊天', 'chat-forward', $1) RETURNING id").bind(serde_json::json!({"target_type":"openai", "path_rewrite":{"old":"/v1/chat/completions", "new":"/v1/chat/completions"}}).to_string()).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed, forward_rule_ids) VALUES ('e2e-chat', 'chat model', 'chat-model', $1, 1, 1, 1, $2)").bind(chat_rule).bind(serde_json::json!([chat_forward]).to_string()).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('e2e-chat', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'e2e-chat', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let video_forward: i64 = sqlx::query_scalar("INSERT INTO forward_rules (name, rule_type, category, eid, config_json) VALUES ('video-forward', 'custom', '视频', 'video-forward', $1) RETURNING id").bind(serde_json::json!({"target_type":"openai", "path_rewrite":{"old":"/v1/video/generations", "new":"/v1/video/generations"}}).to_string()).fetch_one(&pool).await.unwrap();
    sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed, forward_rule_ids) VALUES ('e2e-video', 'video model', 'video-model', $1, 1, 1, 1, $2)").bind(rule).bind(serde_json::json!([video_forward]).to_string()).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('e2e-video', 1, 1, 3)").execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'e2e-video', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
    let race_mode = std::env::var("MERCHANT_ASYNC_RACE").unwrap_or_else(|_| "0".into());
    assert!(["0", "1", "fail-first", "success-first"].contains(&race_mode.as_str()));
    let race = race_mode != "0";
    let barrier = race.then(|| std::sync::Arc::new(tokio::sync::Barrier::new(2)));
    let poll_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let poll_pool = pool.clone();
    let mock_pool = pool.clone();
    let submit_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mock_submit_count = submit_count.clone();
    let audio_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mock_audio_count = audio_count.clone();
    let chat_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mock_chat_count = chat_count.clone();
    let video_count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mock_video_count = video_count.clone();
    let protected_panic = std::env::var_os("MERCHANT_E2E_ALL_PROTECTED_PANIC").is_some();
    let video_missing_id = std::env::var_os("MERCHANT_E2E_VIDEO_MISSING_ID").is_some();
    let image_io_reference_test = std::env::var_os("MERCHANT_E2E_IMAGE_IO_REFERENCE").is_some();
    let image_io_submission_test = std::env::var_os("MERCHANT_E2E_IMAGE_IO_SUBMISSION").is_some();
    let image_io_sync_test = std::env::var_os("MERCHANT_E2E_IMAGE_IO_SYNC").is_some();
    let image_io_stream_test = std::env::var_os("MERCHANT_E2E_IMAGE_IO_STREAM").is_some();
    let image_io_stream_low = std::env::var("MERCHANT_E2E_IMAGE_IO_STREAM").ok().as_deref() == Some("low");
    let image_io_stream_missing = std::env::var("MERCHANT_E2E_IMAGE_IO_STREAM").ok().as_deref() == Some("missing");
    let image_io_stream_output_only = std::env::var("MERCHANT_E2E_IMAGE_IO_STREAM").ok().as_deref() == Some("output-only");
    let image_stream_refund_recovery = std::env::var("MERCHANT_E2E_IMAGE_IO_STREAM").ok().as_deref() == Some("refund-recovery");
    let audio_json_review = std::env::var_os("MERCHANT_E2E_AUDIO_JSON").is_some();
    let image_io_json = std::env::var("MERCHANT_E2E_IMAGE_IO_JSON").unwrap_or_default();
    let image_io_json_sync = image_io_json == "sync" || image_io_json == "sync-zero";
    let image_io_json_async = image_io_json == "async" || image_io_json == "async-zero";
    let image_io_json_zero = image_io_json.ends_with("-zero");
    let upstream = axum::Router::new().route("/v1/images/generations", axum::routing::post(move |axum::Json(body): axum::Json<serde_json::Value>| { let pool = mock_pool.clone(); let count = mock_submit_count.clone(); async move {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if body["prompt"] == "disconnect" {
            if protected_panic { return axum::Json(serde_json::json!({"status":"accepted"})).into_response(); }
            panic!("simulated disconnect after accepting image");
        }
        sqlx::query("UPDATE mc_merchant_models SET ratio = 2 WHERE model_mid = 'e2emid'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE billing_rules SET fixed_rate = 4 WHERE name = 'e2e-rule'").execute(&pool).await.unwrap();
        if image_io_stream_test {
            if image_stream_refund_recovery {
                if body["prompt"] == "upstream error" {
                    return ([(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                        "data: {\"status\":\"running\"}\n\ndata: {\"error\":{\"code\":\"503\",\"message\":\"generation failed\"}}\n\ndata: [DONE]\n\n").into_response();
                }
                return ([(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    "data: {\"error\":{\"code\":\"invalid_api_key\",\"message\":\"unauthorized\"}}\n\ndata: [DONE]\n\n").into_response();
            }
            let body = if image_io_stream_low { "data: {\"usage\":{\"input_images\":1,\"generated_images\":2}}\n\ndata: [DONE]\n\n" } else if image_io_stream_missing { "data: {\"usage\":{\"input_images\":2}}\n\ndata: [DONE]\n\n" } else if image_io_stream_output_only { "data: {\"usage\":{\"image_count\":4}}\n\ndata: [DONE]\n\n" } else { "data: {\"usage\":{\"input_images\":3,\"generated_images\":2}}\n\ndata: [DONE]\n\n" };
            return ([(axum::http::header::CONTENT_TYPE, "text/event-stream")], body).into_response();
        }
        if image_io_json_sync { return axum::Json(serde_json::json!({"task_id":"e2e-task","status":"succeeded","usage":if image_io_json_zero { serde_json::json!({"input_images":0,"image_count":4}) } else { serde_json::json!({"image_count":4}) },"data":[{"url":"https://example.test/1"},{"url":"https://example.test/2"},{"url":"https://example.test/3"},{"url":"https://example.test/4"}]})).into_response(); }
        if image_io_json_async { return axum::Json(serde_json::json!({"task_id":"e2e-task","status":"pending","usage":{"image_count":4}})).into_response(); }
        if image_io_sync_test { return axum::Json(serde_json::json!({"usage":{"input_images":1},"data":[{"url":"https://example.test/a.png"},{"url":"https://example.test/b.png"}]})).into_response(); }
        if image_io_submission_test { return axum::Json(serde_json::json!({"task_id":"e2e-task","status":"pending","usage":{"input_images":1}})).into_response(); }
        axum::Json(serde_json::json!({"task_id":"e2e-task","status":"pending"})).into_response()
    }})).route("/v1/audio/speech", axum::routing::post(move || { let count = mock_audio_count.clone(); async move {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if !protected_panic && !audio_json_review { panic!("simulated disconnect after accepting audio"); }
        ([("x-request-id", "audio-accepted-fixture")], axum::Json(serde_json::json!({"status":"accepted"})))
    } })).route("/v1/chat/completions", axum::routing::post(move || { let count = mock_chat_count.clone(); async move { count.fetch_add(1, std::sync::atomic::Ordering::SeqCst); if !protected_panic { panic!("simulated disconnect after accepting chat"); } axum::Json(serde_json::json!({"status":"accepted"})) } })).route("/v1/video/generations", axum::routing::post(move || { let count = mock_video_count.clone(); async move { count.fetch_add(1, std::sync::atomic::Ordering::SeqCst); if !protected_panic && !video_missing_id { panic!("simulated disconnect after accepting video"); } axum::Json(serde_json::json!({"status":"accepted"})) } })).route("/v1/tasks/{task_id}", axum::routing::get(move || { let barrier = barrier.clone(); let count = poll_count.clone(); let mode = race_mode.clone(); let pool = poll_pool.clone(); async move {
        let call = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        if call < 2 {
            if let Some(barrier) = barrier { tokio::time::timeout(std::time::Duration::from_secs(5), barrier.wait()).await.unwrap(); }
            if call == 1 && (mode == "fail-first" || mode == "success-first") {
                tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
                    let complete: bool = sqlx::query_scalar("SELECT is_completed = 1 FROM logs WHERE user_id = 'e2e-user'").fetch_one(&pool).await.unwrap();
                    if complete { break; } tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }}).await.unwrap();
            }
            if (call == 0 && mode == "fail-first") || (call == 1 && mode == "success-first") {
                return axum::Json(serde_json::json!({"task_id":"e2e-task","status":"failed","error":{"message":"simulated failure"}}));
            }
        }
        if image_io_json_async {
            return axum::Json(serde_json::json!({"task_id":"e2e-task","status":"succeeded","usage":if image_io_json_zero && call == 0 { serde_json::json!({"input_images":0,"image_count":4}) } else if image_io_json_zero && call > 1 { serde_json::json!({"input_images":2,"image_count":4}) } else { serde_json::json!({"image_count":4}) },"data":[{"url":"https://example.test/1"},{"url":"https://example.test/2"},{"url":"https://example.test/3"},{"url":"https://example.test/4"}]}));
        }
        if image_io_reference_test {
            return axum::Json(serde_json::json!({"task_id":"e2e-task","status":"succeeded","usage":{"input_images":if call == 0 { 1 } else { 2 }},"data":[{"url":"https://example.test/a.png"},{"url":"https://example.test/b.png"}]}));
        }
        axum::Json(serde_json::json!({"task_id":"e2e-task","status":"succeeded","data":[{"url":"https://example.test/a.png"},{"url":"https://example.test/b.png"}]}))
    }}));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let upstream_url = format!("http://{}", listener.local_addr().unwrap());
    let upstream_task = tokio::spawn(async move { axum::serve(listener, upstream).await.unwrap() });
    sqlx::query("INSERT INTO channels (name, provider_type, base_url, api_key, models, status) VALUES ('e2e-channel', 'openai', $1, 'unused', '[\"e2emodel\",\"hidden-model\",\"audio-model\",\"chat-model\",\"video-model\"]', 1)").bind(upstream_url).execute(&pool).await.unwrap();
    let zero_prepay = std::env::var_os("MERCHANT_E2E_ZERO_PREPAY").is_some();
    let zero_config = if zero_prepay {
        sqlx::query("UPDATE models SET pre_deduction = 0 WHERE mid = 'e2emid'").execute(&pool).await.unwrap();
        let config: i64 = sqlx::query_scalar("INSERT INTO channel_configs (name, provider_type, base_url, api_key) SELECT 'e2e-preset', provider_type, base_url, api_key FROM channels WHERE name = 'e2e-channel' RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE channels SET preset_id = $1 WHERE name = 'e2e-channel'").bind(config).execute(&pool).await.unwrap();
        Some(config)
    } else { None };
    let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
        db: crate::db::Database { pool: pool.clone() },
        config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: "merchant-image-e2e-receipts".into(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
        http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
        relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
    });
    let app = axum::Router::new().route("/v1/images/generations", axum::routing::post(crate::relay::image::image_generations)).route("/v1/audio/speech", axum::routing::post(crate::relay::audio::audio_speech)).route("/v1/chat/completions", axum::routing::post(crate::relay::chat::chat_completions)).route("/v1/video/generations", axum::routing::post(crate::relay::video::video_generations)).route("/v1/tasks/{task_id}", axum::routing::get(crate::relay::task::task_status)).layer(axum::middleware::from_fn_with_state(state.clone(), crate::middleware::api_key_middleware)).with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(); let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    if zero_prepay {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let receipt_recovery = std::env::var_os("MERCHANT_E2E_RECEIPT_RECOVERY").is_some();
        if receipt_recovery {
            sqlx::query("ALTER TABLE mc_billing_receipts ADD CONSTRAINT e2e_no_ack CHECK (state = 0) NOT VALID").execute(&pool).await.unwrap();
        }
        let submit = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":2})).send().await.unwrap();
        let status = submit.status();
        let response = submit.text().await.unwrap();
        if receipt_recovery {
            assert_eq!(status, reqwest::StatusCode::CONFLICT, "{response}");
            let pending: (i64, i64) = sqlx::query_as("SELECT l.status_code,r.state FROM mc_billing_receipts r JOIN logs l ON l.id=r.log_id")
                .fetch_one(&pool).await.unwrap();
            assert_eq!(pending, (0, 0));
            sqlx::query("ALTER TABLE mc_billing_receipts DROP CONSTRAINT e2e_no_ack").execute(&pool).await.unwrap();
            assert!(super::recover_billing_receipt(&state).await.unwrap());
            assert!(!super::recover_billing_receipt(&state).await.unwrap());
        } else {
            assert_eq!(status, reqwest::StatusCode::OK, "{response}");
        }
        let accepted: (i64, String, i64) = sqlx::query_as("SELECT l.status_code,l.task_id,r.state FROM logs l JOIN mc_billing_receipts r ON r.log_id=l.id")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(accepted, (200, "e2e-task".into(), 1));
        if receipt_recovery {
            // Rotate the live route before the first poll. The recovered task must
            // still query the original mock server, using the accepted snapshot.
            sqlx::query("UPDATE channels SET base_url='http://127.0.0.1:1', api_key='changed' WHERE name='e2e-channel'")
                .execute(&pool).await.unwrap();
            sqlx::query("UPDATE channel_configs SET base_url='http://127.0.0.1:1', api_key='changed' WHERE name='e2e-preset'")
                .execute(&pool).await.unwrap();
            crate::relay::router::invalidate_channel_cache();
            crate::relay::router::invalidate_channel_configs_cache();
        }
        let pending: (i64, f64, f64, f64, i64) = sqlx::query_as("SELECT l.id, l.cost, u.balance, u.gift_balance, l.is_completed FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = 'e2e-user'").fetch_one(&pool).await.unwrap();
        assert_eq!((pending.1, pending.2, pending.3, pending.4), (0.0, 10.0, 1.0, 0));
        let selected: Option<i64> = sqlx::query_scalar("SELECT channel_config_id FROM logs WHERE id = $1").bind(pending.0).fetch_one(&pool).await.unwrap();
        assert_eq!(selected, zero_config);
        let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
        let status = poll.status(); let response = poll.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{response}");
        let settled: (f64, f64, f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.pre_deduct_gift, e.original_amount, e.supplemental_amount, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN mc_async_final_quota_evidence e ON e.log_id = l.id WHERE l.id = $1").bind(pending.0).fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (8.0, 0.0, 3.0, 1.0, 0.0, 3.0, 1));
        let route_cleared: bool = sqlx::query_scalar("SELECT accepted_poll_route IS NULL FROM mc_billing_receipts WHERE log_id=$1")
            .bind(pending.0).fetch_one(&pool).await.unwrap();
        assert!(route_cleared);
        let quota: (f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used FROM logs l JOIN channels c ON c.id = l.channel_id JOIN channel_configs p ON p.id = l.channel_config_id WHERE l.id = $1").bind(pending.0).fetch_one(&pool).await.unwrap();
        assert_eq!(quota, (3.0, 3.0));
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'merchant_center'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id,uid,username,email,password_hash,role) VALUES ('zero-e2e-admin','971099','zero_e2e_admin','zero-admin@e2e.invalid','unused','admin')").execute(&pool).await.unwrap();
        let admin_app = crate::api::build_router(state.clone());
        let admin_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}{}/merchant-center/admin/settled-logs/{}/refund", admin_listener.local_addr().unwrap(), state.config.admin_api_prefix, pending.0);
        let admin_server = tokio::spawn(async move { axum::serve(admin_listener, admin_app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
        let token = crate::auth::create_token("zero-e2e-admin", "zero_e2e_admin", "admin", &state.config.jwt_secret).unwrap();
        let body = serde_json::json!({"request_key":"zero-e2e", "reason":"zero prepayment test", "expected_user_id":"e2e-user", "expected_merchant_id":merchant.to_string(), "expected_charge":"3", "expected_gift_paid":"1"});
        let (a, b) = tokio::join!(client.post(&url).bearer_auth(&token).json(&body).send(), client.post(&url).bearer_auth(&token).json(&body).send());
        assert_eq!(a.unwrap().status(), reqwest::StatusCode::OK); assert_eq!(b.unwrap().status(), reqwest::StatusCode::OK);
        let refunded: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, t.quota_used, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_manual_refunds WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE l.id = $1").bind(pending.0).fetch_one(&pool).await.unwrap();
        assert_eq!(refunded, (10.0, 1.0, 0.0, 0.0, 2, 1));
        let quota: (f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used FROM logs l JOIN channels c ON c.id = l.channel_id JOIN channel_configs p ON p.id = l.channel_config_id WHERE l.id = $1").bind(pending.0).fetch_one(&pool).await.unwrap();
        assert_eq!(quota, (0.0, 0.0));
        admin_server.abort(); server.abort(); upstream_task.abort(); return;
    }
    if image_io_json_sync || image_io_json_async {
        sqlx::query("UPDATE billing_rules SET billing_rule = 'image_resolution_io', pricing_tiers = $1 WHERE id = $2").bind(r#"[{"resolution":"1k","rate":1,"input_rate":1}]"#).bind(rule).execute(&pool).await.unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":4,"image":["https://example.test/1.png","https://example.test/2.png"]})).send().await.unwrap();
        if image_io_json_sync && image_io_json_zero { assert_eq!(response.status(), reqwest::StatusCode::CONFLICT); }
        else { assert!(response.status().is_success(), "{}", response.status()); }
        if image_io_json_async {
            if image_io_json_zero { sqlx::query("UPDATE logs SET error_message = 'existing diagnostic' WHERE user_id = 'e2e-user'").execute(&pool).await.unwrap(); }
            let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
            assert_eq!(poll.status(), if image_io_json_zero { reqwest::StatusCode::CONFLICT } else { reqwest::StatusCode::OK });
        }
        if image_io_json_zero {
            let pending: (f64, f64, f64, i64, i64, i64, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id), t.quota_used FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE u.id = 'e2e-user'").fetch_one(&pool).await.unwrap();
            assert_eq!(pending, if image_io_json_async { (9.5, 0.0, 1.5, 0, 0, 0, 1.5) } else { (9.5, 0.0, 1.5, 0, 0, 1, 0.0) });
            if image_io_json_async {
                let (reason, conflict): (String, i64) = sqlx::query_as("SELECT error_message, mc_image_ref_conflict FROM logs WHERE user_id = 'e2e-user'").fetch_one(&pool).await.unwrap();
                assert_eq!((reason.as_str(), conflict), ("existing diagnostic", 1));
                sqlx::query("UPDATE logs SET error_message = '[POLL_FAIL:1:502] later failure' WHERE user_id = 'e2e-user'").execute(&pool).await.unwrap();
                let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
                assert_eq!(poll.status(), reqwest::StatusCode::CONFLICT);
                let still_pending: (f64, i64, i64) = sqlx::query_as("SELECT l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l WHERE l.user_id = 'e2e-user'").fetch_one(&pool).await.unwrap();
                assert_eq!(still_pending, (1.5, 0, 0));
                let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
                assert_eq!(poll.status(), reqwest::StatusCode::OK);
                let recovered: (f64, f64, f64, i64, i64, Option<String>) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), l.error_message FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-user'").fetch_one(&pool).await.unwrap();
                assert_eq!(recovered, (2.0, 0.0, 9.0, 1, 1, None));
            }
            server.abort(); upstream_task.abort(); return;
        }
        let settled: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (2.0, 0.0, 9.0, 6.0, 1, 1));
        server.abort(); upstream_task.abort(); return;
    }
    if image_io_stream_test {
        sqlx::query("UPDATE billing_rules SET billing_rule = 'image_resolution_io', pricing_tiers = $1 WHERE id = $2").bind(r#"[{"resolution":"1k","rate":1,"input_rate":1}]"#).bind(rule).execute(&pool).await.unwrap();
        if image_stream_refund_recovery {
            sqlx::query("ALTER TABLE logs ADD CONSTRAINT e2e_no_stream_close CHECK (status_code=0 OR user_id<>'e2e-user') NOT VALID")
                .execute(&pool).await.unwrap();
        }
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":2,"stream":true,"image":["https://example.test/1.png","https://example.test/2.png"]})).send().await.unwrap();
        assert!(response.status().is_success());
        let body = response.text().await.unwrap();
        if image_stream_refund_recovery {
            assert!(body.contains("invalid_api_key"), "{body}");
            let log_id: i64 = sqlx::query_scalar("SELECT id FROM logs WHERE user_id='e2e-user'").fetch_one(&pool).await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while state.in_flight_logs.contains_key(&log_id) {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.expect("initial stream refund did not finish");
            let proof: (i64, i64, Option<i64>) = sqlx::query_as("SELECT l.status_code,a.state,a.merchant_failure_status FROM logs l JOIN channel_quota_reservation_attempts a ON a.log_id=l.id WHERE l.id=$1")
                .bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(proof, (0, 3, Some(401)));
            sqlx::query("ALTER TABLE logs DROP CONSTRAINT e2e_no_stream_close").execute(&pool).await.unwrap();
            sqlx::query("UPDATE channel_quota_reservation_attempts SET updated_at=now()-interval '2 hours' WHERE log_id=$1")
                .bind(log_id).execute(&pool).await.unwrap();
            super::cleanup_orphan_pending_logs(&state).await;
            super::cleanup_orphan_pending_logs(&state).await;
            let refunded: (i64, i64, f64, f64, f64) = sqlx::query_as("SELECT l.status_code,l.is_completed,l.cost,u.balance,u.gift_balance FROM logs l JOIN users u ON u.id=l.user_id WHERE l.id=$1")
                .bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(refunded, (401, 1, 0.0, 10.0, 1.0));
            assert_eq!(submit_count.load(std::sync::atomic::Ordering::SeqCst), 1);

            let response = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key")
                .json(&serde_json::json!({"model":"e2emodel","prompt":"upstream error","n":2,"stream":true,"image":["https://example.test/1.png","https://example.test/2.png"]}))
                .send().await.unwrap();
            assert_eq!(response.status(), reqwest::StatusCode::OK);
            let body = response.text().await.unwrap();
            assert!(body.contains("generation failed"), "{body}");
            let failure_log: i64 = sqlx::query_scalar("SELECT id FROM logs WHERE user_id='e2e-user' AND id<>$1")
                .bind(log_id).fetch_one(&pool).await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while state.in_flight_logs.contains_key(&failure_log) {
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
            }).await.expect("explicit stream failure did not settle");
            let refunded: (i64, i64, f64, f64, f64, i64, i64, i64) = sqlx::query_as(
                "SELECT l.status_code,l.is_completed,l.cost,u.balance,u.gift_balance,a.state,
                 (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id=l.id),
                 (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id=l.id)
                 FROM logs l JOIN users u ON u.id=l.user_id JOIN channel_quota_reservation_attempts a ON a.log_id=l.id WHERE l.id=$1"
            ).bind(failure_log).fetch_one(&pool).await.unwrap();
            assert_eq!(refunded, (503, 1, 0.0, 10.0, 1.0, 3, 0, 0));
            assert_eq!(submit_count.load(std::sync::atomic::Ordering::SeqCst), 2);
            server.abort(); upstream_task.abort(); return;
        }
        assert!(body.contains(if image_io_stream_output_only { "image_count" } else { "input_images" }), "unexpected stream body: {body}");
        if image_io_stream_low || image_io_stream_missing {
            let log_id: i64 = sqlx::query_scalar("SELECT id FROM logs WHERE user_id = 'e2e-user'").fetch_one(&pool).await.unwrap();
            tokio::time::timeout(std::time::Duration::from_secs(5), async { while state.in_flight_logs.contains_key(&log_id) {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }}).await.expect("image stream settlement did not finish");
            let pending: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(pending, (9.5, 0.0, 1.5, 0, 0, 1));
            let reason: String = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(log_id).fetch_one(&pool).await.unwrap();
            assert_eq!(reason, super::MERCHANT_SETTLEMENT_REVIEW_REASON);
            assert_eq!(submit_count.load(std::sync::atomic::Ordering::SeqCst), 1);
            server.abort(); upstream_task.abort(); return;
        }
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let completed: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM logs WHERE user_id = 'e2e-user' AND is_completed = 1)").fetch_one(&pool).await.unwrap();
            if completed { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.expect("image stream was not settled");
        let settled: (f64, f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(settled, if image_io_stream_output_only { (2.0, 0.0, 9.0, 6.0, 1) } else { (3.5, 0.0, 7.5, 5.0, 1) });
        server.abort(); upstream_task.abort(); return;
    }
    if image_io_submission_test || image_io_sync_test {
        sqlx::query("UPDATE billing_rules SET billing_rule = 'image_resolution_io', pricing_tiers = $1 WHERE id = $2").bind(r#"[{"resolution":"1k","rate":1,"input_rate":1}]"#).bind(rule).execute(&pool).await.unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":2,"image":["https://example.test/1.png","https://example.test/2.png"]})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::CONFLICT);
        assert_eq!(submit_count.load(std::sync::atomic::Ordering::SeqCst), 1);
        let pending: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(pending, (9.5, 0.0, 1.5, 0, 0, 1));
        server.abort(); upstream_task.abort(); return;
    }
    if image_io_reference_test {
        sqlx::query("UPDATE billing_rules SET billing_rule = 'image_resolution_io', pricing_tiers = $1 WHERE id = $2").bind(r#"[{"resolution":"1k","rate":1,"input_rate":1}]"#).bind(rule).execute(&pool).await.unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let response = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":2,"image":["https://example.test/1.png","https://example.test/2.png"]})).send().await.unwrap();
        assert!(response.status().is_success());
        let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
        assert_eq!(poll.status(), reqwest::StatusCode::CONFLICT);
        let pending: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(pending, (9.5, 0.0, 1.5, 0, 0));
        let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
        assert_eq!(poll.status(), reqwest::StatusCode::OK);
        let settled: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-user'").fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (5.0, 0.0, 6.0, 4.0, 1, 1));
        server.abort(); upstream_task.abort(); return;
    }
    if std::env::var("MERCHANT_E2E_IMAGE_MULTIPLIER").is_ok() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut change = pool.begin().await.unwrap();
        sqlx::query("UPDATE billing_rules SET extended_config = $1 WHERE id = $2").bind(r#"{"prompt_extend_multiplier":"2"}"#).bind(rule).execute(&mut *change).await.unwrap();
        let request = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":2,"prompt_extend":true}));
        let request = tokio::spawn(async move { request.send().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT * FROM billing_rules WHERE id = %FOR SHARE')").fetch_one(&pool).await.unwrap();
            if waiting { break; }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }}).await.expect("image prepayment did not wait for multiplier change");
        change.commit().await.unwrap();
        let response = request.await.unwrap(); assert_eq!(response.status(), reqwest::StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(submit_count.load(std::sync::atomic::Ordering::SeqCst), 0);
        let observed: (f64, f64, f64, i64, i64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used, l.status_code, l.is_completed, l.cost, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id JOIN api_tokens t ON t.id = l.token_id WHERE t.token_key = 'merchant-e2e-key' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(observed, (10.0, 1.0, 0.0, 500, 1, 0.0, 0));
        sqlx::query("UPDATE billing_rules SET extended_config = '{}' WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
        let response = client.post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":2})).send().await.unwrap();
        assert!(response.status().is_success());
        let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
        assert_eq!(poll.status(), reqwest::StatusCode::OK);
        let settled: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = 'e2e-user' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
        assert_eq!(settled, (8.0, 0.0, 3.0, 2.0, 1, 1));
        server.abort(); upstream_task.abort(); return;
    }
    let denied = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/images/generations")).bearer_auth("merchant-denied-key").json(&serde_json::json!({"model":"hidden-model","prompt":"test","n":2})).send().await.unwrap();
    let status = denied.status(); let body = denied.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("商户模型未开放或商户已停用"), "{body}");
    assert_eq!(submit_count.load(std::sync::atomic::Ordering::SeqCst), 0);
    let denied_funds: (f64, f64, f64) = sqlx::query_as("SELECT u.balance, u.gift_balance, t.quota_used FROM users u JOIN api_tokens t ON t.user_id = u.id WHERE u.id = 'e2e-denied'").fetch_one(&pool).await.unwrap();
    assert_eq!(denied_funds, (10.0, 1.0, 0.0));
    let denied_log: (i64, i64, f64, f64, i64) = sqlx::query_as("SELECT l.status_code, l.is_completed, l.cost, l.pre_deduct_gift, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l WHERE l.user_id = 'e2e-denied' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
    assert_eq!(denied_log, (403, 1, 0.0, 0.0, 0));
    let audio = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/audio/speech")).bearer_auth("merchant-audio-key").json(&serde_json::json!({"model":"audio-model","input":"test"})).send().await.unwrap();
    let status = audio.status(); let body = audio.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::CONFLICT, "{body}");
    assert_eq!(audio_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    let audio_state: (f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-audio'").fetch_one(&pool).await.unwrap();
    assert_eq!(audio_state, (9.5, 0.0, 1.5, 0, 0));
    let audio_log: i64 = sqlx::query_scalar("SELECT id FROM logs WHERE user_id = 'e2e-audio'").fetch_one(&pool).await.unwrap();
    assert!(!state.in_flight_logs.contains_key(&audio_log));
    if audio_json_review {
        let proof: (String, String, bool) = sqlx::query_as("SELECT error_message,upstream_request_id,EXISTS(SELECT 1 FROM mc_billing_receipts WHERE log_id=$1) FROM logs WHERE id=$1")
            .bind(audio_log).fetch_one(&pool).await.unwrap();
        assert_eq!(proof, ("上游语音接口返回 JSON，音频交付结果待核对".into(), "audio-accepted-fixture".into(), false));
        server.abort(); upstream_task.abort(); return;
    }
    let image_drop = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/images/generations")).bearer_auth("merchant-image-drop-key").json(&serde_json::json!({"model":"e2emodel","prompt":"disconnect","n":2})).send().await.unwrap();
    let status = image_drop.status(); let body = image_drop.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::CONFLICT, "{body}");
    assert_eq!(submit_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    let image_state: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-image-drop'").fetch_one(&pool).await.unwrap();
    assert_eq!(image_state, (9.5, 0.0, 1.5, 0, 0, 1));
    for (user, key, stream, calls) in [("e2e-chat-drop", "merchant-chat-drop-key", false, 1), ("e2e-chat-stream", "merchant-chat-stream-key", true, 2)] {
        let chat = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/chat/completions")).bearer_auth(key).json(&serde_json::json!({"model":"chat-model","messages":[{"role":"user","content":"test"}],"stream":stream})).send().await.unwrap();
        let status = chat.status(); let body = chat.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::CONFLICT, "{body}");
        assert_eq!(chat_count.load(std::sync::atomic::Ordering::SeqCst), calls);
        let chat_state: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = $1").bind(user).fetch_one(&pool).await.unwrap();
        assert_eq!(chat_state, (9.5, 0.0, 1.5, 0, 0, 1));
    }
    let video = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/video/generations")).bearer_auth("merchant-video-drop-key").json(&serde_json::json!({"model":"video-model","prompt":"test"})).send().await.unwrap();
    let status = video.status(); let body = video.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::CONFLICT, "{body}");
    assert_eq!(video_count.load(std::sync::atomic::Ordering::SeqCst), 1);
    let video_state: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id), (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-video-drop'").fetch_one(&pool).await.unwrap();
    assert_eq!(video_state, (13.5, 0.0, 7.5, 0, 0, 1));
    let reasons: Vec<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE user_id IN ('e2e-audio', 'e2e-image-drop', 'e2e-chat-drop', 'e2e-chat-stream', 'e2e-video-drop') ORDER BY user_id").fetch_all(&pool).await.unwrap();
    let expected_reason = if protected_panic { "请求处理异常终止，请核对上游后处理" } else { "上游提交结果不确定，请核对上游后处理" };
    assert_eq!(reasons, vec![expected_reason; 5]);
    if protected_panic {
        // Give an incorrectly spawned Drop refund a chance to run before rechecking the wallets.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let closed: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE user_id IN ('e2e-audio', 'e2e-image-drop', 'e2e-chat-drop', 'e2e-chat-stream', 'e2e-video-drop') AND (is_completed <> 0 OR cost <= 0)").fetch_one(&pool).await.unwrap();
        assert_eq!(closed, 0);
    }
    let chat_log: i64 = sqlx::query_scalar("SELECT id FROM logs WHERE user_id = 'e2e-chat-drop'").fetch_one(&pool).await.unwrap();
    crate::relay::mark_merchant_submission_uncertain(&state, Some(chat_log), merchant, "should not overwrite").await;
    let preserved: String = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(chat_log).fetch_one(&pool).await.unwrap();
    assert_eq!(preserved, expected_reason);
    let locked_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, status_code, is_completed, cost) VALUES ('e2e-audio', $1, 0, 0, 1) RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let mut lock = pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(locked_log).fetch_one(&mut *lock).await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(3), crate::relay::mark_merchant_submission_uncertain(&state, Some(locked_log), merchant, "lock timeout test")).await.expect("reason update must not wait indefinitely for the log lock");
    let locked_state: (f64, i64) = sqlx::query_as("SELECT cost, is_completed FROM logs WHERE id = $1").bind(locked_log).fetch_one(&mut *lock).await.unwrap();
    assert_eq!(locked_state, (1.0, 0));
    lock.rollback().await.unwrap();
    let disconnected_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, status_code, is_completed, cost) VALUES ('e2e-audio', $1, 0, 0, 1) RETURNING id").bind(merchant).fetch_one(&pool).await.unwrap();
    let mut disconnected_token: crate::models::ApiToken = sqlx::query_as("SELECT * FROM api_tokens WHERE token_key = 'merchant-audio-key'").fetch_one(&pool).await.unwrap();
    disconnected_token.id = 9_000_000_001;
    disconnected_token.quota_limit = 1.0;
    disconnected_token.quota_used = 0.0;
    disconnected_token.daily_quota_limit = -1.0;
    disconnected_token.weekly_quota_limit = -1.0;
    disconnected_token.monthly_quota_limit = -1.0;
    disconnected_token.usage_limit = -1;
    state.quota_memory.reserve_for_log(&disconnected_token, 1.0, "Asia/Shanghai", Some(disconnected_log)).unwrap();
    assert_eq!(state.quota_memory.remaining_min_quota(&disconnected_token, "Asia/Shanghai"), Some(0.0));
    state.in_flight_logs.insert(disconnected_log, std::time::Instant::now() - std::time::Duration::from_secs(3601));
    super::cleanup_orphan_pending_logs(&state).await;
    assert!(state.in_flight_logs.contains_key(&disconnected_log));
    assert_eq!(state.quota_memory.remaining_min_quota(&disconnected_token, "Asia/Shanghai"), Some(0.0));
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance) VALUES ('e2e-cleanup-direct', '971098', 'e2e_cleanup_direct', 'cleanup-direct@e2e.invalid', 'unused', 5)").execute(&pool).await.unwrap();
    let direct_log: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, status_code, is_completed, cost, created_at) VALUES ('e2e-cleanup-direct', 0, 0, 0, 1, now() - interval '2 hours') RETURNING id").fetch_one(&pool).await.unwrap();
    let mut direct_token = disconnected_token.clone();
    direct_token.id = 9_000_000_002;
    state.quota_memory.reserve_for_log(&direct_token, 1.0, "Asia/Shanghai", Some(direct_log)).unwrap();
    state.in_flight_logs.insert(direct_log, std::time::Instant::now() - std::time::Duration::from_secs(3601));
    super::cleanup_orphan_pending_logs(&state).await;
    let direct_closed: (i64, i64, f64) = sqlx::query_as("SELECT l.is_completed, l.status_code, u.balance FROM logs l JOIN users u ON u.id = l.user_id WHERE l.id = $1").bind(direct_log).fetch_one(&pool).await.unwrap();
    assert_eq!(direct_closed, (1, 408, 6.0));
    assert!(!state.in_flight_logs.contains_key(&direct_log));
    assert_eq!(state.quota_memory.remaining_min_quota(&direct_token, "Asia/Shanghai"), Some(1.0));
    let mut disconnected_ha = crate::relay::ha::HaAttempt::begin(&state, 0, std::time::Instant::now()).await;
    disconnected_ha.pending_log_id = Some(disconnected_log);
    let (release, wait) = tokio::sync::oneshot::channel::<()>();
    let receiver = crate::relay::spawn_protected(&state, &disconnected_ha, async move {
        wait.await.unwrap();
        Err::<(), _>(crate::error::AppError::Internal("injected worker failure".into()))
    });
    drop(receiver);
    release.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(3), async { loop {
        let reason: Option<String> = sqlx::query_scalar("SELECT error_message FROM logs WHERE id = $1").bind(disconnected_log).fetch_one(&pool).await.unwrap();
        if reason.as_deref() == Some(crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON) { break; }
        tokio::task::yield_now().await;
    }}).await.unwrap();
    let disconnected: (i64, f64) = sqlx::query_as("SELECT is_completed, cost FROM logs WHERE id = $1").bind(disconnected_log).fetch_one(&pool).await.unwrap();
    assert_eq!(disconnected, (0, 1.0));
    assert_eq!(state.quota_memory.remaining_min_quota(&disconnected_token, "Asia/Shanghai"), Some(0.0));
    state.quota_memory.release_for_log(Some(disconnected_log));
    assert_eq!(state.quota_memory.remaining_min_quota(&disconnected_token, "Asia/Shanghai"), Some(1.0));
    disconnected_ha.retain_pending_for_review();
    sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-reason-failure', '971012', 'e2e_reason_failure', 'reason-failure@e2e.invalid', 'unused', 10, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
    sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-reason-failure', 'merchant-reason-failure-key', now())").execute(&pool).await.unwrap();
    sqlx::raw_sql("CREATE FUNCTION e2e_reject_review_reason() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected review reason failure'; END $$; CREATE TRIGGER e2e_reject_review_reason BEFORE UPDATE OF error_message ON logs FOR EACH ROW WHEN (NEW.user_id = 'e2e-reason-failure' AND NEW.error_message IS DISTINCT FROM OLD.error_message) EXECUTE FUNCTION e2e_reject_review_reason()").execute(&pool).await.unwrap();
    let failure = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/chat/completions")).bearer_auth("merchant-reason-failure-key").json(&serde_json::json!({"model":"chat-model","messages":[{"role":"user","content":"test"}]})).send().await.unwrap();
    let status = failure.status(); let body = failure.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::CONFLICT, "{body}");
    let failure_state: (f64, f64, f64, i64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE log_id = l.id), (SELECT COUNT(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE u.id = 'e2e-reason-failure'").fetch_one(&pool).await.unwrap();
    assert_eq!(failure_state, (9.5, 0.0, 1.5, 0, 1, 0));
    sqlx::raw_sql("DROP TRIGGER e2e_reject_review_reason ON logs; DROP FUNCTION e2e_reject_review_reason()").execute(&pool).await.unwrap();
    #[cfg(feature = "plugin_comfyui")]
    {
        sqlx::query("UPDATE plugins SET is_enabled = 1 WHERE name = 'comfyui_bridge'").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash, balance, gift_balance, merchant_id) VALUES ('e2e-comfy', '971009', 'e2e_comfy', 'comfy@e2e.invalid', 'unused', 20, 1, $1)").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO api_tokens (user_id, token_key, last_used_at) VALUES ('e2e-comfy', 'merchant-comfy-key', now())").execute(&pool).await.unwrap();
        let node: i64 = sqlx::query_scalar("INSERT INTO comfyui_servers (name, base_url) VALUES ('e2e-node', 'http://127.0.0.1:1') RETURNING id").fetch_one(&pool).await.unwrap();
        let workflow: i64 = sqlx::query_scalar("INSERT INTO comfyui_workflows (name, prompt_template, scenes, is_active) VALUES ('e2e-workflow', $1, '[\"text\"]', 1) RETURNING id").bind(serde_json::json!({"1":{"class_type":"Example","inputs":{}}}).to_string()).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO comfyui_workflow_nodes (workflow_id, server_id) VALUES ($1, $2)").bind(workflow).bind(node).execute(&pool).await.unwrap();
        let forward: i64 = sqlx::query_scalar("INSERT INTO forward_rules (name, rule_type, category, eid, config_json) VALUES ('comfy-e2e', 'custom', '视频', 'comfy-e2e', $1) RETURNING id").bind(serde_json::json!({"target_type":"comfyui", "path_rewrite":{"old":"/v1/video/generations", "new":"/prompt"}}).to_string()).fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, pre_deduction, is_active, is_listed, forward_rule_ids) VALUES ('e2e-comfy', 'comfy model', 'comfy-model', $1, 1, 1, 1, $2)").bind(rule).bind(serde_json::json!([forward]).to_string()).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('e2e-comfy', 1, 1, 3)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'e2e-comfy', 1.5, 1)").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO channels (name, provider_type, base_url, api_key, models, status, config) VALUES ('comfy-channel', 'openai', 'http://127.0.0.1:1', 'unused', '[\"comfy-model\"]', 1, $1)").bind(serde_json::json!({"comfyui_server_ids":[node]}).to_string()).execute(&pool).await.unwrap();
        crate::relay::router::invalidate_channel_cache();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for provider in ["openai", "comfyui"] {
            if provider == "comfyui" {
                sqlx::query("UPDATE channels SET provider_type = $1 WHERE name = 'comfy-channel'").bind(provider).execute(&pool).await.unwrap();
                sqlx::query("UPDATE forward_rules SET config_json = $1 WHERE id = $2")
                    .bind(serde_json::json!({"target_type":"openai","path_rewrite":{"old":"/v1/video/generations","new":"/v1/video/generations"}}).to_string())
                    .bind(forward).execute(&pool).await.unwrap();
                crate::relay::router::invalidate_channel_cache();
            }
            let response = client.post(format!("{base}/v1/video/generations")).bearer_auth("merchant-comfy-key").json(&serde_json::json!({"model":"comfy-model","prompt":"test"})).send().await.unwrap();
            let status = response.status();
            let body = response.text().await.unwrap();
            assert_eq!(status, reqwest::StatusCode::FORBIDDEN, "{provider}: {body}");
            assert!(body.contains("商户用户不能使用 ComfyUI"), "{provider}: {body}");
        }
        let wallet: (f64, f64) = sqlx::query_as("SELECT balance, gift_balance FROM users WHERE id = 'e2e-comfy'").fetch_one(&pool).await.unwrap();
        assert_eq!(wallet, (20.0, 1.0));
        let effects: (i64, i64, i64, i64, i64) = sqlx::query_as("SELECT
            (SELECT COUNT(*) FROM logs WHERE user_id = 'e2e-comfy' AND (cost <> 0 OR is_completed = 0)),
            (SELECT COUNT(*) FROM comfyui_request_queue),
            (SELECT COUNT(*) FROM comfyui_jobs),
            (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE user_id = 'e2e-comfy'),
            (SELECT COUNT(*) FROM mc_profit_events e JOIN logs l ON l.id = e.source_log_id WHERE l.user_id = 'e2e-comfy')")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(effects, (0, 0, 0, 0, 0));
    }
    let resp = reqwest::Client::builder().no_proxy().build().unwrap().post(format!("{base}/v1/images/generations")).bearer_auth("merchant-e2e-key").json(&serde_json::json!({"model":"e2emodel","prompt":"test","n":2})).send().await.unwrap();
    let status = resp.status(); let body = resp.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
    let frozen: (f64, f64, f64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.is_completed FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = 'e2e-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(frozen, (9.5, 0.0, 1.5, 0));
    let client = reqwest::Client::builder().no_proxy().timeout(std::time::Duration::from_secs(10)).build().unwrap();
    if race {
        let (first, second) = tokio::join!(client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send(), client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send());
        let statuses = [first.unwrap().status(), second.unwrap().status()];
        assert!(statuses.contains(&reqwest::StatusCode::OK), "{statuses:?}");
        assert!(statuses.iter().all(|status| [reqwest::StatusCode::OK, reqwest::StatusCode::CONFLICT].contains(status)), "{statuses:?}");
    } else {
        let poll = client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send().await.unwrap();
        let status = poll.status(); let body = poll.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
    }
    let row: (f64, f64, f64, f64, i64, i64) = sqlx::query_as("SELECT u.balance, u.gift_balance, l.cost, l.merchant_base_cost, l.is_completed, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = 'e2e-user' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
    assert_eq!(row, (8.0, 0.0, 3.0, 2.0, 1, 1));
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let (first, second) = tokio::join!(client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send(), client.get(format!("{base}/v1/tasks/e2e-task")).bearer_auth("merchant-e2e-key").send());
    assert_eq!(first.unwrap().status(), reqwest::StatusCode::OK); assert_eq!(second.unwrap().status(), reqwest::StatusCode::OK);
    let again: (f64, f64, i64) = sqlx::query_as("SELECT u.balance, l.cost, (SELECT count(*) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l JOIN users u ON u.id = l.user_id WHERE l.user_id = 'e2e-user'").fetch_one(&pool).await.unwrap();
    assert_eq!(again, (8.0, 3.0, 1));
    let quota: (f64, i64) = sqlx::query_as("SELECT quota_used, (SELECT COUNT(*) FROM mc_token_quota_reservations WHERE token_id = api_tokens.id) FROM api_tokens WHERE token_key = 'merchant-e2e-key'").fetch_one(&pool).await.unwrap();
    assert_eq!(quota, (3.0, 0));
    let profit: (f64, f64, Option<f64>) = sqlx::query_as("SELECT l.pre_deduct_gift, l.merchant_profit, (SELECT SUM(profit) FROM mc_profit_events WHERE source_log_id = l.id) FROM logs l WHERE l.user_id = 'e2e-user' ORDER BY l.id DESC LIMIT 1").fetch_one(&pool).await.unwrap();
    assert_eq!(profit, (1.0, 0.666667, Some(0.666667)));
    server.abort(); upstream_task.abort();
}

/// Corrupt or age a disposable test fixture without leaving production triggers disabled.
#[cfg(feature = "commercial_plugins")]
async fn mutate_immutable_profit_fixture(pool: &sqlx::PgPool, statement: &str, id: i64) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = 'replica'").execute(&mut *tx).await.unwrap();
    sqlx::query(statement).bind(id).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
}

pub(crate) fn sample_quota_token(id: i64, quota_limit: f64, quota_used: f64) -> crate::models::ApiToken {
    crate::models::ApiToken {
        id,
        user_id: "u_quota_test".into(),
        token_key: "sk-test".into(),
        token_key_enc: String::new(),
        token_key_masked: String::new(),
        kid: None,
        name: "test".into(),
        quota_limit,
        quota_used,
        allowed_models: "[]".into(),
        allowed_ips: "[]".into(),
        rps_limit: 0,
        rpm_limit: 0,
        expires_at: None,
        is_active: 1,
        created_at: crate::time_system::DbTs::default(),
        updated_at: crate::time_system::DbTs::default(),
        last_used_at: None,
        only_playground: 0,
        only_playground_2026: 0,
        token_type: "standard".into(),
        high_availability: 0,
        daily_quota_limit: -1.0,
        daily_quota_used: 0.0,
        weekly_quota_limit: -1.0,
        weekly_quota_used: 0.0,
        monthly_quota_limit: -1.0,
        monthly_quota_used: 0.0,
        usage_limit: -1,
        usage_used: 0,
        last_reset_day: None,
        last_reset_week: None,
        last_reset_month: None,
        quota_billing_mode: 0,
        current_daily_quota_used: None,
        current_weekly_quota_used: None,
        current_monthly_quota_used: None,
        unavailable_reason: None,
        team_id: 0,
        hosting_route_mode: 0,
        hosting_route_id: None,
    }
}

#[test]
fn test_token_quota_high_concurrency_reservation_and_lifecycle() {
    use crate::relay::quota_memory::{MemoryQuotaGuard, QuotaMemoryError};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    // 1. 临界剩余额度拦截：总额度 100.0，已用 99.95，模型预扣 0.1 -> 必须拦截（不可因 99.95 < 100 放行）
    let guard = MemoryQuotaGuard::new();
    let tok_threshold = sample_quota_token(101, 100.0, 99.95);
    assert!(guard.check_quota(&tok_threshold, "Asia/Shanghai").is_ok());
    assert_eq!(
        guard.check_quota_with_amount(&tok_threshold, 0.1, "Asia/Shanghai"),
        Err(QuotaMemoryError::TotalExhausted)
    );
    assert!(guard
        .reserve_pre_log(&tok_threshold, 0.1, "Asia/Shanghai")
        .is_err());

    // 2. 2000 路高并发精确截断（钱包 1000、令牌限额 100、预扣 0.1 -> 精确放行 1000 路，拒绝 1000 路）
    let guard_conc = Arc::new(MemoryQuotaGuard::new());
    let tok_conc = Arc::new(sample_quota_token(102, 100.0, 0.0));
    let pass_count = Arc::new(AtomicUsize::new(0));
    let reject_count = Arc::new(AtomicUsize::new(0));
    let mut handles = Vec::with_capacity(16);
    for t in 0..16 {
        let g = Arc::clone(&guard_conc);
        let tok = Arc::clone(&tok_conc);
        let pass = Arc::clone(&pass_count);
        let rej = Arc::clone(&reject_count);
        handles.push(std::thread::spawn(move || {
            for i in 0..125 {
                let log_id = (t * 1000 + i + 1) as i64;
                match g.reserve_pre_log(&tok, 0.1, "Asia/Shanghai") {
                    Ok((Some(hold), _)) => {
                        g.bind_pre_log_to_log(log_id, hold);
                        pass.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok((None, _)) => panic!("expected Some(hold) for positive pre_deduction"),
                    Err(_) => {
                        rej.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(pass_count.load(Ordering::Relaxed), 1000);
    assert_eq!(reject_count.load(Ordering::Relaxed), 1000);
    assert_eq!(
        guard_conc.remaining_min_quota(&tok_conc, "Asia/Shanghai"),
        Some(0.0)
    );

    // 3. 上游失败释放与多退少补结算闭环
    // 释放第 1 路失败请求 -> 剩余额度恢复 0.1，可再放行 1 路新请求
    guard_conc.release_for_log(Some(1));
    assert_eq!(
        guard_conc.remaining_min_quota(&tok_conc, "Asia/Shanghai"),
        Some(0.1)
    );

    // 第 2 路请求真实结算消费 0.06（预扣 0.1，少用退回 0.04）：先累加实付 0.06，再释放预占 0.1
    guard_conc.force_incr(&tok_conc, 0.06, 1, "Asia/Shanghai");
    guard_conc.release_for_log(Some(2));
    assert_eq!(
        guard_conc.remaining_min_quota(&tok_conc, "Asia/Shanghai"),
        Some(0.14)
    );

    // 4. RAII 提前中止自动释放（PreLogQuotaHold 未绑定 log_id 直接 Drop）与视频时长增量补占 / HA 幂等
    let guard_raii = MemoryQuotaGuard::new();
    let tok_raii = sample_quota_token(103, 1.0, 0.0);
    {
        let (_hold, rem) = guard_raii
            .reserve_pre_log(&tok_raii, 1.0, "Asia/Shanghai")
            .unwrap();
        assert_eq!(rem, Some(0.0));
        // 预占期间剩余为 0，新请求被拒
        assert!(guard_raii
            .reserve_pre_log(&tok_raii, 0.1, "Asia/Shanghai")
            .is_err());
    }
    // _hold 离开作用域自动 Drop 释放，额度恢复为 1.0
    assert_eq!(
        guard_raii.remaining_min_quota(&tok_raii, "Asia/Shanghai"),
        Some(1.0)
    );

    // 绑定 log_id 后，HA 重试相同金额（0.2 -> 0.2）0 增量幂等通过；视频按时长放大（0.2 -> 0.6）仅补占差额 0.4
    let (hold, rem) = guard_raii
        .reserve_pre_log(&tok_raii, 0.2, "Asia/Shanghai")
        .unwrap();
    assert_eq!(rem, Some(0.8));
    guard_raii.bind_pre_log_to_log(9001, hold.unwrap());
    assert!(guard_raii
        .reserve_for_log(&tok_raii, 0.2, "Asia/Shanghai", Some(9001))
        .is_ok());
    assert_eq!(
        guard_raii.remaining_min_quota(&tok_raii, "Asia/Shanghai"),
        Some(0.8)
    );
    assert!(guard_raii
        .reserve_for_log(&tok_raii, 0.6, "Asia/Shanghai", Some(9001))
        .is_ok());
    assert_eq!(
        guard_raii.remaining_min_quota(&tok_raii, "Asia/Shanghai"),
        Some(0.4)
    );
    guard_raii.release_for_log(Some(9001));
    assert_eq!(
        guard_raii.remaining_min_quota(&tok_raii, "Asia/Shanghai"),
        Some(1.0)
    );
}

#[test]
fn test_channel_and_preset_quota_high_concurrency_and_realtime_routing() {
    use crate::models::channel_quota::to_quota_micros;
    use crate::models::quota_period_keys;
    use crate::relay::channel_quota::{
        aggregator, bind_pre_log_to_log, clear_config_quota_buffer, pending_extra_config,
        record_config_quota, release_for_log, PreLogChannelHold, QuotaTarget,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    let preset_id = 990_001_i64;
    aggregator().clear_all_for_test(QuotaTarget::Config(preset_id));

    let (now_day, now_week, now_month) = quota_period_keys("Asia/Shanghai");
    let preset = crate::models::ChannelConfig {
        id: preset_id,
        name: "Preset Quota Test".into(),
        provider_type: "openai".into(),
        base_url: "https://api.example.com".into(),
        backup_base_urls: "[]".into(),
        api_key: "sk-test".into(),
        remark: None,
        created_at: crate::time_system::DbTs::default(),
        updated_at: crate::time_system::DbTs::default(),
        yid: "399001".into(),
        sort_order: 0,
        rate: 1.0,
        priority: 10,
        weight: 1,
        quota_limit: 100.0,
        quota_used: 0.0,
        daily_quota_limit: -1.0,
        daily_quota_used: 0.0,
        weekly_quota_limit: -1.0,
        weekly_quota_used: 0.0,
        monthly_quota_limit: -1.0,
        monthly_quota_used: 0.0,
        last_reset_day: now_day,
        last_reset_week: now_week.clone(),
        last_reset_month: now_month.clone(),
        daily_reset_hour: 0,
        daily_reset_minute: 0,
        daily_reset_cooldown_minutes: 0,
        quota_billing_mode: 0,
        status: 1,
        category_id: None,
        category_ids: "[]".into(),
        upstream_system: String::new(),
        upstream_group: String::new(),
        upstream_sync_interval_minutes: 0,
        upstream_sync_rate_add: 0.0,
        upstream_sync_mode: "apply".to_string(),
        upstream_synced_rate: None,
        upstream_currency: String::new(),
        site_currency: String::new(),
        upstream_currency_rate: 1.0,
        upstream_user_id: String::new(),
        upstream_access_token: String::new(),
        upstream_synced_at: None,
        volc_ak: String::new(),
        volc_sk: String::new(),
        upstream_balance: None,
        upstream_balance_updated_at: None,
        rpm_limit: 0,
        hosting_account_id: None,
        hosting_owner_uid: String::new(),
    };

    let (db_rem, err_msg) = preset
        .db_remaining_min_micros("Asia/Shanghai", &now_week, &now_month)
        .unwrap();
    assert_eq!(db_rem, to_quota_micros(100.0));
    assert_eq!(err_msg, "上游总额度已耗尽");

    // 1. 2000 路并发争抢预设 100.0 限额（每路预扣 0.1）-> 精确放行 1000 路，拦截 1000 路
    let pass_count = Arc::new(AtomicUsize::new(0));
    let reject_count = Arc::new(AtomicUsize::new(0));
    let req_micros = to_quota_micros(0.1);
    let mut handles = Vec::with_capacity(16);
    for t in 0..16 {
        let pass = Arc::clone(&pass_count);
        let rej = Arc::clone(&reject_count);
        handles.push(std::thread::spawn(move || {
            for i in 0..125 {
                let log_id = (500_000 + t * 1000 + i + 1) as i64;
                match aggregator().try_reserve_target(
                    QuotaTarget::Config(preset_id),
                    db_rem,
                    err_msg,
                    req_micros,
                ) {
                    Ok(m) => {
                        let hold = PreLogChannelHold::new_for_test(None, Some((preset_id, m)));
                        bind_pre_log_to_log(log_id, hold);
                        pass.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(_) => {
                        rej.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(pass_count.load(Ordering::Relaxed), 1000);
    assert_eq!(reject_count.load(Ordering::Relaxed), 1000);
    assert!((pending_extra_config(preset_id) - 100.0).abs() < 1e-6);

    // 2. 零盲区路由联动：在未刷盘（DB quota_used 仍为 0.0）时，选渠实时感知满载并自动剔除该预设
    assert!(!preset.has_available_quota("Asia/Shanghai", &now_week, &now_month));
    assert!(!preset.has_available_quota_with_cost("Asia/Shanghai", &now_week, &now_month, 0.1));

    // 3. 释放 1 路失败请求（log_id=500001，释放 0.1）-> 剩余 0.1，预扣 0.1 可选但预扣 0.2 不可选
    release_for_log(Some(500_001));
    assert!(preset.has_available_quota_with_cost("Asia/Shanghai", &now_week, &now_month, 0.1));
    assert!(!preset.has_available_quota_with_cost("Asia/Shanghai", &now_week, &now_month, 0.2));

    // 4. 结算无缝交接与刷盘饱和扣减：第 2 路（log_id=500002）实际消费 0.06，转入待刷缓冲区并释放 0.1 在途预占
    record_config_quota(preset_id, 0.06);
    release_for_log(Some(500_002));
    // 此时已用 = 998 * 0.1 (inflight) + 0.06 (buffer) = 99.86，剩余 0.14
    assert!((pending_extra_config(preset_id) - 99.86).abs() < 1e-6);
    assert!(preset.has_available_quota_with_cost("Asia/Shanghai", &now_week, &now_month, 0.14));
    assert!(!preset.has_available_quota_with_cost("Asia/Shanghai", &now_week, &now_month, 0.15));

    // 模拟 2s 刷盘落库成功：饱和扣减 buffer 中的 0.06
    let flushed = aggregator().sample_target_for_test(QuotaTarget::Config(preset_id)).unwrap();
    assert_eq!(flushed.micros, to_quota_micros(0.06));
    aggregator().sub_flushed(&flushed);
    assert!((pending_extra_config(preset_id) - 99.8).abs() < 1e-6);

    clear_config_quota_buffer(preset_id);
    aggregator().clear_all_for_test(QuotaTarget::Config(preset_id));
}

/// 渠道额度高并发「准入预占 → 上游耗时 → 结算换手（先释放在途后记已用）」：
/// 预占与实扣相等且总量恰好占满时不得出现任何误报额度耗尽；超卖时放行数只允许比容量多出并发线程数。
#[test]
fn test_channel_quota_high_concurrency_settle_handoff_no_false_exhausted() {
    use crate::models::channel_quota::to_quota_micros;
    use crate::relay::channel_quota::{
        aggregator, bind_pre_log_to_log, pending_extra_config, record_config_quota,
        release_for_log, PreLogChannelHold, QuotaTarget,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    const THREADS: usize = 20;
    let db_rem = to_quota_micros(100.0);
    let req_micros = to_quota_micros(0.1);

    let run = |preset_id: i64, per_thread: usize| {
        aggregator().clear_all_for_test(QuotaTarget::Config(preset_id));
        let passed = Arc::new(AtomicUsize::new(0));
        let rejected = Arc::new(AtomicUsize::new(0));
        let mut hs = Vec::new();
        for t in 0..THREADS {
            let (passed, rejected) = (Arc::clone(&passed), Arc::clone(&rejected));
            hs.push(std::thread::spawn(move || {
                for i in 0..per_thread {
                    let log_id = preset_id * 1_000_000 + (t * per_thread + i + 1) as i64;
                    match aggregator().try_reserve_target(
                        QuotaTarget::Config(preset_id),
                        db_rem,
                        "额度已耗尽",
                        req_micros,
                    ) {
                        Ok(m) => {
                            bind_pre_log_to_log(
                                log_id,
                                PreLogChannelHold::new_for_test(None, Some((preset_id, m))),
                            );
                            std::thread::yield_now();
                            // 与 billing.rs 结算顺序一致：先释放在途预占，再记已用
                            release_for_log(Some(log_id));
                            record_config_quota(preset_id, 0.1);
                            passed.fetch_add(1, Ordering::Relaxed);
                        }
                        Err(_) => {
                            rejected.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }));
        }
        for h in hs {
            h.join().unwrap();
        }
        (
            passed.load(Ordering::Relaxed),
            rejected.load(Ordering::Relaxed),
            pending_extra_config(preset_id),
        )
    };

    // 1. 1000 路 × 0.1 恰好占满 100.0：必须全部放行，且无在途泄漏（已用 + 在途 = 100.0）
    for round in 0..5 {
        let preset_id = 990_300 + round;
        let (passed, rejected, extra) = run(preset_id, 50);
        assert_eq!(rejected, 0, "第 {round} 轮出现误报渠道额度耗尽");
        assert_eq!(passed, 1000);
        assert!((extra - 100.0).abs() < 1e-6, "extra={extra}");
        aggregator().clear_all_for_test(QuotaTarget::Config(preset_id));
    }

    // 2. 超卖：2000 路争 1000 路容量，放行数 ∈ [1000, 1000 + 线程数]
    let (passed, rejected, extra) = run(990_310, 100);
    assert!(
        (1000..=1000 + THREADS).contains(&passed),
        "放行数应在容量与容量+并发数之间，实际 {passed}"
    );
    assert_eq!(passed + rejected, 2000);
    assert!((extra - passed as f64 * 0.1).abs() < 1e-6, "extra={extra}");
    aggregator().clear_all_for_test(QuotaTarget::Config(990_310));
}

#[test]
fn test_ha_sub_channel_switch_quota_fail_preserves_frozen_refund_and_releases_hold() {
    use crate::models::channel_quota::to_quota_micros;
    use crate::relay::channel_quota::{
        aggregator, bind_pre_log_to_log, pending_extra_channel_micros, pending_extra_config,
        release_for_log, PreLogChannelHold, QuotaTarget,
    };

    let ch_id = 990_100_i64;
    let sub1_id = 990_101_i64;
    let sub2_id = 990_102_i64;
    let log_id = 880_001_i64;
    aggregator().clear_all_for_test(QuotaTarget::Channel(ch_id));
    aggregator().clear_all_for_test(QuotaTarget::Config(sub1_id));
    aggregator().clear_all_for_test(QuotaTarget::Config(sub2_id));

    let req_micros = to_quota_micros(5.0);
    // 1. 首轮尝试（父渠道 ch_id + 子渠 sub1_id）：预占 5.0 并绑定挂起日志 log_id
    let ch_held = aggregator()
        .try_reserve_target(
            QuotaTarget::Channel(ch_id),
            to_quota_micros(100.0),
            "总额度已耗尽",
            req_micros,
        )
        .unwrap();
    let sub1_held = aggregator()
        .try_reserve_target(
            QuotaTarget::Config(sub1_id),
            to_quota_micros(20.0),
            "日额度已耗尽",
            req_micros,
        )
        .unwrap();
    bind_pre_log_to_log(
        log_id,
        PreLogChannelHold::new_for_test(Some((ch_id, ch_held)), Some((sub1_id, sub1_held))),
    );
    assert_eq!(pending_extra_channel_micros(ch_id), req_micros);
    assert!((pending_extra_config(sub1_id) - 5.0).abs() < 1e-6);

    // 2. HA 续试切到同父渠道下的子渠 sub2_id，但 sub2_id 剩余额度仅 2.0（不足 5.0）：
    //    先释放 log_id 原有 sub1_id 预占，再尝试预占 sub2_id 被拦截，不残留任何在途泄漏
    release_for_log(Some(log_id));
    let sub2_res = aggregator().try_reserve_target(
        QuotaTarget::Config(sub2_id),
        to_quota_micros(2.0),
        "日额度已耗尽",
        req_micros,
    );
    assert_eq!(sub2_res, Err("日额度已耗尽"));
    release_for_log(Some(log_id));
    assert_eq!(pending_extra_channel_micros(ch_id), 0);
    assert!((pending_extra_config(sub1_id) - 0.0).abs() < 1e-6);
    assert!((pending_extra_config(sub2_id) - 0.0).abs() < 1e-6);

    // 3. 资金退补核算防回归：
    //    - 首轮未扣款（cost=0）时归一化为 (0.0, 0.0)
    assert_eq!(super::prepay::normalize_pending_frozen(None), (0.0, 0.0));
    assert_eq!(
        super::prepay::normalize_pending_frozen(Some((0.0, 0.0))),
        (0.0, 0.0)
    );

    //    - HA 续试首轮已冻结 5.0（其中卡券承担 1.5、赠送金 2.0、充值余额 1.5），切子渠 403 关单（settled_cost=0）：
    //      必须按真实冻结额 5.0 参与结算，卡券归还 1.5 后，钱包精确退回 3.5（赠送金 2.0 + 充值余额 1.5）
    let (pre_deducted, pre_deduct_gift) =
        super::prepay::normalize_pending_frozen(Some((5.0, 2.0)));
    assert_eq!((pre_deducted, pre_deduct_gift), (5.0, 2.0));
    let (settled_cost, _) = crate::money::settlement_delta(0.0, pre_deducted);
    assert_eq!(settled_cost, 0.0);
    // 0 元失败结算时，卡券 retarget 归还全部持仓（voucher_final = 0.0, voucher_held = 1.0；coupon_final = 0.0, coupon_held = 0.5）
    let (settled_rest, pre_rest, _) =
        crate::money::wallet_leg(settled_cost, pre_deducted, 0.0, 1.0);
    let (wallet_settled, wallet_pre, wallet_apply) =
        crate::money::wallet_leg(settled_rest, pre_rest, 0.0, 0.5);
    assert_eq!(wallet_settled, 0.0);
    assert!((wallet_pre - 3.5).abs() < 1e-6);
    assert!((wallet_apply - (-3.5)).abs() < 1e-6);
    let refund = -wallet_apply;
    let gift_cost = wallet_settled.min(pre_deduct_gift);
    let gift_refund = pre_deduct_gift - gift_cost;
    let balance_refund = refund - gift_refund;
    assert!((gift_refund - 2.0).abs() < 1e-6);
    assert!((balance_refund - 1.5).abs() < 1e-6);

    aggregator().clear_all_for_test(QuotaTarget::Channel(ch_id));
    aggregator().clear_all_for_test(QuotaTarget::Config(sub1_id));
    aggregator().clear_all_for_test(QuotaTarget::Config(sub2_id));
}

#[test]
fn test_team_member_quota_arbitrarily_allocated_with_inflight_hold_and_lazy_reset() {
    use super::team_wallet::{
        apply_member_refund_mem, bind_member_pre_log_to_log, invalidate_team,
        release_member_for_log, reserve_member_pre_log, settle_member_mem, TeamAccessInfo,
    };
    use crate::models::quota_period_keys;

    let team_id = 990042;
    let user_id = "u_member_quota_990042";
    invalidate_team(team_id);

    let (now_day, now_week, now_month) = quota_period_keys("Asia/Shanghai");
    // 成员日限额 500 元（可任意分配，哪怕高于创建者当前余额 10 元），周/月不限
    let info = TeamAccessInfo {
        owner_user_id: "u_owner_990042".to_string(),
        owner_avail: 10.0,
        owner_timedisplay: "Asia/Shanghai".into(),
        member_daily_limit: 500.0,
        member_weekly_limit: -1.0,
        member_monthly_limit: -1.0,
        member_daily_used: 495.0,
        member_weekly_used: 0.0,
        member_monthly_used: 0.0,
        member_last_reset_day: now_day.clone(),
        member_last_reset_week: now_week.clone(),
        member_last_reset_month: now_month.clone(),
    };

    // 1. 预占 3.0：495 + 3 = 498 <= 500 通过，返回成员剩余 2.0
    let (hold1, rem1) = reserve_member_pre_log(&info, team_id, user_id, 3.0).unwrap();
    assert_eq!(rem1, Some(2.0));
    // 未绑定 log_id 时 Drop 自动释放，第二次仍可再占 3.0
    drop(hold1);

    let (hold2, rem2) = reserve_member_pre_log(&info, team_id, user_id, 3.0).unwrap();
    assert_eq!(rem2, Some(2.0));
    // 再并发预占 3.0（495 + 3 + 3 > 500）必须拦截
    assert_eq!(
        reserve_member_pre_log(&info, team_id, user_id, 3.0).unwrap_err(),
        "成员今日额度已耗尽"
    );

    // 2. 交棒绑定 log_id 后，再退回剩余释放 / 结算记账
    let log_id = 99004201;
    bind_member_pre_log_to_log(log_id, hold2.unwrap());
    let ev = settle_member_mem(team_id, user_id, 4.0, "Asia/Shanghai", Some(log_id)).unwrap();
    assert_eq!(ev.amount, 4.0);
    // 已用变成 499.0，剩余 1.0；申请 1.5 拦截，申请 1.0 通过
    assert!(reserve_member_pre_log(&info, team_id, user_id, 1.5).is_err());
    let (hold3, rem3) = reserve_member_pre_log(&info, team_id, user_id, 1.0).unwrap();
    assert_eq!(rem3, Some(0.0));
    bind_member_pre_log_to_log(99004202, hold3.unwrap());
    release_member_for_log(Some(99004202));

    // 3. 回滚退款 2.0 后已用降为 497.0
    apply_member_refund_mem(team_id, user_id, 2.0);
    let (_hold4, rem4) = reserve_member_pre_log(&info, team_id, user_id, 2.0).unwrap();
    assert_eq!(rem4, Some(1.0));

    // 4. 跨周期懒重置：旧日期已用 499.0 在新一周期自动清零后按全额 10.0 可用
    let stale_team_id = 990043;
    invalidate_team(stale_team_id);
    let stale_info = TeamAccessInfo {
        owner_user_id: "u_owner_990042".to_string(),
        owner_avail: 0.0,
        owner_timedisplay: "Asia/Shanghai".into(),
        member_daily_limit: 10.0,
        member_weekly_limit: 20.0,
        member_monthly_limit: 30.0,
        member_daily_used: 9.9,
        member_weekly_used: 19.9,
        member_monthly_used: 29.9,
        member_last_reset_day: "1999-01-01".to_string(),
        member_last_reset_week: "1999-W01".to_string(),
        member_last_reset_month: "1999-01".to_string(),
    };
    let (_h5, rem5) = reserve_member_pre_log(&stale_team_id_info(&stale_info), stale_team_id, user_id, 8.0).unwrap();
    assert_eq!(rem5, Some(2.0));

    invalidate_team(team_id);
    invalidate_team(stale_team_id);
}

fn stale_team_id_info(info: &super::team_wallet::TeamAccessInfo) -> super::team_wallet::TeamAccessInfo {
    info.clone()
}

#[test]
fn test_team_inflight_scope_isolated_from_personal_and_released_on_handoff() {
    use crate::models::InflightCat;
    use crate::relay::relay_settings::{
        release_pre_log_inflight_seq, try_reserve_pre_log_inflight_slot,
    };

    let team_scope = "team:990001";
    let user_a = "u_team_member_a_990001";
    let user_b = "u_team_member_b_990001";

    // 低余额团队（上限 1 路）：成员 A 预占团队槽位后，同团队成员 B 共享 `team:990001` 槽位被拦截（防多成员并发穿透刷爆团队余额）
    let (team_seq, before) =
        try_reserve_pre_log_inflight_slot(team_scope, InflightCat::Chat, 1).unwrap();
    assert_eq!(before, 0);
    assert!(try_reserve_pre_log_inflight_slot(team_scope, InflightCat::Chat, 1).is_none());

    // 成员 A 与 B 各自的个人钱包作用域与团队作用域物理隔离，互不阻塞
    let (ua_seq, _) = try_reserve_pre_log_inflight_slot(user_a, InflightCat::Chat, 1).unwrap();
    let (ub_seq, _) = try_reserve_pre_log_inflight_slot(user_b, InflightCat::Chat, 1).unwrap();

    // 模拟 PreLogHold 携带完整 scope_key 交棒释放团队槽位后，团队可立即受理下一路请求
    let hold = super::PreLogHold {
        inflight_seq: Some((team_scope.to_string(), InflightCat::Chat, team_seq, 1, false)),
        quota_hold: None,
        member_hold: None,
        channel_hold: None,
    };
    if let Some((ref scope_key, cat, seq, _, _)) = hold.inflight_seq {
        release_pre_log_inflight_seq(scope_key, cat, seq);
    }
    let (team_seq2, before2) =
        try_reserve_pre_log_inflight_slot(team_scope, InflightCat::Chat, 1).unwrap();
    assert_eq!(before2, 0);

    release_pre_log_inflight_seq(team_scope, InflightCat::Chat, team_seq2);
    release_pre_log_inflight_seq(user_a, InflightCat::Chat, ua_seq);
    release_pre_log_inflight_seq(user_b, InflightCat::Chat, ub_seq);
}

#[test]
fn test_team_token_unavailable_reason_uses_owner_funds_state() {
    let (day, week, month) = ("2026-11-11", "2026-W46", "2026-11");

    // 个人 0 余额成员持有创建者有余额/卡券的团队密钥（personal_arrears=false, owner_arrears=false, owner_no_funds=false）：应正常可用
    let mut funded_team_token = sample_quota_token(801, -1.0, 0.0);
    funded_team_token.team_id = 42;
    funded_team_token.fill_unavailable_reason(false, false, day, week, month);
    assert_eq!(funded_team_token.unavailable_reason, None);

    // 创建者 0 余额且无卡券（owner_no_funds=true）：应标记不可用原因（无可用资金）
    let mut empty_team_token = sample_quota_token(802, -1.0, 0.0);
    empty_team_token.team_id = 42;
    empty_team_token.fill_unavailable_reason(false, true, day, week, month);
    assert!(empty_team_token.unavailable_reason.is_some());

    // 创建者欠费或成员本人个人现金穿仓（arrears=true）：优先标记欠费不可用
    let mut arrears_team_token = sample_quota_token(803, -1.0, 0.0);
    arrears_team_token.team_id = 42;
    arrears_team_token.fill_unavailable_reason(true, false, day, week, month);
    assert!(arrears_team_token
        .unavailable_reason
        .as_deref()
        .is_some_and(|r| r == "arrears" || r.contains("欠费")));
}

#[tokio::test]
async fn test_close_pending_and_refund_releases_inflight_even_on_db_failure() {
    use crate::relay::quota_memory::QuotaMemoryError;
    use std::sync::Arc;
    use std::time::Instant;

    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://127.0.0.1:5432/unused")
        .unwrap();
    pool.close().await;
    let db = crate::db::Database { pool };
    let (_shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(true);
    let pipeline = crate::relay::billing_pipeline::BillingPipelineHandle::start(
        db.clone(),
        shutdown_rx.clone(),
    );
    let state = Arc::new(crate::AppState {
        db,
        config: crate::config::AppConfig {
            host: String::new(),
            port: 0,
            database_url: String::new(),
            jwt_secret: String::new(),
            encryption_key: String::new(),
            default_user_quota: 0.0,
            register_enabled: false,
            base_url: String::new(),
            data_dir: String::new(),
            portal_dir: String::new(),
            portal_pro_dir: String::new(),
            assets_dir: String::new(),
            admin_api_prefix: String::new(),
            admin_api_prefix_locked: false,
        },
        http_client: reqwest::Client::new(),
        rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(),
        login_codes: dashmap::DashMap::new(),
        #[cfg(feature = "plugin_site_icons")]
        icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
        dashboard_cache: dashmap::DashMap::new(),
        model_trend_cache: dashmap::DashMap::new(),
        failed_channels: dashmap::DashMap::new(),
        sub_rpm_windows: dashmap::DashMap::new(),
        cascade_s2_inflight: dashmap::DashMap::new(),
        s2_wake: dashmap::DashMap::new(),
        quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(),
        billing_ingress: pipeline.ingress(),
        relay_drain: crate::relay::DrainCounter::new(),
        in_flight_logs: dashmap::DashMap::new(),
        http_shutdown_rx: shutdown_rx,
        download_signer: Arc::new(crate::services::download_signer::MediaDownloadSigner::new(
            "test-jwt-secret",
            None,
            crate::services::download_signer::DownloadSignMode::Enforce,
        )),
        admin_api_prefix: std::sync::RwLock::new(Arc::from("")),
    });

    let mut tok = sample_quota_token(901, 10.0, 0.0);
    tok.usage_limit = 1;
    tok.usage_used = 0;

    let (hold, _) = state
        .quota_memory
        .reserve_pre_log(&tok, 1.0, "Asia/Shanghai")
        .unwrap();
    state.in_flight_logs.insert(5001, Instant::now());
    state.quota_memory.bind_pre_log_to_log(5001, hold.unwrap());
    assert_eq!(
        state.quota_memory.check_quota(&tok, "Asia/Shanghai"),
        Err(QuotaMemoryError::UsageCountExhausted)
    );

    // 连接池异常不可用时立即返回 false（不叠加重试阻塞），并无条件归还本机内存次数与金额预占，杜绝锁死 70 分钟
    let closed = close_pending_and_refund(
        &state,
        5001,
        499,
        "Client Disconnected",
        "客户端连接中断，预扣费已退回",
    )
    .await;
    assert!(!closed);
    assert!(!state.in_flight_logs.contains_key(&5001));
    assert!(state
        .quota_memory
        .check_quota(&tok, "Asia/Shanghai")
        .is_ok());
    assert_eq!(
        state
            .quota_memory
            .remaining_min_quota(&tok, "Asia/Shanghai"),
        Some(10.0)
    );
}

#[test]
fn test_zero_prepay_micro_balance_and_token_quota_anti_overdraft() {
    use crate::models::settings::InflightCat;
    use crate::relay::quota_memory::MemoryQuotaGuard;
    use crate::relay::relay_settings::resolve_effective_max_inflight;

    // 1. 即使后台未开启 inflight_limits (configured = None)，0.01 元微额账户也强制串行 1 路，高余额用户不受影响
    assert_eq!(
        resolve_effective_max_inflight(None, 0.01, InflightCat::Chat),
        Some(1)
    );
    assert_eq!(
        resolve_effective_max_inflight(None, 0.01, InflightCat::Image),
        Some(1)
    );
    assert_eq!(
        resolve_effective_max_inflight(None, 1.50, InflightCat::Video),
        Some(1)
    );
    assert_eq!(
        resolve_effective_max_inflight(None, 50.0, InflightCat::Chat),
        None
    );
    assert_eq!(
        resolve_effective_max_inflight(None, 50.0, InflightCat::Video),
        None
    );

    // 2. 令牌限额仅剩 0.05 元且模型 pre_deduction = 0.0 时：第 1 路临时冻结剩余微额，并发第 2 路立即被拦截
    let guard = MemoryQuotaGuard::new();
    let tok_micro = sample_quota_token(905, 0.05, 0.0);
    let (hold1, rem1) = guard
        .reserve_pre_log(&tok_micro, 0.0, "Asia/Shanghai")
        .expect("first zero-prepay request should pass");
    assert!(hold1.is_some());
    assert_eq!(rem1, Some(0.0));
    assert!(guard
        .reserve_pre_log(&tok_micro, 0.0, "Asia/Shanghai")
        .is_err());

    guard.bind_pre_log_to_log(99001, hold1.unwrap());
    guard.force_incr(&tok_micro, 0.02, 1, "Asia/Shanghai");
    guard.release_for_log(Some(99001));
    assert_eq!(
        guard.remaining_min_quota(&tok_micro, "Asia/Shanghai"),
        Some(0.03)
    );
}

#[test]
fn test_log_gift_settlement_convergence_across_all_paths() {
    use super::team_wallet::settled_gift_amount;

    // 1. 异步任务冻结与部分退款收敛（预扣赠送金 30.0，终态实结 8.396147）
    assert_eq!(settled_gift_amount(0.0, 30.0, 30.0, 0.0, true), 30.0);

    let (settled_cost, apply) = crate::money::settlement_delta(8.396147, 30.0);
    let init_gift = settled_gift_amount(0.0, settled_cost, 30.0, 0.0, false);
    let final_gift = settled_gift_amount(apply, settled_cost, 30.0, 0.0, false);
    assert_eq!(init_gift, 8.396147);
    assert_eq!(final_gift, 8.396147);
    assert!((final_gift - init_gift).abs() < 1e-6);

    // 2. 预扣请求上游失败 / 流式 0 产出全额退费（cost=0）及半截断连非零结算（cost=0.8）
    assert_eq!(settled_gift_amount(0.0, 0.0, 10.0, 0.0, false), 0.0);
    assert_eq!(settled_gift_amount(-10.0, 0.0, 10.0, 0.0, false), 0.0);
    assert_eq!(settled_gift_amount(-4.2, 0.8, 5.0, 0.0, false), 0.8);

    // 3. 0 预扣聊天模型与补扣（wallet_apply > 0.0）：充足、恰尽、混合扣款、纯现金、预扣后再补扣
    assert_eq!(settled_gift_amount(0.0, 0.123456, 0.0, 0.0, false), 0.0);
    assert_eq!(settled_gift_amount(0.123456, 0.123456, 0.0, 5.0, false), 0.123456);
    assert_eq!(settled_gift_amount(2.0, 2.0, 0.0, 2.0, false), 2.0);
    assert_eq!(settled_gift_amount(3.0, 3.0, 0.0, 1.2, false), 1.2);
    assert_eq!(settled_gift_amount(3.0, 3.0, 0.0, 0.0, false), 0.0);
    assert_eq!(settled_gift_amount(4.0, 9.0, 3.0, 1.5, false), 4.5);

    // 4. 代金券优先抵扣压缩钱包实付：总价 5.0 = 券 4.0 + 赠送金 1.0 + 现金 0.0
    let (wallet_settled, _, wallet_apply) = crate::money::wallet_leg(5.0, 10.0, 4.0, 4.0);
    let init_with_card = settled_gift_amount(0.0, 5.0, 6.0, 0.0, false);
    let final_with_card = settled_gift_amount(wallet_apply, wallet_settled, 6.0, 0.0, false);
    assert_eq!(init_with_card, 5.0);
    assert_eq!(final_with_card, 1.0);
    assert!((final_with_card - init_with_card).abs() >= 1e-6);
}

#[test]
fn test_sanitize_base64_variants_and_english_prompt_safety() {
    let b64 = format!(
        "{}681TqL_bO6o-G17l+kk2\\/Tg1Eqsh\\n{}",
        "UklGRtiz".repeat(15),
        "A".repeat(120)
    );
    let prompt = "Generate a realistic high resolution photograph of a cute shiba inu dog running happily across the green meadow under a bright blue sky with soft clouds in the background and warm sunlight shining through the trees during golden hour";
    // Python json.dumps 默认 ensure_ascii=True 生成的 \uXXXX 纯中文长提示词（>200字节）绝不可被误判为 Base64
    let unicode_zh_prompt = "\\u4e00\\u53ea\\u5728\\u8349\\u5730\\u4e0a\\u5954\\u8dd1\\u7684\\u67f4\\u72ac\\uff0c".repeat(4);
    let req = format!(r#"{{"prompt":"{prompt}","zh":"{unicode_zh_prompt}","data":"{b64}"}}"#);
    assert_eq!(
        sanitize_base64(&req),
        format!(r#"{{"prompt":"{prompt}","zh":"{unicode_zh_prompt}","data":"base64数据"}}"#)
    );
}

#[test]
fn test_team_model_scope_inheritance_and_member_overrides() {
    use super::team_wallet::{
        normalize_allowed_models, parse_allowed_models_json, TeamModelScope,
    };

    assert_eq!(
        normalize_allowed_models(&[
            "  gpt-4o ".to_string(),
            "".to_string(),
            "claude-sonnet-4-6".to_string(),
            "gpt-4o".to_string(),
        ]),
        vec!["gpt-4o".to_string(), "claude-sonnet-4-6".to_string()]
    );
    assert_eq!(
        parse_allowed_models_json(r#"[" gpt-4o ", "", "gpt-4o", "gemini-2.5-flash"]"#),
        vec!["gpt-4o".to_string(), "gemini-2.5-flash".to_string()]
    );

    // 1. 跟随团队模型（mode = 0）：团队未开启限制 -> 继承创建者全部；开启限制 -> 仅允许团队白名单
    let follow_open = TeamModelScope::from_config(0, r#"["gpt-4o"]"#, 0, r#"["x"]"#);
    assert_eq!(follow_open, TeamModelScope::AllOwnerModels);
    assert!(follow_open.is_model_allowed("claude-sonnet-4-6"));

    let follow_team_limit =
        TeamModelScope::from_config(1, r#"["gpt-4o","claude-sonnet-4-6"]"#, 0, r#"[]"#);
    assert!(follow_team_limit.is_model_allowed("gpt-4o"));
    assert!(follow_team_limit.is_model_allowed("claude-sonnet-4-6"));
    assert!(!follow_team_limit.is_model_allowed("gemini-2.5-pro"));

    // 2. 单独指定模型（mode = 1）：严格受团队模型最高优先级上限约束（求交集），不可越出团队已选模型
    let custom_member_intersected = TeamModelScope::from_config(
        1,
        r#"["gpt-4o","claude-sonnet-4-6"]"#,
        1,
        r#"["gpt-4o","gemini-2.5-flash"]"#,
    );
    assert!(custom_member_intersected.is_model_allowed("gpt-4o"));
    assert!(!custom_member_intersected.is_model_allowed("claude-sonnet-4-6"));
    assert!(!custom_member_intersected.is_model_allowed("gemini-2.5-flash"));

    let custom_member_when_team_open =
        TeamModelScope::from_config(0, r#"[]"#, 1, r#"["gemini-2.5-flash"]"#);
    assert!(custom_member_when_team_open.is_model_allowed("gemini-2.5-flash"));
    assert!(!custom_member_when_team_open.is_model_allowed("gpt-4o"));

    let deny_all_member = TeamModelScope::from_config(0, r#"[]"#, 1, r#"[]"#);
    assert!(!deny_all_member.is_model_allowed("gpt-4o"));

    // 3. 历史遗留 mode = 2：团队开启限制时同样受团队模型上限严格约束，不可绕过团队模型白名单
    let legacy_mode2_capped = TeamModelScope::from_config(1, r#"["gpt-4o"]"#, 2, r#"[]"#);
    assert!(legacy_mode2_capped.is_model_allowed("gpt-4o"));
    assert!(!legacy_mode2_capped.is_model_allowed("claude-sonnet-4-6"));

    let legacy_mode2_open = TeamModelScope::from_config(0, r#"["gpt-4o"]"#, 2, r#"[]"#);
    assert_eq!(legacy_mode2_open, TeamModelScope::AllOwnerModels);
}

#[test]
fn test_parse_mp4_duration_from_unaligned_tail() {
    let mut mvhd = vec![0u8; 108];
    mvhd[..4].copy_from_slice(&108u32.to_be_bytes());
    mvhd[4..8].copy_from_slice(b"mvhd");
    mvhd[20..24].copy_from_slice(&1000u32.to_be_bytes());
    mvhd[24..28].copy_from_slice(&4042u32.to_be_bytes());
    mvhd[28..32].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    let mut tail = vec![0xABu8; 64];
    tail.extend(mvhd);
    assert_eq!(parse_mp4_duration(&tail), Some(4.042));
}

#[test]
fn test_parse_mp4_video_wh_from_tkhd() {
    fn wrap(tag: &[u8; 4], inner: &[u8]) -> Vec<u8> {
        let mut v = ((8 + inner.len()) as u32).to_be_bytes().to_vec();
        v.extend(tag);
        v.extend(inner);
        v
    }
    let mut tkhd = vec![0u8; 92];
    tkhd[..4].copy_from_slice(&92u32.to_be_bytes());
    tkhd[4..8].copy_from_slice(b"tkhd");
    tkhd[84..88].copy_from_slice(&(1280u32 << 16).to_be_bytes());
    tkhd[88..92].copy_from_slice(&(720u32 << 16).to_be_bytes());
    let audio = {
        let mut b = vec![0u8; 92];
        b[..4].copy_from_slice(&92u32.to_be_bytes());
        b[4..8].copy_from_slice(b"tkhd");
        b
    };
    let raw = wrap(b"moov", &{
        let mut inner = wrap(b"trak", &audio);
        inner.extend(wrap(b"trak", &tkhd));
        inner
    });
    assert_eq!(parse_mp4_video_wh(&raw), Some((1280, 720)));

    // 火山增强成片：tkhd 宽为 0，编码尺寸在 avc1
    let mut broken = vec![0u8; 92];
    broken[..4].copy_from_slice(&92u32.to_be_bytes());
    broken[4..8].copy_from_slice(b"tkhd");
    broken[88..92].copy_from_slice(&(834u32 << 16).to_be_bytes());
    let mut avc1 = vec![0u8; 36];
    avc1[..4].copy_from_slice(&36u32.to_be_bytes());
    avc1[4..8].copy_from_slice(b"avc1");
    avc1[32..34].copy_from_slice(&1120u16.to_be_bytes());
    avc1[34..36].copy_from_slice(&834u16.to_be_bytes());
    let stsd_inner = {
        let mut v = vec![0u8; 8];
        v.extend(avc1);
        v
    };
    let volc = wrap(
        b"moov",
        &wrap(
            b"trak",
            &[
                broken,
                wrap(b"mdia", &wrap(b"minf", &wrap(b"stbl", &wrap(b"stsd", &stsd_inner)))),
            ]
            .concat(),
        ),
    );
    assert_eq!(parse_mp4_video_wh(&volc), Some((1120, 834)));

    // 尾部 Range 从 mdat 中间截断：跳过前置残余字节对齐 moov 解析宽高
    let mut unaligned_tail = vec![0xABu8; 64];
    unaligned_tail.extend_from_slice(&raw);
    assert_eq!(parse_mp4_video_wh(&unaligned_tail), Some((1280, 720)));

    // MOV + ProRes：tkhd 宽为 0，编码尺寸在 ProRes 4444 sample entry（Seedance MOV 带 Alpha / 火山抠图转 MOV）
    let mut zero_tkhd = vec![0u8; 92];
    zero_tkhd[..4].copy_from_slice(&92u32.to_be_bytes());
    zero_tkhd[4..8].copy_from_slice(b"tkhd");
    let mut ap4h = vec![0u8; 36];
    ap4h[..4].copy_from_slice(&36u32.to_be_bytes());
    ap4h[4..8].copy_from_slice(b"ap4h");
    ap4h[32..34].copy_from_slice(&1920u16.to_be_bytes());
    ap4h[34..36].copy_from_slice(&1080u16.to_be_bytes());
    let prores = [zero_tkhd, ap4h].concat();
    assert_eq!(parse_mp4_video_wh(&prores), Some((1920, 1080)));
}

#[test]
fn test_format_count_voucher_detail_preserves_all_mapping_sources() {
    let orig = "按次计费 | 模型映射: a ➞ b | 分辨率映射@2k(文生): c ➞ d | 渠道映射: e ➞ f";
    let out = format_count_voucher_detail(Some("生图次卡"), Some(orig), false);
    assert!(out.contains("模型映射: a ➞ b") && out.contains("分辨率映射@2k(文生): c ➞ d") && out.contains("渠道映射: e ➞ f"));
}

#[test]
fn test_parse_user_model_discount_at_resolution_and_expiry() {
    let raw = Some(
        r#"{
            "301": 0.8,
            "302": {"discount": 0.85, "end_at": "2026-12-01 00:00:00"},
            "303": {"resolution_discounts": {"480p": 0.9, "1080": 0.75}, "end_at": "2026-12-01 00:00:00"}
        }"#
        .to_string(),
    );
    let before = chrono::NaiveDate::from_ymd_opt(2026, 11, 20)
        .unwrap()
        .and_hms_opt(15, 0, 0)
        .unwrap();
    let after = chrono::NaiveDate::from_ymd_opt(2026, 12, 1)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();

    assert_eq!(parse_user_model_discount_at(&raw, "301", false, None, after), Some(0.8));
    assert_eq!(parse_user_model_discount_at(&raw, "302", false, None, before), Some(0.85));
    assert_eq!(parse_user_model_discount_at(&raw, "302", false, None, after), None);
    assert_eq!(
        parse_user_model_discount_at(&raw, "303", true, Some("1080p"), before),
        Some(0.75)
    );
    assert_eq!(
        parse_user_model_discount_at(&raw, "303", true, Some("1080"), before),
        Some(0.75)
    );
    // 异步任务提交于运营时区 2026-11-30 23:58:00（UTC 15:58:00），排队跨过 2026-12-01 00:00:00 后按提交时刻仍有效
    let submitted_utc = chrono::DateTime::parse_from_rfc3339("2026-11-30T15:58:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let submitted_site = crate::models::utc_to_site_naive(submitted_utc, "Asia/Shanghai");
    assert_eq!(
        parse_user_model_discount_at(&raw, "303", true, Some("1080p"), submitted_site),
        Some(0.75)
    );
    assert_eq!(
        parse_user_model_discount_at(&raw, "303", true, Some("720p"), before),
        None
    );
    assert_eq!(
        parse_user_model_discount_at(&raw, "303", false, Some("1080p"), before),
        None
    );
    assert_eq!(
        parse_user_model_discount_at(&raw, "303", true, Some("1080p"), after),
        None
    );
    let cr_raw = Some(
        r#"{"401":{"discount":0.7,"cache_read_discount":0.9,"end_at":"2026-12-01 00:00:00"},"402":0.75}"#
            .to_string(),
    );
    assert_eq!(
        parse_user_model_discount_pair_at(&cr_raw, "401", false, None, before),
        (Some(0.7), Some(0.9))
    );
    assert_eq!(
        parse_user_model_discount_pair_at(&cr_raw, "401", false, None, after),
        (None, None)
    );
    assert_eq!(
        parse_user_model_discount_pair_at(&cr_raw, "402", false, None, before),
        (Some(0.75), Some(0.75))
    );
}

#[cfg(feature = "plugin_volcengine_enhance")]
#[test]
fn test_volc_mediakit_preset_row_matches_video_image_and_library_copies() {
    use super::team_wallet::is_volc_mediakit_preset_row;

    // 视频超画质 / 擦除 / 插帧 / 深度动捕直出预置行
    for (mid, model_id) in [
        ("vve-sd", "volc_video_enhance_standard"),
        ("vve-pf", "volc_video_enhance_professional"),
        ("vve-ft", "volc_video_enhance_fast"),
        ("vve-gt", "volc_video_enhance_generative"),
        ("vvs-er", "volc_video_subtitle_erase"),
        ("vvs-ep", "volc_video_subtitle_erase_pro"),
        ("vvi-fi", "volc_video_frame_interpolation"),
        ("vvd-mc", "volc_video_depth"),
        ("vie-en", "volc_image_enhance"),
        ("vir-bg", "volc_image_remove_bg"),
    ] {
        assert!(is_volc_mediakit_preset_row(mid, model_id, None));
    }

    // 模型库上架的自定义 mid 副本应通过 library_mid 命中
    assert!(is_volc_mediakit_preset_row("custom_mid_01", "my_super_hd", Some("vve-sd")));
    assert!(is_volc_mediakit_preset_row("custom_mid_02", "my_erase", Some("vvs-ep")));

    // 常规非 MediaKit 模型不误命中
    assert!(!is_volc_mediakit_preset_row("310009", "ark-video-sr-standard", None));
    assert!(!is_volc_mediakit_preset_row("gpt-4o", "gpt-4o", Some("gpt-4o")));
}

#[test]
fn test_cancelled_volc_poll_body_infers_499_and_clean_error_message() {
    let body = r#"{"id":"cgt-20261201-8cv10","model":"doubao-seedance-2-0-260128-G-0","status":"cancelled","created_at":1796090922,"service_tier":"default"}"#;
    assert_eq!(extract_error_message(body), "Task cancelled");
    assert_eq!(infer_error_status_code_from_str(body), 499);
}

#[test]
fn test_quota_billing_mode_normalization_and_sync_amount_selection() {
    use super::billing::resolve_billing_quota_amounts;
    use crate::models::channel_quota::{
        normalize_quota_billing_mode, select_quota_amount, QUOTA_BILLING_MODE_DISCOUNTED,
        QUOTA_BILLING_MODE_ORIGINAL,
    };

    assert_eq!(normalize_quota_billing_mode(0), QUOTA_BILLING_MODE_DISCOUNTED);
    assert_eq!(normalize_quota_billing_mode(1), QUOTA_BILLING_MODE_ORIGINAL);
    assert_eq!(normalize_quota_billing_mode(-1), QUOTA_BILLING_MODE_DISCOUNTED);
    assert_eq!(normalize_quota_billing_mode(99), QUOTA_BILLING_MODE_DISCOUNTED);

    assert!((select_quota_amount(0, 3.5, 10.0) - 3.5).abs() < 1e-9);
    assert!((select_quota_amount(1, 3.5, 10.0) - 10.0).abs() < 1e-9);
    assert!((select_quota_amount(1, 3.5, -2.0) - 0.0).abs() < 1e-9);

    // 1. 常规同步/流式成功：三目标可独立选择折后实付价(0)或模型原价(1)
    assert_eq!(
        resolve_billing_quota_amounts(false, false, false, false, 3.5, 3.5, 10.0, 0, 0, 0),
        (3.5, 3.5, 3.5)
    );
    assert_eq!(
        resolve_billing_quota_amounts(false, false, false, false, 3.5, 3.5, 10.0, 1, 0, 1),
        (10.0, 3.5, 10.0)
    );
    assert_eq!(
        resolve_billing_quota_amounts(false, false, false, false, 3.5, 3.5, 10.0, 0, 1, 1),
        (3.5, 10.0, 10.0)
    );

    // 2. 异步冻结阶段 / 失败 / 自用托管 BYOK：始终沿用 effective_cost，保证后续终态差额/退费严格守恒
    assert_eq!(
        resolve_billing_quota_amounts(true, false, false, false, 5.0, 5.0, 10.0, 1, 1, 1),
        (5.0, 5.0, 5.0)
    );
    assert_eq!(
        resolve_billing_quota_amounts(false, true, false, false, 0.0, 0.0, 10.0, 1, 1, 1),
        (0.0, 0.0, 0.0)
    );
    assert_eq!(
        resolve_billing_quota_amounts(false, false, true, false, 0.0, 0.0, 10.0, 1, 1, 1),
        (0.0, 0.0, 0.0)
    );

    // 3. 按次卡券抵扣：仅豁免用户令牌金额配额(0.0)；渠道分组与上游配置按各自模式统计真实折后价或模型原价
    assert_eq!(
        resolve_billing_quota_amounts(false, false, false, true, 0.0, 3.5, 10.0, 1, 0, 1),
        (0.0, 3.5, 10.0)
    );
    assert_eq!(
        resolve_billing_quota_amounts(false, false, false, true, 0.0, 3.5, 10.0, 1, 1, 0),
        (0.0, 10.0, 3.5)
    );
}

#[test]
fn test_action_type_from_path_distinguishes_ark_audio_and_video() {
    assert_eq!(action_type_from_path("/api/v3/contents/generations"), Some("音频"));
    assert_eq!(
        action_type_from_path("/api/v3/contents/generations/tasks"),
        Some("视频")
    );
    assert_eq!(
        action_type_from_path("/api/v3/contents/generations/tasks/cgt-123"),
        Some("视频")
    );
}

#[test]
fn test_sanitize_error_message_bare_domain_and_no_false_positive() {
    assert_eq!(
        sanitize_error_message("Not Allowed For relay.example.com\n"),
        "Not Allowed For ***"
    );
    assert_eq!(
        sanitize_error_message("Denied by api.relay.example.com:8443\n"),
        "Denied by ***"
    );
    assert_eq!(
        sanitize_error_message("upstream a.b.com.cn."),
        "upstream ***."
    );
    assert_eq!(
        upstream_fail(
            403,
            "Not Allowed For relay.example.com\n",
            None,
            "/v1/chat/completions"
        )
        .message(),
        "Not Allowed For ***"
    );

    let wrapped = r#"{"error":{"code":"403","type":"api_error","message":"Not Allowed For relay.example.com\n"}}"#;
    let body = upstream_fail(403, wrapped, None, "/v1/chat/completions").message();
    let v: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["error"]["code"], "403");
    assert_eq!(v["error"]["message"], "Not Allowed For ***");

    let escaped =
        sanitize_error_message(r#"{"message":"Denied:\nrelay.example.com and \\relay.example.com"}"#);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&escaped).unwrap()["message"],
        "Denied:\n*** and \\***"
    );

    assert_eq!(
        sanitize_error_message("POST https://api.relay.example.com/v1/chat failed"),
        "POST https://***/v1/chat failed"
    );
    let safe_input = "model gemini-2.5.pro / gpt-4.1 with sample.mp4, clip.mov, content.video_url, config.cn.json, IP 203.0.113.94 not whitelisted";
    assert_eq!(sanitize_error_message(safe_input), safe_input);

    // 扩展密钥、签名查询参数与内网 IP 脱敏
    assert_eq!(
        sanitize_error_message(concat!(
            "upstream err ",
            "AKID", "AbCdEfGhIjKlMnOpQrStUvWxYz ",
            "LTAI", "5tAbCdEfGhIjKlMnOp ",
            "AKIA", "IOSFODNN7EXAMPLE ",
            "ASIA", "IOSFODNN7EXAMPLE ",
            "tb_acct_abcdef123456 SK-UpperCaseKey1234"
        )),
        "upstream err *** *** *** *** *** ***"
    );
    assert_eq!(
        sanitize_error_message("GET https://oss.example.com/obj?token=abc&secret=xyz&apikey=123&X-Tos-Signature=sig1&X-Amz-Signature=sig2"),
        "GET https://***/obj?token=***&secret=***&apikey=***&X-Tos-Signature=***&X-Amz-Signature=***"
    );
    assert_eq!(
        sanitize_error_message("connect 10.0.1.5:8080 and 192.168.1.20 and [fd00::1]:9000 failed"),
        "connect *** and *** and *** failed"
    );
}

#[tokio::test]
async fn user_wallet_permit_limits_concurrency_and_isolates_users() {
    let user_a = "test_wallet_permit_user_a";
    let user_b = "test_wallet_permit_user_b";
    let wait = Some(std::time::Duration::from_millis(40));

    let p1 = super::team_wallet::acquire_user_wallet_permit(user_a, wait)
        .await
        .unwrap()
        .expect("permit 1");
    let p2 = super::team_wallet::acquire_user_wallet_permit(user_a, wait)
        .await
        .unwrap()
        .expect("permit 2");
    let p3 = super::team_wallet::acquire_user_wallet_permit(user_a, wait)
        .await
        .unwrap()
        .expect("permit 3");

    // 同一付款人第 4 路并发超时返回 PoolTimedOut，但不阻塞另一用户获取许可
    let err = super::team_wallet::acquire_user_wallet_permit(user_a, wait)
        .await
        .unwrap_err();
    assert!(matches!(err, sqlx::Error::PoolTimedOut));

    let pb = super::team_wallet::acquire_user_wallet_permit(user_b, wait)
        .await
        .unwrap()
        .expect("user b permit");

    // 释放 1 路许可后立即恢复；全部释放后可通过 vacuum 清理
    drop(p1);
    let p4 = super::team_wallet::acquire_user_wallet_permit(user_a, wait)
        .await
        .unwrap()
        .expect("permit 4 after release");
    drop((p2, p3, p4, pb));
    super::team_wallet::vacuum_user_wallet_semaphores();
}

#[test]
fn service_unavailable_returns_503_with_retry_after() {
    use axum::response::IntoResponse;

    let err = crate::error::AppError::ServiceUnavailable("服务繁忙，请稍后重试".into());
    assert_eq!(err.http_status(), 503);
    assert_eq!(err.message(), "服务繁忙，请稍后重试");

    let resp = err.into_response();
    assert_eq!(resp.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        resp.headers()
            .get(axum::http::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok()),
        Some("2")
    );

    let upstream_503 =
        crate::error::AppError::UpstreamHttpError(503, "upstream busy".into(), None)
            .into_response();
    assert_eq!(upstream_503.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
    assert!(upstream_503.headers().get(axum::http::header::RETRY_AFTER).is_none());

    for busy_err in [sqlx::Error::PoolTimedOut, sqlx::Error::PoolClosed] {
        let app_err = crate::error::AppError::Database(busy_err);
        assert_eq!(app_err.http_status(), 503);
        let resp = app_err.into_response();
        assert_eq!(resp.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(
            resp.headers()
                .get(axum::http::header::RETRY_AFTER)
                .and_then(|v| v.to_str().ok()),
            Some("2")
        );
    }

    let real_db_err = crate::error::AppError::Database(sqlx::Error::RowNotFound);
    assert_eq!(real_db_err.http_status(), 500);
    let real_db_resp = real_db_err.into_response();
    assert_eq!(
        real_db_resp.status(),
        axum::http::StatusCode::INTERNAL_SERVER_ERROR
    );
    assert!(real_db_resp
        .headers()
        .get(axum::http::header::RETRY_AFTER)
        .is_none());
}

#[test]
fn test_inflight_cat_3d_isolated_and_legacy_json_compat() {
    use crate::models::settings::{InflightCat, InflightLimits};

    assert_eq!(InflightCat::of("3D"), InflightCat::ThreeD);
    assert_eq!(InflightCat::ThreeD.count_sql(), "AND action_type = '3D'");
    assert_eq!(
        InflightCat::Other.count_sql(),
        "AND COALESCE(action_type, '') NOT IN ('视频','媒体工具','图片','3D','聊天')"
    );

    let legacy_json = r#"{"video":{"enabled":true},"image":{"enabled":false}}"#;
    let parsed: InflightLimits = serde_json::from_str(legacy_json).unwrap();
    assert!(parsed.video.enabled);
    assert!(!parsed.threed.enabled);
}
