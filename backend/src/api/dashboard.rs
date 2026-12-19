/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::auth;
use crate::error::AppResult;
use crate::middleware::live_metrics::MetricsSnapshot;
use crate::models::{DashboardStats, ModelStat, RequestLog};
use crate::AppState;
use axum::{
    extract::{Extension, State},
    Json,
};
use std::sync::Arc;
use std::time::Duration;

/// 看板缓存条目存活上限：超过后由后台任务剔除，防止 DashMap 无限增长
pub const DASHBOARD_CACHE_TTL: Duration = Duration::from_secs(30 * 60);
/// 清理扫描间隔
pub const DASHBOARD_CACHE_CLEANUP_INTERVAL_SECS: u64 = 300;
/// 看板 SWR 缓存有效时长。与前端自动刷新间隔一致，避免每次轮询都重扫 logs。
pub const DASHBOARD_SWR_TTL: Duration = Duration::from_secs(180);
/// 系统概览「模型分布 (按成本)」最多展示前 30 个有使用记录的模型，不足则按实际数量展示。
const DASHBOARD_MODEL_STATS_LIMIT: usize = 30;

pub struct DashboardCacheEntry {
    pub stats: DashboardStats,
    pub timestamp: std::time::Instant,
}

/// 剔除超过 TTL 的看板缓存 key
pub fn cleanup_stale_dashboard_cache(
    cache: &dashmap::DashMap<String, DashboardCacheEntry>,
    ttl: Duration,
) -> usize {
    let stale_keys: Vec<String> = cache
        .iter()
        .filter(|entry| entry.timestamp.elapsed() >= ttl)
        .map(|entry| entry.key().clone())
        .collect();
    let n = stale_keys.len();
    for key in stale_keys {
        cache.remove(&key);
    }
    n
}

fn cleanup_stale_model_trend_cache(
    cache: &dashmap::DashMap<String, ModelTrendCacheEntry>,
    ttl: Duration,
) -> usize {
    let stale_keys: Vec<String> = cache
        .iter()
        .filter(|entry| entry.timestamp.elapsed() >= ttl)
        .map(|entry| entry.key().clone())
        .collect();
    let n = stale_keys.len();
    for key in stale_keys {
        cache.remove(&key);
    }
    n
}

/// 后台定期清理过期看板缓存
pub async fn run_dashboard_cache_cleanup_loop(
    state: Arc<AppState>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let mut interval =
        tokio::time::interval(Duration::from_secs(DASHBOARD_CACHE_CLEANUP_INTERVAL_SECS));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    interval.tick().await;
    loop {
        tokio::select! {
            _ = interval.tick() => {
                let removed = cleanup_stale_dashboard_cache(&state.dashboard_cache, DASHBOARD_CACHE_TTL);
                let removed_trend = cleanup_stale_model_trend_cache(
                    &state.model_trend_cache,
                    DASHBOARD_CACHE_TTL,
                );
                if removed > 0 || removed_trend > 0 {
                    tracing::debug!(
                        "[DashboardCache] 已清理 {} 条概览缓存、{} 条用量趋势缓存",
                        removed,
                        removed_trend
                    );
                }
            }
            _ = shutdown.changed() => {
                tracing::info!("[DashboardCache] 过期缓存清理任务已退出");
                return;
            }
        }
    }
}

#[derive(Debug, serde::Deserialize, Clone)]
pub struct DashboardParams {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    /// 手动刷新：跳过缓存，同步重算后写回。
    pub refresh: Option<bool>,
}

/// 看板视角：全站管理员 / 用户端（个人或当前团队空间）
#[derive(Debug, Clone)]
pub(crate) enum DashboardScope {
    AdminGlobal,
    UserOrTeam {
        user_id: String,
        team_id: i64,
        see_all: bool,
    },
}

impl DashboardScope {
    pub(crate) fn is_admin_global(&self) -> bool {
        matches!(self, Self::AdminGlobal)
    }

    pub(crate) fn as_stats_scope(&self) -> crate::relay::usage_stats::StatsScope<'_> {
        match self {
            Self::AdminGlobal => crate::relay::usage_stats::StatsScope::Global,
            Self::UserOrTeam {
                user_id,
                team_id,
                see_all,
            } => {
                if *team_id > 0 && *see_all {
                    crate::relay::usage_stats::StatsScope::TeamAll(*team_id)
                } else if *team_id > 0 {
                    crate::relay::usage_stats::StatsScope::TeamMember {
                        user_id,
                        team_id: *team_id,
                    }
                } else {
                    crate::relay::usage_stats::StatsScope::Personal(user_id)
                }
            }
        }
    }
}

pub(crate) async fn resolve_user_dashboard_scope(
    state: &AppState,
    claims: &auth::Claims,
) -> AppResult<DashboardScope> {
    let view = crate::api::user_teams::log_view_for_claims(state, claims).await?;
    Ok(DashboardScope::UserOrTeam {
        user_id: claims.sub.clone(),
        team_id: view.team_id,
        see_all: view.see_all,
    })
}

/// 看板首屏：统计走 SWR 缓存，实时吞吐每次现算（不进缓存）
#[derive(Debug, serde::Serialize)]
pub struct DashboardPageResponse {
    #[serde(flatten)]
    pub stats: DashboardStats,
    pub live_metrics: MetricsSnapshot,
}

async fn with_live_metrics(
    db: &crate::db::Database,
    stats: DashboardStats,
    scope: &DashboardScope,
) -> DashboardPageResponse {
    DashboardPageResponse {
        stats,
        live_metrics: crate::api::metrics::live_metrics_snapshot_for_scope(db, scope).await,
    }
}

/// 用户端看板首屏（仅本人或团队空间视角，禁止管理全局提权）
pub async fn get_stats(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<DashboardParams>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<DashboardPageResponse>> {
    let scope = resolve_user_dashboard_scope(&state, &claims).await?;
    get_stats_for_scope(state, params, scope).await
}

/// 管理端看板首屏（固定全站全局视角，强制校验 `dashboard` 读权限）
pub async fn admin_get_stats(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(params): axum::extract::Query<DashboardParams>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<DashboardPageResponse>> {
    crate::admin_permission::require_admin_view(&state, &claims, "dashboard", "无控制台查看权限")
        .await?;
    get_stats_for_scope(state, params, DashboardScope::AdminGlobal).await
}

pub(crate) async fn get_stats_for_scope(
    state: Arc<AppState>,
    params: DashboardParams,
    scope: DashboardScope,
) -> AppResult<Json<DashboardPageResponse>> {
    // 仪表盘日界与 usage_daily_stats 归档统一锁定站点运营时区，忽略请求展示时区
    let tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;

    let cache_key = match &scope {
        DashboardScope::AdminGlobal => format!(
            "admin_global_{}_{:?}_{:?}",
            tz.name(),
            params.start_date,
            params.end_date
        ),
        DashboardScope::UserOrTeam {
            user_id,
            team_id,
            see_all,
        } => format!(
            "user_{}_{}_{}_{}_{:?}_{:?}",
            user_id,
            team_id,
            *see_all as u8,
            tz.name(),
            params.start_date,
            params.end_date
        ),
    };

    let force_refresh = params.refresh.unwrap_or(false);

    // Stale-While-Revalidate：有效期内直接返回。过期则先回旧数据，后台重算。
    // 手动刷新不走这条路径。
    if !force_refresh {
        if let Some(entry) = state.dashboard_cache.get(&cache_key) {
            let elapsed = entry.timestamp.elapsed();
            if elapsed < DASHBOARD_SWR_TTL {
                // 必须在 .await（查库）前克隆并释放 DashMap 分片读锁，避免与同分片 insert/get_mut/retain 抢写锁卡死 Tokio worker
                let stats = entry.stats.clone();
                drop(entry);
                return Ok(Json(with_live_metrics(&state.db, stats, &scope).await));
            } else {
                drop(entry);

                if let Some(mut write_entry) = state.dashboard_cache.get_mut(&cache_key) {
                    if write_entry.timestamp.elapsed() >= DASHBOARD_SWR_TTL {
                        let previous_timestamp = write_entry.timestamp;
                        let claim_timestamp = std::time::Instant::now();
                        write_entry.timestamp = claim_timestamp;
                        drop(write_entry);

                        let state_clone = state.clone();
                        let cache_key_clone = cache_key.clone();
                        let params_clone = params.clone();
                        let scope_clone = scope.clone();
                        let tz_clone = tz;

                        tokio::spawn(async move {
                            match calculate_dashboard_stats(
                                state_clone.clone(),
                                scope_clone,
                                params_clone,
                                tz_clone,
                            )
                            .await
                            {
                                Ok(new_stats) => {
                                    let newer_landed = state_clone
                                        .dashboard_cache
                                        .get(&cache_key_clone)
                                        .is_some_and(|entry| entry.timestamp > claim_timestamp);
                                    if newer_landed {
                                        return;
                                    }
                                    state_clone.dashboard_cache.insert(
                                        cache_key_clone.clone(),
                                        DashboardCacheEntry {
                                            stats: new_stats,
                                            timestamp: std::time::Instant::now(),
                                        },
                                    );
                                    tracing::debug!(
                                        "✅ [SWR] 后台异步更新控制台仪表盘缓存成功: {}",
                                        cache_key_clone
                                    );
                                }
                                Err(e) => {
                                    if let Some(mut failed) =
                                        state_clone.dashboard_cache.get_mut(&cache_key_clone)
                                    {
                                        if failed.timestamp == claim_timestamp {
                                            failed.timestamp = previous_timestamp;
                                        }
                                    }
                                    tracing::warn!(
                                        "❌ [SWR] 后台异步更新控制台仪表盘缓存失败: {:?}, key: {}",
                                        e,
                                        cache_key_clone
                                    );
                                }
                            }
                        });
                    }
                }

                // 先克隆并在分号处释放 DashMap 分片读锁，再 .await 查库（上方刚 spawn 了写同一 cache_key 的后台任务）
                let stale_stats = state
                    .dashboard_cache
                    .get(&cache_key)
                    .map(|entry| entry.stats.clone());
                if let Some(stats) = stale_stats {
                    return Ok(Json(with_live_metrics(&state.db, stats, &scope).await));
                }
            }
        }
    }

    // 缓存首次加载时触发同步计算
    let stats = calculate_dashboard_stats(state.clone(), scope.clone(), params, tz).await?;
    state.dashboard_cache.insert(
        cache_key,
        DashboardCacheEntry {
            stats: stats.clone(),
            timestamp: std::time::Instant::now(),
        },
    );

    Ok(Json(with_live_metrics(&state.db, stats, &scope).await))
}

async fn query_aggregated_data_helper(
    state: &Arc<AppState>,
    scope: crate::relay::usage_stats::StatsScope<'_>,
    slices: &crate::api::date_helper::QueryTimeSlice,
    tz: chrono_tz::Tz,
) -> AppResult<(i64, i64, f64, i64)> {
    use crate::relay::usage_stats::StatsScope;

    let mut total_requests = 0i64;
    let mut total_tokens = 0i64;
    let mut total_cost = 0.0f64;
    let mut active_tokens = 0i64;

    // A. 历史天段统计（个人/全局走 usage_daily_stats，团队视角按 tz 半开区间走 logs）
    if slices.has_history_days {
        if scope.is_team() {
            if let (Some(hist_start), Some(hist_end)) = (slices.hist_start_date, slices.hist_end_date) {
                let (start_ts, end_ts) =
                    crate::api::date_helper::date_range_timestamptz_bounds(hist_start, hist_end, tz);
                let (where_who, user_bind) = scope.logs_where_and_user_bind("");
                let formatted = state.db.format_query(&format!(
                    "SELECT COUNT(*)::bigint, \
                     (COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0))::bigint, \
                     COALESCE(SUM(cost), 0)::float8, \
                     COUNT(DISTINCT token_id) FILTER (WHERE token_id != -1)::bigint \
                     FROM logs WHERE {where_who} AND created_at >= ?::timestamptz AND created_at < ?::timestamptz"
                ));
                let mut q = sqlx::query_as::<_, (i64, i64, f64, i64)>(&formatted);
                if let Some(uid) = user_bind {
                    q = q.bind(uid);
                }
                let (reqs, tokens, cost, distinct_toks) = q
                    .bind(&start_ts)
                    .bind(&end_ts)
                    .fetch_one(&state.db.pool)
                    .await?;
                total_requests += reqs;
                total_tokens += tokens;
                total_cost += cost;
                active_tokens = active_tokens.max(distinct_toks);
            }
        } else {
            let mut where_hist = String::new();
            let mut uid_bind = None;
            if let StatsScope::Personal(uid) = scope {
                where_hist.push_str("user_id = ? AND ");
                uid_bind = Some(uid);
            }
            where_hist.push_str(&slices.history_cond("stat_date"));
            let formatted = state.db.format_query(&format!(
                "SELECT CAST(SUM(total_requests) AS BIGINT), CAST(SUM(total_tokens) AS BIGINT), \
                 SUM(total_cost), COUNT(DISTINCT token_id) FILTER (WHERE token_id != -1)::bigint \
                 FROM usage_daily_stats WHERE {where_hist}"
            ));
            let mut q =
                sqlx::query_as::<_, (Option<i64>, Option<i64>, Option<f64>, Option<i64>)>(&formatted);
            if let Some(uid) = uid_bind {
                q = q.bind(uid);
            }
            let (reqs, tokens, cost, active_toks) = q
                .bind(slices.hist_start_date)
                .bind(slices.hist_end_date)
                .fetch_one(&state.db.pool)
                .await?;
            total_requests += reqs.unwrap_or(0);
            total_tokens += tokens.unwrap_or(0);
            total_cost += cost.unwrap_or(0.0);
            active_tokens = active_tokens.max(active_toks.unwrap_or(0));
        }
    }

    // B. 实时及碎片段：COUNT/SUM/DISTINCT 一次扫过 covering 列，避免同区间二次全表聚合
    let (where_who, user_bind) = scope.logs_where_and_user_bind("");
    for r_slice in slices.realtime_slices() {
        let where_rt = format!("{where_who} AND {}", r_slice.sql_cond("created_at"));
        let formatted = state.db.format_query(&format!(
            "SELECT COUNT(*)::bigint, \
             (COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0))::bigint, \
             COALESCE(SUM(cost), 0)::float8, \
             COUNT(DISTINCT token_id) FILTER (WHERE token_id != -1)::bigint \
             FROM logs WHERE {where_rt}"
        ));
        let mut q = sqlx::query_as::<_, (i64, i64, f64, i64)>(&formatted);
        if let Some(uid) = user_bind {
            q = q.bind(uid);
        }
        let (reqs, tokens, cost, distinct_toks) = q
            .bind(&r_slice.start)
            .bind(&r_slice.end)
            .fetch_one(&state.db.pool)
            .await?;
        total_requests += reqs;
        total_tokens += tokens;
        total_cost += cost;
        active_tokens = active_tokens.max(distinct_toks);
    }

    Ok((total_requests, total_tokens, total_cost, active_tokens))
}

/// 同一段 logs 同时拿出按模型合计和全段合计（含去重令牌数），避免当天热表扫两遍。
async fn query_logs_rollup(
    state: &Arc<AppState>,
    scope: crate::relay::usage_stats::StatsScope<'_>,
    slices: &crate::api::date_helper::QueryTimeSlice,
) -> AppResult<(
    std::collections::HashMap<String, (i64, f64, i64)>,
    i64,
    i64,
    f64,
    i64,
)> {
    #[derive(sqlx::FromRow)]
    struct RollupRow {
        model: String,
        count: i64,
        tokens: i64,
        cost: f64,
        active_tokens: i64,
    }

    let mut model_map = std::collections::HashMap::new();
    let mut total_requests = 0i64;
    let mut total_tokens = 0i64;
    let mut total_cost = 0.0f64;
    let mut active_tokens = 0i64;

    let (where_who, user_bind) = scope.logs_where_and_user_bind("");
    for r_slice in slices.realtime_slices() {
        let where_clause = format!("{where_who} AND {}", r_slice.sql_cond("created_at"));
        // 单次扫描 logs 覆盖索引（idx_logs_stat_covering_v5 / idx_logs_user_stat_covering_v5），
        // 在内存 HashAggregate 极小结果集上同时产出按模型汇总与活跃令牌去重数，0 回表、0 重复扫描
        let formatted = state.db.format_query(&format!(
            "WITH base AS ( \
                 SELECT model, token_id, \
                        COUNT(*)::bigint AS count, \
                        (COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0))::bigint AS tokens, \
                        COALESCE(SUM(cost), 0)::float8 AS cost \
                 FROM logs WHERE {where_clause} \
                 GROUP BY model, token_id \
             ) \
             SELECT model, \
                    SUM(count)::bigint AS count, \
                    SUM(tokens)::bigint AS tokens, \
                    SUM(cost)::float8 AS cost, \
                    (SELECT COUNT(DISTINCT token_id) FILTER (WHERE token_id != -1)::bigint FROM base) AS active_tokens \
             FROM base GROUP BY model"
        ));

        let mut q = sqlx::query_as::<_, RollupRow>(&formatted);
        if let Some(uid) = user_bind {
            q = q.bind(uid);
        }
        let rows: Vec<RollupRow> = q
            .bind(&r_slice.start)
            .bind(&r_slice.end)
            .fetch_all(&state.db.pool)
            .await?;

        for row in rows {
            total_requests += row.count;
            total_tokens += row.tokens;
            total_cost += row.cost;
            active_tokens = active_tokens.max(row.active_tokens);
            let entry = model_map.entry(row.model).or_insert((0i64, 0.0f64, 0i64));
            entry.0 += row.count;
            entry.1 += row.cost;
            entry.2 += row.tokens;
        }
    }

    Ok((
        model_map,
        total_requests,
        total_tokens,
        total_cost,
        active_tokens,
    ))
}

/// 按总成本降序（同成本按请求数降序、模型名升序）筛选已使用模型并截取前 30 条。
fn rank_dashboard_models(
    model_map: std::collections::HashMap<String, (i64, f64, i64)>,
) -> Vec<(String, f64, i64, i64)> {
    let mut models: Vec<(String, f64, i64, i64)> = model_map
        .into_iter()
        .filter(|(_, (cnt, _, _))| *cnt > 0)
        .map(|(m, (cnt, c, t))| (m, c, t, cnt))
        .collect();
    models.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.0.cmp(&b.0))
    });
    models.truncate(DASHBOARD_MODEL_STATS_LIMIT);
    models
}

/// 采用 Lambda 增量聚合架构（历史汇总表 + 今日日志表分段合并；团队视角直读 logs）的高性能控制台统计函数
async fn calculate_dashboard_stats(
    state: Arc<AppState>,
    scope: DashboardScope,
    params: DashboardParams,
    tz: chrono_tz::Tz,
) -> AppResult<DashboardStats> {
    use chrono::{Duration, NaiveDate};
    use crate::relay::usage_stats::StatsScope;
    use std::collections::HashMap;

    let is_admin_global = scope.is_admin_global();
    let is_team_scope = scope.as_stats_scope().is_team();
    let bounds = crate::api::date_helper::get_timezone_time_bounds(tz);
    let today_date = bounds.today;
    let today_str = today_date.format("%Y-%m-%d").to_string();
    let yesterday_date = bounds.yesterday;
    let yesterday_str = yesterday_date.format("%Y-%m-%d").to_string();

    let start_naive = crate::api::date_helper::parse_to_naive_date(
        params.start_date.as_deref(),
        NaiveDate::from_ymd_opt(1970, 1, 1).unwrap(),
        tz,
    );
    let end_naive = crate::api::date_helper::parse_to_naive_date(
        params.end_date.as_deref(),
        NaiveDate::from_ymd_opt(9999, 12, 31).unwrap(),
        tz,
    );

    // 趋势跨度硬上限 366 天，防止异常超早 start_date 触发巨型补桶循环与 OOM
    let mut trend_start_date = if params.start_date.is_some() {
        start_naive
    } else {
        today_date - Duration::days(29)
    };
    let trend_end_date = if params.end_date.is_some() {
        end_naive.min(today_date)
    } else {
        today_date
    };
    if trend_end_date > trend_start_date
        && (trend_end_date - trend_start_date) > Duration::days(365)
    {
        trend_start_date = trend_end_date - Duration::days(365);
    }

    let slices = if is_team_scope {
        crate::api::date_helper::calculate_query_slices(
            params.start_date.as_deref().or(Some("1970-01-01")),
            params.end_date.as_deref(),
            tz,
        )
    } else {
        crate::api::date_helper::plan_daily_stats_slices(
            &state.db,
            params.start_date.as_deref().or(Some("1970-01-01")),
            params.end_date.as_deref(),
        )
        .await
        .slices
    };
    let today_slices =
        crate::api::date_helper::calculate_query_slices(Some(&today_str), Some(&today_str), tz);
    let detail_days = crate::api::date_helper::model_detail_days(
        if params.end_date.is_some() {
            Some(end_naive)
        } else {
            None
        },
        today_date,
    );
    let need_today_models = slices.has_today || detail_days.contains(&today_date);
    let hist_only = slices.excluding_today();
    let hist_days: Vec<NaiveDate> = detail_days
        .iter()
        .copied()
        .filter(|d| *d < yesterday_date)
        .collect();
    let archive_trend_end = (yesterday_date - Duration::days(1)).min(trend_end_date);

    // 昨日归档态判断（复用 plan_daily_stats_slices 已核验结果，仅范围未覆盖昨日时再查库）
    let yesterday_archived = if is_team_scope || slices.yesterday_fallback.is_some() {
        false
    } else if slices
        .hist_end_date
        .is_some_and(|hist_end| hist_end >= yesterday_date)
    {
        true
    } else {
        crate::api::date_helper::usage_daily_stat_ready(&state.db, yesterday_date).await
    };
    let yesterday_slices = if yesterday_archived {
        crate::api::date_helper::calculate_query_slices(
            Some(&yesterday_str),
            Some(&yesterday_str),
            tz,
        )
    } else {
        crate::api::date_helper::logs_calendar_day_slice(yesterday_date, tz)
    };
    let need_yesterday_models = detail_days.contains(&yesterday_date);

    let mut date_where = String::new();
    let mut recent_binds = Vec::new();
    if let Some(ref s) = params.start_date {
        crate::api::date_helper::push_timestamptz_bound(
            &mut date_where,
            &mut recent_binds,
            "l.created_at",
            s,
            false,
            tz,
        );
    }
    if let Some(ref e) = params.end_date {
        crate::api::date_helper::push_timestamptz_bound(
            &mut date_where,
            &mut recent_binds,
            "l.created_at",
            e,
            true,
            tz,
        );
    }

    // 1. 今日聚合
    let today_fut = async {
        let stats_scope = scope.as_stats_scope();
        if need_today_models {
            query_logs_rollup(&state, stats_scope, &today_slices).await
        } else {
            let (reqs, tokens, cost, active) =
                query_aggregated_data_helper(&state, stats_scope, &today_slices, tz).await?;
            Ok((HashMap::new(), reqs, tokens, cost, active))
        }
    };

    // 2. 昨日聚合
    let yesterday_fut = async {
        let stats_scope = scope.as_stats_scope();
        if need_yesterday_models && !yesterday_archived {
            query_logs_rollup(&state, stats_scope, &yesterday_slices).await
        } else {
            let (reqs, tokens, cost, active) =
                query_aggregated_data_helper(&state, stats_scope, &yesterday_slices, tz).await?;
            let map = if need_yesterday_models {
                crate::relay::usage_stats::query_model_stats_by_slices_scoped(
                    &state.db,
                    stats_scope,
                    tz,
                    &yesterday_slices,
                )
                .await?
            } else {
                HashMap::new()
            };
            Ok((map, reqs, tokens, cost, active))
        }
    };

    // 3. 基础关系表计数（全局合并为单条 SQL）
    let counts_fut = async {
        if is_admin_global {
            sqlx::query_as::<_, (i64, i64, i64)>(&state.db.format_query(
                "SELECT (SELECT COUNT(*) FROM users)::bigint, \
                        (SELECT COUNT(*) FROM channels)::bigint, \
                        (SELECT COUNT(*) FROM api_tokens)::bigint",
            ))
            .fetch_one(&state.db.pool)
            .await
            .map_err(crate::error::AppError::from)
        } else {
            let tok_cnt = match scope.as_stats_scope() {
                StatsScope::Global => 0,
                StatsScope::TeamAll(team_id) => sqlx::query_scalar::<_, i64>(
                    &state.db.format_query("SELECT COUNT(*) FROM api_tokens WHERE team_id = ?"),
                )
                .bind(team_id)
                .fetch_one(&state.db.pool)
                .await?,
                StatsScope::TeamMember { user_id, team_id } => sqlx::query_scalar::<_, i64>(
                    &state.db.format_query(
                        "SELECT COUNT(*) FROM api_tokens WHERE user_id = ? AND team_id = ?",
                    ),
                )
                .bind(user_id)
                .bind(team_id)
                .fetch_one(&state.db.pool)
                .await?,
                StatsScope::Personal(user_id) => sqlx::query_scalar::<_, i64>(
                    &state.db.format_query(
                        "SELECT COUNT(*) FROM api_tokens WHERE user_id = ? AND COALESCE(team_id, 0) = 0",
                    ),
                )
                .bind(user_id)
                .fetch_one(&state.db.pool)
                .await?,
            };
            Ok((1i64, 0i64, tok_cnt))
        }
    };

    // 4. 最近活动（不选 TOAST 大字段）
    let recent_fut = async {
        const RECENT_LOG_COLS: &str = "l.id, l.user_id, l.channel_id, l.token_id, l.model, \
             l.prompt_tokens, l.completion_tokens, l.cached_tokens, l.cost, l.latency_ms, \
             l.status_code, l.endpoint, l.error_message, l.task_id, l.created_at, \
             COALESCE(u.nickname, u.username) AS user_nickname, u.uid AS user_uid";
        let (recent_who, recent_user_bind) = scope.as_stats_scope().logs_where_and_user_bind("l.");
        let recent_sql = format!(
            "SELECT {RECENT_LOG_COLS} FROM logs l LEFT JOIN users u ON l.user_id = u.id \
             WHERE {recent_who}{date_where} ORDER BY l.created_at DESC LIMIT 15"
        );
        let formatted_recent = state.db.format_query(&recent_sql);
        let mut recent_q = sqlx::query_as::<_, RequestLog>(&formatted_recent);
        if let Some(uid) = recent_user_bind {
            recent_q = recent_q.bind(uid);
        }
        for bind_val in &recent_binds {
            recent_q = recent_q.bind(bind_val);
        }
        let mut logs: Vec<RequestLog> = recent_q.fetch_all(&state.db.pool).await?;
        if !is_admin_global {
            for log in &mut logs {
                crate::api::logs::redact_request_log_for_user(log);
            }
        }
        Ok::<Vec<RequestLog>, crate::error::AppError>(logs)
    };

    // 5. 历史汇总 + 历史模型排行 + 近几日模型明细 + 每日历史趋势
    //    个人/全局走 usage_daily_stats、团队走 logs：统一复用单次日维度扫描并在内存分桶
    let hist_fut = async {
        let hist_only_range = hist_only
            .has_history_days
            .then(|| hist_only.hist_start_date.zip(hist_only.hist_end_date))
            .flatten()
            .filter(|(s, e)| s <= e);
        let detail_hist_range = hist_days
            .first()
            .copied()
            .zip(hist_days.last().copied())
            .filter(|(s, e)| s <= e);
        let trend_hist_range =
            (trend_start_date <= archive_trend_end).then_some((trend_start_date, archive_trend_end));

        let mut union_min: Option<NaiveDate> = None;
        let mut union_max: Option<NaiveDate> = None;
        for (s, e) in [hist_only_range, detail_hist_range, trend_hist_range]
            .into_iter()
            .flatten()
        {
            union_min = Some(union_min.map_or(s, |m| m.min(s)));
            union_max = Some(union_max.map_or(e, |m| m.max(e)));
        }

        let daily_fut = async {
            if let Some((u_start, u_end)) = union_min.zip(union_max) {
                crate::relay::usage_stats::query_model_daily_stats_history_scoped(
                    &state.db,
                    scope.as_stats_scope(),
                    tz,
                    u_start,
                    u_end,
                )
                .await
            } else {
                Ok(HashMap::new())
            }
        };
        let rt_fut = async {
            if hist_only.realtime_slices().is_empty() {
                Ok((HashMap::new(), 0i64, 0i64, 0.0f64, 0i64))
            } else {
                query_logs_rollup(&state, scope.as_stats_scope(), &hist_only).await
            }
        };

        let (by_date, (mut model_map, mut hist_reqs, mut hist_tokens, mut hist_cost, _)) =
            tokio::try_join!(daily_fut, rt_fut)?;

        let fmt_range = |(s, e): (NaiveDate, NaiveDate)| {
            (s.format("%Y-%m-%d").to_string(), e.format("%Y-%m-%d").to_string())
        };
        let hist_str_range = hist_only_range.map(fmt_range);
        let trend_str_range = trend_hist_range.map(fmt_range);
        let hist_day_strs: Vec<String> =
            hist_days.iter().map(|d| d.format("%Y-%m-%d").to_string()).collect();

        let mut stats_by_date: HashMap<String, HashMap<String, (i64, f64, i64)>> = HashMap::new();
        let mut trends_map: HashMap<String, (i64, f64)> = HashMap::new();

        for (d_str, day_models) in by_date {
            let in_hist = hist_str_range.as_ref().is_some_and(|(s, e)| d_str >= *s && d_str <= *e);
            let in_trend = trend_str_range.as_ref().is_some_and(|(s, e)| d_str >= *s && d_str <= *e);
            let in_detail = hist_day_strs.contains(&d_str);

            if in_hist || in_trend {
                let mut day_reqs = 0i64;
                let mut day_cost = 0.0f64;
                for (model, &(cnt, cost, toks)) in &day_models {
                    if in_hist {
                        hist_reqs += cnt;
                        hist_tokens += toks;
                        hist_cost += cost;
                        let entry = model_map.entry(model.clone()).or_insert((0, 0.0, 0));
                        entry.0 += cnt;
                        entry.1 += cost;
                        entry.2 += toks;
                    }
                    day_reqs += cnt;
                    day_cost += cost;
                }
                if in_trend {
                    trends_map.insert(d_str.clone(), (day_reqs, day_cost));
                }
            }
            if in_detail {
                stats_by_date.insert(d_str, day_models);
            }
        }

        Ok::<_, crate::error::AppError>((
            hist_reqs,
            hist_tokens,
            hist_cost,
            model_map,
            stats_by_date,
            trends_map,
        ))
    };

    let (
        (today_model_map, today_requests, today_tokens, today_cost, today_active_tokens),
        (
            yesterday_model_map,
            yesterday_requests,
            yesterday_tokens,
            yesterday_cost,
            yesterday_active_tokens,
        ),
        (total_users, total_channels, total_api_tokens),
        recent_logs,
        (hist_requests, hist_tokens, hist_cost, mut model_map, mut stats_by_date, mut trends_map),
    ) = tokio::try_join!(today_fut, yesterday_fut, counts_fut, recent_fut, hist_fut)?;

    let mut total_requests = hist_requests;
    let mut total_tokens = hist_tokens;
    let mut total_cost = hist_cost;
    if slices.has_today {
        total_requests += today_requests;
        total_tokens += today_tokens;
        total_cost += today_cost;
        for (m, (cnt, c, t)) in &today_model_map {
            let entry = model_map.entry(m.clone()).or_insert((0i64, 0.0f64, 0i64));
            entry.0 += cnt;
            entry.1 += c;
            entry.2 += t;
        }
    }

    // 转换并对模型进行排序（按总花费降序、总请求数降序，最多取前 30 个已使用模型）
    let top_models = rank_dashboard_models(model_map);

    if need_yesterday_models {
        stats_by_date.insert(yesterday_str.clone(), yesterday_model_map);
    }
    if detail_days.contains(&today_date) {
        stats_by_date.insert(today_str.clone(), today_model_map);
    }

    let day_stats_list: Vec<(String, HashMap<String, (i64, f64, i64)>)> = detail_days
        .iter()
        .map(|day| {
            let date_str = day.format("%Y-%m-%d").to_string();
            let day_stats = stats_by_date.remove(&date_str).unwrap_or_default();
            (date_str, day_stats)
        })
        .collect();

    let mut model_stats = Vec::with_capacity(top_models.len());
    for (m_name, m_cost, m_tokens, m_count) in top_models {
        let mut last_three_days = Vec::new();
        for (target_date, day_stats) in &day_stats_list {
            let found = day_stats.get(m_name.as_str());
            last_three_days.push(crate::models::DashboardModelDailyStatInfo {
                date: target_date.clone(),
                count: found.map(|f| f.0).unwrap_or(0),
                total_cost: found.map(|f| f.1).unwrap_or(0.0),
            });
        }
        model_stats.push(ModelStat {
            model: m_name,
            count: m_count,
            total_tokens: Some(m_tokens),
            total_cost: Some(m_cost),
            last_three_days,
        });
    }

    if trend_start_date <= yesterday_date && trend_end_date >= yesterday_date {
        trends_map.insert(yesterday_str.clone(), (yesterday_requests, yesterday_cost));
    }
    if trend_end_date >= today_date {
        trends_map.insert(today_str.clone(), (today_requests, today_cost));
    }

    // 生成顺序完整、无断档的趋势数组
    let mut daily_trends = Vec::new();
    let mut d_iter = trend_start_date;
    while d_iter <= trend_end_date {
        let d_str = d_iter.format("%Y-%m-%d").to_string();
        let val = trends_map.get(&d_str).cloned().unwrap_or((0, 0.0));
        daily_trends.push(crate::models::DashboardDailyTrend {
            date: d_str,
            requests: val.0,
            cost: val.1,
        });
        d_iter += Duration::days(1);
    }

    let stats = DashboardStats {
        total_requests,
        total_tokens,
        total_cost,
        total_users,
        total_channels,
        total_api_tokens,
        today_requests,
        today_tokens,
        today_cost,
        today_active_tokens,
        yesterday_requests,
        yesterday_tokens,
        yesterday_cost,
        yesterday_active_tokens,
        recent_logs,
        model_stats,
        daily_trends,
    };

    Ok(stats)
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]

pub struct ModelStat30d {
    pub model: String,
    pub count: i64,
    pub total_tokens: i64,
    pub total_cost: f64,
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct ModelDailyStat {
    pub date: String,
    pub model: String,
    pub count: i64,
    pub total_cost: f64,
}

pub struct ModelTrendCacheEntry {
    pub response: ModelTrend30dResponse,
    pub timestamp: std::time::Instant,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ModelTrend30dResponse {
    pub top_models: Vec<ModelStat30d>,
    pub daily_data: Vec<ModelDailyStat>,
    /// 当前窗口内有调用记录的模型总数（含合并入 `__other__` 的长尾模型）
    pub total_models: i64,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ModelTrendParams {
    pub days: Option<i64>,
    pub limit: Option<i64>,
    /// 前 N 名之外的模型按日合并为 `__other__`，确保按日汇总等于全站完整消耗。
    pub include_other: Option<bool>,
    /// 手动刷新：跳过缓存，同步重算后写回。
    pub refresh: Option<bool>,
}

const USAGE_TREND_OTHER_MODEL: &str = "__other__";

/// 趋势窗口起点相对今天的回看天数。
/// 未传或非法值保持原接口：`today - 30`。
/// 7 / 30 / 90 为闭区间：最近 7 天、最近 30 天、最近 90 天。
fn trend_lookback_days(days: Option<i64>) -> i64 {
    match days {
        Some(7) => 6,
        Some(30) => 29,
        Some(90) => 89,
        _ => 30,
    }
}

/// 按成本返回的模型数。未传默认 16；共享趋势接口支持传 64 兼顾概览面积图与分布页搜索。
fn trend_model_limit(limit: Option<i64>) -> usize {
    match limit {
        Some(10) => 10,
        Some(15) => 15,
        Some(16) => 16,
        Some(64) => 64,
        _ => 16,
    }
}

async fn calculate_model_stats_30d(
    state: Arc<AppState>,
    scope: DashboardScope,
    tz: chrono_tz::Tz,
    lookback_days: i64,
    model_limit: usize,
    include_other: bool,
) -> AppResult<ModelTrend30dResponse> {
    let stats_scope = scope.as_stats_scope();
    let bounds = crate::api::date_helper::get_timezone_time_bounds(tz);
    let today_date = bounds.today;
    let yesterday_date = bounds.yesterday;
    let trend_start_date = today_date - chrono::Duration::days(lookback_days);
    let today_start_ts = bounds.today_start_ts;

    // 团队视角历史本就按 tz 日桶查 logs，直接覆盖至昨日，避免拆段重复扫表；
    // 个人/全局视角先检查昨日是否已归档入 usage_daily_stats。
    let yesterday_archived = if stats_scope.is_team() || trend_start_date > yesterday_date {
        true
    } else {
        crate::api::date_helper::usage_daily_stat_ready(&state.db, yesterday_date).await
    };
    let hist_end_date = if yesterday_archived {
        yesterday_date
    } else {
        yesterday_date - chrono::Duration::days(1)
    };

    #[derive(Debug, sqlx::FromRow)]
    struct ModelRawToday {
        model: String,
        count: Option<i64>,
        total_tokens: Option<i64>,
        total_cost: Option<f64>,
    }

    let (logs_who, logs_user_bind) = stats_scope.logs_where_and_user_bind("");

    let hist_fut = async {
        if trend_start_date <= hist_end_date {
            crate::relay::usage_stats::query_model_daily_stats_history_scoped(
                &state.db,
                stats_scope,
                tz,
                trend_start_date,
                hist_end_date,
            )
            .await
            .unwrap_or_default()
        } else {
            std::collections::HashMap::new()
        }
    };

    let today_fut = async {
        let sql = state.db.format_query(&format!(
            "SELECT model, COUNT(*)::bigint as count, \
             (COALESCE(SUM(prompt_tokens), 0) + COALESCE(SUM(completion_tokens), 0))::bigint as total_tokens, \
             COALESCE(SUM(cost), 0.0)::float8 as total_cost \
             FROM logs WHERE {logs_who} AND created_at >= ?::timestamptz GROUP BY model"
        ));
        let mut q = sqlx::query_as::<_, ModelRawToday>(&sql);
        if let Some(uid) = logs_user_bind {
            q = q.bind(uid);
        }
        q.bind(&today_start_ts)
            .fetch_all(&state.db.pool)
            .await
            .unwrap_or_default()
    };

    let yesterday_fut = async {
        if yesterday_archived || trend_start_date > yesterday_date {
            std::collections::HashMap::new()
        } else {
            let yesterday_slices =
                crate::api::date_helper::logs_calendar_day_slice(yesterday_date, tz);
            crate::relay::usage_stats::query_model_stats_by_slices_scoped(
                &state.db,
                stats_scope,
                tz,
                &yesterday_slices,
            )
            .await
            .unwrap_or_default()
        }
    };

    // 单次并发扫描历史预聚合表与今日实时热表，在内存一次归并出排行、明细与长尾汇总
    let (mut by_date, today_stats, yesterday_models) =
        tokio::join!(hist_fut, today_fut, yesterday_fut);

    if !yesterday_models.is_empty() {
        let yesterday_str = yesterday_date.format("%Y-%m-%d").to_string();
        let day_map = by_date.entry(yesterday_str).or_default();
        for (model, (count, cost, tokens)) in yesterday_models {
            let entry = day_map.entry(model).or_insert((0, 0.0, 0));
            entry.0 += count;
            entry.1 += cost;
            entry.2 += tokens;
        }
    }

    if !today_stats.is_empty() {
        let today_str = today_date.format("%Y-%m-%d").to_string();
        let day_map = by_date.entry(today_str).or_default();
        for row in today_stats {
            let entry = day_map.entry(row.model).or_insert((0, 0.0, 0));
            entry.0 += row.count.unwrap_or(0);
            entry.1 += row.total_cost.unwrap_or(0.0);
            entry.2 += row.total_tokens.unwrap_or(0);
        }
    }

    let mut merge_map: std::collections::HashMap<String, ModelStat30d> =
        std::collections::HashMap::new();
    for day_models in by_date.values() {
        for (model, &(count, cost, tokens)) in day_models {
            let entry = merge_map
                .entry(model.clone())
                .or_insert_with(|| ModelStat30d {
                    model: model.clone(),
                    count: 0,
                    total_tokens: 0,
                    total_cost: 0.0,
                });
            entry.count += count;
            entry.total_tokens += tokens;
            entry.total_cost += cost;
        }
    }

    let mut all_models: Vec<ModelStat30d> =
        merge_map.into_values().filter(|m| m.count > 0).collect();
    let total_models = all_models.len() as i64;
    all_models.sort_by(|a, b| {
        b.total_cost
            .partial_cmp(&a.total_cost)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.model.cmp(&b.model))
    });

    let top_models: Vec<ModelStat30d> = all_models.into_iter().take(model_limit).collect();
    let top_model_names: std::collections::HashSet<&str> =
        top_models.iter().map(|s| s.model.as_str()).collect();

    let mut sorted_days: Vec<(String, std::collections::HashMap<String, (i64, f64, i64)>)> =
        by_date.into_iter().collect();
    sorted_days.sort_by(|a, b| a.0.cmp(&b.0));

    let mut daily_data = Vec::new();
    if !top_model_names.is_empty() {
        for (date, day_models) in sorted_days {
            let mut other_count = 0i64;
            let mut other_cost = 0.0f64;
            for (model, (count, cost, _)) in day_models {
                if top_model_names.contains(model.as_str()) {
                    if count > 0 || cost.abs() > 0.0 {
                        daily_data.push(ModelDailyStat {
                            date: date.clone(),
                            model,
                            count,
                            total_cost: cost,
                        });
                    }
                } else if include_other {
                    other_count += count;
                    other_cost += cost;
                }
            }
            if include_other && (other_count != 0 || other_cost.abs() > 0.0) {
                daily_data.push(ModelDailyStat {
                    date,
                    model: USAGE_TREND_OTHER_MODEL.to_string(),
                    count: other_count,
                    total_cost: other_cost,
                });
            }
        }
    }

    Ok(ModelTrend30dResponse {
        top_models,
        daily_data,
        total_models,
    })
}

/// 用户端 30 天模型趋势（仅本人或团队空间视角）
pub async fn get_model_stats_30d(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(query): axum::extract::Query<ModelTrendParams>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<ModelTrend30dResponse>> {
    let scope = resolve_user_dashboard_scope(&state, &claims).await?;
    get_model_stats_30d_for_scope(state, query, scope).await
}

/// 管理端 30 天模型趋势（固定全站全局视角，强制校验 `dashboard` 读权限）
pub async fn admin_get_model_stats_30d(
    State(state): State<Arc<AppState>>,
    axum::extract::Query(query): axum::extract::Query<ModelTrendParams>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<ModelTrend30dResponse>> {
    crate::admin_permission::require_admin_view(&state, &claims, "dashboard", "无控制台查看权限")
        .await?;
    get_model_stats_30d_for_scope(state, query, DashboardScope::AdminGlobal).await
}

pub(crate) async fn get_model_stats_30d_for_scope(
    state: Arc<AppState>,
    query: ModelTrendParams,
    scope: DashboardScope,
) -> AppResult<Json<ModelTrend30dResponse>> {
    // 模型趋势自然日统一锁定站点运营时区，与 usage_daily_stats 保持一致
    let tz = crate::api::date_helper::resolve_site_operation_timezone(&state.db).await;

    let bounds = crate::api::date_helper::get_timezone_time_bounds(tz);
    let lookback_days = trend_lookback_days(query.days);
    let model_limit = trend_model_limit(query.limit);
    let include_other = query.include_other.unwrap_or(false);
    let force_refresh = query.refresh.unwrap_or(false);

    let scope_key = match &scope {
        DashboardScope::AdminGlobal => "admin".to_string(),
        DashboardScope::UserOrTeam {
            user_id,
            team_id,
            see_all,
        } => format!("user:{}:{}:{}", user_id, team_id, *see_all as u8),
    };
    let trend_cache_key = format!(
        "trend:{}:{}:{}:{}:{}:{}",
        scope_key,
        tz.name(),
        bounds.today,
        lookback_days,
        model_limit,
        include_other
    );

    // Stale-While-Revalidate：有效期内直接命中返回；过期先秒回旧缓存，后台异步重算更新，消除打开卡菊花
    if !force_refresh {
        if let Some(hit) = state.model_trend_cache.get(&trend_cache_key) {
            if hit.timestamp.elapsed() < DASHBOARD_SWR_TTL {
                return Ok(Json(hit.response.clone()));
            }
            let stale_response = hit.response.clone();
            drop(hit);

            if let Some(mut write_entry) = state.model_trend_cache.get_mut(&trend_cache_key) {
                if write_entry.timestamp.elapsed() >= DASHBOARD_SWR_TTL {
                    let previous_timestamp = write_entry.timestamp;
                    let claim_timestamp = std::time::Instant::now();
                    write_entry.timestamp = claim_timestamp;
                    drop(write_entry);

                    let state_clone = state.clone();
                    let key_clone = trend_cache_key.clone();
                    let scope_clone = scope.clone();
                    tokio::spawn(async move {
                        match calculate_model_stats_30d(
                            state_clone.clone(),
                            scope_clone,
                            tz,
                            lookback_days,
                            model_limit,
                            include_other,
                        )
                        .await
                        {
                            Ok(fresh) => {
                                let newer_landed = state_clone
                                    .model_trend_cache
                                    .get(&key_clone)
                                    .is_some_and(|e| e.timestamp > claim_timestamp);
                                if !newer_landed {
                                    state_clone.model_trend_cache.insert(
                                        key_clone,
                                        ModelTrendCacheEntry {
                                            response: fresh,
                                            timestamp: std::time::Instant::now(),
                                        },
                                    );
                                }
                            }
                            Err(e) => {
                                if let Some(mut failed) =
                                    state_clone.model_trend_cache.get_mut(&key_clone)
                                {
                                    if failed.timestamp == claim_timestamp {
                                        failed.timestamp = previous_timestamp;
                                    }
                                }
                                tracing::warn!(
                                    "❌ [SWR] 后台异步更新模型趋势缓存失败: {:?}, key: {}",
                                    e,
                                    key_clone
                                );
                            }
                        }
                    });
                }
            }

            return Ok(Json(stale_response));
        }
    }

    let response = calculate_model_stats_30d(
        state.clone(),
        scope,
        tz,
        lookback_days,
        model_limit,
        include_other,
    )
    .await?;
    state.model_trend_cache.insert(
        trend_cache_key,
        ModelTrendCacheEntry {
            response: response.clone(),
            timestamp: std::time::Instant::now(),
        },
    );
    Ok(Json(response))
}

#[cfg(test)]
mod tests {
    use super::{
        rank_dashboard_models, trend_lookback_days, trend_model_limit, DASHBOARD_MODEL_STATS_LIMIT,
    };
    use std::collections::HashMap;

    #[test]
    fn rank_dashboard_models_caps_at_top_30_by_cost() {
        let mut map = HashMap::new();
        for i in 1..=35_i64 {
            map.insert(format!("model-{i:02}"), (i, i as f64, i * 10));
        }
        map.insert("unused-high-cost".to_string(), (0, 9999.0, 0));

        let ranked = rank_dashboard_models(map);
        assert_eq!(ranked.len(), DASHBOARD_MODEL_STATS_LIMIT);
        assert_eq!(ranked[0].0, "model-35");
        assert_eq!(ranked[29].0, "model-06");
        assert!(ranked.iter().all(|(m, _, _, cnt)| m != "unused-high-cost" && *cnt > 0));
    }

    #[test]
    fn rank_dashboard_models_returns_all_when_fewer_than_30() {
        let mut map = HashMap::new();
        map.insert("b-model".to_string(), (2, 1.0, 100));
        map.insert("a-model".to_string(), (2, 1.0, 50));
        map.insert("c-model".to_string(), (5, 1.0, 200));
        map.insert("top-model".to_string(), (1, 9.5, 300));
        map.insert("zero-count".to_string(), (0, 5.0, 0));

        let ranked = rank_dashboard_models(map);
        let names: Vec<&str> = ranked.iter().map(|(m, _, _, _)| m.as_str()).collect();
        assert_eq!(names, vec!["top-model", "c-model", "a-model", "b-model"]);
    }

    #[test]
    fn trend_lookback_keeps_default_30_day_offset() {
        assert_eq!(trend_lookback_days(None), 30);
        assert_eq!(trend_lookback_days(Some(30)), 29);
        assert_eq!(trend_lookback_days(Some(15)), 30);
        assert_eq!(trend_lookback_days(Some(7)), 6);
        assert_eq!(trend_lookback_days(Some(90)), 89);
    }

    #[test]
    fn trend_model_limit_defaults_to_twelve() {
        assert_eq!(trend_model_limit(None), 16);
        assert_eq!(trend_model_limit(Some(16)), 16);
        assert_eq!(trend_model_limit(Some(11)), 16);
        assert_eq!(trend_model_limit(Some(10)), 10);
        assert_eq!(trend_model_limit(Some(15)), 15);
        assert_eq!(trend_model_limit(Some(64)), 64);
    }
}
