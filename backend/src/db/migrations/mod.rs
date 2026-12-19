/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 迁移：`ledger/` 冻结历史 → [`incremental.rs`](incremental.rs) 追加新迁移。
//! 合并其他分支：`python3 scripts/port_legacy_migrations.py --from-incremental <对方incremental.rs>` + `--check-duplicates`
//! 详规：`.agents/rules/db-migrations.md`

use std::collections::HashSet;

pub(crate) mod macros;
pub(crate) use macros::{once_heavy_migration, once_migration, run_once_helper};

pub(crate) mod helpers;
mod incremental;
#[cfg(test)]
pub(crate) use incremental::{MERCHANT_SNAPSHOT_EVIDENCE_SQL, CHANNEL_RESERVATION_SETTLEMENT_SQL, CHANNEL_RESERVATION_SPLIT_SQL, CASCADE_COST_SCHEMA_SQL};
mod ledger;

pub async fn run_pg(pool: &sqlx::Pool<sqlx::Postgres>) -> anyhow::Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS sys_migration_history (\
         id TEXT PRIMARY KEY, \
         executed_at TEXT NOT NULL DEFAULT (now()::text))",
    )
    .execute(pool)
    .await
    .ok();

    // 针对历史老库可能已存在 sys_migration_history 但缺少主键/唯一约束的情况，
    // 自动去重并补全 PRIMARY KEY (id)，确保 ON CONFLICT (id) 语法永不报错
    sqlx::query(
        r#"DO $$
        BEGIN
            IF NOT EXISTS (
                SELECT 1 FROM pg_constraint c
                JOIN pg_class t ON c.conrelid = t.oid
                WHERE t.relname = 'sys_migration_history' AND c.contype IN ('p', 'u')
            ) THEN
                DELETE FROM sys_migration_history a USING sys_migration_history b
                WHERE a.ctid < b.ctid AND a.id = b.id;

                ALTER TABLE sys_migration_history ADD PRIMARY KEY (id);
            END IF;
        EXCEPTION WHEN OTHERS THEN
            NULL;
        END $$;"#,
    )
    .execute(pool)
    .await
    .ok();

    let mut done: HashSet<String> = sqlx::query_scalar("SELECT id FROM sys_migration_history")
        .fetch_all(pool)
        .await
        .unwrap_or_default()
        .into_iter()
        .collect();
    let new_docs_table: bool = sqlx::query_scalar("SELECT to_regclass('plugin_docs') IS NULL").fetch_one(pool).await?;

    // 新装默认值写在各自的模型/INSERT 里；下列冻结 ledger 迁移若再执行，会在系统更新时改写管理员已设好的开关或站点基础设置。
    skip_switch_overwrite_migrations(pool, &mut done).await?;

    macros::clear_heavy_migration_queue();
    ledger::run_all(pool, &mut done).await?;
    incremental::run(pool, &mut done, new_docs_table).await?;
    verify_merchant_profit_guards(pool).await?;
    tracing::info!("PostgreSQL AnyPool migrations completed successfully");
    macros::spawn_queued_heavy_migrations(pool.clone());
    Ok(())
}

async fn verify_merchant_profit_guards(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let valid: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM pg_trigger t WHERE t.tgrelid = to_regclass('mc_profit_events') AND NOT t.tgisinternal AND t.tgenabled = 'O' AND (\
         (t.tgname = 'mc_profit_legacy_insert_guard' AND t.tgtype = 7 AND t.tgfoid = to_regprocedure('mc_profit_legacy_insert_guard()')) OR \
         (t.tgname = 'mc_profit_event_immutable_guard' AND t.tgtype = 27 AND t.tgfoid = to_regprocedure('mc_profit_event_immutable_guard()')) OR \
         (t.tgname = 'mc_profit_event_truncate_guard' AND t.tgtype = 34 AND t.tgfoid = to_regprocedure('mc_profit_event_immutable_guard()')))"
    ).fetch_one(pool).await?;
    anyhow::ensure!(valid == 3, "商户收益账本保护缺失或无效，拒绝启动");
    Ok(())
}

/// 站点插件 `is_enabled`、MediaKit 预置模型 `is_active` 及站点基础设置（`site_settings`、`menu_config_settings` 等）只由管理员修改。
/// 提前登记后，冻结 ledger 里对应的覆盖语句不再执行。
async fn skip_switch_overwrite_migrations(
    pool: &sqlx::PgPool,
    done: &mut HashSet<String>,
) -> anyhow::Result<()> {
    const IDS: &[&str] = &[
        "volcengine_enhance_default_off_v1",
        "playground_2026_default_off_v1",
        "volc_mediakit_preset_models_default_off_v1",
        // 以下 4 条 ledger 迁移会改写已保存的 site_settings / menu_config_settings（新装默认值均已在代码默认函数中对齐）
        "update_menu_playground_label_to_creation_center_20260621",
        "update_menu_wallet_label_to_my_wallet_20260815",
        "update_site_copyright_default_20260815",
        "asset_manager_user_menu_default_off_v1",
    ];
    for id in IDS {
        if done.contains(*id) {
            continue;
        }
        sqlx::query(
            "INSERT INTO sys_migration_history (id) VALUES ($1) ON CONFLICT (id) DO NOTHING",
        )
        .bind(*id)
        .execute(pool)
        .await?;
        done.insert((*id).to_string());
        tracing::info!("跳过会改写已有开关或站点基础设置的迁移: {id}");
    }
    Ok(())
}

#[cfg(test)]
mod merchant_startup_migration_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires an empty disposable PostgreSQL database in MERCHANT_TEST_DATABASE_URL"]
    async fn fresh_startup_registers_merchant_policy_migration() {
        let url = std::env::var("MERCHANT_TEST_DATABASE_URL").expect("set an empty disposable test database URL");
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(8).connect(&url).await.unwrap();
        let database: String = sqlx::query_scalar("SELECT current_database()").fetch_one(&pool).await.unwrap();
        assert!(database.starts_with("merchant_goal_startup_"), "test requires a disposable startup database");
        let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'public'").fetch_one(&pool).await.unwrap();
        assert_eq!(tables, 0, "test requires an empty database");
        tokio::time::timeout(std::time::Duration::from_secs(25), run_pg(&pool)).await.expect("startup migration timed out").unwrap();
        let docs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plugin_docs WHERE is_preset = 1").fetch_one(&pool).await.unwrap();
        assert_eq!(docs, crate::api::plugins::docs_api::builtin_doc_slugs().len() as i64);
        assert!(!crate::api::plugins::docs_api::seed_new_empty_docs(&pool).await.unwrap());
        let docs_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plugin_docs WHERE is_preset = 1").fetch_one(&pool).await.unwrap();
        assert_eq!(docs_after, docs);
        sqlx::query("DELETE FROM plugin_docs").execute(&pool).await.unwrap();
        let (first, second) = tokio::join!(crate::api::plugins::docs_api::seed_new_empty_docs(&pool), crate::api::plugins::docs_api::seed_new_empty_docs(&pool));
        assert_ne!(first.unwrap(), second.unwrap());
        let concurrent_docs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plugin_docs WHERE is_preset = 1").fetch_one(&pool).await.unwrap();
        assert_eq!(concurrent_docs, docs);
        let done: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sys_migration_history WHERE id = 'merchant_profit_allocation_policy_snapshot_v1'").fetch_one(&pool).await.unwrap();
        assert_eq!(done, 1);
        let columns: Vec<String> = sqlx::query_scalar("SELECT column_name FROM information_schema.columns WHERE table_schema = 'public' AND table_name = 'mc_profit_allocations' AND column_name IN ('freeze_days', 'settlement_timezone') ORDER BY column_name")
            .fetch_all(&pool).await.unwrap();
        assert_eq!(columns, ["freeze_days", "settlement_timezone"]);
        let ledger_migrations: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sys_migration_history WHERE id = ANY($1)")
            .bind(&["merchant_profit_legacy_insert_v1", "merchant_profit_event_immutable_v1"][..]).fetch_one(&pool).await.unwrap();
        assert_eq!(ledger_migrations, 2);
        let media_markers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = 'public' AND table_name IN ('plugin_volcengine_enhance_logs', 'plugin_tencent_enhance_logs') AND column_name = 'mc_preserve_evidence' AND data_type = 'bigint' AND is_nullable = 'NO'").fetch_one(&pool).await.unwrap();
        assert_eq!(media_markers, 2);
        let ledger_triggers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_trigger t JOIN pg_class c ON c.oid = t.tgrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'public' AND c.relname = 'mc_profit_events' AND t.tgenabled = 'O' AND NOT t.tgisinternal AND ((t.tgname = 'mc_profit_legacy_insert_guard' AND t.tgtype = 7) OR (t.tgname = 'mc_profit_event_immutable_guard' AND t.tgtype = 27) OR (t.tgname = 'mc_profit_event_truncate_guard' AND t.tgtype = 34))")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(ledger_triggers, 3);
        sqlx::query("ALTER TABLE mc_profit_events DISABLE TRIGGER mc_profit_event_immutable_guard").execute(&pool).await.unwrap();
        let error = run_pg(&pool).await.unwrap_err();
        assert!(error.to_string().contains("商户收益账本保护缺失或无效"));
        sqlx::query("ALTER TABLE mc_profit_events ENABLE TRIGGER mc_profit_event_immutable_guard").execute(&pool).await.unwrap();
        verify_merchant_profit_guards(&pool).await.unwrap();
        let plugin_enabled: i64 = sqlx::query_scalar("SELECT is_enabled FROM plugins WHERE name = 'merchant_center'").fetch_one(&pool).await.unwrap();
        assert_eq!(plugin_enabled, 0);
        let migrations = ["merchant_center_indexes_v1", "merchant_profit_events_pending_index_v1", "merchant_ark_task_review_lookup_v1", "merchant_ark_binding_history_lookup_v1", "merchant_ark_ownership_confirmation_unique_v1", "merchant_withdrawal_request_key_unique_v1", "merchant_statistics_indexes_v1", "merchant_profit_allocations_due_index_v1", "merchant_profit_event_source_user_indexes_v1", "merchant_model_mid_lookup_index_v1", "merchant_unverified_usage_refund_index_v1", "merchant_cascade_tool_review_indexes_v1"];
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            loop {
                let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sys_migration_history WHERE id = ANY($1)")
                    .bind(&migrations[..]).fetch_one(&pool).await.unwrap();
                if count == migrations.len() as i64 { break; }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }).await.expect("merchant background index migrations did not finish");
        let indexes = ["idx_users_merchant_id", "idx_logs_merchant_created", "idx_mc_profit_events_pending", "idx_ark_video_tasks_account_endpoint_id", "idx_mc_ark_binding_history_binding", "idx_mc_ark_confirmed_task", "idx_mc_withdrawal_request_key", "idx_mc_profit_events_merchant_occurred", "idx_mc_profit_events_merchant_pending", "idx_users_merchant_created", "idx_mc_profit_allocations_due", "idx_mc_profit_events_user", "idx_mc_profit_events_unknown_user", "idx_models_merchant_mid_lookup", "idx_mc_refunds_usage_unverified", "idx_volc_enhance_relay_review", "idx_tencent_enhance_relay_review"];
        let valid: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'public' AND c.relname = ANY($1) AND i.indisvalid AND i.indisready AND (c.relname NOT IN ('idx_mc_ark_confirmed_task', 'idx_mc_withdrawal_request_key') OR i.indisunique)")
            .bind(&indexes[..]).fetch_one(&pool).await.unwrap();
        assert_eq!(valid, indexes.len() as i64);
        let epoch_columns: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = 'public' AND table_name IN ('api_tokens', 'channels', 'channel_configs') AND column_name IN ('mc_total_epoch', 'mc_daily_epoch', 'mc_weekly_epoch', 'mc_monthly_epoch') AND data_type = 'bigint' AND is_nullable = 'NO' AND column_default = '0'::text")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(epoch_columns, 12);
        let evidence_epochs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = 'public' AND table_name IN ('mc_task_quota_period_snapshots', 'mc_async_final_quota_evidence') AND column_name = ANY($1) AND data_type = 'bigint' AND is_nullable = 'YES' AND column_default IS NULL")
            .bind(&["token_total_epoch", "token_daily_epoch", "token_weekly_epoch", "token_monthly_epoch", "channel_total_epoch", "channel_daily_epoch", "channel_weekly_epoch", "channel_monthly_epoch", "config_total_epoch", "config_daily_epoch", "config_weekly_epoch", "config_monthly_epoch"][..]).fetch_one(&pool).await.unwrap();
        assert_eq!(evidence_epochs, 24);
        let event_index: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'public' AND c.relname = 'idx_mc_settled_refund_missing_evidence_events_log' AND i.indisvalid AND i.indisready")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(event_index, 1);
        let channel: i64 = sqlx::query_scalar("INSERT INTO channels (name, provider_type, base_url, api_key, quota_used, mc_total_epoch) VALUES ('migration-test', 'test', '', '', 7.5, 3) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_task_quota_period_snapshots (log_id, token_id, channel_id, config_id) VALUES (900000001, 0, $1, 0)").bind(channel).execute(&pool).await.unwrap();
        let insert_event = "INSERT INTO mc_settled_refund_missing_evidence_events (log_id, merchant_id, user_id, actor, request_key, reason, charge, gift_paid, source_archived, evidence_kind) VALUES (900000001, 1, 'user', 'admin', $1, 'review', 1, 0, $2, $3)";
        sqlx::query(insert_event).bind("migration-event").bind(0_i64).bind("original_epoch_missing").execute(&pool).await.unwrap();
        assert!(sqlx::query(insert_event).bind("migration-event").bind(0_i64).bind("original_epoch_missing").execute(&pool).await.is_err());
        assert!(sqlx::query(insert_event).bind("invalid-source").bind(2_i64).bind("original_epoch_missing").execute(&pool).await.is_err());
        assert!(sqlx::query(insert_event).bind("invalid-kind").bind(0_i64).bind("invalid").execute(&pool).await.is_err());
        let reservation_bigints: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.columns WHERE table_schema = 'public' AND data_type = 'bigint' AND ((table_name = 'channel_quota_reservation_attempts' AND column_name IN ('id', 'log_id', 'attempt_no', 'merchant_id', 'state')) OR (table_name = 'channel_quota_reservation_targets' AND column_name IN ('id', 'attempt_id', 'target_kind', 'target_id', 'total_epoch', 'daily_epoch', 'weekly_epoch', 'monthly_epoch', 'site_timezone_revision', 'config_reset_hour', 'config_reset_minute', 'config_reset_cooldown', 'config_reset_revision')))").fetch_one(&pool).await.unwrap();
        assert_eq!(reservation_bigints, 18);
        let reservation_indexes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pg_index i JOIN pg_class c ON c.oid = i.indexrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = 'public' AND c.relname IN ('idx_channel_quota_reservation_targets_target', 'idx_channel_quota_reservation_attempts_state') AND i.indisvalid AND i.indisready").fetch_one(&pool).await.unwrap();
        assert_eq!(reservation_indexes, 2);
        let insert_target = "INSERT INTO channel_quota_reservation_targets (attempt_id, target_kind, target_id, amount, total_epoch, daily_epoch, weekly_epoch, monthly_epoch, day, week, month, site_timezone, site_timezone_revision) VALUES ($1, $2, $3, $4::text::numeric, 0, 0, 0, 0, 'day', 'week', 'month', 'UTC', 0)";
        let insert_attempt = "INSERT INTO channel_quota_reservation_attempts (log_id, attempt_no, user_id, merchant_id, state, protocol_version, expected_channel_id, expected_config_id, expected_amount) VALUES ($1, $2, 'user', $3, 0, 1, $4, $5, $6::text::numeric) RETURNING id";
        let mut reservation_tx = pool.begin().await.unwrap();
        let attempt: i64 = sqlx::query_scalar(insert_attempt).bind(900000001_i64).bind(1_i64).bind(0_i64).bind(channel).bind(1_i64).bind("1.000001").fetch_one(&mut *reservation_tx).await.unwrap();
        let second_attempt: i64 = sqlx::query_scalar(insert_attempt).bind(900000001_i64).bind(2_i64).bind(1_i64).bind(channel).bind(0_i64).bind("2").fetch_one(&mut *reservation_tx).await.unwrap();
        sqlx::query(insert_target).bind(attempt).bind(1_i64).bind(channel).bind("1.000001").execute(&mut *reservation_tx).await.unwrap();
        sqlx::query(insert_target).bind(attempt).bind(2_i64).bind(1_i64).bind("1.000001").execute(&mut *reservation_tx).await.unwrap();
        sqlx::query(insert_target).bind(second_attempt).bind(1_i64).bind(channel).bind("2").execute(&mut *reservation_tx).await.unwrap();
        reservation_tx.commit().await.unwrap();
        assert!(sqlx::query("INSERT INTO channel_quota_reservation_attempts (log_id, attempt_no, user_id, merchant_id, state, protocol_version, expected_channel_id, expected_config_id, expected_amount) VALUES (900000001, 3, 'user', 1, 1, 1, $1, 0, 0)").bind(channel).execute(&pool).await.is_err());
        assert!(sqlx::query("UPDATE channel_quota_reservation_attempts SET user_id = 'other' WHERE id = $1").bind(second_attempt).execute(&pool).await.is_err());
        let mut transition_tx = pool.begin().await.unwrap();
        let transition_attempts: Vec<i64> = sqlx::query_scalar("INSERT INTO channel_quota_reservation_attempts (log_id, attempt_no, user_id, merchant_id, state, protocol_version, expected_channel_id, expected_config_id, expected_amount) VALUES (900000002, 1, 'user', 0, 0, 1, $1, 0, 0), (900000002, 2, 'user', 0, 0, 1, $1, 0, 0), (900000002, 3, 'user', 0, 0, 1, $1, 0, 0), (900000002, 4, 'user', 0, 0, 1, $1, 0, 0) RETURNING id").bind(channel).fetch_all(&mut *transition_tx).await.unwrap();
        for id in &transition_attempts { sqlx::query(insert_target).bind(id).bind(1_i64).bind(channel).bind("0").execute(&mut *transition_tx).await.unwrap(); }
        transition_tx.commit().await.unwrap();
        for (id, reviewed, terminal) in [(transition_attempts[0], false, 2_i64), (transition_attempts[1], false, 3), (transition_attempts[2], true, 2), (transition_attempts[3], true, 3)] {
            if reviewed { sqlx::query("UPDATE channel_quota_reservation_attempts SET state = 1 WHERE id = $1").bind(id).execute(&pool).await.unwrap(); }
            sqlx::query("UPDATE channel_quota_reservation_attempts SET state = $2 WHERE id = $1").bind(id).bind(terminal).execute(&pool).await.unwrap();
            assert!(sqlx::query("UPDATE channel_quota_reservation_attempts SET state = 0 WHERE id = $1").bind(id).execute(&pool).await.is_err());
        }
        assert!(sqlx::query_scalar::<_, i64>(insert_attempt).bind(900000001_i64).bind(1_i64).bind(0_i64).bind(channel).bind(1_i64).bind("1.000001").fetch_one(&pool).await.is_err());
        sqlx::query("UPDATE channel_quota_reservation_attempts SET state = 1 WHERE id = $1").bind(second_attempt).execute(&pool).await.unwrap();
        assert!(sqlx::query("UPDATE channel_quota_reservation_attempts SET state = 0 WHERE id = $1").bind(second_attempt).execute(&pool).await.is_err());
        assert!(sqlx::query(insert_target).bind(second_attempt).bind(2_i64).bind(3_i64).bind("0").execute(&pool).await.is_err());
        assert!(sqlx::query("UPDATE channel_quota_reservation_targets SET amount = 0 WHERE attempt_id = $1").bind(attempt).execute(&pool).await.is_err());
        assert!(sqlx::query("DELETE FROM channel_quota_reservation_targets WHERE attempt_id = $1").bind(attempt).execute(&pool).await.is_err());
        assert!(sqlx::query("DELETE FROM channel_quota_reservation_attempts WHERE id = $1").bind(attempt).execute(&pool).await.is_err());
        assert!(sqlx::query(insert_target).bind(attempt).bind(1_i64).bind(channel).bind("0").execute(&pool).await.is_err());
        assert!(sqlx::query(insert_target).bind(attempt).bind(3_i64).bind(1_i64).bind("0").execute(&pool).await.is_err());
        for amount in ["-1", "NaN", "Infinity", "0.0000001"] {
            let mut invalid_tx = pool.begin().await.unwrap();
            let id: i64 = sqlx::query_scalar(insert_attempt).bind(900000003_i64).bind(1_i64).bind(0_i64).bind(channel).bind(0_i64).bind("0").fetch_one(&mut *invalid_tx).await.unwrap();
            assert!(sqlx::query(insert_target).bind(id).bind(1_i64).bind(channel).bind(amount).execute(&mut *invalid_tx).await.is_err());
            invalid_tx.rollback().await.unwrap();
        }
        let mut incomplete_tx = pool.begin().await.unwrap();
        let id: i64 = sqlx::query_scalar(insert_attempt).bind(900000004_i64).bind(1_i64).bind(0_i64).bind(channel).bind(1_i64).bind("0").fetch_one(&mut *incomplete_tx).await.unwrap();
        sqlx::query(insert_target).bind(id).bind(1_i64).bind(channel).bind("0").execute(&mut *incomplete_tx).await.unwrap();
        assert!(incomplete_tx.commit().await.is_err());
        for (wrong_config, amount) in [(2_i64, "0"), (1_i64, "0.000001")] {
            let mut mismatch_tx = pool.begin().await.unwrap();
            let id: i64 = sqlx::query_scalar(insert_attempt).bind(900000005_i64).bind(1_i64).bind(0_i64).bind(channel).bind(1_i64).bind("0").fetch_one(&mut *mismatch_tx).await.unwrap();
            sqlx::query(insert_target).bind(id).bind(1_i64).bind(channel).bind("0").execute(&mut *mismatch_tx).await.unwrap();
            sqlx::query(insert_target).bind(id).bind(2_i64).bind(wrong_config).bind(amount).execute(&mut *mismatch_tx).await.unwrap();
            assert!(mismatch_tx.commit().await.is_err());
        }
        sqlx::query("DELETE FROM plugin_docs").execute(&pool).await.unwrap();
        run_pg(&pool).await.unwrap();
        let reservation_preserved: (i64, i64, String) = sqlx::query_as("SELECT (SELECT COUNT(*) FROM channel_quota_reservation_attempts WHERE log_id = 900000001), COUNT(*), SUM(amount)::text FROM channel_quota_reservation_targets WHERE attempt_id IN ($1, $2)").bind(attempt).bind(second_attempt).fetch_one(&pool).await.unwrap();
        assert_eq!(reservation_preserved, (2, 3, "4.000002".into()));
        let preserved: (f64, i64, Option<i64>) = sqlx::query_as("SELECT c.quota_used, c.mc_total_epoch, s.channel_total_epoch FROM channels c JOIN mc_task_quota_period_snapshots s ON s.channel_id = c.id WHERE c.id = $1 AND s.log_id = 900000001").bind(channel).fetch_one(&pool).await.unwrap();
        assert_eq!(preserved, (7.5, 3, None));
        let event_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM mc_settled_refund_missing_evidence_events WHERE log_id = 900000001").fetch_one(&pool).await.unwrap();
        assert_eq!(event_count, 1);
        let remaining: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM plugin_docs").fetch_one(&pool).await.unwrap();
        assert_eq!(remaining, 0, "an existing cleared docs table must not be repopulated");
    }
}
