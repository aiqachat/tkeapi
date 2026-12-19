use super::*;

#[test]
fn micro_amounts_never_round_through_float() {
    assert_eq!(amount(0).unwrap(), "0.000000");
    assert_eq!(amount(1).unwrap(), "0.000001");
    assert_eq!(amount(i64::MAX).unwrap(), "9223372036854.775807");
    assert!(amount(-1).is_err());
}

// Run explicitly against a disposable PostgreSQL database. These call the real
// production functions through independent connections, rather than mirroring
// the admission formula. Full v1-v4 trigger migration acceptance is additionally
// required in incremental.rs's migration suite before the traffic gate is opened.
async fn fixture() -> (sqlx::PgPool, sqlx::PgPool, String) {
    let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("isolated PostgreSQL required");
    let control = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
    let schema = format!("channel_protocol_{}", ulid::Ulid::new().to_string().to_lowercase());
    sqlx::query(&format!("CREATE SCHEMA {schema}")).execute(&control).await.unwrap();
    let path = schema.clone();
    let pool = sqlx::postgres::PgPoolOptions::new().max_connections(3).after_connect(move |connection, _| {
        let sql = format!("SET search_path TO {path}");
        Box::pin(async move { sqlx::query(&sql).execute(connection).await?; Ok(()) })
    }).connect(&url).await.unwrap();
    sqlx::raw_sql(r#"
CREATE TABLE logs (id BIGINT PRIMARY KEY, user_id TEXT NOT NULL, merchant_id BIGINT NOT NULL, is_completed BIGINT DEFAULT 0, status_code BIGINT DEFAULT 0);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, mc_quota_site_revision BIGINT DEFAULT 0);
INSERT INTO settings VALUES ('site_settings','{"default_timezone":"UTC"}',0);
CREATE TABLE channels (id BIGINT PRIMARY KEY, quota_limit FLOAT8 DEFAULT 10, quota_used FLOAT8 DEFAULT 0,
daily_quota_limit FLOAT8 DEFAULT -1, daily_quota_used FLOAT8 DEFAULT 0,
weekly_quota_limit FLOAT8 DEFAULT -1, weekly_quota_used FLOAT8 DEFAULT 0,
monthly_quota_limit FLOAT8 DEFAULT -1, monthly_quota_used FLOAT8 DEFAULT 0,
last_reset_day TEXT DEFAULT '', last_reset_week TEXT DEFAULT '', last_reset_month TEXT DEFAULT '',
mc_total_epoch BIGINT DEFAULT 0, mc_daily_epoch BIGINT DEFAULT 0, mc_weekly_epoch BIGINT DEFAULT 0, mc_monthly_epoch BIGINT DEFAULT 0, last_used_at TIMESTAMPTZ);
CREATE TABLE channel_configs (LIKE channels INCLUDING ALL, daily_reset_hour BIGINT DEFAULT 0, daily_reset_minute BIGINT DEFAULT 0, daily_reset_cooldown_minutes BIGINT DEFAULT 0, mc_quota_reset_revision BIGINT DEFAULT 0);
CREATE TABLE channel_quota_reservation_attempts (id BIGSERIAL PRIMARY KEY, log_id BIGINT, attempt_no BIGINT, user_id TEXT, merchant_id BIGINT, state BIGINT, protocol_version BIGINT, expected_channel_id BIGINT, expected_config_id BIGINT, expected_amount NUMERIC, created_at TIMESTAMPTZ DEFAULT now(), updated_at TIMESTAMPTZ DEFAULT now(), UNIQUE(log_id,attempt_no));
CREATE TABLE channel_quota_reservation_targets (attempt_id BIGINT REFERENCES channel_quota_reservation_attempts(id), target_kind BIGINT, target_id BIGINT, amount NUMERIC, total_epoch BIGINT, daily_epoch BIGINT, weekly_epoch BIGINT, monthly_epoch BIGINT, day TEXT, week TEXT, month TEXT, site_timezone TEXT, site_timezone_revision BIGINT, config_reset_hour BIGINT, config_reset_minute BIGINT, config_reset_cooldown BIGINT, config_reset_revision BIGINT, UNIQUE(attempt_id,target_kind,target_id));
INSERT INTO channels(id) VALUES(1),(2); INSERT INTO channel_configs(id) VALUES(1),(2);
INSERT INTO logs(id,user_id,merchant_id) VALUES (1,'direct',0),(2,'merchant',7),(3,'direct',0);
"#).execute(&pool).await.unwrap();
    sqlx::raw_sql(crate::db::migrations::CHANNEL_RESERVATION_SETTLEMENT_SQL).execute(&pool).await.unwrap();
    sqlx::raw_sql(crate::db::migrations::CHANNEL_RESERVATION_SPLIT_SQL).execute(&pool).await.unwrap();
    // Reuse the actual production guards; this catches evidence mutation and
    // deferred completeness failures without copying their implementations.
    let source = include_str!("../db/migrations/incremental.rs");
    for function in ["channel_quota_reservation_state_guard", "channel_quota_reservation_protocol_guard", "channel_quota_reservation_target_guard", "channel_quota_reservation_complete_targets"] {
        let marker = format!("CREATE OR REPLACE FUNCTION {function}()");
        let start = source.rfind(&marker).unwrap();
        let end = start + source[start..].find("\n                $body$").unwrap() + "\n                $body$".len();
        sqlx::raw_sql(&source[start..end]).execute(&pool).await.unwrap();
    }
    sqlx::raw_sql("CREATE TRIGGER state_guard BEFORE INSERT OR UPDATE ON channel_quota_reservation_attempts FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_state_guard(); CREATE TRIGGER protocol_guard BEFORE INSERT OR UPDATE ON channel_quota_reservation_attempts FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_protocol_guard(); CREATE TRIGGER target_guard BEFORE INSERT OR UPDATE OR DELETE ON channel_quota_reservation_targets FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_target_guard(); CREATE CONSTRAINT TRIGGER attempt_complete AFTER INSERT ON channel_quota_reservation_attempts DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_complete_targets(); CREATE CONSTRAINT TRIGGER target_complete AFTER INSERT ON channel_quota_reservation_targets DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION channel_quota_reservation_complete_targets();").execute(&pool).await.unwrap();
    (pool, control, schema)
}
fn request(log: i64, channel: i64, config: i64, micros: i64) -> Request<'static> {
    Request { log_id: log, attempt_no: 1, user_id: if log == 2 { "merchant" } else { "direct" }, merchant_id: if log == 2 { 7 } else { 0 }, channel_id: channel, config_id: config, amount_micros: micros }
}
async fn cleanup(pool: sqlx::PgPool, control: sqlx::PgPool, schema: String) {
    pool.close().await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE")).execute(&control).await.unwrap();
    control.close().await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn independent_instances_share_capacity_and_settlement_is_atomic_and_idempotent() {
    let (pool, control, schema) = fixture().await;
    let r = request(1,1,1,6_000_000);
    let mut first = pool.begin().await.unwrap();
    assert!(matches!(reserve(&mut first,r).await.unwrap(), Reserved::Created(_)));
    // A second instance blocks on the same target, never admits from stale DB.
    let other_pool = pool.clone();
    let contender = tokio::spawn(async move {
        let mut second = other_pool.begin().await.unwrap();
        let result = reserve(&mut second,request(2,1,1,6_000_000)).await;
        second.rollback().await.unwrap(); result
    });
    first.commit().await.unwrap();
    assert!(tokio::time::timeout(std::time::Duration::from_secs(5),contender).await.unwrap().unwrap().is_err());
    let mut tx = pool.begin().await.unwrap();
    assert!(matches!(reserve(&mut tx,r).await.unwrap(), Reserved::Existing(_)));
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 8_000_001 }).await.unwrap(), Finished::Converted);
    tx.rollback().await.unwrap();
    let used: f64 = sqlx::query_scalar("SELECT quota_used FROM channels WHERE id = 1").fetch_one(&pool).await.unwrap();
    assert_eq!(used,0.0);
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 8_000_001 }).await.unwrap(), Finished::Converted);
    tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 8_000_001 }).await.unwrap(), Finished::Converted);
    assert!(finish(&mut tx,r,Finish::Convert { actual_micros: 8_000_002 }).await.is_err());
    tx.rollback().await.unwrap();
    let used: Vec<f64> = sqlx::query_scalar("SELECT quota_used FROM channels WHERE id = 1 UNION ALL SELECT quota_used FROM channel_configs WHERE id = 1").fetch_all(&pool).await.unwrap();
    assert_eq!(used,vec![8.000001,8.000001]);
    let split = request(2,2,2,1_000_000);
    let mut tx = pool.begin().await.unwrap();
    reserve(&mut tx,split).await.unwrap();
    let conversion = Finish::Convert { actual_micros: 4_000_000 };
    assert_eq!(finish_with_config(&mut tx, split, conversion, Some(1_500_000)).await.unwrap(), Finished::Converted);
    tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish_with_config(&mut tx, split, conversion, Some(1_500_000)).await.unwrap(), Finished::Converted);
    assert!(finish_with_config(&mut tx, split, conversion, Some(1_500_001)).await.is_err());
    tx.rollback().await.unwrap();
    let used: (f64, f64) = sqlx::query_as("SELECT c.quota_used, p.quota_used FROM channels c JOIN channel_configs p ON p.id = c.id WHERE c.id = 2").fetch_one(&pool).await.unwrap();
    assert_eq!(used, (4.0, 1.5));
    cleanup(pool,control,schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn zero_unknown_reset_and_ha_preserve_unresolved_capacity() {
    let (pool, control, schema) = fixture().await;
    let r = request(1,1,1,0);
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,r).await.unwrap(); tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(reserve(&mut tx,request(2,1,1,1)).await.is_err()); tx.rollback().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Unknown).await.unwrap(),Finished::Review); tx.commit().await.unwrap();
    // HA may acquire a disjoint new pair; old unknown targets remain held.
    let ha = Request { attempt_no: 2, channel_id: 2, config_id: 2, amount_micros: 7_000_000, ..r };
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,ha).await.unwrap(); tx.commit().await.unwrap();
    sqlx::query("UPDATE channels SET mc_total_epoch = 1 WHERE id = 2").execute(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,ha,Finish::Convert { actual_micros: 6_000_000 }).await.unwrap(),Finished::Review); tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(reserve(&mut tx,request(2,2,2,4_000_000)).await.is_err()); tx.rollback().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,ha,Finish::Release).await.unwrap(),Finished::Released); tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,request(2,2,2,4_000_000)).await.unwrap(); tx.commit().await.unwrap();
    // Target evidence is immutable even after termination.
    sqlx::query("UPDATE channel_quota_reservation_targets SET day = '2000-01-01' WHERE attempt_id IN (SELECT id FROM channel_quota_reservation_attempts WHERE log_id = 2)").execute(&pool).await.unwrap_err();
    cleanup(pool,control,schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn calendar_or_timezone_revision_change_never_erases_a_hold() {
    let (pool, control, schema) = fixture().await;
    let r = request(1,1,0,7_000_000);
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,r).await.unwrap(); tx.commit().await.unwrap();
    // Simulate yesterday's admitted request without corrupting immutable evidence:
    // freeze the real guard briefly in this isolated schema only.
    sqlx::raw_sql("ALTER TABLE channel_quota_reservation_targets DISABLE TRIGGER target_guard; UPDATE channel_quota_reservation_targets SET day = '2000-01-01'; ALTER TABLE channel_quota_reservation_targets ENABLE TRIGGER target_guard;").execute(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert!(reserve(&mut tx,request(2,1,0,4_000_000)).await.is_err()); tx.rollback().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 6_000_000 }).await.unwrap(),Finished::Converted); tx.commit().await.unwrap();
    let current: String = sqlx::query_scalar("SELECT last_reset_day FROM channels WHERE id = 1").fetch_one(&pool).await.unwrap();
    assert_eq!(current,crate::models::quota_period_keys("UTC").0);
    let r = request(2,1,0,1_000_000);
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,r).await.unwrap(); tx.commit().await.unwrap();
    sqlx::query("UPDATE settings SET mc_quota_site_revision = 1").execute(&pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 1_000_000 }).await.unwrap(),Finished::Review); tx.commit().await.unwrap();
    cleanup(pool,control,schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn confirmed_failure_releases_then_ha_reserves_without_second_wallet_prepayment() {
    let (pool, control, schema) = fixture().await;
    let first = request(1,1,1,6_000_000);
    let second = Request { attempt_no: 2, channel_id: 2, config_id: 2, ..first };
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,first).await.unwrap(); tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,first,Finish::Release).await.unwrap(),Finished::Released);
    tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,second).await.unwrap(); tx.commit().await.unwrap();
    let states: Vec<i64> = sqlx::query_scalar("SELECT state FROM channel_quota_reservation_attempts WHERE log_id = 1 ORDER BY attempt_no").fetch_all(&pool).await.unwrap();
    assert_eq!(states,vec![3,0]);
    // A different request can use the full released old channel capacity.
    let mut tx = pool.begin().await.unwrap(); reserve(&mut tx,request(2,1,1,10_000_000)).await.unwrap(); tx.commit().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,second,Finish::Convert { actual_micros: 5_000_000 }).await.unwrap(),Finished::Converted);
    tx.commit().await.unwrap();
    let usage: Vec<f64> = sqlx::query_scalar("SELECT quota_used FROM channels ORDER BY id").fetch_all(&pool).await.unwrap();
    assert_eq!(usage,vec![0.0,5.0]);
    cleanup(pool,control,schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn persistent_admission_rounds_each_operand_and_rejects_invalid_ranges() {
    let (pool, control, schema) = fixture().await;
    for (limit, used, micros, allowed) in [
        ("1.0000004", "1", 0, false),
        ("1.0000006", "1", 1, true),
        ("1.000001", "1.0000006", 0, false),
        ("1.000001", "1.0000004", 1, true),
        ("Infinity", "0", 0, false),
        ("-Infinity", "0", 0, false),
        ("NaN", "0", 0, false),
        ("-1", "Infinity", 0, false),
        ("-1", "NaN", 0, false),
        ("9223372036855", "0", 0, false),
        ("-1", "9223372036855", 0, false),
    ] {
        for table in ["channels", "channel_configs"] {
            sqlx::query(&format!("UPDATE {table} SET quota_limit = $1::text::float8, quota_used = $2::text::float8 WHERE id = 1"))
                .bind(limit).bind(used).execute(&pool).await.unwrap();
            let mut tx = pool.begin().await.unwrap();
            assert_eq!(reserve(&mut tx,request(1,1,1,micros)).await.is_ok(),allowed,"{table}: limit={limit} used={used} request={micros}");
            tx.rollback().await.unwrap();
            sqlx::query(&format!("UPDATE {table} SET quota_limit = 10, quota_used = 0 WHERE id = 1")).execute(&pool).await.unwrap();
        }
    }
    cleanup(pool,control,schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn conversion_normalizes_legacy_float_tails_before_adding_micros() {
    let (pool, control, schema) = fixture().await;
    let (day, week, month) = crate::models::quota_period_keys("UTC");
    for table in ["channels", "channel_configs"] {
        sqlx::query(&format!("UPDATE {table} SET quota_used = 0.1::float8 + 0.2::float8, daily_quota_used = 0.1::float8 + 0.2::float8, weekly_quota_used = 1.0000004, monthly_quota_used = 1.0000006, last_reset_day = $1, last_reset_week = $2, last_reset_month = $3 WHERE id = 1"))
            .bind(&day).bind(&week).bind(&month).execute(&pool).await.unwrap();
    }
    let r = request(2,1,1,1);
    let mut tx = pool.begin().await.unwrap();
    reserve(&mut tx,r).await.unwrap();
    tx.commit().await.unwrap();
    // Rollback includes both target normalization and the terminal marker.
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 1 }).await.unwrap(),Finished::Converted);
    tx.rollback().await.unwrap();
    let state: i64 = sqlx::query_scalar("SELECT state FROM channel_quota_reservation_attempts WHERE log_id = 2").fetch_one(&pool).await.unwrap();
    assert_eq!(state,0);
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 1 }).await.unwrap(),Finished::Converted);
    tx.commit().await.unwrap();
    // A replay acknowledges the same result without adding the micro twice.
    let mut tx = pool.begin().await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 1 }).await.unwrap(),Finished::Converted);
    tx.commit().await.unwrap();
    for table in ["channels", "channel_configs"] {
        let usage: (f64,f64,f64,f64) = sqlx::query_as(&format!("SELECT quota_used,daily_quota_used,weekly_quota_used,monthly_quota_used FROM {table} WHERE id = 1")).fetch_one(&pool).await.unwrap();
        assert_eq!(usage,(0.300001,0.300001,1.000001,1.000002),"{table}");
        // Expired period values are discarded, even if invalid; total survives.
        sqlx::query(&format!("UPDATE {table} SET daily_quota_used = 'NaN', weekly_quota_used = 'Infinity', monthly_quota_used = '-Infinity', last_reset_day = '', last_reset_week = '', last_reset_month = '' WHERE id = 1")).execute(&pool).await.unwrap();
    }
    let r = request(1,1,1,1);
    let mut tx = pool.begin().await.unwrap();
    reserve(&mut tx,r).await.unwrap();
    assert_eq!(finish(&mut tx,r,Finish::Convert { actual_micros: 1 }).await.unwrap(),Finished::Converted);
    tx.commit().await.unwrap();
    for table in ["channels", "channel_configs"] {
        let usage: (f64,f64,f64,f64) = sqlx::query_as(&format!("SELECT quota_used,daily_quota_used,weekly_quota_used,monthly_quota_used FROM {table} WHERE id = 1")).fetch_one(&pool).await.unwrap();
        assert_eq!(usage,(0.300002,0.000001,0.000001,0.000001),"{table}");
    }
    cleanup(pool,control,schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn conversion_rejects_nonfinite_out_of_range_and_lost_micros_atomically() {
    let (pool, control, schema) = fixture().await;
    let r = request(2,1,1,1);
    let mut tx = pool.begin().await.unwrap();
    reserve(&mut tx,r).await.unwrap();
    tx.commit().await.unwrap();
    let (day, week, month) = crate::models::quota_period_keys("UTC");
    for table in ["channels", "channel_configs"] {
        for column in ["quota_used", "daily_quota_used", "weekly_quota_used", "monthly_quota_used"] {
            for (used, actual_micros) in [
                ("NaN",1), ("Infinity",1), ("-Infinity",1),
                ("-0.0000001",1), ("-1",2_000_000),
                ("9223372036855",1), ("9223372036854",1_000_000),
                ("10000000000",1),
            ] {
                // Inject after reservation: settlement must independently guard
                // every active dimension, including unlimited period quotas.
                let mut tx = pool.begin().await.unwrap();
                for target in ["channels", "channel_configs"] {
                    sqlx::query(&format!("UPDATE {target} SET last_reset_day = $1, last_reset_week = $2, last_reset_month = $3 WHERE id = 1"))
                        .bind(&day).bind(&week).bind(&month).execute(&mut *tx).await.unwrap();
                }
                sqlx::query(&format!("UPDATE {table} SET {column} = $1::text::float8 WHERE id = 1"))
                    .bind(used).execute(&mut *tx).await.unwrap();
                let error = finish(&mut tx,r,Finish::Convert { actual_micros }).await.unwrap_err();
                assert!(error.to_string().contains("quota usage precision mismatch"),"{table}.{column}={used}: {error}");
                tx.rollback().await.unwrap();
                // A config rejection follows the channel UPDATE. Neither that
                // partial write nor an attempt state transition may survive.
                for target in ["channels", "channel_configs"] {
                    let usage: (f64,f64,f64,f64) = sqlx::query_as(&format!("SELECT quota_used,daily_quota_used,weekly_quota_used,monthly_quota_used FROM {target} WHERE id = 1")).fetch_one(&pool).await.unwrap();
                    assert_eq!(usage,(0.0,0.0,0.0,0.0),"{target}");
                }
                let state: i64 = sqlx::query_scalar("SELECT state FROM channel_quota_reservation_attempts WHERE log_id = 2").fetch_one(&pool).await.unwrap();
                assert_eq!(state,0);
            }
        }
    }
    cleanup(pool,control,schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn quota_refund_normalizes_only_matching_usage_and_preserves_micro_precision() {
    let (pool, control, schema) = fixture().await;
    let mut tx = pool.begin().await.unwrap();
    let old_usage = 19.909955000000004_f64;
    sqlx::query("UPDATE channels SET quota_used = $1, daily_quota_used = $1, weekly_quota_used = $1, monthly_quota_used = $1, last_reset_day = 'D2', last_reset_week = 'W1', last_reset_month = 'M1', mc_weekly_epoch = 1 WHERE id = 1")
        .bind(old_usage).execute(&mut *tx).await.unwrap();
    crate::relay::channel_quota::refund_merchant_quota(
        &mut tx, "channels", 1, 9.3, Some("D1"), Some("W1"), Some("M1"), (0, 0, 0, 0),
    ).await.unwrap();
    let usage: (f64, f64, f64, f64) = sqlx::query_as("SELECT quota_used, daily_quota_used, weekly_quota_used, monthly_quota_used FROM channels WHERE id = 1")
        .fetch_one(&mut *tx).await.unwrap();
    assert_eq!(usage, (10.609955, old_usage, old_usage, 10.609955));

    // 该量级的 FLOAT8 无法记录 1 微单位退款，必须拒绝整行更新。
    sqlx::query("UPDATE channels SET quota_used = 1000000000000 WHERE id = 1").execute(&mut *tx).await.unwrap();
    let error = crate::relay::channel_quota::refund_merchant_quota(
        &mut tx, "channels", 1, 0.000001, Some("D1"), Some("W1"), Some("M1"), (0, 0, 0, 0),
    ).await.unwrap_err();
    assert!(matches!(error, sqlx::Error::Protocol(message) if message == "merchant quota refund: precision mismatch"));
    tx.rollback().await.unwrap();
    cleanup(pool, control, schema).await;
}

#[tokio::test]
#[ignore = "requires isolated PostgreSQL in MERCHANT_TEST_DATABASE_URL"]
async fn direct_async_refund_preserves_new_day_usage_and_manual_epochs() {
    let (pool, control, schema) = fixture().await;
    sqlx::raw_sql(r#"
ALTER TABLE logs ADD COLUMN token_id BIGINT, ADD COLUMN team_id BIGINT DEFAULT 0;
CREATE TABLE users (id TEXT PRIMARY KEY); INSERT INTO users VALUES ('direct');
CREATE TABLE api_tokens (LIKE channels INCLUDING ALL, usage_used BIGINT DEFAULT 0, mc_usage_epoch BIGINT DEFAULT 0, updated_at TIMESTAMPTZ);
INSERT INTO api_tokens(id,usage_used,quota_used,daily_quota_used,weekly_quota_used,monthly_quota_used,last_reset_day,last_reset_week,last_reset_month) VALUES (1,2,9,4,9,9,'D2','W1','M1');
UPDATE logs SET token_id = 1 WHERE id = 1;
CREATE TABLE mc_task_quota_period_snapshots (log_id BIGINT PRIMARY KEY, token_id BIGINT, channel_id BIGINT, config_id BIGINT, settlement_origin TEXT,
token_day TEXT,token_week TEXT,token_month TEXT,channel_day TEXT,channel_week TEXT,channel_month TEXT,config_day TEXT,config_week TEXT,config_month TEXT,
token_total_epoch BIGINT,token_daily_epoch BIGINT,token_weekly_epoch BIGINT,token_monthly_epoch BIGINT,token_usage_epoch BIGINT,
channel_total_epoch BIGINT,channel_daily_epoch BIGINT,channel_weekly_epoch BIGINT,channel_monthly_epoch BIGINT,
config_total_epoch BIGINT,config_daily_epoch BIGINT,config_weekly_epoch BIGINT,config_monthly_epoch BIGINT);
INSERT INTO mc_task_quota_period_snapshots VALUES (1,1,1,1,'async','D1','W1','M1','D1','W1','M1','D1','W1','M1',0,0,0,0,0,0,0,0,0,0,0,0,0);
UPDATE channels SET quota_used=9,daily_quota_used=4,weekly_quota_used=9,monthly_quota_used=9,last_reset_day='D2',last_reset_week='W1',last_reset_month='M1' WHERE id=1;
UPDATE channel_configs SET quota_used=9,daily_quota_used=4,weekly_quota_used=9,monthly_quota_used=9,last_reset_day='D2',last_reset_week='W1',last_reset_month='M1' WHERE id=1;
"#).execute(&pool).await.unwrap();
    // Use production reservation guards to create the immutable attempt, then
    // simulate its already-converted acceptance without changing original keys.
    let mut tx=pool.begin().await.unwrap();
    let db = crate::db::Database { pool: pool.clone() };
    assert!(!crate::relay::proxy::settle_direct_durable_delta(&db,&mut tx,3,None,1,0,[-3.0; 3],"UTC","UTC").await.unwrap());
    tx.rollback().await.unwrap();
    let r = request(1,1,1,1_000_000);
    let mut tx=pool.begin().await.unwrap(); reserve(&mut tx,r).await.unwrap();
    sqlx::query("UPDATE channel_quota_reservation_attempts SET state=2,settled_amount=5 WHERE log_id=1").execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    // Successful negative delta refunds the original periods but keeps the call.
    let mut tx=pool.begin().await.unwrap();
    let db = crate::db::Database { pool: pool.clone() };
    assert!(crate::relay::proxy::settle_direct_durable_delta(&db,&mut tx,1,Some(1),1,1,[-3.0; 3],"UTC","UTC").await.unwrap());
    let usage:(f64,f64,i64)=sqlx::query_as("SELECT quota_used,daily_quota_used,usage_used FROM api_tokens WHERE id=1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(usage,(6.0,4.0,2));
    tx.rollback().await.unwrap();
    // Positive delta is synchronous and transactionally reversible, never buffered.
    let db = crate::db::Database { pool: pool.clone() };
    let mut tx=pool.begin().await.unwrap();
    assert!(crate::relay::proxy::settle_direct_durable_delta(&db,&mut tx,1,Some(1),1,1,[2.0; 3],"UTC","UTC").await.unwrap());
    let token_usage:(f64,i64)=sqlx::query_as("SELECT quota_used,usage_used FROM api_tokens WHERE id=1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(token_usage,(11.0,2));
    let (day,week,month)=crate::models::quota_period_keys("UTC");
    for table in ["api_tokens","channels","channel_configs"] {
        let periods:(String,String,String)=sqlx::query_as(&format!("SELECT last_reset_day,last_reset_week,last_reset_month FROM {table} WHERE id=1")).fetch_one(&mut *tx).await.unwrap();
        assert_eq!(periods,(day.clone(),week.clone(),month.clone()),"{table}");
    }
    let used:f64=sqlx::query_scalar("SELECT quota_used FROM channels WHERE id=1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(used,11.0);
    tx.rollback().await.unwrap();
    let used:f64=sqlx::query_scalar("SELECT quota_used FROM channels WHERE id=1").fetch_one(&pool).await.unwrap();
    assert_eq!(used,9.0);
    // A zero-cost terminal refund still requires the original quota epochs before returning the call.
    let mut tx = pool.begin().await.unwrap();
    assert!(crate::relay::proxy::refund_direct_durable_quota(&mut tx, 1, 0.0, true).await.unwrap());
    let usage: (f64, i64) = sqlx::query_as("SELECT quota_used, usage_used FROM api_tokens WHERE id = 1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(usage, (9.0, 1));
    tx.rollback().await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("UPDATE mc_task_quota_period_snapshots SET config_total_epoch = NULL WHERE log_id = 1").execute(&mut *tx).await.unwrap();
    let error = crate::relay::proxy::refund_direct_durable_quota(&mut tx, 1, 0.0, true).await.unwrap_err();
    assert!(matches!(error, sqlx::Error::Protocol(message) if message == "direct quota snapshot epoch missing"));
    let calls: i64 = sqlx::query_scalar("SELECT usage_used FROM api_tokens WHERE id = 1").fetch_one(&mut *tx).await.unwrap();
    assert_eq!(calls, 2);
    tx.rollback().await.unwrap();
    let mut tx=pool.begin().await.unwrap();
    assert!(crate::relay::proxy::refund_direct_durable_quota(&mut tx,1,5.0,true).await.unwrap());
    tx.rollback().await.unwrap();
    let mut tx=pool.begin().await.unwrap();
    assert!(crate::relay::proxy::refund_direct_durable_quota(&mut tx,1,5.0,true).await.unwrap());
    tx.commit().await.unwrap();
    for table in ["api_tokens","channels","channel_configs"] {
        let usage:(f64,f64,f64,f64)=sqlx::query_as(&format!("SELECT quota_used,daily_quota_used,weekly_quota_used,monthly_quota_used FROM {table} WHERE id=1")).fetch_one(&pool).await.unwrap();
        assert_eq!(usage,(4.0,4.0,4.0,4.0),"{table}");
    }
    // Reset creates new epoch; old refund must not consume new usage/count.
    sqlx::raw_sql("UPDATE api_tokens SET quota_used=3,daily_quota_used=3,weekly_quota_used=3,monthly_quota_used=3,mc_total_epoch=1,mc_daily_epoch=1,mc_weekly_epoch=1,mc_monthly_epoch=1,usage_used=2,mc_usage_epoch=1; UPDATE channels SET quota_used=3,mc_total_epoch=1; UPDATE channel_configs SET quota_used=3,mc_total_epoch=1").execute(&pool).await.unwrap();
    let mut tx=pool.begin().await.unwrap();
    crate::relay::proxy::refund_direct_durable_quota(&mut tx,1,5.0,true).await.unwrap();
    tx.commit().await.unwrap();
    let used:(f64,i64)=sqlx::query_as("SELECT quota_used,usage_used FROM api_tokens WHERE id=1").fetch_one(&pool).await.unwrap();
    assert_eq!(used,(3.0,2));
    cleanup(pool,control,schema).await;
}

#[cfg(feature = "commercial_plugins")]
#[test]
fn ark_recovery_adds_only_known_acceptance_fields_to_frozen_cascade() {
    let original=serde_json::json!({"forward":"video","cascade":{"target":"720p","s2_channel":17},"locked":{"x":1}});
    let accepted=crate::relay::proxy::expected_ark_acceptance_tag(Some(&original.to_string()),"real-task").unwrap();
    assert_eq!(accepted["cascade"]["target"],"720p");
    assert_eq!(accepted["cascade"]["s2_channel"],17);
    assert_eq!(accepted["cascade"]["s1_task_id"],"real-task");
    assert_eq!(accepted["upstream_task"],"real-task");
    assert_eq!(accepted["locked"],original["locked"]);
    assert_eq!(crate::relay::proxy::expected_ark_acceptance_tag(Some(&accepted.to_string()),"real-task").unwrap(),accepted);
    assert!(crate::relay::proxy::expected_ark_acceptance_tag(Some(&accepted.to_string()),"another-task").is_err());
}
