/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::api::logs::{
    lock_log_admin_view,
    deferred_join_page_sql, fetch_logs_count, fetch_logs_count_and_processing,
    push_admin_log_search_keyword, push_created_at_bound, push_log_action_filter,
    push_log_model_filter, push_log_status_filter, push_user_log_search_keyword,
    request_timedisplay_scoped, resolve_admin_model_filter, resolve_log_pagination,
    resolve_user_filter, user_allow_view_log_details, ResolvedModelFilter, LOGS_MODEL_MID_JOIN,
    LOGS_TEAM_ADMIN_JOINS, LOGS_TEAM_ADMIN_SELECT_COLS, LOGS_TEAM_USER_JOINS,
    LOGS_TEAM_USER_SELECT_COLS, SQL_BILLING_SETTLE_FLAGS,
};
use crate::auth;
use crate::error::{AppError, AppResult};
use crate::models::{
    TaskLog, TaskLogListResponse, TaskLogQuery, UserTaskLog, UserTaskLogListResponse,
    UserTaskLogQuery,
};
use crate::relay::task::sync_single_task;
use crate::time_system::DbTs;
use crate::AppState;
use axum::http::{header, HeaderMap, StatusCode};
use axum::{
    extract::{Extension, Path, Query, State},
    response::{IntoResponse, Response},
    Json,
};
use std::sync::Arc;

#[cfg(feature = "commercial_plugins")]
const MERCHANT_UNSETTLED_SQL: &str = "(l.is_completed = 0 AND (l.merchant_id <> 0 OR EXISTS (SELECT 1 FROM users mu WHERE mu.id = l.user_id AND mu.merchant_id <> 0) OR l.mc_quota_reservation_version <> 0 OR l.mc_image_ref_conflict <> 0 OR COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) OR EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = l.id) OR EXISTS (SELECT 1 FROM mc_profit_events e WHERE e.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = l.id AND o.user_id = l.user_id)))";
#[cfg(not(feature = "commercial_plugins"))]
const MERCHANT_UNSETTLED_SQL: &str = "FALSE";

#[inline]
fn task_base_where(action_type: Option<&str>) -> String {
    match action_type.map(str::trim) {
        Some(t) if t == "聊天" || t.eq_ignore_ascii_case("chat") => {
            " WHERE (l.status_code = 200 OR l.is_completed = 0)"
        }
        _ => " WHERE (l.status_code = 200 OR (l.task_id IS NOT NULL AND l.task_id <> '') OR l.is_completed = 0)",
    }
    .to_string()
}

/// 管理端任务日志 WHERE（支持全量用户、用户等级、模型 MID 与完整关键词；显式携带 `<> ''` 命中部分索引）
fn build_admin_task_log_where(
    query: &TaskLogQuery,
    tz: chrono_tz::Tz,
    resolved_model: Option<&ResolvedModelFilter>,
) -> (String, Vec<String>) {
    let mut where_clause = task_base_where(query.action_type.as_deref());
    let mut binds: Vec<String> = Vec::new();

    if let Some(ref st) = query.status {
        push_log_status_filter(&mut where_clause, st);
    }

    if let Some(ref uid) = query.user_id {
        where_clause.push_str(" AND l.user_id = ?");
        binds.push(uid.clone());
    }

    if let Some(ref group) = query.user_group {
        if !group.is_empty() {
            where_clause.push_str(
                " AND EXISTS (SELECT 1 FROM users xu WHERE xu.id = l.user_id AND xu.user_group = ?)",
            );
            binds.push(group.clone());
        }
    }

    if let Some(ref at) = query.action_type {
        push_log_action_filter(&mut where_clause, &mut binds, at);
    }

    push_log_model_filter(
        &mut where_clause,
        &mut binds,
        query.model.as_deref(),
        resolved_model,
    );

    if let Some(ref s) = query.start_date {
        push_created_at_bound(&mut where_clause, &mut binds, s, false, tz);
    }
    if let Some(ref e) = query.end_date {
        push_created_at_bound(&mut where_clause, &mut binds, e, true, tz);
    }

    if let Some(ref log_id) = query.log_id {
        if !log_id.is_empty() {
            where_clause.push_str(" AND l.log_id <> '' AND l.log_id = ?");
            binds.push(log_id.clone());
        }
    }

    if let Some(ref task_id) = query.task_id {
        if !task_id.is_empty() {
            where_clause.push_str(" AND l.task_id <> '' AND l.task_id = ?");
            binds.push(task_id.clone());
        }
    }

    if let Some(ref token_kid) = query.token_kid {
        if !token_kid.is_empty() {
            where_clause.push_str(
                " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND xt.kid = ?)",
            );
            binds.push(token_kid.clone());
        }
    }

    if let Some(ref keyword) = query.search_keyword {
        push_admin_log_search_keyword(&mut where_clause, &mut binds, keyword);
    }

    (where_clause, binds)
}

/// 纯用户端任务日志 WHERE（强制绑定本人/团队范围，物理不含 user_id/user_group，关键词仅限 log_id/task_id/KID）
fn build_user_task_log_where(
    user_id: &str,
    query: &UserTaskLogQuery,
    tz: chrono_tz::Tz,
    team: Option<&crate::api::user_teams::TeamLogView>,
) -> (String, Vec<String>) {
    let mut where_clause = task_base_where(query.action_type.as_deref());
    let mut binds: Vec<String> = Vec::new();

    if let Some(ref st) = query.status {
        push_log_status_filter(&mut where_clause, st);
        if matches!(st.as_str(), "fail" | "failed") {
            where_clause.push_str(&format!(" AND NOT {MERCHANT_UNSETTLED_SQL}"));
        }
    }

    if let Some(view) = team {
        if view.team_id > 0 && view.see_all {
            where_clause.push_str(" AND l.team_id = CAST(? AS BIGINT)");
            binds.push(view.team_id.to_string());
        } else if view.team_id > 0 {
            where_clause.push_str(" AND l.user_id = ? AND l.team_id = CAST(? AS BIGINT)");
            binds.push(user_id.to_string());
            binds.push(view.team_id.to_string());
        } else {
            where_clause.push_str(" AND l.user_id = ? AND COALESCE(l.team_id, 0) = 0");
            binds.push(user_id.to_string());
        }
    } else {
        where_clause.push_str(" AND l.user_id = ?");
        binds.push(user_id.to_string());
    }

    if let Some(ref at) = query.action_type {
        push_log_action_filter(&mut where_clause, &mut binds, at);
    }

    push_log_model_filter(&mut where_clause, &mut binds, query.model.as_deref(), None);

    if let Some(ref s) = query.start_date {
        push_created_at_bound(&mut where_clause, &mut binds, s, false, tz);
    }
    if let Some(ref e) = query.end_date {
        push_created_at_bound(&mut where_clause, &mut binds, e, true, tz);
    }

    if let Some(ref log_id) = query.log_id {
        if !log_id.is_empty() {
            where_clause.push_str(" AND l.log_id <> '' AND l.log_id = ?");
            binds.push(log_id.clone());
        }
    }

    if let Some(ref task_id) = query.task_id {
        if !task_id.is_empty() {
            where_clause.push_str(" AND l.task_id <> '' AND l.task_id = ?");
            binds.push(task_id.clone());
        }
    }

    if let Some(ref token_kid) = query.token_kid {
        if !token_kid.is_empty() {
            where_clause.push_str(
                " AND EXISTS (SELECT 1 FROM api_tokens xt WHERE xt.id = l.token_id AND xt.kid = ?)",
            );
            binds.push(token_kid.clone());
        }
    }

    if let Some(ref keyword) = query.search_keyword {
        push_user_log_search_keyword(&mut where_clause, &mut binds, keyword);
    }

    (where_clause, binds)
}

const ADMIN_TASK_LIST_JOINS: &str = " LEFT JOIN channels c ON l.channel_id = c.id \
         LEFT JOIN channel_configs cc ON l.channel_config_id = cc.id \
         LEFT JOIN users u ON l.user_id = u.id";

/// 列表可预览类型（与前端预览按钮一致）；仅这些行读 response_content。
fn preview_urls_from_response(raw: &str) -> Vec<String> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(raw) else {
        return Vec::new();
    };
    // 级联 {stage1,stage2} 取产物 stage2，避免扫到 stage1 输入图
    let root = match (v.get("stage1"), v.get("stage2")) {
        (Some(_), Some(s2)) => s2,
        _ => &v,
    };
    // 只回传 http(s)：日志里 base64 已脱敏为占位符，data: 无预览价值且易撑爆分页
    crate::relay::response_formatter::find_urls(root)
        .into_iter()
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .collect()
}

async fn run_task_logs_page_and_count<T>(
    db: &crate::db::Database,
    known_total: Option<i64>,
    page: i64,
    where_clause: &str,
    binds: &[String],
    fetch_rows: impl std::future::Future<Output = Result<Vec<T>, sqlx::Error>>,
) -> AppResult<(i64, Option<i64>, Vec<T>)> {
    if let Some(known) = known_total.filter(|&n| page > 1 && n >= 0) {
        return Ok((known, None, fetch_rows.await?));
    }
    let (agg_res, data_res) = tokio::join!(
        fetch_logs_count_and_processing(db, where_clause, binds),
        fetch_rows
    );
    let (total, processing) = agg_res?;
    Ok((total, Some(processing), data_res?))
}

/// 管理端任务列表（挂载于 admin_routes，校验 logs.tasks 读权限）
pub async fn admin_list_task_logs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<TaskLogQuery>,
) -> AppResult<Json<TaskLogListResponse>> {
    let (page, per_page, offset) = resolve_log_pagination(query.page, query.per_page)?;

    let rate_key = format!("admin_task_logs:{}", claims.sub);
    if !state.rate_limiter.check_heavy_query(&rate_key, 120) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }

    let mut q = query.clone();
    let user_filter_key = q.user_id.as_deref();
    let model_filter_key = q.model.as_deref();

    let (ctx_res, tz_res, resolved_uid_res, resolved_model_res) = tokio::join!(
        crate::admin_permission::load_admin_context(&state, &claims.sub),
        request_timedisplay_scoped(&state.db, true, &claims.sub, &headers),
        async {
            match user_filter_key {
                Some(u) => Ok::<_, sqlx::Error>(Some(resolve_user_filter(&state.db, u).await?)),
                None => Ok(None),
            }
        },
        async {
            match model_filter_key {
                Some(m) => resolve_admin_model_filter(&state.db, m).await,
                None => Ok(None),
            }
        },
    );

    let ctx = ctx_res?;
    if !crate::admin_permission::can_view(&ctx, "logs.tasks") {
        return Err(AppError::Forbidden("无任务列表查看权限".to_string()));
    }
    let tz = tz_res?;
    if let Some(uid) = resolved_uid_res? {
        q.user_id = Some(uid);
    }
    let resolved_model = resolved_model_res?;

    let (where_clause, binds) = build_admin_task_log_where(&q, tz, resolved_model.as_ref());

    // 仅媒体类读 response_content，内存抽 preview_urls 后丢弃大字段（一次查询、不回传正文）
    let data_sql = state.db.format_query(&deferred_join_page_sql(
        &format!(
            "SELECT l.id, l.log_id, l.user_id, COALESCE(l.team_id, 0) AS team_id, l.channel_id, l.model, l.endpoint, \
             l.prompt_tokens, l.completion_tokens, l.cached_tokens, l.cost, l.latency_ms, l.status_code, \
             l.error_message, l.upstream_request_id, \
             CASE WHEN l.action_type IN ('图片','视频','媒体工具','音频','3D') THEN l.response_content ELSE NULL END AS response_content, \
             {SQL_BILLING_SETTLE_FLAGS}, {MERCHANT_UNSETTLED_SQL} AS merchant_unsettled, \
             c.name AS channel_name, c.group_aid AS channel_group_aid, \
             COALESCE(u.nickname, u.username) AS user_nickname, u.uid AS user_uid, \
             NULLIF(btrim(COALESCE(u.admin_remark, '')), '') AS user_admin_remark, \
             l.task_id, l.action_type, cc.yid AS yid, COALESCE(NULLIF(l.model_mid, ''), md.mid) AS mid, l.billing_pid, l.forward_eid, l.is_ha, l.is_completed, l.has_video, \
             COALESCE(l.voucher_count_deduct, 0)::bigint AS voucher_count_deduct, l.created_at{LOGS_TEAM_ADMIN_SELECT_COLS}"
        ),
        &format!("{ADMIN_TASK_LIST_JOINS}{LOGS_TEAM_ADMIN_JOINS}{LOGS_MODEL_MID_JOIN}"),
        &where_clause,
        per_page,
        offset,
    ));

    let fetch_rows = async {
        let mut dq = sqlx::query_as::<_, TaskLog>(&data_sql);
        for v in &binds {
            dq = dq.bind(v);
        }
        dq.fetch_all(&state.db.pool).await
    };
    let (total, processing_count, mut data) = run_task_logs_page_and_count(
        &state.db,
        query.known_total,
        page,
        &where_clause,
        &binds,
        fetch_rows,
    )
    .await?;

    for log in &mut data {
        if let Some(raw) = log.response_content.take() {
            log.preview_urls = preview_urls_from_response(&raw);
        }
    }

    let (allowed, _, guard) = lock_log_admin_view(&state, &claims, "logs.tasks").await?;
    if !allowed { return Err(AppError::Forbidden("无任务列表查看权限".into())); }
    if let Some(tx) = guard { tx.commit().await?; }
    Ok(Json(TaskLogListResponse {
        data,
        total,
        processing_count,
        allow_details: true,
    }))
}

/// 纯用户端任务列表（白名单 UserTaskLog，个人模式 0 JOIN、未完成任务不读 TOAST response_content）
pub async fn user_list_task_logs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<UserTaskLogQuery>,
) -> AppResult<Json<UserTaskLogListResponse>> {
    let (page, per_page, offset) = resolve_log_pagination(query.page, query.per_page)?;

    let rate_key = format!("user_task_logs:{}", claims.sub);
    if !state.rate_limiter.check_heavy_query(&rate_key, 60) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }

    // 前置并发：个人时区 + 团队视图 + 详情查看开关，压缩为 1 轮 RTT
    let (tz_res, team_res, allow_details_res) = tokio::join!(
        request_timedisplay_scoped(&state.db, false, &claims.sub, &headers),
        crate::api::user_teams::log_view_for_claims(&state, &claims),
        user_allow_view_log_details(&state.db, &claims.sub),
    );
    let tz = tz_res?;
    let team_view = team_res?;
    let allow_details = allow_details_res?;

    let (where_clause, binds) =
        build_user_task_log_where(&claims.sub, &query, tz, Some(&team_view));

    let need_user_join = team_view.team_id > 0;
    let (user_cols, joins) = if need_user_join {
        (
            format!(
                ", COALESCE(u.nickname, u.username) AS user_nickname, u.uid AS user_uid{LOGS_TEAM_USER_SELECT_COLS}"
            ),
            format!(" LEFT JOIN users u ON l.user_id = u.id{LOGS_TEAM_USER_JOINS}"),
        )
    } else {
        (String::new(), String::new())
    };

    let upstream_model_sql = crate::api::logs::SQL_UPSTREAM_MODEL_EXPR;
    // 用户端仅已完成媒体任务读取 response_content（避免未完成级联 S1 暴露，同时跳过 TOAST 解压）
    let data_sql = state.db.format_query(&deferred_join_page_sql(
        &format!(
            "SELECT l.id, l.log_id, l.user_id, COALESCE(l.team_id, 0) AS team_id, l.model, l.endpoint, \
             l.prompt_tokens, l.completion_tokens, l.cached_tokens, l.cost, l.latency_ms, l.status_code, \
             l.error_message, \
             CASE WHEN l.is_completed = 1 AND l.status_code <> 200 AND l.error_message IS NOT NULL THEN {upstream_model_sql} ELSE NULL END AS upstream_model, \
             CASE WHEN l.is_completed = 1 AND l.action_type IN ('图片','视频','媒体工具','音频','3D') THEN l.response_content ELSE NULL END AS response_content, \
             {SQL_BILLING_SETTLE_FLAGS}, \
             l.task_id, l.action_type, l.is_completed, l.has_video, \
             COALESCE(l.voucher_count_deduct, 0)::bigint AS voucher_count_deduct, l.created_at{user_cols}"
        ),
        &joins,
        &where_clause,
        per_page,
        offset,
    ));

    let fetch_rows = async {
        let mut dq = sqlx::query_as::<_, UserTaskLog>(&data_sql);
        for v in &binds {
            dq = dq.bind(v);
        }
        dq.fetch_all(&state.db.pool).await
    };
    let (total, processing_count, mut data) = run_task_logs_page_and_count(
        &state.db,
        query.known_total,
        page,
        &where_clause,
        &binds,
        fetch_rows,
    )
    .await?;

    for log in &mut data {
        let upstream_model = log.upstream_model.take();
        if let Some(raw) = log.response_content.take() {
            if log.is_completed == 1 {
                log.preview_urls = preview_urls_from_response(&raw);
            }
        }
        crate::relay::proxy::sanitize_user_log_error_field(
            log.is_completed,
            &mut log.status_code,
            false,
            &log.model,
            upstream_model.as_deref(),
            &mut log.error_message,
        );
    }

    Ok(Json(UserTaskLogListResponse {
        data,
        total,
        processing_count,
        allow_details,
    }))
}

/// 管理端手动同步单个任务日志状态（挂载于 admin_routes，写权限由 admin_write_middleware 校验 logs.tasks）
pub async fn admin_sync_task_log(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(log_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let id: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM logs WHERE log_id <> '' AND log_id = ?"),
    )
    .bind(&log_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(id) = id else {
        return Err(AppError::BadRequest("日志记录不存在".to_string()));
    };

    #[cfg(feature = "commercial_plugins")]
    if merchant_task_evidence(&state, id).await? {
        let mut tx = state.db.pool.begin().await?;
        crate::admin_permission::lock_plugin_permission(&mut tx, &claims.sub, "plugin:merchant_center", true).await?;
        tx.commit().await?;
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = &claims;
    match sync_single_task(&state, id, true).await {
        Ok(msg) => Ok(Json(serde_json::json!({ "message": msg }))),
        Err(e) => Err(AppError::UpstreamError(e.to_string())),
    }
}

/// 用户端同步任务提示脱敏（统一英文提示）：屏蔽级联阶段二（S2）与上游终态原始诊断信息
fn sanitize_user_sync_message(msg: String) -> String {
    if msg.starts_with("S2 失败") {
        "Task execution failed".to_string()
    } else if msg.starts_with("上游终态失败") || msg == "失败已退费" {
        "Task failed and refunded".to_string()
    } else if msg.contains("阶段二") || msg.starts_with("S2 ") {
        "Status synced; task is still processing".to_string()
    } else if msg.contains("重提") {
        "Too many requests, please try again later".to_string()
    } else {
        match msg.as_str() {
            "已完成" => "Completed".to_string(),
            "处理中" | "任务仍在处理中" => "Task is still processing".to_string(),
            "受理中" => "Task accepted and queued".to_string(),
            "成功已计费" => "Completed and billed".to_string(),
            _ => {
                let mut sc = 502;
                let formatted =
                    crate::relay::proxy::format_user_error_text(&msg, false, "", None, &mut sc);
                #[cfg(feature = "commercial_plugins")]
                let replace_enabled =
                    crate::api::plugins::error_mapping::is_relay_replace_enabled();
                #[cfg(not(feature = "commercial_plugins"))]
                let replace_enabled = false;
                if formatted == "生成失败" && !replace_enabled {
                    "Generation failed".to_string()
                } else {
                    formatted
                }
            }
        }
    }
}

/// 用户端手动同步本人任务日志状态（严格归属校验 + 阶段二与上游错误脱敏）
pub async fn user_sync_task_log(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(log_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let row: Option<(i64, String)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT id, user_id FROM logs WHERE log_id <> '' AND log_id = ?"),
    )
    .bind(&log_id)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some((id, owner_id)) = row else {
        return Err(AppError::BadRequest("日志记录不存在".to_string()));
    };

    if owner_id != claims.sub {
        return Err(AppError::Forbidden("无权操作此记录".to_string()));
    }

    match sync_single_task(&state, id, true).await {
        Ok(msg) => Ok(Json(
            serde_json::json!({ "message": sanitize_user_sync_message(msg) }),
        )),
        Err(_) => Err(AppError::UpstreamError(
            "Failed to sync task status, please try again later".to_string(),
        )),
    }
}

const TASK_EXPORT_LIMIT: i64 = 100_000;

#[derive(sqlx::FromRow)]
struct ExportRow {
    id: i64,
    user_id: String,
    model: String,
    prompt_tokens: i64,
    completion_tokens: i64,
    cached_tokens: i64,
    cost: f64,
    latency_ms: i64,
    status_code: i64,
    action_type: Option<String>,
    task_id: Option<String>,
    billing_detail: Option<String>,
    created_at: DbTs,
    user_nickname: Option<String>,
    user_uid: Option<String>,
}

/// 管理端任务列表 CSV 导出（挂载于 admin_routes，校验 logs.tasks 读权限）
pub async fn admin_export_task_logs(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<TaskLogQuery>,
) -> Result<Response, AppError> {
    let (_, super_admin, guard) = lock_log_admin_view(&state, &claims, "logs.tasks").await?;
    if !super_admin { return Err(AppError::Forbidden("仅超级管理员可导出数据".to_string())); }
    if let Some(tx) = guard { tx.commit().await?; }

    let mut q = query.clone();
    let user_filter_key = q.user_id.as_deref();
    let model_filter_key = q.model.as_deref();

    let (ctx_res, tz_res, resolved_uid_res, resolved_model_res) = tokio::join!(
        crate::admin_permission::load_admin_context(&state, &claims.sub),
        request_timedisplay_scoped(&state.db, true, &claims.sub, &headers),
        async {
            match user_filter_key {
                Some(u) => Ok::<_, sqlx::Error>(Some(resolve_user_filter(&state.db, u).await?)),
                None => Ok(None),
            }
        },
        async {
            match model_filter_key {
                Some(m) => resolve_admin_model_filter(&state.db, m).await,
                None => Ok(None),
            }
        },
    );

    let ctx = ctx_res?;
    if !crate::admin_permission::can_view(&ctx, "logs.tasks") {
        return Err(AppError::Forbidden("无任务列表查看权限".to_string()));
    }
    let tz = tz_res?;
    if let Some(uid) = resolved_uid_res? {
        q.user_id = Some(uid);
    }
    let resolved_model = resolved_model_res?;

    let (where_clause, binds) = build_admin_task_log_where(&q, tz, resolved_model.as_ref());
    let total = fetch_logs_count(&state.db, &where_clause, &binds).await?;

    if total > TASK_EXPORT_LIMIT {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": format!("当前筛选条件下共 {} 条数据，超出单次导出上限 {} 条，请缩小时间范围或增加筛选条件后重试", total, TASK_EXPORT_LIMIT)
            })),
        )
            .into_response());
    }

    let data_sql = state.db.format_query(&format!(
        "SELECT l.id, l.user_id, l.model, l.prompt_tokens, l.completion_tokens, l.cached_tokens, \
         l.cost, l.latency_ms, l.status_code, l.action_type, l.task_id, \
         l.billing_detail, l.created_at, \
         COALESCE(u.nickname, u.username) as user_nickname, u.uid as user_uid \
         FROM logs l LEFT JOIN users u ON l.user_id = u.id \
         {where_clause} ORDER BY l.created_at DESC LIMIT {TASK_EXPORT_LIMIT}"
    ));

    let rows: Vec<ExportRow> = {
        let mut q = sqlx::query_as(&data_sql);
        for v in &binds {
            q = q.bind(v);
        }
        q.fetch_all(&state.db.pool).await?
    };

    let mut csv = String::from("\u{FEFF}ID,用户ID,用户UID,用户昵称,模型,类型,任务ID,输入Tokens,输出Tokens,缓存Tokens,费用,耗时(ms),状态码,计费明细,时间\n");
    for r in &rows {
        let formatted_time = crate::api::logs::format_db_time(&r.created_at);
        let esc = crate::api::logs::csv_escape;
        csv.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            r.id,
            esc(&r.user_id),
            esc(r.user_uid.as_deref().unwrap_or("-")),
            esc(r.user_nickname.as_deref().unwrap_or("-")),
            esc(&r.model),
            esc(r.action_type.as_deref().unwrap_or("-")),
            esc(r.task_id.as_deref().unwrap_or("-")),
            r.prompt_tokens,
            r.completion_tokens,
            r.cached_tokens,
            crate::money::format_clean_money(r.cost),
            r.latency_ms,
            r.status_code,
            esc(r.billing_detail.as_deref().unwrap_or("")),
            esc(&formatted_time),
        ));
    }

    let (_, super_admin, guard) = lock_log_admin_view(&state, &claims, "logs.tasks").await?;
    if !super_admin { return Err(AppError::Forbidden("仅超级管理员可导出数据".to_string())); }
    if let Some(tx) = guard { tx.commit().await?; }
    let filename = format!(
        "task_logs_{}.csv",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    );
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/csv; charset=utf-8")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", filename),
        )
        .body(axum::body::Body::from(csv))
        .unwrap())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) struct MerchantVolcCancel<'a> {
    pub log_id: i64, pub user_id: &'a str, pub task_id: &'a str, pub channel_id: i64,
    pub channel_config_id: Option<i64>, pub token_id: Option<i64>, pub cost: f64, pub gift: f64,
    pub actor_id: &'a str, pub upstream_task_id: &'a str, pub upstream_url: &'a str, pub plugin_tag: &'a str,
    pub target: Option<(&'a str, &'a str)>,
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn merchant_task_evidence(state: &AppState, id: i64) -> AppResult<bool> {
    sqlx::query_scalar("SELECT l.merchant_id <> 0 OR COALESCE(u.merchant_id, 0) <> 0 OR (l.mc_quota_reservation_version <> 0 OR l.mc_image_ref_conflict <> 0) OR COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) OR EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = l.id) OR EXISTS (SELECT 1 FROM mc_profit_events e WHERE e.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = l.id) OR EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = l.id AND o.user_id = l.user_id) FROM logs l LEFT JOIN users u ON u.id = l.user_id WHERE l.id = $1")
        .bind(id).fetch_optional(&state.db.pool).await?.ok_or_else(|| AppError::Conflict("任务记录已改变，请刷新后重试".into()))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn cancel_merchant_volc_task(state: &Arc<AppState>, input: MerchantVolcCancel<'_>) -> AppResult<()> {
    let MerchantVolcCancel { log_id: id, user_id, task_id, channel_id, channel_config_id: log_cfg_id, token_id: token_id_opt, cost: pre_deduction, gift: pre_deduct_gift, actor_id, upstream_task_id, upstream_url, plugin_tag, target } = input;
    let merchant_evidence = true;
    let failure_meta = crate::relay::task::SettleFailureMeta {
        cost: pre_deduction, pre_deduct_gift, user_id: &user_id, token_id: token_id_opt,
        channel_id: Some(channel_id), channel_config_id: log_cfg_id, task_identity: None, team_id: 0,
    };
    #[cfg(feature = "commercial_plugins")]
    let mut failure_meta = failure_meta;
    #[cfg(feature = "commercial_plugins")]
    let merchant_identity: Option<(i64, String, String, String)> = if merchant_evidence {
        let row: Option<(i64, Option<i64>, String, String, String, i64)> = sqlx::query_as("SELECT l.merchant_id, u.merchant_id, COALESCE(l.billing_features, ''), COALESCE(l.model, ''), COALESCE(l.model_mid, ''), COALESCE(l.team_id, 0) FROM logs l LEFT JOIN users u ON u.id = l.user_id WHERE l.id = $1 AND l.user_id = $2 AND l.task_id = $3 AND l.channel_id = $4 AND l.channel_config_id IS NOT DISTINCT FROM $5 AND l.token_id IS NOT DISTINCT FROM $6 AND l.cost = $7 AND l.pre_deduct_gift = $8 AND l.status_code = 200 AND l.is_completed = 0")
            .bind(id).bind(&user_id).bind(&task_id).bind(channel_id).bind(log_cfg_id).bind(token_id_opt).bind(pre_deduction).bind(pre_deduct_gift).fetch_optional(&state.db.pool).await?;
        let Some((merchant_id, Some(owner), features, model, mid, team_id)) = row else { return Err(AppError::Conflict("商户任务身份无法确认，请核对".into())); };
        let json: serde_json::Value = serde_json::from_str(&features).map_err(|_| AppError::Conflict("商户计费快照无效，请核对".into()))?;
        if merchant_id <= 0 || owner != merchant_id || team_id != 0 || crate::relay::proxy::frozen_merchant_snapshot(&json, merchant_id).ok().flatten().is_none()
            || crate::relay::proxy::validate_merchant_prepayment(pre_deduction, pre_deduct_gift).is_err() {
            return Err(AppError::Conflict("商户任务身份或冻结凭证无效，请核对".into()));
        }
        Some((merchant_id, features, model, mid))
    } else { None };
    #[cfg(feature = "commercial_plugins")]
    if let Some((_, _, model, mid)) = merchant_identity.as_ref() {
        failure_meta.task_identity = Some((&task_id, model, mid));
        let existing: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id = $1)").bind(id).fetch_one(&state.db.pool).await?;
        if existing {
            if !crate::relay::task::execute_volc_cancel_refund(&state, id, &failure_meta).await {
                return Err(AppError::Conflict("取消凭证或退款状态无法确认，请核对".into()));
            }
            return Ok(());
        }
    }

    let (url, api_key) = target.ok_or_else(|| AppError::Conflict("缺少已核验的原取消目标".into()))?;

    #[cfg(feature = "commercial_plugins")]
    let claim_token = if let Some((merchant_id, features, model, mid)) = merchant_identity.as_ref() {
        let mut tx = state.db.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 AND task_id = $4 AND channel_id = $5 AND channel_config_id IS NOT DISTINCT FROM $6 AND token_id IS NOT DISTINCT FROM $7 AND cost = $8 AND pre_deduct_gift = $9 AND COALESCE(billing_features, '') = $10 AND COALESCE(model, '') = $11 AND COALESCE(model_mid, '') = $12 AND status_code = 200 AND is_completed = 0 AND COALESCE(team_id, 0) = 0 AND COALESCE(plugin_tag, '') = $13 AND COALESCE(upstream_url, '') = $14 AND billing_detail ILIKE '%冻结%' FOR UPDATE")
            .bind(id).bind(&user_id).bind(merchant_id).bind(&task_id).bind(channel_id).bind(log_cfg_id).bind(token_id_opt).bind(pre_deduction).bind(pre_deduct_gift).bind(features).bind(model).bind(mid).bind(plugin_tag).bind(upstream_url).fetch_optional(&mut *tx).await?;
        if locked.is_none() { return Err(AppError::Conflict("商户任务状态已改变，请核对".into())); }
        let polling: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_task_poll_claims WHERE log_id = $1)")
            .bind(id).fetch_one(&mut *tx).await?;
        if polling { return Err(AppError::Conflict("商户轮询结果尚未核对，请稍后处理".into())); }
        let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE").bind(&user_id).fetch_optional(&mut *tx).await?;
        if owner != Some(*merchant_id) { return Err(AppError::Conflict("商户任务归属已改变，请核对".into())); }
        if user_id != actor_id { crate::admin_permission::lock_plugin_permission(&mut tx, actor_id, "plugin:merchant_center", true).await?; }
        let token = uuid::Uuid::new_v4();
        let claimed: Option<uuid::Uuid> = sqlx::query_scalar("INSERT INTO mc_volc_cancel_claims (log_id, claim_token) VALUES ($1, $2) ON CONFLICT (log_id) DO NOTHING RETURNING claim_token")
            .bind(id).bind(token).fetch_optional(&mut *tx).await?;
        if claimed.is_none() { return Err(AppError::Conflict("取消请求已提交或结果待核对".into())); }
        let encrypted = crate::relay::task::freeze_cancel_target(state, token, id, user_id, *merchant_id,
            channel_id, log_cfg_id, upstream_task_id, url, api_key)?;
        use sha2::{Digest, Sha256};
        sqlx::query("INSERT INTO mc_task_poll_attempts (attempt_id,log_id,merchant_id,user_id,gateway_task_id,upstream_task_id,model_mid,channel_id,channel_config_id,stage,source,snapshot_sha256,encrypted_plan) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,0,'cancel_check',$10,$11)")
            .bind(token).bind(id).bind(merchant_id).bind(user_id).bind(task_id).bind(upstream_task_id).bind(mid)
            .bind(channel_id).bind(log_cfg_id).bind(hex::encode(Sha256::digest(encrypted.as_bytes()))).bind(encrypted)
            .execute(&mut *tx).await?;
        tx.commit().await?;
        Some(token)
    } else { None };

    tracing::info!(
        "[CancelTaskLog] user={}, log_id={}, task_id={}, url={}",
        user_id,
        id,
        task_id,
        url
    );

    let request = state
        .http_client
        .delete(url)
        .bearer_auth(api_key)
        .timeout(std::time::Duration::from_secs(15))
        .build();
    let request = match request {
        Ok(request) => request,
        Err(_) => {
            // build() never entered the transport. Releasing exactly our claim
            // is safe only with an immutable not_sent audit in the same tx.
            if let Some(claim) = claim_token {
                let mut tx = state.db.pool.begin().await?;
                sqlx::query("SELECT id FROM logs WHERE id = $1 FOR UPDATE").bind(id).execute(&mut *tx).await?;
                sqlx::query("INSERT INTO mc_volc_cancel_attempt_results (log_id,claim_token,outcome,evidence) VALUES ($1,$2,'not_sent','request_build_failed')")
                    .bind(id).bind(claim).execute(&mut *tx).await?;
                sqlx::query("DELETE FROM mc_volc_cancel_claims WHERE log_id = $1 AND claim_token = $2 AND NOT EXISTS (SELECT 1 FROM mc_volc_cancel_receipts WHERE log_id = $1)")
                    .bind(id).bind(claim).execute(&mut *tx).await?;
                tx.commit().await?;
            }
            return Err(AppError::UpstreamError("取消请求未发送，请核对渠道配置".into()));
        }
    };
    let resp = match state.http_client.execute(request).await {
        Ok(response) => response,
        Err(_) => {
            if let Some(claim) = claim_token {
                sqlx::query("INSERT INTO mc_volc_cancel_attempt_results (log_id,claim_token,outcome,evidence) VALUES ($1,$2,'unknown','transport_outcome_unknown') ON CONFLICT (claim_token) DO NOTHING")
                    .bind(id).bind(claim).execute(&state.db.pool).await?;
            }
            return Err(AppError::Conflict("取消是否受理未知，保留领取；仅可核对，禁止重发".into()));
        }
    };

    let status = resp.status().as_u16();
    if !resp.status().is_success() {
        if let Some(claim) = claim_token {
            // HTTP failure does not establish non-acceptance of DELETE.
            sqlx::query("INSERT INTO mc_volc_cancel_attempt_results (log_id,claim_token,outcome,evidence) VALUES ($1,$2,'unknown',$3) ON CONFLICT (claim_token) DO NOTHING")
                .bind(id).bind(claim).bind(format!("cancel_http_outcome_unknown:{status}"))
                .execute(&state.db.pool).await?;
        }
    }
    if merchant_evidence && status == 404 {
        return Err(AppError::Conflict("上游取消结果无法确认，请核对任务状态".into()));
    }
    if !resp.status().is_success() && status != 404 {
        let err_body = resp.text().await.unwrap_or_default();
        tracing::warn!(
            "[CancelTaskLog] 上游返回错误 status={}, body={}",
            status,
            err_body
        );
        let detail = serde_json::from_str::<serde_json::Value>(&err_body)
            .ok()
            .and_then(|v| {
                v.pointer("/error/message")
                    .or(v.get("message"))
                    .and_then(|m| m.as_str())
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| format!("上游返回错误状态码: {}", status));
        return Err(AppError::UpstreamError(detail));
    }

    #[cfg(feature = "commercial_plugins")]
    if let Some((merchant_id, features, model, mid)) = merchant_identity.as_ref() {
        let mut tx = state.db.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        let locked: Option<i64> = sqlx::query_scalar("SELECT id FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 AND task_id = $4 AND channel_id = $5 AND channel_config_id IS NOT DISTINCT FROM $6 AND token_id IS NOT DISTINCT FROM $7 AND cost = $8 AND pre_deduct_gift = $9 AND COALESCE(billing_features, '') = $10 AND COALESCE(model, '') = $11 AND COALESCE(model_mid, '') = $12 AND status_code = 200 AND is_completed = 0 AND COALESCE(team_id, 0) = 0 AND COALESCE(plugin_tag, '') = $13 AND COALESCE(upstream_url, '') = $14 AND billing_detail ILIKE '%冻结%' FOR UPDATE")
            .bind(id).bind(&user_id).bind(merchant_id).bind(&task_id).bind(channel_id).bind(log_cfg_id).bind(token_id_opt).bind(pre_deduction).bind(pre_deduct_gift).bind(features).bind(model).bind(mid).bind(plugin_tag).bind(upstream_url).fetch_optional(&mut *tx).await?;
        if locked.is_none() { return Err(AppError::Conflict("取消结果已返回，但任务状态改变，请核对".into())); }
        let owner: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE").bind(&user_id).fetch_optional(&mut *tx).await?;
        if owner != Some(*merchant_id) { return Err(AppError::Conflict("取消结果已返回，但商户归属改变，请核对".into())); }
        let valid_claim: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM mc_volc_cancel_claims WHERE log_id = $1 AND claim_token = $2)")
            .bind(id).bind(claim_token).fetch_one(&mut *tx).await?;
        if !valid_claim { return Err(AppError::Conflict("取消提交凭证已改变，请核对".into())); }
        sqlx::query("INSERT INTO mc_volc_cancel_receipts (log_id, merchant_id, user_id, task_id, model, model_mid, channel_id, channel_config_id, token_id, cost, pre_deduct_gift, billing_features) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) ON CONFLICT (log_id) DO NOTHING")
            .bind(id).bind(merchant_id).bind(&user_id).bind(&task_id).bind(model).bind(mid).bind(channel_id).bind(log_cfg_id).bind(token_id_opt).bind(pre_deduction).bind(pre_deduct_gift).bind(features).execute(&mut *tx).await?;
        tx.commit().await?;
        if !crate::relay::task::execute_volc_cancel_refund(&state, id, &failure_meta).await {
            return Err(AppError::Conflict("退款未完成，请刷新任务状态后重试".into()));
        }
        return Ok(());
    }
    Err(AppError::Conflict("商户取消状态无法确认，请核对".into()))
}

async fn execute_cancel_task(
    state: &Arc<AppState>,
    id: i64,
    task_id: &str,
    actor_id: &str,
) -> AppResult<Json<serde_json::Value>> {
    if task_id.is_empty() {
        return Err(AppError::BadRequest(
            "此记录无关联任务ID，不支持取消操作".to_string(),
        ));
    }

    #[cfg(feature = "plugin_comfyui")]
    {
        if crate::api::plugins::comfyui_bridge::cancel_video(state, task_id, id).await? {
            return Ok(Json(serde_json::json!({
                "message": "任务已取消，预扣费已退回"
            })));
        }
    }

    crate::relay::native::cancel_volcengine_video_by_log_id(state, id, true, actor_id).await?;

    Ok(Json(
        serde_json::json!({ "message": "任务已取消，预扣费已退回" }),
    ))
}

/// 管理端取消未完成的异步视频任务（挂载于 admin_routes，写权限由 admin_write_middleware 校验 logs.tasks）
pub async fn admin_cancel_task_log(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(log_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let row: Option<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, COALESCE(task_id, '') FROM logs WHERE log_id <> '' AND log_id = ?",
    ))
    .bind(&log_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((id, task_id)) = row else {
        return Err(AppError::BadRequest("日志记录不存在".to_string()));
    };

    #[cfg(feature = "commercial_plugins")]
    if merchant_task_evidence(&state, id).await? {
        let mut tx = state.db.pool.begin().await?;
        crate::admin_permission::lock_plugin_permission(&mut tx, &claims.sub, "plugin:merchant_center", true).await?;
        tx.commit().await?;
    }
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = &claims;
    execute_cancel_task(&state, id, &task_id, &claims.sub).await
}

/// 用户端取消任务错误脱敏（统一英文提示）：物理拦截上游真实 URL/任务 ID/厂商名与内部渠道文案
fn sanitize_user_cancel_error(err: AppError) -> AppError {
    match err {
        AppError::UpstreamError(_) => AppError::UpstreamError(
            "Failed to cancel task, please try again later".to_string(),
        ),
        AppError::BadRequest(msg) => {
            let safe = if msg.contains("火山方舟") || msg.contains("无关联任务ID") {
                "This task does not support cancellation".to_string()
            } else if msg.contains("画质增强") || msg.contains("已开始生成") {
                "Task is already in progress and cannot be cancelled".to_string()
            } else if msg.contains("已完成或已取消") || msg.contains("已生成完成") {
                "Task is already completed or cancelled".to_string()
            } else if msg.contains("提交至上游") {
                "Task is being submitted, please try again later".to_string()
            } else if msg.contains("处于终态") {
                "Task has already ended, please wait for automatic settlement".to_string()
            } else if msg.contains("渠道") || msg.contains("上游任务ID") {
                "Task cannot be cancelled at this time".to_string()
            } else {
                let redacted = crate::relay::proxy::redact_user_error_message(&msg);
                if redacted == "生成失败" {
                    "Failed to cancel task, please try again later".to_string()
                } else {
                    redacted
                }
            };
            AppError::BadRequest(safe)
        }
        other => other,
    }
}

/// 用户端取消本人未完成的异步视频任务（严格校验 owner_id == claims.sub，并对错误脱敏）
pub async fn user_cancel_task_log(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(log_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let row: Option<(i64, String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, user_id, COALESCE(task_id, '') FROM logs WHERE log_id <> '' AND log_id = ?",
    ))
    .bind(&log_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((id, user_id, task_id)) = row else {
        return Err(AppError::BadRequest("日志记录不存在".to_string()));
    };

    if user_id != claims.sub {
        return Err(AppError::Forbidden("无权操作此记录".to_string()));
    }

    execute_cancel_task(&state, id, &task_id, &claims.sub)
        .await
        .map_err(sanitize_user_cancel_error)
}

/// 管理员手动结束超过 1 小时仍未完成的异步任务并原路退回预扣费（仅挂载于 admin_routes）
pub async fn admin_terminate_task_log(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(log_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let row: Option<(i64, i64, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, COALESCE(is_completed, 0), \
                EXTRACT(EPOCH FROM (CURRENT_TIMESTAMP - created_at))::bigint \
         FROM logs WHERE log_id <> '' AND log_id = ?",
    ))
    .bind(&log_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((id, is_completed, age_secs)) = row else {
        return Err(AppError::BadRequest("日志记录不存在".to_string()));
    };

    if is_completed == 1 {
        return Err(AppError::BadRequest("任务已结束，无需重复操作".to_string()));
    }
    if age_secs < 3600 {
        return Err(AppError::BadRequest("未满 1 小时，暂不可强制结束".to_string()));
    }

    #[cfg(feature = "commercial_plugins")]
    let merchant = {
        let merchant = merchant_task_evidence(&state, id).await?;
        if merchant {
            let mut tx = state.db.pool.begin().await?;
            crate::admin_permission::lock_plugin_permission(&mut tx, &claims.sub, "plugin:merchant_center", true).await?;
            tx.commit().await?;
        }
        merchant
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let _ = &claims;
    #[cfg(not(feature = "commercial_plugins"))]
    let merchant = false;

    // 商户只允许查询原任务并按终态结算，强制同步可能重提级联二阶段。
    match sync_single_task(&state, id, !merchant).await.as_deref() {
        Ok("成功已计费" | "已完成") => {
            return Ok(Json(serde_json::json!({
                "message": "任务已完成，已同步状态"
            })));
        }
        Ok("失败已退费") => {
            return Ok(Json(serde_json::json!({
                "message": "任务已结束，预扣费已退回"
            })));
        }
        _ if merchant => {
            return Err(AppError::Conflict("商户任务终态或退款凭证待核对".into()));
        }
        Ok(s) if s.starts_with("上游终态失败:") || s.starts_with("S2 失败:") => {
            return Ok(Json(serde_json::json!({ "message": "任务已结束，预扣费已退回" })));
        }
        Ok(sync_msg @ ("阶段二正在提交中，请稍候"
        | "S2 提交中"
        | "S2 后处理中"
        | "已触发阶段二重新提交，请稍后刷新查看结果"
        | "异步任务切渠重提交中，请稍候"
        | "异步失败，切换子渠重提中"
        | "产物域名违规，切换子渠重生成中")) => {
            return Err(AppError::BadRequest(format!(
                "任务正在后台处理中（{}），暂不可强制结束，请稍后再试",
                sync_msg
            )));
        }
        _ => {}
    }

    let committed = crate::relay::task::settle_forced_failure(&state, id, "Task timed out", 499).await;
    if !committed {
        return Err(AppError::Conflict("退款未提交，请刷新任务状态后重试".into()));
    }

    Ok(Json(serde_json::json!({
        "message": "任务已结束，预扣费已退回"
    })))
}

#[derive(Debug, Default, serde::Deserialize, Clone)]
pub struct ApiScopedTaskLogQuery {
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub kid: Option<String>,
    pub token_kid: Option<String>,
    pub action_type: Option<String>,
    pub model: Option<String>,
    pub status: Option<String>,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub log_id: Option<String>,
    pub task_id: Option<String>,
    pub known_total: Option<i64>,
}

pub(crate) fn build_scoped_api_task_log_where(
    owner: crate::api::logs::ScopedApiLogOwner<'_>,
    query: &ApiScopedTaskLogQuery,
    tz: chrono_tz::Tz,
) -> (String, Vec<String>) {
    let mut where_clause = task_base_where(query.action_type.as_deref());
    let mut binds: Vec<String> = Vec::new();
    crate::api::logs::push_scoped_api_log_owner_where(
        &mut where_clause,
        &mut binds,
        owner,
        query.kid.as_deref(),
        query.token_kid.as_deref(),
    );

    if let Some(ref st) = query.status {
        push_log_status_filter(&mut where_clause, st);
    }
    if let Some(ref at) = query.action_type {
        push_log_action_filter(&mut where_clause, &mut binds, at);
    }
    push_log_model_filter(&mut where_clause, &mut binds, query.model.as_deref(), None);

    if let Some(ref s) = query.start_date {
        push_created_at_bound(&mut where_clause, &mut binds, s, false, tz);
    }
    if let Some(ref e) = query.end_date {
        push_created_at_bound(&mut where_clause, &mut binds, e, true, tz);
    }
    if let Some(ref log_id) = query.log_id {
        if !log_id.trim().is_empty() {
            where_clause.push_str(" AND l.log_id <> '' AND l.log_id = ?");
            binds.push(log_id.trim().to_string());
        }
    }
    if let Some(ref task_id) = query.task_id {
        if !task_id.trim().is_empty() {
            where_clause.push_str(" AND l.task_id <> '' AND l.task_id = ?");
            binds.push(task_id.trim().to_string());
        }
    }

    (where_clause, binds)
}

pub(crate) async fn query_scoped_api_task_logs(
    state: &AppState,
    owner: crate::api::logs::ScopedApiLogOwner<'_>,
    query: &ApiScopedTaskLogQuery,
) -> AppResult<serde_json::Value> {
    let (page, per_page, offset) = resolve_log_pagination(query.page, query.per_page)?;
    let (tz, show_tz) =
        crate::api::plugins::site_advanced_api::load_site_time_format_ctx(&state.db).await;
    let (where_clause, binds) = build_scoped_api_task_log_where(owner, query, tz);

    let upstream_model_sql = crate::api::logs::SQL_UPSTREAM_MODEL_EXPR;
    let data_sql = state.db.format_query(&deferred_join_page_sql(
        &format!(
            "SELECT l.id, l.log_id, l.user_id, l.model, l.endpoint, \
             l.prompt_tokens, l.completion_tokens, l.cached_tokens, l.cost, l.latency_ms, l.status_code, \
             l.error_message, \
             CASE WHEN l.is_completed = 1 AND l.status_code <> 200 AND l.error_message IS NOT NULL THEN {upstream_model_sql} ELSE NULL END AS upstream_model, \
             CASE WHEN l.is_completed = 1 AND l.action_type IN ('图片','视频','媒体工具','音频','3D') THEN l.response_content ELSE NULL END AS response_content, \
             {SQL_BILLING_SETTLE_FLAGS}, \
             t.name AS token_name, t.kid AS token_kid, \
             l.task_id, l.action_type, l.is_completed, l.has_video, \
             COALESCE(l.voucher_count_deduct, 0)::bigint AS voucher_count_deduct, l.created_at"
        ),
        " LEFT JOIN api_tokens t ON l.token_id = t.id",
        &where_clause,
        per_page,
        offset,
    ));

    let fetch_rows = async {
        let mut dq = sqlx::query_as::<_, UserTaskLog>(&data_sql);
        for v in &binds {
            dq = dq.bind(v);
        }
        dq.fetch_all(&state.db.pool).await
    };
    let (total, mut rows) = match query.known_total.filter(|&n| page > 1 && n >= 0) {
        Some(known) => (known, fetch_rows.await?),
        None => {
            let (total_res, data_res) =
                tokio::join!(fetch_logs_count(&state.db, &where_clause, &binds), fetch_rows);
            (total_res?, data_res?)
        }
    };

    let mut data = Vec::with_capacity(rows.len());
    for log in &mut rows {
        let upstream_model = log.upstream_model.take();
        let completed_flag = log.is_completed;
        if let Some(raw) = log.response_content.take() {
            if completed_flag == 1 {
                log.preview_urls = preview_urls_from_response(&raw);
            }
        }
        crate::relay::proxy::sanitize_user_log_error_field(
            completed_flag,
            &mut log.status_code,
            false,
            &log.model,
            upstream_model.as_deref(),
            &mut log.error_message,
        );
        log.created_at = DbTs::new(
            crate::api::plugins::site_advanced_api::format_raw_ts_for_site(
                log.created_at.as_str(),
                tz,
                show_tz,
            ),
        );
        let mut val = serde_json::to_value(&*log)
            .map_err(|e| AppError::Internal(format!("序列化任务日志响应失败: {e}")))?;
        if let Some(obj) = val.as_object_mut() {
            obj.remove("id");
            obj.remove("user_id");
            obj.insert("is_completed".to_string(), serde_json::json!(completed_flag));
        }
        data.push(val);
    }

    Ok(serde_json::json!({
        "data": data,
        "total": total.max(0),
        "page": page,
        "per_page": per_page,
    }))
}

#[cfg(test)]
mod tests {
    use super::{
        build_admin_task_log_where, build_user_task_log_where, sanitize_user_cancel_error,
        sanitize_user_sync_message,
    };
    use crate::error::AppError;
    use crate::models::{TaskLogQuery, UserTaskLogQuery};

    fn empty_admin_query() -> TaskLogQuery {
        TaskLogQuery {
            page: None,
            per_page: None,
            user_id: None,
            user_group: None,
            action_type: None,
            model: None,
            start_date: None,
            end_date: None,
            log_id: None,
            task_id: None,
            token_kid: None,
            search_keyword: None,
            status: None,
            known_total: None,
        }
    }

    fn empty_user_query() -> UserTaskLogQuery {
        UserTaskLogQuery {
            page: None,
            per_page: None,
            action_type: None,
            model: None,
            start_date: None,
            end_date: None,
            log_id: None,
            task_id: None,
            token_kid: None,
            search_keyword: None,
            status: None,
            known_total: None,
        }
    }

    #[test]
    fn admin_task_where_supports_user_group_and_partial_indexes() {
        let mut q = empty_admin_query();
        q.user_group = Some("vip".to_string());
        q.log_id = Some("log_abc".to_string());
        q.task_id = Some("cgt-123".to_string());

        let (sql, binds) = build_admin_task_log_where(&q, chrono_tz::UTC, None);
        assert!(sql.contains("xu.user_group = ?"));
        assert!(sql.contains("l.log_id <> '' AND l.log_id = ?"));
        assert!(sql.contains("l.task_id <> '' AND l.task_id = ?"));
        assert_eq!(binds, vec!["vip", "log_abc", "cgt-123"]);
    }

    #[test]
    fn user_task_where_locks_owner_and_blocks_channel_side_channels() {
        let mut q = empty_user_query();
        q.search_keyword = Some("1234".to_string()); // 4 位数字不得触碰 channels.group_aid

        let (sql, binds) = build_user_task_log_where("user-42", &q, chrono_tz::UTC, None);
        assert!(sql.contains("AND l.user_id = ?"));
        assert!(!sql.contains("channels"));
        assert!(!sql.contains("channel_configs"));
        assert!(!sql.contains("upstream_request_id"));
        assert_eq!(binds, vec!["user-42", "1234", "1234"]);
    }

    #[test]
    fn user_sync_and_cancel_sanitize_internal_upstream_and_cascade_details() {
        assert_eq!(
            sanitize_user_sync_message("上游终态失败: InvalidApiKey at https://ark.cn-beijing.volces.com/api/v3".into()),
            "Task failed and refunded"
        );
        assert_eq!(
            sanitize_user_sync_message("S2 提交中".into()),
            "Status synced; task is still processing"
        );
        assert_eq!(
            sanitize_user_sync_message("S2 后处理中".into()),
            "Status synced; task is still processing"
        );
        assert_eq!(
            sanitize_user_sync_message("S2 失败: CosBucket error".into()),
            "Task execution failed"
        );
        assert_eq!(
            sanitize_user_sync_message("距上次重提不足 30 秒，请稍后再试".into()),
            "Too many requests, please try again later"
        );
        assert_eq!(
            sanitize_user_sync_message("成功已计费".into()),
            "Completed and billed"
        );

        let up_err = sanitize_user_cancel_error(AppError::UpstreamError(
            "请求上游失败: error sending request for url (https://ark.cn-beijing.volces.com/api/v3/contents/generations/tasks/cgt-real-999)".into(),
        ));
        match up_err {
            AppError::UpstreamError(m) => {
                assert_eq!(m, "Failed to cancel task, please try again later");
                assert!(!m.contains("volces"));
                assert!(!m.contains("cgt-real-999"));
            }
            other => panic!("unexpected error variant: {:?}", other),
        }

        match sanitize_user_cancel_error(AppError::BadRequest(
            "此任务不支持取消操作，仅火山方舟视频任务可取消".into(),
        )) {
            AppError::BadRequest(m) => {
                assert_eq!(m, "This task does not support cancellation");
            }
            other => panic!("unexpected error variant: {:?}", other),
        }

        match sanitize_user_cancel_error(AppError::BadRequest(
            "任务已进入画质增强阶段，无法取消".into(),
        )) {
            AppError::BadRequest(m) => {
                assert_eq!(m, "Task is already in progress and cannot be cancelled");
            }
            other => panic!("unexpected error variant: {:?}", other),
        }

        match sanitize_user_cancel_error(AppError::BadRequest(
            "任务对应的渠道不存在或已被删除".into(),
        )) {
            AppError::BadRequest(m) => {
                assert_eq!(m, "Task cannot be cancelled at this time");
            }
            other => panic!("unexpected error variant: {:?}", other),
        }
    }

    #[test]
    fn test_scoped_api_task_log_where_enforces_token_isolation() {
        let q = super::ApiScopedTaskLogQuery {
            kid: Some("other_kid".to_string()),
            task_id: Some("cgt-123".to_string()),
            ..Default::default()
        };
        let (sql, binds) = super::build_scoped_api_task_log_where(
            crate::api::logs::ScopedApiLogOwner::SingleToken {
                user_id: "u2",
                token_id: 88,
            },
            &q,
            chrono_tz::Asia::Shanghai,
        );
        assert!(sql.contains("l.token_id = CAST(? AS BIGINT)"));
        assert!(!sql.contains("xt.kid"));
        assert_eq!(binds, vec!["u2", "88", "cgt-123"]);
    }

    #[test]
    fn test_chat_task_log_where_omits_task_id_for_covering_index() {
        for at in ["chat", "聊天", " Chat "] {
            let mut admin_q: super::TaskLogQuery = serde_json::from_str("{}").unwrap();
            admin_q.action_type = Some(at.to_string());
            let mut user_q: super::UserTaskLogQuery = serde_json::from_str("{}").unwrap();
            user_q.action_type = Some(at.to_string());
            let api_q = super::ApiScopedTaskLogQuery {
                action_type: Some(at.to_string()),
                ..Default::default()
            };
            let owner = crate::api::logs::ScopedApiLogOwner::SingleToken { user_id: "u1", token_id: 1 };
            assert!(!super::build_admin_task_log_where(&admin_q, chrono_tz::Asia::Shanghai, None).0.contains("l.task_id"));
            assert!(!super::build_user_task_log_where("u1", &user_q, chrono_tz::Asia::Shanghai, None).0.contains("l.task_id"));
            assert!(!super::build_scoped_api_task_log_where(owner, &api_q, chrono_tz::Asia::Shanghai).0.contains("l.task_id"));
        }
        for at in [Some("video"), None] {
            assert!(super::task_base_where(at).contains("l.task_id IS NOT NULL AND l.task_id <> ''"));
        }
    }
}
