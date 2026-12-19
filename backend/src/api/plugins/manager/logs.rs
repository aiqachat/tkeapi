/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 插件调用日志与数据生命周期管理：通用日志分页检索与各插件专属日志过期自动分批清理。

use crate::{
    auth,
    error::{AppError, AppResult},
    time_system::DbTs,
    AppState,
};
use axum::{
    extract::{Extension, Path, State},
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const PLUGIN_LOG_RETENTION_KEY: &str = "plugin_log_retention_days";
pub const DEFAULT_PLUGIN_LOG_RETENTION_DAYS: i32 = 60;

#[derive(Serialize, sqlx::FromRow)]
pub struct PluginApiLog {
    pub id: i64,
    pub user_id: String,
    pub plugin_name: String,
    pub api_endpoint: String,
    pub request_payload: Option<String>,
    pub response_payload: Option<String>,
    pub status_code: Option<i64>,
    pub source: String,
    pub created_at: DbTs,
}

#[derive(Deserialize)]
pub struct LogQuery {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub source: Option<String>,
    pub keyword: Option<String>,
    pub status: Option<String>,
}

#[derive(Deserialize)]
pub struct PluginLogRetentionReq {
    pub retention_days: i32,
}

/// 读取插件日志保留天数（天；0 表示永久保留；未配置默认 60 天）
pub async fn load_plugin_log_retention_days(state: &AppState, plugin_name: &str) -> i32 {
    let row: Option<(String,)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT config_value FROM plugin_configs WHERE plugin_name = ? AND config_key = ?",
        ),
    )
    .bind(plugin_name)
    .bind(PLUGIN_LOG_RETENTION_KEY)
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or(None);

    row.and_then(|(v,)| v.parse::<i32>().ok())
        .unwrap_or(DEFAULT_PLUGIN_LOG_RETENTION_DAYS)
}

/// 保存插件日志保留天数
pub async fn save_plugin_log_retention_days(
    state: &AppState,
    plugin_name: &str,
    days: i32,
) -> Result<(), sqlx::Error> {
    let clamped = days.clamp(0, 365);
    super::upsert_config(state, plugin_name, PLUGIN_LOG_RETENTION_KEY, &clamped.to_string()).await
}

/// 管理员：获取插件 API 日志
pub(crate) async fn get_plugin_api_logs(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    axum::extract::Query(query): axum::extract::Query<LogQuery>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_view(&state, &claims, &name).await?;

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;

    // 动态拼接过滤条件
    let mut where_clause = "WHERE plugin_name = $1".to_string();
    let mut param_idx = 2u32;

    let source_filter = query.source.as_deref().unwrap_or("").to_string();
    if !source_filter.is_empty() {
        where_clause.push_str(&format!(" AND source = ${}", param_idx));
        param_idx += 1;
    }

    let status_filter = query.status.as_deref().unwrap_or("").trim().to_lowercase();
    if status_filter == "success" {
        where_clause.push_str(" AND (status_code >= 200 AND status_code < 300)");
    } else if status_filter == "failed" {
        where_clause
            .push_str(" AND (status_code IS NULL OR status_code < 200 OR status_code >= 300)");
    }

    let keyword = query.keyword.as_deref().unwrap_or("").to_string();
    if !keyword.is_empty() {
        where_clause.push_str(&format!(
            " AND (api_endpoint ILIKE ${p} OR user_id ILIKE ${p} OR user_id IN (SELECT id FROM users WHERE uid ILIKE ${p} OR username ILIKE ${p}))",
            p = param_idx
        ));
        param_idx += 1;
    }

    // 构造 count 查询
    let count_sql = format!("SELECT COUNT(*) FROM plugin_api_logs {}", where_clause);
    let mut count_q = sqlx::query_scalar::<_, i64>(&count_sql).bind(&name);
    if !source_filter.is_empty() {
        count_q = count_q.bind(&source_filter);
    }
    if !keyword.is_empty() {
        count_q = count_q.bind(format!("%{}%", keyword));
    }
    let total: i64 = count_q.fetch_one(&state.db.pool).await?;

    // 构造数据查询
    let data_sql = format!(
        "SELECT * FROM plugin_api_logs {} ORDER BY id DESC LIMIT ${} OFFSET ${}",
        where_clause,
        param_idx,
        param_idx + 1
    );
    let mut data_q = sqlx::query_as::<_, PluginApiLog>(&data_sql).bind(&name);
    if !source_filter.is_empty() {
        data_q = data_q.bind(&source_filter);
    }
    if !keyword.is_empty() {
        data_q = data_q.bind(format!("%{}%", keyword));
    }
    let logs: Vec<PluginApiLog> = data_q
        .bind(page_size)
        .bind(offset)
        .fetch_all(&state.db.pool)
        .await?;

    // 构建 user_id -> uid/username 映射
    let user_ids: Vec<String> = logs
        .iter()
        .map(|a| a.user_id.clone())
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let mut uid_map = serde_json::Map::new();
    for uid_chunk in user_ids.chunks(50) {
        let placeholders = uid_chunk.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let sql = state.db.format_query(&format!(
            "SELECT id, uid, username FROM users WHERE id IN ({})",
            placeholders
        ));
        let mut q = sqlx::query_as::<_, (String, String, String)>(&sql);
        for id in uid_chunk {
            q = q.bind(id);
        }
        if let Ok(rows) = q.fetch_all(&state.db.pool).await {
            for (id, uid, username) in rows {
                uid_map.insert(id, serde_json::json!({"uid": uid, "username": username}));
            }
        }
    }

    Ok(Json(serde_json::json!({
        "logs": logs,
        "total": total,
        "page": page,
        "page_size": page_size,
        "uid_map": serde_json::Value::Object(uid_map)
    })))
}

/// 管理员：获取插件日志保留天数设置
pub(crate) async fn get_plugin_log_retention(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_view(&state, &claims, &name).await?;
    let days = load_plugin_log_retention_days(&state, &name).await;
    Ok(Json(serde_json::json!({ "retention_days": days })))
}

/// 管理员：保存插件日志保留天数设置
pub(crate) async fn save_plugin_log_retention(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(req): Json<PluginLogRetentionReq>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_edit(&state, &claims, &name).await?;
    save_plugin_log_retention_days(&state, &name, req.retention_days)
        .await
        .map_err(|e| AppError::Internal(format!("保存失败: {}", e)))?;
    Ok(Json(serde_json::json!({
        "message": "已保存",
        "retention_days": req.retention_days.clamp(0, 365)
    })))
}

/// 辅助：按 created_at（及可选附加过滤条件）分批删除单表过期行（每批 2000 条，杜绝长事务锁表）
pub async fn delete_batch_by_created_at(
    state: &AppState,
    table: &str,
    pk: &str,
    days: i32,
    extra_where: Option<&str>,
) -> i64 {
    let mut total = 0i64;
    let extra = extra_where
        .filter(|s| !s.trim().is_empty())
        .map(|s| format!(" AND ({s})"))
        .unwrap_or_default();
    let preserve_pending_audit = if table == "content_security_logs" {
        "AND (t.comfyui_relay_log_id IS NULL OR NOT EXISTS (
            SELECT 1 FROM logs l WHERE l.id = t.comfyui_relay_log_id AND l.is_completed = 0
        ))"
    } else {
        ""
    };
    let sql = state.db.format_query(&format!(
        "DELETE FROM {table} WHERE {pk} IN (
            SELECT t.{pk} FROM {table} t
            WHERE t.created_at < CURRENT_TIMESTAMP - (? * INTERVAL '1 day')
            {preserve_pending_audit}{extra}
            LIMIT 2000
        )"
    ));
    loop {
        match sqlx::query(&sql)
            .bind(days as f64)
            .execute(&state.db.pool)
            .await
        {
            Ok(res) => {
                let rows = res.rows_affected() as i64;
                total += rows;
                if rows < 2000 {
                    break;
                }
                tokio::task::yield_now().await;
            }
            Err(e) => {
                tracing::warn!("[PluginLogCleanup] 清理表 {table} 失败: {:?}", e);
                break;
            }
        }
    }
    total
}

/// 辅助：清理通过 log_id 关联 logs 表的插件日志关联表（只删子表关联行，绝不删除 logs 主表）
pub async fn delete_batch_joined_logs(state: &AppState, table: &str, days: i32) -> i64 {
    let mut total = 0i64;
    let sql = state.db.format_query(&format!(
        "DELETE FROM {table} WHERE log_id IN (
            SELECT t.log_id FROM {table} t
            JOIN logs l ON l.id = t.log_id
            WHERE l.created_at < CURRENT_TIMESTAMP - (? * INTERVAL '1 day')
            LIMIT 2000
        )"
    ));
    loop {
        match sqlx::query(&sql)
            .bind(days as f64)
            .execute(&state.db.pool)
            .await
        {
            Ok(res) => {
                let rows = res.rows_affected() as i64;
                total += rows;
                if rows < 2000 {
                    break;
                }
                tokio::task::yield_now().await;
            }
            Err(e) => {
                tracing::warn!("[PluginLogCleanup] 清理关联表 {table} 失败: {:?}", e);
                break;
            }
        }
    }
    // 顺带清理原 logs 已不存在的孤立关联行
    let _ = sqlx::query(&format!(
        "DELETE FROM {table} WHERE log_id IN (
            SELECT t.log_id FROM {table} t
            LEFT JOIN logs l ON l.id = t.log_id
            WHERE l.id IS NULL
            LIMIT 2000
        )"
    ))
    .execute(&state.db.pool)
    .await;

    total
}

pub(crate) async fn cleanup_comfyui_queue(state: &AppState, days: i32) -> i64 {
    let sql = state.db.format_query(
        "WITH candidates AS MATERIALIZED (SELECT q.id FROM comfyui_request_queue q \
         WHERE q.status IN ('succeeded', 'failed', 'cancelled', 'timeout') AND q.created_at < CURRENT_TIMESTAMP - (? * INTERVAL '1 day') \
         AND ((q.log_id IS NULL AND q.mc_submit_started = 0 AND (NOT EXISTS (SELECT 1 FROM comfyui_jobs j WHERE j.queue_id = q.id) OR \
             (EXISTS (SELECT 1 FROM comfyui_jobs j JOIN logs l ON l.id = j.log_id WHERE j.queue_id = q.id AND l.is_completed <> 0 FOR SHARE OF l SKIP LOCKED) \
              AND NOT EXISTS (SELECT 1 FROM comfyui_jobs j LEFT JOIN logs l ON l.id = j.log_id WHERE j.queue_id = q.id AND (l.id IS NULL OR l.is_completed = 0))))) \
           OR (q.log_id IS NOT NULL AND EXISTS (SELECT 1 FROM logs l WHERE l.id = q.log_id AND l.is_completed <> 0 FOR SHARE SKIP LOCKED)) \
           OR (q.log_id IS NULL AND q.mc_submit_started <> 0 \
             AND EXISTS (SELECT 1 FROM comfyui_jobs j JOIN logs l ON l.id = j.log_id WHERE j.queue_id = q.id AND l.is_completed <> 0 FOR SHARE OF l SKIP LOCKED) \
             AND NOT EXISTS (SELECT 1 FROM comfyui_jobs j LEFT JOIN logs l ON l.id = j.log_id WHERE j.queue_id = q.id AND (l.id IS NULL OR l.is_completed = 0)))) \
         LIMIT 2000 FOR UPDATE OF q SKIP LOCKED) \
         DELETE FROM comfyui_request_queue q USING candidates c WHERE q.id = c.id",
    );
    let mut total = 0;
    loop {
        match sqlx::query(&sql).bind(days as f64).execute(&state.db.pool).await {
            Ok(result) => { let n = result.rows_affected() as i64; total += n; if n < 2000 { break; } tokio::task::yield_now().await; }
            Err(e) => { tracing::warn!("[PluginLogCleanup] 清理 comfyui_request_queue 失败: {:?}", e); break; }
        }
    }
    total
}

pub(crate) async fn cleanup_comfyui_jobs(state: &AppState, days: i32) -> i64 {
    let sql = state.db.format_query(
        "WITH candidates AS MATERIALIZED (SELECT j.log_id FROM comfyui_jobs j JOIN logs l ON l.id = j.log_id JOIN users u ON u.id = l.user_id \
         WHERE l.created_at < CURRENT_TIMESTAMP - (? * INTERVAL '1 day') AND (l.is_completed <> 0 OR \
           (l.merchant_id = 0 AND u.merchant_id = 0 AND l.mc_quota_reservation_version = 0 AND l.mc_image_ref_conflict = 0 AND NOT COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) \
            AND NOT EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = l.id) \
            AND NOT EXISTS (SELECT 1 FROM mc_profit_events e WHERE e.source_log_id = l.id) \
            AND NOT EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = l.id) AND NOT EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = l.id AND o.user_id = l.user_id) \
            AND NOT EXISTS (SELECT 1 FROM comfyui_request_queue q WHERE (q.id = j.queue_id OR q.log_id = j.log_id) AND q.mc_submit_started <> 0))) \
         LIMIT 2000 FOR UPDATE OF j, l SKIP LOCKED FOR SHARE OF u SKIP LOCKED) \
         DELETE FROM comfyui_jobs j USING candidates c WHERE j.log_id = c.log_id",
    );
    let mut total = 0;
    loop {
        match sqlx::query(&sql).bind(days as f64).execute(&state.db.pool).await {
            Ok(result) => { let n = result.rows_affected() as i64; total += n; if n < 2000 { break; } tokio::task::yield_now().await; }
            Err(e) => { tracing::warn!("[PluginLogCleanup] 清理 comfyui_jobs 失败: {:?}", e); break; }
        }
    }
    let _ = sqlx::query("DELETE FROM comfyui_jobs j WHERE j.log_id IN (SELECT t.log_id FROM comfyui_jobs t LEFT JOIN logs l ON l.id = t.log_id WHERE l.id IS NULL AND NOT EXISTS (SELECT 1 FROM comfyui_request_queue q WHERE (q.id = t.queue_id OR q.log_id = t.log_id) AND (q.mc_submit_started <> 0 OR q.log_id IS NOT NULL)) LIMIT 2000)")
        .execute(&state.db.pool).await;
    total
}

/// 分批清理各插件专属日志（严禁删除 logs 核心表及业务关联表）
pub async fn cleanup_expired_plugin_logs(state: &AppState) {
    tracing::info!("[PluginLogCleanup] 开始检查并清理各插件过期日志...");

    // 1. 清理 plugin_api_logs（通用接口日志与上游转发转换日志）
    // 精确收集写入 plugin_api_logs 的命名空间，避免在日志大表上执行全表 DISTINCT 扫描
    let mut plugin_names: Vec<String> = sqlx::query_scalar::<_, String>("SELECT name FROM plugins")
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();

    plugin_names.push("uar:convert".to_string());
    plugin_names.push("uar:download".to_string());
    plugin_names.push("upstream_asset_relay".to_string());

    for ns in plugin_names {
        let lookup_ns = if ns.starts_with("uar:") {
            "upstream_asset_relay"
        } else {
            ns.as_str()
        };
        let days = load_plugin_log_retention_days(state, lookup_ns).await;
        if days <= 0 {
            continue;
        }

        let mut deleted_total = 0i64;
        let delete_sql = state.db.format_query(
            "DELETE FROM plugin_api_logs WHERE id IN (
                SELECT id FROM plugin_api_logs
                WHERE plugin_name = ? AND created_at < CURRENT_TIMESTAMP - (? * INTERVAL '1 day')
                LIMIT 2000
            )",
        );
        loop {
            match sqlx::query(&delete_sql)
                .bind(&ns)
                .bind(days as f64)
                .execute(&state.db.pool)
                .await
            {
                Ok(res) => {
                    let rows = res.rows_affected() as i64;
                    deleted_total += rows;
                    if rows < 2000 {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
                Err(e) => {
                    tracing::warn!(
                        "[PluginLogCleanup] 清理 plugin_api_logs ({ns}) 失败: {:?}",
                        e
                    );
                    break;
                }
            }
        }
        if deleted_total > 0 {
            tracing::info!(
                "[PluginLogCleanup] 成功清理 plugin_api_logs [{ns}] 过期记录共 {deleted_total} 条 (保留 {days} 天)"
            );
        }
    }

    // 2. 高可用插件使用日志（只删 ha_usage_logs，严禁触碰 logs 表）
    let ha_days = load_plugin_log_retention_days(state, "high_availability_channel").await;
    if ha_days > 0 {
        let n = delete_batch_by_created_at(state, "ha_usage_logs", "log_id", ha_days, None).await;
        if n > 0 {
            tracing::info!(
                "[PluginLogCleanup] 成功清理 ha_usage_logs 过期记录共 {n} 条 (保留 {ha_days} 天)"
            );
        }
    }

    // 3. 内容安全审核任务日志
    let cs_days = load_plugin_log_retention_days(state, "content_security").await;
    if cs_days > 0 {
        let n =
            delete_batch_by_created_at(state, "content_security_logs", "id", cs_days, None).await;
        if n > 0 {
            tracing::info!("[PluginLogCleanup] 成功清理 content_security_logs 过期记录共 {n} 条 (保留 {cs_days} 天)");
        }
    }

    // 4. 火山 MediaKit 画质增强任务日志（只删 volcengine_enhance_logs 关联表，绝不触碰 logs 表）
    let enhance_days = load_plugin_log_retention_days(state, "volcengine_enhance").await;
    if enhance_days > 0 {
        let n = delete_batch_joined_logs(state, "volcengine_enhance_logs", enhance_days).await;
        if n > 0 {
            tracing::info!("[PluginLogCleanup] 成功清理 volcengine_enhance_logs 过期记录共 {n} 条 (保留 {enhance_days} 天)");
        }
    }

    // 4b. 火山增强自测与级联流水（与直打关联表共用保留天数）
    if enhance_days > 0 {
        let n = delete_batch_by_created_at(
            state,
            "plugin_volcengine_enhance_logs",
            "id",
            enhance_days,
            None,
        )
        .await;
        if n > 0 {
            tracing::info!("[PluginLogCleanup] 成功清理 plugin_volcengine_enhance_logs 过期记录共 {n} 条 (保留 {enhance_days} 天)");
        }
    }

    // 4c. 腾讯云增强物理产物与流水清理
    #[cfg(feature = "plugin_tencent_enhance")]
    {
        let te_days = load_plugin_log_retention_days(state, "tencent_enhance").await;
        crate::api::plugins::cleanup_tencent_enhance_logs(state, te_days).await;
    }

    // 5. 数据同步操作审计日志
    let ds_days = load_plugin_log_retention_days(state, "data_sync").await;
    if ds_days > 0 {
        let n = delete_batch_by_created_at(state, "data_sync_logs", "id", ds_days, None).await;
        if n > 0 {
            tracing::info!(
                "[PluginLogCleanup] 成功清理 data_sync_logs 过期记录共 {n} 条 (保留 {ds_days} 天)"
            );
        }
    }

    // 6. 站点图标同步历史日志
    let icon_days = load_plugin_log_retention_days(state, "site_icons").await;
    if icon_days > 0 {
        let n =
            delete_batch_by_created_at(state, "site_icon_sync_logs", "id", icon_days, None).await;
        if n > 0 {
            tracing::info!("[PluginLogCleanup] 成功清理 site_icon_sync_logs 过期记录共 {n} 条 (保留 {icon_days} 天)");
        }
    }

    // 7. ComfyUI 任务与终态排队记录（只删插件专属表，严禁触碰 logs 表）
    let comfy_days = load_plugin_log_retention_days(state, "comfyui_bridge").await;
    if comfy_days > 0 {
        let n_queue = cleanup_comfyui_queue(state, comfy_days).await;
        let n_jobs = cleanup_comfyui_jobs(state, comfy_days).await;
        if n_jobs > 0 || n_queue > 0 {
            tracing::info!(
                "[PluginLogCleanup] 成功清理 comfyui_bridge 过期任务 {n_jobs} 条 / 队列 {n_queue} 条 (保留 {comfy_days} 天)"
            );
        }
    }

    // 8. 可灵扩展接口调用日志（只删无资金变动的免费/拨测日志，扣费与退费对账记录永久保留）
    #[cfg(feature = "commercial_plugins")]
    {
        let kling_days = load_plugin_log_retention_days(state, "kling_extension_apis").await;
        if kling_days > 0 {
            let n = delete_batch_by_created_at(
                state,
                "kling_extension_logs",
                "id",
                kling_days,
                Some("cost <= 0 AND gift_deduct <= 0 AND billing_note NOT LIKE '%退回%'"),
            )
            .await;
            if n > 0 {
                tracing::info!(
                    "[PluginLogCleanup] 成功清理 kling_extension_logs 免费过期记录共 {n} 条 (保留 {kling_days} 天，付费/退费记录永久保留)"
                );
            }
        }
    }

    // 9. 素材库插件使用记录
    #[cfg(feature = "commercial_plugins")]
    {
        let fl_days = load_plugin_log_retention_days(state, "file_library").await;
        if fl_days > 0 {
            let n = delete_batch_by_created_at(
                state,
                "plugin_file_library_logs",
                "id",
                fl_days,
                None,
            )
            .await;
            if n > 0 {
                tracing::info!(
                    "[PluginLogCleanup] 成功清理 plugin_file_library_logs 过期记录共 {n} 条 (保留 {fl_days} 天)"
                );
            }
        }
    }

    tracing::info!("[PluginLogCleanup] 插件日志清理检查完成。");
}
