/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use std::sync::atomic::{AtomicBool, Ordering};

use crate::{api, db::Database, models, relay, time_system, AppState};

static MAINTENANCE_RUNNING: AtomicBool = AtomicBool::new(false);
static ARCHIVE_RUNNING: AtomicBool = AtomicBool::new(false);

struct RunningGuard(&'static AtomicBool);

impl RunningGuard {
    fn try_acquire(flag: &'static AtomicBool) -> Option<Self> {
        (!flag.swap(true, Ordering::SeqCst)).then_some(Self(flag))
    }
}

impl Drop for RunningGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// 执行日常全量系统维护任务（用量增量统计、日志大字段清理、错误日志清理、日志归档、临时存储清理等）
/// 严格遵循安全执行顺序：先聚合统计用量，再进行冷行删除归档。
pub async fn run_daily_maintenance_job(state: &AppState) {
    let Some(_guard) = RunningGuard::try_acquire(&MAINTENANCE_RUNNING) else {
        tracing::warn!("⚠️ 当前已有系统维护任务正在后台执行中，跳过本次触发");
        return;
    };

    // 1. 每日用量增量统计（必须最优先执行！在日志行归档从 logs 表移走物理删除前，先将近 3 天数据增量聚合入库）
    let stats_synced = match relay::usage_stats::sync_daily_stats_force(state).await {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!("系统维护: 每日用量增量统计执行失败，跳过错误日志清理及行归档: {:?}", e);
            false
        }
    };

    let cleanup_settings = fetch_log_cleanup_settings(state).await;

    // 2. 清理超期日志的大字段内容（仅置 NULL，保留日志记录，统计数据不受影响）
    cleanup_log_content(
        state,
        cleanup_settings.log_retention_days,
        cleanup_settings.log_row_retention_days,
    )
    .await;

    if stats_synced {
        cleanup_error_logs(state, cleanup_settings.error_log_retention_days, cleanup_settings.log_row_retention_days).await;
        archive_old_logs_synced(state, cleanup_settings.log_row_retention_days).await;
    }

    // 5. 清理已过期的对象存储临时文件与插件日志
    cleanup_storage_and_plugin_logs(state).await;
}

/// 清理已过期的对象存储临时文件、插件运行日志与火山方舟超期资产
pub(super) async fn cleanup_storage_and_plugin_logs(state: &AppState) {
    relay::tos_persist::cleanup_expired_files(state).await;
    api::plugins::manager::cleanup_expired_plugin_logs(state).await;
    #[cfg(feature = "commercial_plugins")]
    api::plugins::assets::cleanup_expired_volc_assets(state).await;
    #[cfg(feature = "commercial_plugins")]
    api::plugins::file_library::cleanup_file_library_lifecycle(state).await;
}

pub(super) async fn fetch_log_cleanup_settings(state: &AppState) -> models::LogCleanupSettings {
    crate::api::settings::load_log_cleanup_settings(state)
        .await
        .unwrap_or_default()
}

/// 按站点运营时区自然日零点计算保留策略截止时刻（`today - days` 本地 00:00:00）。
/// 确保同一自然日的日志整天保留或整天清理/归档，消除按秒截断造成的“同一天删一半留一半”与日统计半天残缺。
async fn retention_cutoff_utc(state: &AppState, days: i64) -> chrono::DateTime<chrono::Utc> {
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let tz = time_system::parse_timedisplay(&tz_name);
    let today = chrono::Utc::now().with_timezone(&tz).date_naive();
    time_system::period::local_calendar_day_bounds(
        today - chrono::Duration::days(days),
        tz.name(),
    )
    .start_utc
}

/// 通用分批执行带时间范围（可选 `lower_ts` + `cutoff`）绑定的日志维护 SQL，每批间短暂休眠 20ms 让出连接池，避免长事务锁表。
async fn run_batched_cutoff_sql(
    db: &Database,
    sql: &str,
    lower_ts: Option<chrono::DateTime<chrono::Utc>>,
    cutoff: chrono::DateTime<chrono::Utc>,
    batch_limit: u64,
    err_label: &str,
) -> (u64, bool) {
    let mut total: u64 = 0;
    loop {
        let q = match lower_ts {
            Some(lo) => sqlx::query(sql).bind(lo).bind(cutoff),
            None => sqlx::query(sql).bind(cutoff),
        };
        match q.execute(&db.pool).await {
            Ok(r) => {
                let affected = r.rows_affected();
                total += affected;
                if affected < batch_limit {
                    return (total, true);
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            Err(e) => {
                tracing::warn!("{err_label}失败: {e}");
                return (total, false);
            }
        }
    }
}

/// 当热表冷归档已启用且清理天数严格短于热表保留天数（`archive_row_days.max(3)`）时，
/// 超期行在迁入冷表前已在热表按日清完，无需每晚全表空扫数百万行 `logs_archive`。
#[inline]
fn cleanup_target_tables(days: i64, archive_row_days: i64) -> &'static [&'static str] {
    if archive_row_days > 0 && days < archive_row_days.max(3) {
        &["logs"]
    } else {
        &["logs", "logs_archive"]
    }
}

/// 按主键 `id` 倒序闭区间分片置空超期日志大字段：
/// 0 新索引（保留 PG HOT Update 零写放大）、线性一次扫过（消除无游标 `LIMIT` 尾批重复空扫），
/// 配合 `days.max(4)` 秒级冻结水位下界跳过已清理且已结案的历史冷页；
/// 有更新区间用 2,000 小步长并间隔 20ms 控锁，已清理空历史区间切 20,000 大步长零等待快速掠过。
async fn run_watermarked_cleanup<F, Fut>(
    state: &AppState,
    wm_prefix: &str,
    days: i64,
    archive_row_days: i64,
    run_table: F,
) -> [u64; 2]
where
    F: Fn(&'static str, chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>) -> Fut,
    Fut: std::future::Future<Output = (u64, bool)>,
{
    let mut totals = [0u64; 2];
    if days <= 0 {
        return totals;
    }
    let cutoff = retention_cutoff_utc(state, days).await;
    let freeze_secs = if days >= 4 { cutoff } else { retention_cutoff_utc(state, 4).await }.timestamp();
    let now_secs = chrono::Utc::now().timestamp();
    for (i, &table) in cleanup_target_tables(days, if archive_row_days > 0 { archive_row_days.saturating_add(2) } else { archive_row_days }).iter().enumerate() {
        let wm_key = format!("{wm_prefix}_{table}");
        let saved: i64 = sqlx::query_scalar::<_, Option<String>>("SELECT value FROM settings WHERE key = $1")
            .bind(&wm_key)
            .fetch_optional(&state.db.pool)
            .await
            .ok()
            .flatten()
            .flatten()
            .and_then(|v| v.parse().ok())
            .filter(|&s| s > 0 && s <= now_secs)
            .unwrap_or(0);
        let lower_ts = chrono::DateTime::from_timestamp(saved, 0).unwrap_or(chrono::DateTime::UNIX_EPOCH);
        if lower_ts >= cutoff {
            continue;
        }
        let (count, completed) = run_table(table, lower_ts, cutoff).await;
        totals[i] = count;
        if completed && freeze_secs > saved && freeze_secs > 0 {
            if let Err(e) = sqlx::query(
                "INSERT INTO settings (key, value) VALUES ($1, $2) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
            )
            .bind(&wm_key)
            .bind(freeze_secs.to_string())
            .execute(&state.db.pool)
            .await
            {
                tracing::warn!("保存维护水位 {wm_key} 失败: {e}");
            }
        }
    }
    totals
}

async fn cleanup_table_content_by_id_ranges(
    db: &Database,
    table: &str,
    lower_ts: chrono::DateTime<chrono::Utc>,
    cutoff: chrono::DateTime<chrono::Utc>,
) -> (u64, bool) {
    let bounds_sql = format!(
        "SELECT (SELECT id FROM {table} WHERE created_at >= $1 AND created_at < $2 ORDER BY created_at ASC LIMIT 1), \
                (SELECT id FROM {table} WHERE created_at >= $1 AND created_at < $2 ORDER BY created_at DESC LIMIT 1)"
    );
    let (first_id, last_id) = match sqlx::query_as::<_, (Option<i64>, Option<i64>)>(&bounds_sql)
        .bind(lower_ts)
        .bind(cutoff)
        .fetch_one(&db.pool)
        .await
    {
        Ok((Some(a), Some(b))) => (a, b),
        Ok(_) => return (0, true),
        Err(e) => {
            tracing::warn!("日志清理 ({table})查询范围失败: {e}");
            return (0, false);
        }
    };

    // 首尾各留 1,000 缓冲兜底高并发同秒写入的微小 id 乱序（实际过滤仍由 created_at < $3 精确卡边）
    let lower_id = first_id.min(last_id).saturating_sub(1_000).max(1);
    let mut hi = first_id.max(last_id).saturating_add(1_000);
    let update_sql = format!(
        "UPDATE {table} SET request_content = NULL, response_content = NULL, upstream_req_content = NULL, post_response = NULL \
         WHERE id >= $1 AND id <= $2 \
           AND created_at < $3 \
           AND is_completed = 1 \
           AND NOT EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = {table}.id) \
           AND (request_content IS NOT NULL OR response_content IS NOT NULL OR upstream_req_content IS NOT NULL OR post_response IS NOT NULL)"
    );
    let (mut chunk, mut total) = (2_000_i64, 0_u64);
    loop {
        let lo = hi.saturating_sub(chunk - 1).max(lower_id);
        match sqlx::query(&update_sql).bind(lo).bind(hi).bind(cutoff).execute(&db.pool).await {
            Ok(r) => {
                total += r.rows_affected();
                if lo <= lower_id {
                    return (total, true);
                }
                hi = lo - 1;
                if r.rows_affected() > 0 { tokio::time::sleep(std::time::Duration::from_millis(20)).await; }
                chunk = if r.rows_affected() > 0 { 2_000 } else { 20_000 };
            }
            Err(e) => {
                tracing::warn!("日志清理 ({table})失败: {e}");
                return (total, false);
            }
        }
    }
}

/// 清理超期日志的大字段内容（request_content / response_content / upstream_req_content / post_response）
/// 仅置 NULL，不删除日志记录，统计数据不受影响
pub(crate) async fn cleanup_log_content(state: &AppState, retention_days: i64, archive_row_days: i64) {
    let totals = run_watermarked_cleanup(state, "maint_content_wm", retention_days, archive_row_days, |t, lo, hi| {
        cleanup_table_content_by_id_ranges(&state.db, t, lo, hi)
    })
    .await;
    if totals[0] > 0 || totals[1] > 0 {
        tracing::info!(
            "🧹 日志清理: 已清理超过 {} 天的日志详情 (logs: {} 条, logs_archive: {} 条)",
            retention_days, totals[0], totals[1]
        );
    }
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn is_archive_job_running() -> bool {
    ARCHIVE_RUNNING.load(Ordering::SeqCst)
}

/// 将超期日志行迁入 logs_archive 并从热表删除（分批；`log_row_retention_days<=0` 时跳过）。
pub(crate) async fn archive_old_logs(state: &AppState, row_days: i64) {
    if row_days <= 0 {
        return;
    }
    // 关键防序倒置保护：执行日志行归档前，必须确保当天的每日用量增量统计已先落地，杜绝漏算
    if let Err(e) = relay::usage_stats::sync_daily_stats_force(state).await {
        tracing::warn!("归档前预先执行用量统计失败: {:?}", e);
        return;
    }

    archive_old_logs_synced(state, row_days).await;
}

async fn archive_old_logs_synced(state: &AppState, row_days: i64) {
    if row_days <= 0 {
        return;
    }

    let Some(_guard) = RunningGuard::try_acquire(&ARCHIVE_RUNNING) else {
        tracing::warn!("⚠️ 当前已有历史日志冷归档任务正在后台执行中，跳过本次重复触发");
        return;
    };

    // 配置天数 +2 缓冲，降低「今日统计未落档就被迁走」的风险
    let effective_days = row_days.saturating_add(2).max(3);
    let cutoff = retention_cutoff_utc(state, effective_days).await;
    // 已有同 ID 归档时保留热表行，避免旧归档覆盖或删除较新的结算记录。
    let archive_sql = "WITH candidates AS (\
            SELECT * FROM logs \
            WHERE created_at < $1 \
              AND NOT EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = logs.id) \
              AND is_completed = 1 \
              AND NOT EXISTS (SELECT 1 FROM logs_archive a WHERE a.id = logs.id) \
            ORDER BY created_at ASC LIMIT 5000 FOR UPDATE SKIP LOCKED\
         ), inserted AS (\
            INSERT INTO logs_archive (\
                id, user_id, channel_id, token_id, model, prompt_tokens, completion_tokens, cached_tokens, \
                cost, latency_ms, status_code, endpoint, error_message, upstream_url, request_content, response_content, \
                upstream_req_content, is_stream, billing_detail, billing_pid, forward_eid, created_at, log_id, task_id, \
                is_completed, pre_deduct_gift, action_type, channel_config_id, post_response, plugin_tag, is_ha, \
                upstream_request_id, billing_features, has_video, commission_posted, coupon_deduct, pre_deduct_voucher, voucher_count_deduct, team_id, merchant_id, merchant_base_cost, merchant_profit, model_mid, mc_quota_reservation_version, mc_image_ref_conflict, hosting_mode, hosting_account_id, hosting_provider_uid, hosting_locked_discount, hosting_settle_points, archived_at\
            ) \
            SELECT \
                c.id, c.user_id, c.channel_id, c.token_id, c.model, c.prompt_tokens, c.completion_tokens, c.cached_tokens, \
                c.cost, c.latency_ms, c.status_code, c.endpoint, c.error_message, c.upstream_url, c.request_content, c.response_content, \
                c.upstream_req_content, c.is_stream, c.billing_detail, c.billing_pid, c.forward_eid, c.created_at, c.log_id, c.task_id, \
                c.is_completed, c.pre_deduct_gift, c.action_type, c.channel_config_id, c.post_response, c.plugin_tag, c.is_ha, \
                c.upstream_request_id, c.billing_features, c.has_video, c.commission_posted, c.coupon_deduct, c.pre_deduct_voucher, c.voucher_count_deduct, COALESCE(c.team_id, 0), c.merchant_id, c.merchant_base_cost, c.merchant_profit, c.model_mid, c.mc_quota_reservation_version, c.mc_image_ref_conflict, c.hosting_mode, c.hosting_account_id, c.hosting_provider_uid, c.hosting_locked_discount, c.hosting_settle_points, NOW() \
            FROM candidates c \
            ON CONFLICT (id) DO NOTHING \
            RETURNING id\
         ) \
         DELETE FROM logs WHERE id IN (SELECT id FROM inserted)";

    let (total, _) =
        run_batched_cutoff_sql(&state.db, archive_sql, None, cutoff, 5000, "日志归档").await;
    if total > 0 {
        let _ = sqlx::query("ANALYZE logs_archive")
            .execute(&state.db.pool)
            .await;
        tracing::info!(
            "📦 日志归档: 已迁入 logs_archive {} 条（保留热表 {} 天）",
            total,
            effective_days
        );
    }
}

/// 分批删除指定表中非 200 且非 0（排除 pending 状态）已结案的超期错误记录
#[cfg(test)]
pub(crate) async fn delete_expired_error_logs(db: &crate::db::Database, table: &str, cutoff: chrono::DateTime<chrono::Utc>) -> u64 {
    delete_error_logs_in_range(db, table, chrono::DateTime::UNIX_EPOCH, cutoff).await.0
}

async fn delete_error_logs_in_range(db: &crate::db::Database, table: &str, lower: chrono::DateTime<chrono::Utc>, cutoff: chrono::DateTime<chrono::Utc>) -> (u64, bool) {
    let sql = format!(
        "WITH candidates AS MATERIALIZED (\
            SELECT l.id, l.user_id FROM {table} l \
            WHERE l.created_at >= $1 AND l.created_at < $2 \
              AND l.status_code NOT IN (200, 0) \
              AND l.is_completed = 1 \
              AND l.merchant_id = 0 \
              AND l.mc_quota_reservation_version = 0 \
              AND l.mc_image_ref_conflict = 0 \
              AND EXISTS (SELECT 1 FROM users u WHERE u.id = l.user_id AND u.merchant_id = 0) \
              AND NOT COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) \
              AND NOT EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = l.id) \
              AND NOT EXISTS (SELECT 1 FROM mc_profit_events p WHERE p.source_log_id = l.id) \
              AND NOT EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = l.id) AND NOT EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = l.id AND o.user_id = l.user_id) \
            LIMIT 5000 FOR UPDATE OF l SKIP LOCKED\
         ), direct_users AS MATERIALIZED (\
            SELECT c.id FROM candidates c JOIN users u ON u.id = c.user_id \
            WHERE u.merchant_id = 0 FOR SHARE OF u SKIP LOCKED\
         ) DELETE FROM {table} WHERE id IN (SELECT id FROM direct_users)"
    );
    let mut total: u64 = 0;
    loop {
        match sqlx::query(&sql).bind(lower).bind(cutoff).execute(&db.pool).await {
            Ok(r) => {
                let affected = r.rows_affected();
                total += affected;
                if affected < 5000 {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            Err(e) => {
                tracing::warn!("错误日志清理失败 ({table}): {}", e);
                return (total, false);
            }
        }
    }
    (total, true)
}

pub(crate) async fn cleanup_error_logs_after_sync(state: &AppState, days: i64, archive_row_days: i64) {
    if days <= 0 {
        return;
    }
    if let Err(e) = relay::usage_stats::sync_daily_stats_force(state).await {
        tracing::warn!("错误日志清理前用量统计失败，跳过清理: {:?}", e);
        return;
    }
    cleanup_error_logs(state, days, archive_row_days).await;
}

/// 定期删除日志表 logs 与 logs_archive 中的超期错误记录（`error_log_retention_days <= 0` 时跳过）
async fn cleanup_error_logs(state: &AppState, days: i64, archive_row_days: i64) {
    let totals = run_watermarked_cleanup(state, "maint_err_wm", days, archive_row_days, |table, lo, hi| {
        delete_error_logs_in_range(&state.db, table, lo, hi)
    }).await;
    if totals[0] > 0 || totals[1] > 0 {
        tracing::info!(
            "🧹 错误日志清理: 已彻底删除超过 {} 天的已结案错误记录 (status_code NOT IN (200, 0))，logs: {} 条, logs_archive: {} 条",
            days, totals[0], totals[1]
        );
    }
}

#[cfg(test)]
mod tests {
    use super::cleanup_target_tables;

    #[test]
    fn test_cleanup_target_tables_skips_archive_when_shorter_than_hot_retention() {
        assert_eq!(cleanup_target_tables(1, 35), &["logs"]);
        assert_eq!(cleanup_target_tables(3, 35), &["logs"]);
        assert_eq!(cleanup_target_tables(2, 2), &["logs"]);
        assert_eq!(cleanup_target_tables(3, 2), &["logs", "logs_archive"]);
        assert_eq!(cleanup_target_tables(35, 35), &["logs", "logs_archive"]);
        assert_eq!(cleanup_target_tables(60, 35), &["logs", "logs_archive"]);
        assert_eq!(cleanup_target_tables(1, 0), &["logs", "logs_archive"]);
    }
}

#[cfg(test)]
mod merchant_error_cleanup_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires disposable MERCHANT_CLEANUP_TEST_DATABASE_URL"]
    async fn cleanup_preserves_explicit_merchant_logs() {
        let url = std::env::var("MERCHANT_CLEANUP_TEST_DATABASE_URL").unwrap();
        let name = url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("");
        assert!(name.starts_with("merchant_goal_cleanup_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(2).connect(&url).await.unwrap();
        sqlx::query(crate::db::migrations::MERCHANT_SNAPSHOT_EVIDENCE_SQL).execute(&pool).await.unwrap();
        sqlx::raw_sql("CREATE TABLE users (id TEXT PRIMARY KEY, merchant_id BIGINT NOT NULL); CREATE TABLE logs (id BIGINT PRIMARY KEY, merchant_id BIGINT NOT NULL, created_at TIMESTAMPTZ NOT NULL, status_code BIGINT NOT NULL, is_completed BIGINT NOT NULL, billing_features TEXT, user_id TEXT NOT NULL DEFAULT 'direct'); CREATE TABLE logs_archive (LIKE logs INCLUDING ALL); CREATE TABLE mc_profit_events (source_log_id BIGINT NOT NULL); CREATE TABLE mc_ark_settlements (source_log_id BIGINT NOT NULL); CREATE TABLE mc_cascade_s1_observations (log_id BIGINT NOT NULL, user_id TEXT NOT NULL); INSERT INTO users VALUES ('direct', 0), ('merchant', 7); INSERT INTO logs (id, merchant_id, created_at, status_code, is_completed, billing_features) VALUES (1, 0, NOW() - INTERVAL '10 days', 500, 1, NULL), (2, 7, NOW() - INTERVAL '10 days', 500, 1, NULL), (3, 7, NOW() - INTERVAL '10 days', 201, 1, NULL), (4, -1, NOW() - INTERVAL '10 days', 500, 1, NULL), (5, 0, NOW() - INTERVAL '10 days', 200, 1, NULL), (6, 0, NOW() - INTERVAL '10 days', 500, 1, NULL), (7, 0, NOW() - INTERVAL '10 days', 500, 1, NULL), (8, 0, NOW() - INTERVAL '10 days', 500, 1, '{\"locked_merchant\":{\"merchant_id\":7}}'); INSERT INTO logs VALUES (10, 0, NOW() - INTERVAL '10 days', 500, 1, NULL, 'merchant'), (11, 0, NOW() - INTERVAL '10 days', 500, 1, NULL, 'missing'); INSERT INTO logs_archive SELECT * FROM logs; INSERT INTO mc_profit_events VALUES (6); INSERT INTO mc_ark_settlements VALUES (7)").execute(&pool).await.unwrap();
        sqlx::raw_sql("ALTER TABLE logs ADD COLUMN mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0, ADD COLUMN mc_image_ref_conflict BIGINT NOT NULL DEFAULT 0; ALTER TABLE logs_archive ADD COLUMN mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0, ADD COLUMN mc_image_ref_conflict BIGINT NOT NULL DEFAULT 0; CREATE TABLE mc_token_quota_reservations (log_id BIGINT PRIMARY KEY); INSERT INTO mc_token_quota_reservations VALUES (18)").execute(&pool).await.unwrap();
        for table in ["logs", "logs_archive"] {
            let sql = format!("INSERT INTO {table} (id, merchant_id, created_at, status_code, is_completed, billing_features) VALUES (13, 0, NOW() - INTERVAL '10 days', 500, 1, $1), (14, 0, NOW() - INTERVAL '10 days', 500, 1, $2), (15, 0, NOW() - INTERVAL '10 days', 500, 1, $3), (16, 0, NOW() - INTERVAL '10 days', 500, 1, $4)");
            sqlx::query(&sql).bind(r#"{"\u006cocked_merchant":{"merchant_id":7}}"#).bind(r#"{"locked_merchant":broken"#)
                .bind(r#"{"name":"\u0061"}"#).bind(r#"{"name":"\u0061",broken"#).execute(&pool).await.unwrap();
            sqlx::query(&format!("INSERT INTO {table} (id, merchant_id, created_at, status_code, is_completed, mc_quota_reservation_version) VALUES (17, 0, NOW() - INTERVAL '10 days', 500, 1, 1), (18, 0, NOW() - INTERVAL '10 days', 500, 1, 0)")).execute(&pool).await.unwrap();
        }
        let db = crate::db::Database { pool: pool.clone() };
        for table in ["logs", "logs_archive"] {
            assert_eq!(delete_expired_error_logs(&db, table, chrono::Utc::now() - chrono::Duration::days(1)).await, 3);
            let ids: Vec<i64> = sqlx::query_scalar(&format!("SELECT id FROM {table} ORDER BY id")).fetch_all(&pool).await.unwrap();
            assert_eq!(ids, vec![2, 3, 4, 5, 6, 7, 8, 10, 11, 13, 14, 17, 18]);
        }
        sqlx::query("INSERT INTO logs (id, merchant_id, created_at, status_code, is_completed) VALUES (9, 0, NOW() - INTERVAL '10 days', 500, 1)").execute(&pool).await.unwrap();
        let mut writer = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM logs WHERE id = 9 FOR UPDATE").execute(&mut *writer).await.unwrap();
        sqlx::query("INSERT INTO mc_profit_events VALUES (9)").execute(&mut *writer).await.unwrap();
        assert_eq!(delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)).await, 0);
        writer.commit().await.unwrap();
        assert_eq!(delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)).await, 0);
        let preserved: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logs WHERE id = 9)").fetch_one(&pool).await.unwrap();
        assert!(preserved);
        sqlx::query("INSERT INTO logs (id, merchant_id, created_at, status_code, is_completed) VALUES (12, 0, NOW() - INTERVAL '10 days', 500, 1)").execute(&pool).await.unwrap();
        let mut changing = pool.begin().await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = 7 WHERE id = 'direct'").execute(&mut *changing).await.unwrap();
        assert_eq!(delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)).await, 0);
        changing.commit().await.unwrap();
        assert_eq!(delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)).await, 0);
        let preserved: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM logs WHERE id = 12)").fetch_one(&pool).await.unwrap();
        assert!(preserved);
        sqlx::raw_sql("INSERT INTO users VALUES ('bulk-direct', 0); INSERT INTO logs (id, merchant_id, created_at, status_code, is_completed, user_id) SELECT 100000 + n, 0, NOW() - INTERVAL '20 days', 500, 1, 'merchant' FROM generate_series(1, 5001) n; INSERT INTO logs (id, merchant_id, created_at, status_code, is_completed, user_id) VALUES (200000, 0, NOW() - INTERVAL '10 days', 500, 1, 'bulk-direct')").execute(&pool).await.unwrap();
        assert_eq!(delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)).await, 1);
        let merchant_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE user_id = 'merchant' AND id >= 100000").fetch_one(&pool).await.unwrap();
        assert_eq!(merchant_count, 5001);
        sqlx::query("INSERT INTO logs (id, merchant_id, created_at, status_code, is_completed, user_id) SELECT 300000 + n, 0, NOW() - INTERVAL '10 days', 500, 1, 'bulk-direct' FROM generate_series(1, 10005) n").execute(&pool).await.unwrap();
        let (first, second) = tokio::join!(delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)), delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)));
        let remaining = delete_expired_error_logs(&db, "logs", chrono::Utc::now() - chrono::Duration::days(1)).await;
        assert_eq!(first + second + remaining, 10005);
        let merchant_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM logs WHERE user_id = 'merchant' AND id >= 100000").fetch_one(&pool).await.unwrap();
        assert_eq!(merchant_count, 5001);
    }
}
