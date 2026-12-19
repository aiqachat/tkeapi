/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::AppResult;
use crate::AppState;
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;

/// 归档表 `stat_date` 使用**站点默认 timedisplay** 分桶（全站统一日历）。
async fn archive_timezone(state: &AppState) -> Tz {
    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    crate::time_system::parse_timedisplay(&tz_name)
}

/// 本地日历日半开区间 `[start, end)`（end = 次日零点）。
fn local_day_range_rfc3339(day: NaiveDate, tz: Tz) -> (String, String) {
    let b = crate::time_system::period::local_calendar_day_bounds(day, tz.name());
    (b.start_rfc3339, b.end_rfc3339)
}

async fn earliest_usage_source(db: &crate::db::Database) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
    #[cfg(feature = "commercial_plugins")]
    let query = "SELECT LEAST((SELECT MIN(created_at) FROM logs), (SELECT MIN(created_at) FROM logs_archive))";
    #[cfg(not(feature = "commercial_plugins"))]
    let query = "SELECT MIN(created_at) FROM logs";
    sqlx::query_scalar(query).fetch_one(&db.pool).await
}

/// 日聚合 upsert 模板（`?` 占位）。按日批次调用，避免周扫放大。
#[cfg(not(feature = "commercial_plugins"))]
fn stats_upsert_sql_template() -> String {
    "INSERT INTO usage_daily_stats (
        stat_date, user_id, model, token_id, channel_id, action_type,
        total_requests, total_tokens, prompt_tokens, completion_tokens,
        with_video_tokens,
        total_cost, total_pre_deduct_gift, total_pre_deduct_voucher, success_count, fail_count
    )
    SELECT
        ?::DATE,
        user_id,
        model,
        COALESCE(token_id, -1),
        COALESCE(channel_id, -1),
        COALESCE(action_type, ''),
        COUNT(*),
        SUM(prompt_tokens + completion_tokens),
        SUM(prompt_tokens),
        SUM(completion_tokens),
        SUM(CASE WHEN has_video = 1 THEN completion_tokens ELSE 0 END),
        SUM(cost),
        SUM(pre_deduct_gift),
        SUM(COALESCE(pre_deduct_voucher, 0.0) + COALESCE(coupon_deduct, 0.0)),
        COUNT(*) FILTER (WHERE status_code >= 200 AND status_code < 400),
        COUNT(*) FILTER (WHERE status_code < 200 OR status_code >= 400)
    FROM logs
    WHERE created_at >= ?::timestamptz AND created_at < ?::timestamptz
      AND is_completed = 1
      AND COALESCE(team_id, 0) = 0
    GROUP BY 1, 2, 3, 4, 5, 6
    ON CONFLICT (stat_date, user_id, model, token_id, channel_id, action_type)
    DO UPDATE SET
        total_requests = EXCLUDED.total_requests,
        total_tokens = EXCLUDED.total_tokens,
        prompt_tokens = EXCLUDED.prompt_tokens,
        completion_tokens = EXCLUDED.completion_tokens,
        with_video_tokens = EXCLUDED.with_video_tokens,
        total_cost = EXCLUDED.total_cost,
        total_pre_deduct_gift = EXCLUDED.total_pre_deduct_gift,
        total_pre_deduct_voucher = EXCLUDED.total_pre_deduct_voucher,
        success_count = EXCLUDED.success_count,
        fail_count = EXCLUDED.fail_count"
        .to_string()
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn stats_with_merchant_contributions_sql() -> &'static str {
    "WITH hot AS MATERIALIZED (\
        SELECT id, created_at, merchant_id, user_id, model, token_id, channel_id, action_type, prompt_tokens, completion_tokens, \
               has_video, cost, pre_deduct_gift, pre_deduct_voucher, status_code \
        FROM logs WHERE created_at >= $1::timestamptz AND created_at < $2::timestamptz AND is_completed = 1\
     ), archived AS MATERIALIZED (\
        SELECT id, created_at, merchant_id, user_id, model, token_id, channel_id, action_type, prompt_tokens, completion_tokens, \
               has_video, cost, pre_deduct_gift, pre_deduct_voucher, status_code \
        FROM logs_archive WHERE created_at >= $1::timestamptz AND created_at < $2::timestamptz AND is_completed = 1\
     ), source AS MATERIALIZED (\
        SELECT * FROM hot UNION ALL SELECT * FROM archived\
     ), conflicts AS MATERIALIZED (\
        SELECT (SELECT count(*) FROM hot h JOIN logs_archive a ON a.id = h.id) + \
               (SELECT count(*) FROM archived a JOIN logs l ON l.id = a.id) AS n\
     ), stats AS (\
        INSERT INTO usage_daily_stats (stat_date, user_id, model, token_id, channel_id, action_type, total_requests, total_tokens, \
            prompt_tokens, completion_tokens, with_video_tokens, total_cost, total_pre_deduct_gift, total_pre_deduct_voucher, success_count, fail_count) \
        SELECT $3::date, user_id, model, COALESCE(token_id, -1), COALESCE(channel_id, -1), COALESCE(action_type, ''), COUNT(*), \
            SUM(prompt_tokens + completion_tokens), SUM(prompt_tokens), SUM(completion_tokens), \
            SUM(CASE WHEN has_video = 1 THEN completion_tokens ELSE 0 END), SUM(cost), SUM(pre_deduct_gift), SUM(pre_deduct_voucher), \
            COUNT(*) FILTER (WHERE status_code >= 200 AND status_code < 400), COUNT(*) FILTER (WHERE status_code < 200 OR status_code >= 400) \
        FROM source WHERE (SELECT n FROM conflicts) = 0 GROUP BY 1, 2, 3, 4, 5, 6 \
        ON CONFLICT (stat_date, user_id, model, token_id, channel_id, action_type) DO UPDATE SET \
            total_requests = EXCLUDED.total_requests, total_tokens = EXCLUDED.total_tokens, prompt_tokens = EXCLUDED.prompt_tokens, \
            completion_tokens = EXCLUDED.completion_tokens, with_video_tokens = EXCLUDED.with_video_tokens, total_cost = EXCLUDED.total_cost, \
            total_pre_deduct_gift = EXCLUDED.total_pre_deduct_gift, total_pre_deduct_voucher = EXCLUDED.total_pre_deduct_voucher, \
            success_count = EXCLUDED.success_count, fail_count = EXCLUDED.fail_count RETURNING 1\
     ), stale AS (\
        DELETE FROM mc_usage_daily_contributions c WHERE c.stat_date = $3::date AND (SELECT n FROM conflicts) = 0 \
            AND NOT EXISTS (SELECT 1 FROM source s WHERE s.id = c.log_id AND s.merchant_id > 0) RETURNING 1\
     ), contributions AS (\
        INSERT INTO mc_usage_daily_contributions (log_id, stat_date, timezone, user_id, model, token_id, channel_id, action_type, charge, gift_paid, source_created_at, prompt_tokens, completion_tokens, has_video) \
        SELECT id, $3::date, $4, user_id, model, COALESCE(token_id, -1), COALESCE(channel_id, -1), COALESCE(action_type, ''), cost, pre_deduct_gift, created_at, prompt_tokens, completion_tokens, has_video \
        FROM source WHERE merchant_id > 0 AND (SELECT n FROM conflicts) = 0 \
        ON CONFLICT (log_id) DO UPDATE SET stat_date = EXCLUDED.stat_date, timezone = EXCLUDED.timezone, user_id = EXCLUDED.user_id, \
            model = EXCLUDED.model, token_id = EXCLUDED.token_id, channel_id = EXCLUDED.channel_id, action_type = EXCLUDED.action_type, \
            charge = EXCLUDED.charge, gift_paid = EXCLUDED.gift_paid, source_created_at = EXCLUDED.source_created_at, prompt_tokens = EXCLUDED.prompt_tokens, completion_tokens = EXCLUDED.completion_tokens, has_video = EXCLUDED.has_video, updated_at = CURRENT_TIMESTAMP RETURNING 1\
     ), verified_refunds AS (\
        UPDATE mc_manual_refunds r SET usage_reconciliation = 'applied' FROM source s \
        WHERE r.log_id = s.id AND r.usage_reconciliation = 'unverified' AND s.merchant_id > 0 AND (SELECT n FROM conflicts) = 0 \
            AND s.merchant_id = r.merchant_id AND s.user_id = r.user_id AND s.cost = 0 AND s.pre_deduct_gift = 0 \
            AND r.source_created_at = s.created_at AND r.source_model IS NOT DISTINCT FROM s.model \
            AND r.source_token_id IS NOT DISTINCT FROM s.token_id AND r.source_channel_id IS NOT DISTINCT FROM s.channel_id \
            AND r.source_action_type IS NOT DISTINCT FROM s.action_type RETURNING 1\
     ) SELECT (SELECT count(*) FROM stats), (SELECT count(*) FROM stale), (SELECT count(*) FROM contributions), (SELECT n FROM conflicts)"
}

/// 按本地自然日推进；失败即中止；日间短暂让出连接池。
async fn perform_batch_sync(
    state: &AppState,
    start: NaiveDate,
    end: NaiveDate,
    task_name: &str,
) -> AppResult<()> {
    use chrono::Duration;

    if start >= end {
        crate::relay_debug!(
            "[{}] 落地表数据已是最新，无需同步。范围: {:?} 至 {:?}",
            task_name,
            start,
            end
        );
        return Ok(());
    }

    let archive_tz = archive_timezone(state).await;
    #[cfg(not(feature = "commercial_plugins"))]
    let sql = state.db.format_query(&stats_upsert_sql_template());

    crate::relay_debug!(
        "[{}] 开始按日分批数据同步: {:?} 至 {:?} (archive_tz={})",
        task_name,
        start,
        end,
        archive_tz.name()
    );

    let min_log_ts = earliest_usage_source(&state.db).await?;

    let mut current_day = start;
    while current_day < end {
        let (start_str, end_str) = local_day_range_rfc3339(current_day, archive_tz);

        // 当天早于现存来源的最早时间戳时跳过，避免覆盖历史汇总。
        if let Some(min_ts) = min_log_ts {
            if let Ok(day_end_dt) = DateTime::parse_from_rfc3339(&end_str) {
                if day_end_dt.with_timezone(&Utc) <= min_ts {
                    current_day += Duration::days(1);
                    continue;
                }
            }
        }

        #[cfg(feature = "commercial_plugins")]
        let result: Result<u64, sqlx::Error> = async {
            let mut tx = state.db.pool.begin().await?;
            sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
            sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *tx).await?;
            let counts: (i64, i64, i64, i64) = sqlx::query_as(stats_with_merchant_contributions_sql())
                .bind(&start_str).bind(&end_str).bind(current_day).bind(archive_tz.name()).fetch_one(&mut *tx).await?;
            if counts.3 > 0 { return Err(sqlx::Error::Protocol("usage statistics: duplicate hot and archived log sources".into())); }
            tx.commit().await?;
            Ok(counts.0 as u64)
        }.await;
        #[cfg(not(feature = "commercial_plugins"))]
        let result = sqlx::query(&sql)
            .bind(current_day)
            .bind(&start_str)
            .bind(&end_str)
            .execute(&state.db.pool)
            .await.map(|done| done.rows_affected());
        match result {
            Ok(rows) => {
                crate::relay_debug!(
                    "[{}] 同步 {} 成功，落地行数: {}",
                    task_name,
                    current_day,
                    rows
                );
            }
            Err(e) => {
                tracing::warn!("[{}] 同步 {} 失败: {:?}", task_name, current_day, e);
                return Err(e.into());
            }
        }

        current_day += Duration::days(1);
        if current_day < end {
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        }
    }

    crate::relay_debug!("[{}] 数据同步任务顺利执行完毕。", task_name);
    Ok(())
}

#[cfg(all(test, feature = "commercial_plugins"))]
pub(crate) async fn test_batch_sync(state: &AppState, day: NaiveDate) -> AppResult<()> {
    perform_batch_sync(state, day, day.succ_opt().unwrap(), "test").await
}

static LAST_SYNC_DATE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[inline]
fn local_ymd_num(local: chrono::DateTime<Tz>) -> u32 {
    use chrono::Datelike;
    (local.year() as u32) * 10000 + local.month() * 100 + local.day()
}

/// 定时增量更新最近 3 天日志至每日用量汇总表（自动调度，同一天防重复执行）
pub async fn sync_daily_stats(state: &AppState) -> AppResult<()> {
    sync_daily_stats_internal(state, false).await
}

/// 强制增量更新最近 3 天日志至每日用量汇总表（手动触发维护，穿透防重标记实时聚合）
pub async fn sync_daily_stats_force(state: &AppState) -> AppResult<()> {
    sync_daily_stats_internal(state, true).await
}

async fn sync_daily_stats_internal(state: &AppState, force: bool) -> AppResult<()> {
    use chrono::Duration;

    let archive_tz = archive_timezone(state).await;
    let local_now = chrono::Utc::now().with_timezone(&archive_tz);
    let today_date_num = local_ymd_num(local_now);
    if !force && LAST_SYNC_DATE.load(std::sync::atomic::Ordering::Relaxed) == today_date_num {
        return Ok(());
    }

    let today = local_now.date_naive();
    let three_days_ago = today - Duration::days(3);
    crate::relay_debug!(
        "[CronDailyStats] 每日用量增量统计启动: {} → {} (tz={}, force={})",
        three_days_ago,
        today,
        archive_tz.name(),
        force
    );

    match perform_batch_sync(state, three_days_ago, today, "CronDailyStats").await {
        Ok(()) => {
            crate::relay_debug!("[CronDailyStats] 每日用量增量统计成功完成");
            LAST_SYNC_DATE.store(today_date_num, std::sync::atomic::Ordering::Relaxed);
        }
        Err(e) => {
            tracing::warn!("[CronDailyStats] 每日用量增量统计失败: {:?}", e);
            return Err(e);
        }
    }
    Ok(())
}

/// 启动时后台回填（自动推断起点，按日推进）
pub async fn backfill_usage_daily_stats_on_startup(state: &AppState) -> AppResult<()> {
    use chrono::Duration;

    let archive_tz = archive_timezone(state).await;
    let today_date = chrono::Utc::now().with_timezone(&archive_tz).date_naive();
    let yesterday_date = today_date - Duration::days(1);

    let max_date_val: Option<NaiveDate> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT MAX(stat_date) FROM usage_daily_stats"),
    )
    .fetch_one(&state.db.pool)
    .await
    .unwrap_or(None);

    let start_date = match max_date_val {
        Some(max_d) if max_d >= yesterday_date => {
            crate::relay_debug!(
                "[BackfillDailyStats] 落地表数据已是最新 (最大日期: {:?})，跳过回填。",
                max_d
            );
            return Ok(());
        }
        Some(max_d) => max_d - Duration::days(1),
        None => {
            let min_created_at = earliest_usage_source(&state.db).await?;
            match min_created_at {
                Some(min_ts) => min_ts.with_timezone(&archive_tz).date_naive(),
                None => {
                    tracing::info!("[BackfillDailyStats] 无现存日志，无需回填。");
                    return Ok(());
                }
            }
        }
    };

    perform_batch_sync(state, start_date, today_date, "StartupBackfill").await
}

/// 超级管理员手动校准入口
pub async fn manual_sync_usage_stats(
    state: &AppState,
    start_date: Option<String>,
    end_date: Option<String>,
) -> AppResult<()> {
    use chrono::Duration;

    let archive_tz = archive_timezone(state).await;
    let local_now = chrono::Utc::now().with_timezone(&archive_tz);
    let start = crate::api::date_helper::parse_to_naive_date(
        start_date.as_deref(),
        (local_now - Duration::days(30)).date_naive(),
        archive_tz,
    );
    let end = crate::api::date_helper::parse_to_naive_date(
        end_date.as_deref(),
        local_now.date_naive(),
        archive_tz,
    );

    // 含终止日当天 → 半开上界为 end+1 零点
    perform_batch_sync(state, start, end + Duration::days(1), "AdminManualSync").await
}

/// 统计视角：全站全局 / 个人空间 / 团队普通成员 / 团队创建者看全团
#[derive(Debug, Clone, Copy)]
pub enum StatsScope<'a> {
    Global,
    Personal(&'a str),
    TeamMember { user_id: &'a str, team_id: i64 },
    TeamAll(i64),
}

impl<'a> StatsScope<'a> {
    pub fn is_team(self) -> bool {
        matches!(self, Self::TeamMember { .. } | Self::TeamAll(_))
    }

    /// 返回 `(WHERE 片段, 可选 user_id 绑定)`；`alias` 传 `""` 或 `"l."`。
    pub fn logs_where_and_user_bind(self, alias: &str) -> (String, Option<&'a str>) {
        match self {
            Self::Global => ("1=1".to_string(), None),
            Self::Personal(uid) => (
                format!("{alias}user_id = ? AND COALESCE({alias}team_id, 0) = 0"),
                Some(uid),
            ),
            Self::TeamMember { user_id, team_id } => (
                format!("{alias}user_id = ? AND {alias}team_id = {team_id} AND {alias}team_id > 0"),
                Some(user_id),
            ),
            Self::TeamAll(team_id) => (
                format!("{alias}team_id = {team_id} AND {alias}team_id > 0"),
                None,
            ),
        }
    }
}

/// 按时间切片与视角汇总模型消耗（个人/全局历史走 `usage_daily_stats`，团队历史及所有实时段走 `logs`）
pub async fn query_model_stats_by_slices_scoped(
    db: &crate::db::Database,
    scope: StatsScope<'_>,
    tz: Tz,
    slices: &crate::api::date_helper::QueryTimeSlice,
) -> AppResult<std::collections::HashMap<String, (i64, f64, i64)>> {
    let mut model_map = std::collections::HashMap::new();

    if slices.has_history_days {
        if scope.is_team() {
            if let (Some(hist_start), Some(hist_end)) = (slices.hist_start_date, slices.hist_end_date) {
                #[derive(sqlx::FromRow)]
                struct ModelTeamHistRow {
                    model: String,
                    cost: Option<f64>,
                    tokens: Option<i64>,
                    count: i64,
                }
                let (start_ts, end_ts) =
                    crate::api::date_helper::date_range_timestamptz_bounds(hist_start, hist_end, tz);
                let (where_who, user_bind) = scope.logs_where_and_user_bind("");
                let sql = db.format_query(&format!(
                    "SELECT model, SUM(cost) as cost, \
                     (COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0))::bigint as tokens, \
                     COUNT(*) as count FROM logs \
                     WHERE {where_who} AND created_at >= ?::timestamptz AND created_at < ?::timestamptz \
                     GROUP BY model"
                ));
                let mut q = sqlx::query_as::<_, ModelTeamHistRow>(&sql);
                if let Some(uid) = user_bind {
                    q = q.bind(uid);
                }
                let rows = q.bind(&start_ts).bind(&end_ts).fetch_all(&db.pool).await?;
                for row in rows {
                    let entry = model_map.entry(row.model).or_insert((0i64, 0.0f64, 0i64));
                    entry.0 += row.count;
                    entry.1 += row.cost.unwrap_or(0.0);
                    entry.2 += row.tokens.unwrap_or(0);
                }
            }
        } else {
            #[derive(sqlx::FromRow)]
            struct ModelHistRow {
                model: String,
                cost: Option<f64>,
                tokens: Option<i64>,
                count: Option<i64>,
            }

            let mut sql = String::from(
                "SELECT model, SUM(total_cost) as cost, CAST(SUM(total_tokens) AS BIGINT) as tokens, \
                 CAST(SUM(total_requests) AS BIGINT) as count FROM usage_daily_stats WHERE ",
            );
            let mut uid_bind = None;
            if let StatsScope::Personal(uid) = scope {
                sql.push_str("user_id = ? AND ");
                uid_bind = Some(uid);
            }
            sql.push_str(&slices.history_cond("stat_date"));
            sql.push_str(" GROUP BY model");

            let formatted_sql = db.format_query(&sql);
            let mut q = sqlx::query_as::<_, ModelHistRow>(&formatted_sql);
            if let Some(uid) = uid_bind {
                q = q.bind(uid);
            }
            let hist_rows = q
                .bind(slices.hist_start_date)
                .bind(slices.hist_end_date)
                .fetch_all(&db.pool)
                .await?;
            for row in hist_rows {
                let entry = model_map.entry(row.model).or_insert((0i64, 0.0f64, 0i64));
                entry.0 += row.count.unwrap_or(0);
                entry.1 += row.cost.unwrap_or(0.0);
                entry.2 += row.tokens.unwrap_or(0);
            }
        }
    }

    #[derive(sqlx::FromRow)]
    struct ModelTodayRow {
        model: String,
        cost: Option<f64>,
        tokens: Option<i64>,
        count: i64,
    }

    let (where_who, user_bind) = scope.logs_where_and_user_bind("");
    for r_slice in slices.realtime_slices() {
        let sql = format!(
            "SELECT model, SUM(cost) as cost, \
             (COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0))::bigint as tokens, \
             COUNT(*) as count FROM logs WHERE {where_who} AND {} GROUP BY model",
            r_slice.sql_cond("created_at")
        );
        let formatted_sql = db.format_query(&sql);
        let mut q = sqlx::query_as::<_, ModelTodayRow>(&formatted_sql);
        if let Some(uid) = user_bind {
            q = q.bind(uid);
        }
        let rows = q
            .bind(&r_slice.start)
            .bind(&r_slice.end)
            .fetch_all(&db.pool)
            .await?;
        for row in rows {
            let entry = model_map.entry(row.model).or_insert((0i64, 0.0f64, 0i64));
            entry.0 += row.count;
            entry.1 += row.cost.unwrap_or(0.0);
            entry.2 += row.tokens.unwrap_or(0);
        }
    }

    Ok(model_map)
}

/// 按时间切片汇总模型消耗（历史归档表 + logs 实时段）
pub async fn query_model_stats_by_slices(
    db: &crate::db::Database,
    user_id_filter: Option<&str>,
    slices: &crate::api::date_helper::QueryTimeSlice,
) -> AppResult<std::collections::HashMap<String, (i64, f64, i64)>> {
    let scope = match user_id_filter {
        Some(uid) => StatsScope::Personal(uid),
        None => StatsScope::Global,
    };
    query_model_stats_by_slices_scoped(db, scope, chrono_tz::UTC, slices).await
}

/// 按自然日汇总模型消耗（个人/全局走 `usage_daily_stats`，团队视角按 `tz` 日桶走 `logs`）。
/// 返回 `stat_date -> model -> (count, cost, tokens)`，用于仪表盘明细近几日批量读取，避免按日循环查询。
pub async fn query_model_daily_stats_history_scoped(
    db: &crate::db::Database,
    scope: StatsScope<'_>,
    tz: Tz,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> AppResult<std::collections::HashMap<String, std::collections::HashMap<String, (i64, f64, i64)>>>
{
    #[derive(sqlx::FromRow)]
    struct ModelDayHistRow {
        date: String,
        model: String,
        cost: Option<f64>,
        tokens: Option<i64>,
        count: Option<i64>,
    }

    let rows = if scope.is_team() {
        let (start_ts, end_ts) =
            crate::api::date_helper::date_range_timestamptz_bounds(start_date, end_date, tz);
        let date_bucket = crate::api::date_helper::sql_date_bucket("created_at", tz);
        let (where_who, user_bind) = scope.logs_where_and_user_bind("");
        let formatted_sql = db.format_query(&format!(
            "SELECT {date_bucket} as date, model, SUM(cost) as cost, \
             (COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0))::bigint as tokens, \
             COUNT(*)::bigint as count \
             FROM logs \
             WHERE {where_who} AND created_at >= ?::timestamptz AND created_at < ?::timestamptz \
             GROUP BY 1, model"
        ));
        let mut q = sqlx::query_as::<_, ModelDayHistRow>(&formatted_sql);
        if let Some(uid) = user_bind {
            q = q.bind(uid);
        }
        q.bind(&start_ts)
            .bind(&end_ts)
            .fetch_all(&db.pool)
            .await?
    } else {
        let mut sql = String::from(
            "SELECT stat_date::text as date, model, SUM(total_cost) as cost, \
             CAST(SUM(total_tokens) AS BIGINT) as tokens, \
             CAST(SUM(total_requests) AS BIGINT) as count \
             FROM usage_daily_stats WHERE ",
        );
        let mut uid_bind = None;
        if let StatsScope::Personal(uid) = scope {
            sql.push_str("user_id = ? AND ");
            uid_bind = Some(uid);
        }
        sql.push_str("stat_date >= ? AND stat_date <= ? GROUP BY stat_date, model");

        let formatted_sql = db.format_query(&sql);
        let mut q = sqlx::query_as::<_, ModelDayHistRow>(&formatted_sql);
        if let Some(uid) = uid_bind {
            q = q.bind(uid);
        }
        q.bind(start_date)
            .bind(end_date)
            .fetch_all(&db.pool)
            .await?
    };

    let mut by_date: std::collections::HashMap<
        String,
        std::collections::HashMap<String, (i64, f64, i64)>,
    > = std::collections::HashMap::new();
    for row in rows {
        let day_map = by_date.entry(row.date).or_default();
        let entry = day_map.entry(row.model).or_insert((0i64, 0.0f64, 0i64));
        entry.0 += row.count.unwrap_or(0);
        entry.1 += row.cost.unwrap_or(0.0);
        entry.2 += row.tokens.unwrap_or(0);
    }
    Ok(by_date)
}

#[cfg(all(test, feature = "commercial_plugins"))]
mod merchant_contribution_tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn daily_sync_sees_refund_committed_while_waiting_for_barrier() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
        let setup = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&setup).await.unwrap();
        let id: i64 = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model, cost, pre_deduct_gift, status_code, is_completed, created_at) VALUES ('stats-user', 7, 'model', 3, 1, 200, 1, '2001-01-01T12:00:00Z') RETURNING id").fetch_one(&setup).await.unwrap();
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(4).after_connect(|conn, _| Box::pin(async move {
            sqlx::query("SET default_transaction_isolation TO 'repeatable read'").execute(conn).await?; Ok(())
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
        let mut refund = setup.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *refund).await.unwrap();
        sqlx::query("UPDATE logs SET cost = 0, pre_deduct_gift = 0 WHERE id = $1").bind(id).execute(&mut *refund).await.unwrap();
        let worker_state = state.clone();
        let task = tokio::spawn(async move { perform_batch_sync(&worker_state, NaiveDate::from_ymd_opt(2001, 1, 1).unwrap(), NaiveDate::from_ymd_opt(2001, 1, 2).unwrap(), "test").await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT pg_advisory_xact_lock(46341290210451)%')").fetch_one(&setup).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        refund.commit().await.unwrap();
        task.await.unwrap().unwrap();
        let totals: (f64, f64, f64, f64) = sqlx::query_as("SELECT s.total_cost, s.total_pre_deduct_gift, c.charge, c.gift_paid FROM mc_usage_daily_contributions c JOIN usage_daily_stats s ON s.stat_date = c.stat_date AND s.user_id = c.user_id AND s.model = c.model WHERE c.log_id = $1").bind(id).fetch_one(&pool).await.unwrap();
        assert_eq!(totals, (0.0, 0.0, 0.0, 0.0));
    }

    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn daily_contribution_snapshot_matches_aggregate_and_rolls_back() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        let date = NaiveDate::from_ymd_opt(2001, 1, 1).unwrap();
        let start = "2001-01-01T00:00:00Z";
        let end = "2001-01-02T00:00:00Z";
        let ids: Vec<i64> = sqlx::query_scalar("INSERT INTO logs (user_id, merchant_id, model, cost, pre_deduct_gift, status_code, is_completed, created_at, prompt_tokens, completion_tokens, has_video) VALUES ('stats-user', 7, 'model', 3, 1, 200, 1, '2001-01-01T12:00:00Z', 10, 20, 1), ('stats-user', 0, 'model', 2, 0, 200, 1, '2001-01-01T12:00:01Z', 5, 7, 0) RETURNING id").fetch_all(&pool).await.unwrap();
        async fn sync(pool: &sqlx::PgPool, date: NaiveDate, start: &str, end: &str) -> Result<(), sqlx::Error> {
            let mut tx = pool.begin().await?;
            sqlx::query("SELECT pg_advisory_xact_lock(46341290210451)").execute(&mut *tx).await?;
            let counts: (i64, i64, i64, i64) = sqlx::query_as(stats_with_merchant_contributions_sql()).bind(start).bind(end).bind(date).bind("UTC").fetch_one(&mut *tx).await?;
            if counts.3 > 0 { return Err(sqlx::Error::Protocol("usage statistics: duplicate hot and archived log sources".into())); }
            tx.commit().await
        }
        sync(&pool, date, start, end).await.unwrap();
        let first: (f64, f64, f64, String) = sqlx::query_as("SELECT s.total_cost, s.total_pre_deduct_gift, c.charge, c.timezone FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(first, (5.0, 1.0, 3.0, "UTC".into()));
        let usage: (i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as("SELECT s.total_tokens, s.prompt_tokens, s.completion_tokens, s.with_video_tokens, c.prompt_tokens, c.completion_tokens, c.has_video FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(usage, (42, 15, 27, 20, 10, 20, 1));
        sqlx::query("UPDATE logs SET completion_tokens = 40 WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        sync(&pool, date, start, end).await.unwrap();
        let updated: (i64, i64) = sqlx::query_as("SELECT s.completion_tokens, c.completion_tokens FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(updated, (47, 40));
        sqlx::query("UPDATE logs SET completion_tokens = 20 WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        sync(&pool, date, start, end).await.unwrap();
        let columns = "id, user_id, channel_id, token_id, model, prompt_tokens, completion_tokens, cached_tokens, cost, latency_ms, status_code, endpoint, error_message, upstream_url, request_content, response_content, upstream_req_content, is_stream, billing_detail, billing_pid, forward_eid, created_at, log_id, task_id, is_completed, pre_deduct_gift, action_type, channel_config_id, post_response, plugin_tag, is_ha, upstream_request_id, billing_features, has_video, commission_posted, coupon_deduct, pre_deduct_voucher, merchant_id, merchant_base_cost, merchant_profit, model_mid, mc_quota_reservation_version";
        async fn check_archive(pool: &sqlx::PgPool, ids: &[i64], date: NaiveDate, start: &str, end: &str, columns: &str) {
        let mut archiver = pool.begin().await.unwrap();
        sqlx::query(&format!("INSERT INTO logs_archive ({columns}, archived_at) SELECT {columns}, now() FROM logs WHERE id = $1")).bind(ids[1]).execute(&mut *archiver).await.unwrap();
        sqlx::query("DELETE FROM logs WHERE id = $1").bind(ids[1]).execute(&mut *archiver).await.unwrap();
        sync(pool, date, start, end).await.unwrap();
        let during_archive: f64 = sqlx::query_scalar("SELECT total_cost FROM usage_daily_stats WHERE stat_date = $1").bind(date).fetch_one(pool).await.unwrap();
        assert_eq!(during_archive, 5.0);
        archiver.commit().await.unwrap();
        sync(pool, date, start, end).await.unwrap();
        let mixed: (f64, i64, f64) = sqlx::query_as("SELECT s.total_cost, s.total_requests, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(pool).await.unwrap();
        assert_eq!(mixed, (5.0, 2, 3.0));
        let mut archiver = pool.begin().await.unwrap();
        sqlx::query(&format!("INSERT INTO logs_archive ({columns}, archived_at) SELECT {columns}, now() FROM logs WHERE id = $1")).bind(ids[0]).execute(&mut *archiver).await.unwrap();
        sqlx::query("DELETE FROM logs WHERE id = $1").bind(ids[0]).execute(&mut *archiver).await.unwrap();
        archiver.commit().await.unwrap();
        sync(pool, date, start, end).await.unwrap();
        let archived_contribution: (f64, f64) = sqlx::query_as("SELECT s.total_cost, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(pool).await.unwrap();
        assert_eq!(archived_contribution, (5.0, 3.0));
        let archived_usage: (i64, i64, i64) = sqlx::query_as("SELECT prompt_tokens, completion_tokens, has_video FROM mc_usage_daily_contributions WHERE log_id = $1").bind(ids[0]).fetch_one(pool).await.unwrap();
        assert_eq!(archived_usage, (10, 20, 1));
        let mut restore = pool.begin().await.unwrap();
        sqlx::query(&format!("INSERT INTO logs ({columns}) SELECT {columns} FROM logs_archive WHERE id = $1")).bind(ids[0]).execute(&mut *restore).await.unwrap();
        sqlx::query("DELETE FROM logs_archive WHERE id = $1").bind(ids[0]).execute(&mut *restore).await.unwrap();
        restore.commit().await.unwrap();
        }
        Box::pin(check_archive(&pool, &ids, date, start, end, columns)).await;
        let mut holder = pool.begin().await.unwrap();
        sqlx::query("SELECT id FROM usage_daily_stats WHERE stat_date = $1 FOR UPDATE").bind(date).execute(&mut *holder).await.unwrap();
        let worker_pool = pool.clone();
        let worker = tokio::spawn(async move { sync(&worker_pool, date, start, end).await });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'WITH hot AS MATERIALIZED%')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        sqlx::query("UPDATE logs SET cost = 1, pre_deduct_gift = 0 WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        holder.commit().await.unwrap();
        worker.await.unwrap().unwrap();
        let unchanged: (f64, f64) = sqlx::query_as("SELECT s.total_cost, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(unchanged, (5.0, 3.0));
        sync(&pool, date, start, end).await.unwrap();
        let refreshed: (f64, f64) = sqlx::query_as("SELECT s.total_cost, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(refreshed, (3.0, 1.0));
        sqlx::raw_sql("CREATE FUNCTION reject_contribution_test() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected contribution failure'; END $$; CREATE TRIGGER reject_contribution_test BEFORE INSERT OR UPDATE ON mc_usage_daily_contributions FOR EACH ROW EXECUTE FUNCTION reject_contribution_test()").execute(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET cost = 4 WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        assert!(sync(&pool, date, start, end).await.is_err());
        let rollback: (f64, f64) = sqlx::query_as("SELECT s.total_cost, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(rollback, (3.0, 1.0));
        sqlx::raw_sql("DROP TRIGGER reject_contribution_test ON mc_usage_daily_contributions; DROP FUNCTION reject_contribution_test()").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_manual_refunds (log_id, merchant_id, user_id, actor, request_key, reason, charge, gift_paid, source_created_at, source_model, source_token_id, source_channel_id, source_action_type) SELECT id, merchant_id, 'wrong-user', 'admin', 'key', 'refund', 4, 0, created_at, model, token_id, channel_id, action_type FROM logs WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        sqlx::query("UPDATE logs SET cost = 0, pre_deduct_gift = 0 WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        sync(&pool, date, start, end).await.unwrap();
        let mismatched: String = sqlx::query_scalar("SELECT usage_reconciliation FROM mc_manual_refunds WHERE log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(mismatched, "unverified");
        sqlx::query("UPDATE mc_manual_refunds SET user_id = 'stats-user' WHERE log_id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        sqlx::query(&format!("INSERT INTO logs_archive ({columns}, archived_at) SELECT {columns}, now() FROM logs WHERE id = $1")).bind(ids[0]).execute(&pool).await.unwrap();
        let before_duplicate: (f64, f64) = sqlx::query_as("SELECT s.total_cost, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert!(sync(&pool, date, start, end).await.is_err());
        let after_duplicate: (f64, f64) = sqlx::query_as("SELECT s.total_cost, c.charge FROM usage_daily_stats s JOIN mc_usage_daily_contributions c ON c.stat_date = s.stat_date WHERE c.log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(before_duplicate, after_duplicate);
        let duplicate: String = sqlx::query_scalar("SELECT usage_reconciliation FROM mc_manual_refunds WHERE log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(duplicate, "unverified");
        sqlx::query("DELETE FROM logs_archive WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        sqlx::raw_sql("CREATE FUNCTION reject_stats_test() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected stats failure'; END $$; CREATE TRIGGER reject_stats_test BEFORE UPDATE ON usage_daily_stats FOR EACH ROW EXECUTE FUNCTION reject_stats_test()").execute(&pool).await.unwrap();
        assert!(sync(&pool, date, start, end).await.is_err());
        let failed: String = sqlx::query_scalar("SELECT usage_reconciliation FROM mc_manual_refunds WHERE log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(failed, "unverified");
        sqlx::raw_sql("DROP TRIGGER reject_stats_test ON usage_daily_stats; DROP FUNCTION reject_stats_test()").execute(&pool).await.unwrap();
        sync(&pool, date, start, end).await.unwrap();
        let verified: String = sqlx::query_scalar("SELECT usage_reconciliation FROM mc_manual_refunds WHERE log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(verified, "applied");
        sqlx::query("DELETE FROM logs WHERE id = $1").bind(ids[0]).execute(&pool).await.unwrap();
        sync(&pool, date, start, end).await.unwrap();
        let stale: i64 = sqlx::query_scalar("SELECT count(*) FROM mc_usage_daily_contributions WHERE log_id = $1").bind(ids[0]).fetch_one(&pool).await.unwrap();
        assert_eq!(stale, 0);
    }
}
