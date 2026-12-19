/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Dashboard 实时吞吐 API（QPS / RPM / TPM / Task）

use crate::api::dashboard::{resolve_user_dashboard_scope, DashboardScope};
use crate::auth;
use crate::error::AppResult;
use crate::middleware::live_metrics::{snapshot_global, snapshot_tokens, MetricsSnapshot};
use crate::AppState;
use axum::{
    extract::{Extension, State},
    Json,
};
use std::sync::Arc;

#[derive(Debug, serde::Serialize)]
pub struct LiveMetricsResponse {
    /// 展示用指标：admin=全局，user=当前个人或团队空间汇总
    pub metrics: MetricsSnapshot,
    /// 数据范围：global | self
    pub scope: &'static str,
    pub ts: u64,
}

fn now_sec() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub(crate) async fn live_metrics_snapshot_for_scope(
    db: &crate::db::Database,
    scope: &DashboardScope,
) -> MetricsSnapshot {
    let mut snap = match scope {
        DashboardScope::AdminGlobal => snapshot_global(),
        DashboardScope::UserOrTeam {
            user_id,
            team_id,
            see_all,
        } => {
            let token_ids: Vec<i64> = if *team_id > 0 && *see_all {
                sqlx::query_scalar(&db.format_query("SELECT id FROM api_tokens WHERE team_id = ?"))
                    .bind(*team_id)
                    .fetch_all(&db.pool)
                    .await
                    .unwrap_or_default()
            } else if *team_id > 0 {
                sqlx::query_scalar(
                    &db.format_query("SELECT id FROM api_tokens WHERE user_id = ? AND team_id = ?"),
                )
                .bind(user_id)
                .bind(*team_id)
                .fetch_all(&db.pool)
                .await
                .unwrap_or_default()
            } else {
                sqlx::query_scalar(&db.format_query(
                    "SELECT id FROM api_tokens WHERE user_id = ? AND COALESCE(team_id, 0) = 0",
                ))
                .bind(user_id)
                .fetch_all(&db.pool)
                .await
                .unwrap_or_default()
            };
            snapshot_tokens(&token_ids)
        }
    };

    let (where_who, user_bind) = scope.as_stats_scope().logs_where_and_user_bind("");
    let sql = db.format_query(&format!(
        "SELECT COUNT(*)::bigint FROM logs WHERE {where_who} AND is_completed = 0 AND status_code IN (0, 200)"
    ));
    let mut q = sqlx::query_scalar::<_, i64>(&sql);
    if let Some(uid) = user_bind {
        q = q.bind(uid);
    }
    let pending_tasks = q.fetch_one(&db.pool).await.unwrap_or(0);
    snap.pending_tasks = pending_tasks.max(0);
    snap
}

pub(crate) async fn get_live_metrics_for_scope(
    state: &AppState,
    scope: &DashboardScope,
) -> Json<LiveMetricsResponse> {
    let is_global = scope.is_admin_global();
    Json(LiveMetricsResponse {
        metrics: live_metrics_snapshot_for_scope(&state.db, scope).await,
        scope: if is_global { "global" } else { "self" },
        ts: now_sec(),
    })
}

/// GET /api/v1/metrics/live（纯用户端个人或团队空间）
pub async fn get_live_metrics(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<LiveMetricsResponse>> {
    let scope = resolve_user_dashboard_scope(&state, &claims).await?;
    Ok(get_live_metrics_for_scope(&state, &scope).await)
}

/// GET /api/<admin_api_segment>/v1/metrics/live（管理端全站实时指标，校验 `dashboard` 读权限）
pub async fn admin_get_live_metrics(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<LiveMetricsResponse>> {
    crate::admin_permission::require_admin_view(&state, &claims, "dashboard", "无控制台查看权限")
        .await?;
    Ok(get_live_metrics_for_scope(&state, &DashboardScope::AdminGlobal).await)
}
