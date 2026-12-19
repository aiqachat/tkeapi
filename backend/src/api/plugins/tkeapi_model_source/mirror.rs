/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 源站镜像（Origin Mirror）核心引擎：
//! - 全站唯一互斥门禁与模型管理页写操作保护；
//! - 开启/切换/关闭（含一键还原快照）与单模型屏蔽黑名单；
//! - 防误杀空列表/骤降熔断；
//! - 异步单飞任务队列、Set-Based 批量清场、内存预加载字典 + 增量 Diff + 分批短执行让渡调度，
//!   保障数百/上千模型同步不阻塞线上中继热路径、不压垮数据库。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{Datelike, Utc};
use serde_json::{json, Value};
use sqlx::Row;

use super::billing_sync::{
    cleanup_unused_source_billing_rules, ensure_tkeapi_passthrough_forward_rule_id,
    extract_upstream_billing_fields, format_source_billing_pid, format_source_local_mid,
    is_source_owned_billing_pid, resolve_expected_source_billing_pid,
};
use super::managed::{
    managed_channel_bucket_prefix, managed_channel_group_aid, sync_managed_channel_for_source,
    sync_managed_channel_with_row, sync_model_alias_for_local_model,
};
use super::pricing_guard::{
    build_local_discount_schedule_from_upstream, compute_cache_read_floors,
    compute_cache_read_guard_floor, compute_guarded_discount, compute_local_cost_rate,
    compute_price_sync_cache_read_target, compute_price_sync_targets,
    evaluate_local_pricing_guard, extract_upstream_discount_profile, is_price_sync_mode,
    is_remote_chat_cache_read, resolve_effective_price_guard, resolve_source_currency_context,
    sanitize_positive_f64, LocalBillingSnapshot, LocalPricingRow,
};
use super::publish::load_source_binding_counts;
use super::remote_token::{allowed_models_match, parse_allowed_models};
use super::sources::{ensure_source_code, fetch_and_persist_source_remote_snapshot, load_source_by_id};
use super::types::{
    ActiveMirrorInfo, DisableMirrorRequest, EnableMirrorRequest, MirrorBackupSnapshot,
    MirrorJobRow, MirrorJobView, MirrorPreviewResponse, SetMirrorExcludedRequest,
    TkeapiModelSourceRow, TkeapiModelSourceView, UpdateMirrorConfigRequest,
    AUTO_RAISE_BOTH_INHERIT, BINDING_ACCESS_ALL, BINDING_AUTO_SYNC_FOLLOW_SOURCE,
    MANAGED_CHANNEL_GROUP_AID_PREFIX, MANAGED_CONFIG_YID_PREFIX, MARKUP_ADD, MARKUP_MUL,
    MARKUP_SYNC, MIRROR_DEFAULT_SYNC_INTERVAL_MINUTES, MIRROR_DELIST_BATCH_SIZE,
    MIRROR_KEEP_RECENT_JOBS, MIRROR_MIN_SYNC_INTERVAL_MINUTES, MIRROR_SYNC_BATCH_SIZE,
    PRICE_GUARD_AUTO_RAISE_BOTH,
};
use crate::error::{AppError, AppResult};
use crate::AppState;

/// 供 `api/models.rs` 模型仓库查询复用：排除由 TKEAPI 模型源创建的专属模型（`library_mid` 为空且归属绑定表），
/// 保证镜像清场/源站下架置 `is_listed = 0` 后既彻底从运营列表消失，又不污染本站「模型仓库」。
pub const EXCLUDE_TKEAPI_SOURCE_MODELS_FROM_LIBRARY_SQL: &str =
    " AND NOT (COALESCE(m.library_mid, '') = '' AND EXISTS (SELECT 1 FROM tkeapi_model_source_bindings tmsb WHERE tmsb.local_model_id = m.id))";

const MIRROR_JOB_SELECT_COLS: &str = "id, source_id, action, trigger_type, status, phase, \
    total_items, processed_items, created_count, relisted_count, updated_count, delisted_count, \
    excluded_count, skipped_count, cleared_local_models, disabled_other_sources, \
    disabled_manual_channels, guard_triggered, error_message, warnings_json, \
    started_at, heartbeat_at, finished_at, created_at";

static MIRROR_JOB_RUNNING: AtomicBool = AtomicBool::new(false);

struct MirrorLockGuard;

impl MirrorLockGuard {
    fn try_acquire() -> Option<Self> {
        MIRROR_JOB_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for MirrorLockGuard {
    fn drop(&mut self) {
        MIRROR_JOB_RUNNING.store(false, Ordering::Release);
    }
}

pub(crate) fn is_mirror_job_running() -> bool {
    MIRROR_JOB_RUNNING.load(Ordering::Acquire)
}

// ── 纯函数校验与计算（SSOT，对应 tests.rs 单元测试） ──

pub(crate) fn normalize_mirror_pricing_mode(raw: Option<&str>) -> String {
    match raw
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some(MARKUP_ADD) => MARKUP_ADD.to_string(),
        Some(MARKUP_MUL) => MARKUP_MUL.to_string(),
        _ => MARKUP_SYNC.to_string(),
    }
}

pub(crate) fn normalize_mirror_markup_value(mode: &str, raw: f64) -> f64 {
    if mode == MARKUP_SYNC {
        return 0.0;
    }
    if !raw.is_finite() {
        return if mode == MARKUP_MUL { 1.0 } else { 0.0 };
    }
    let rounded = (raw * 10_000.0).round() / 10_000.0;
    if mode == MARKUP_MUL {
        if rounded <= 0.0 {
            1.0
        } else {
            rounded.min(100.0)
        }
    } else {
        rounded.clamp(0.0, 100.0)
    }
}

pub(crate) fn clamp_mirror_sync_interval(raw: i64) -> i64 {
    if raw <= 0 {
        MIRROR_DEFAULT_SYNC_INTERVAL_MINUTES
    } else {
        raw.clamp(MIRROR_MIN_SYNC_INTERVAL_MINUTES, 1440)
    }
}

pub(crate) fn parse_mirror_excluded_mids(raw: &str) -> Vec<String> {
    let parsed: Vec<String> = serde_json::from_str(raw).unwrap_or_default();
    let set: BTreeSet<String> = parsed
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    set.into_iter().collect()
}

pub(crate) fn merge_mirror_excluded_mids(
    current: &[String],
    targets: &[String],
    excluded: bool,
) -> Vec<String> {
    let mut set: BTreeSet<String> = current
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    for raw in targets {
        let mid = raw.trim();
        if mid.is_empty() {
            continue;
        }
        if excluded {
            set.insert(mid.to_string());
        } else {
            set.remove(mid);
        }
    }
    set.into_iter().collect()
}

pub(crate) fn parse_mirror_backup(raw: &str) -> MirrorBackupSnapshot {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "{}" {
        return MirrorBackupSnapshot::default();
    }
    serde_json::from_str::<MirrorBackupSnapshot>(trimmed).unwrap_or_default()
}

/// 空列表 / 骤降防误杀熔断判定：
/// - `force_allow_empty == true` 或当前无在架镜像模型时直接放行；
/// - 上游返回 0 个可售模型 -> 拦截；
/// - 当前在架 >= 10 且上游可售骤降 > 80%（`upstream_valid * 5 < current_active`）-> 拦截。
pub(crate) fn should_trigger_empty_drop_guard(
    current_active_count: i64,
    upstream_valid_count: i64,
    force_allow_empty: bool,
) -> Option<String> {
    if force_allow_empty || current_active_count <= 0 {
        return None;
    }
    if upstream_valid_count <= 0 {
        return Some(format!(
            "上游返回 0 个可售模型（本站当前在架 {current_active_count} 个镜像模型），已触发防误杀熔断暂停下架；如确认源站已清空，请点击「强制覆盖同步」或等待下一次巡检二次确认"
        ));
    }
    if current_active_count >= 10 && upstream_valid_count.saturating_mul(5) < current_active_count {
        return Some(format!(
            "上游可售模型骤降（{current_active_count} -> {upstream_valid_count}，降幅超 80%），已触发防误杀熔断暂停批量下架；如确认源站已大面积下架，请点击「强制覆盖同步」或等待下一次巡检二次确认"
        ));
    }
    None
}

fn filter_eligible_mirror_models<'a>(
    remote_models: &'a [Value],
    allowed_models: &[String],
    excluded_set: &HashSet<&str>,
    mut progress: Option<&mut JobProgressDelta>,
) -> Vec<(usize, &'a Value, &'a str, &'a str)> {
    let mut eligible = Vec::with_capacity(remote_models.len());
    let mut seen: HashSet<&'a str> = HashSet::with_capacity(remote_models.len());
    for (idx, rm) in remote_models.iter().enumerate() {
        let mid = rm.get("mid").and_then(Value::as_str).map(str::trim).unwrap_or("");
        let model_id = rm.get("model_id").and_then(Value::as_str).map(str::trim).unwrap_or("");
        if mid.is_empty() || model_id.is_empty() {
            if let Some(p) = progress.as_deref_mut() {
                p.skipped_count += 1;
            }
            continue;
        }
        if !seen.insert(mid) {
            continue;
        }
        if excluded_set.contains(mid) {
            if let Some(p) = progress.as_deref_mut() {
                p.excluded_count += 1;
            }
            continue;
        }
        let skip_reason = if rm.get("billing_invalid").and_then(Value::as_bool).unwrap_or(false) {
            Some("上游计费无效")
        } else if !allowed_models_match(allowed_models, model_id) {
            Some("不在专用密钥白名单内")
        } else {
            None
        };
        if let Some(reason) = skip_reason {
            if let Some(p) = progress.as_deref_mut() {
                p.skipped_count += 1;
                if p.warnings.len() < 30 {
                    p.warnings.push(format!("模型 {model_id} {reason}，已跳过"));
                }
            }
            continue;
        }
        eligible.push((idx, rm, mid, model_id));
    }
    eligible
}

async fn count_active_source_models(db: &crate::db::Database, source_id: i64) -> AppResult<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM tkeapi_model_source_bindings b \
         JOIN models m ON m.id = b.local_model_id \
         WHERE b.source_id = $1 AND b.is_active = 1 AND b.remote_missing = 0 \
           AND m.is_listed = 1 AND m.is_active = 1",
    )
    .bind(source_id)
    .fetch_one(&db.pool)
    .await
    .map_err(Into::into)
}

async fn fetch_mirror_snapshot_or_err(
    state: &Arc<AppState>,
    row: &TkeapiModelSourceRow,
    refresh_channel_on_fail: bool,
    fail_msg: &str,
) -> AppResult<Vec<Value>> {
    if let Some(models) = fetch_and_persist_source_remote_snapshot(state, row).await? {
        return Ok(models);
    }
    if let Ok(fresh) = load_source_by_id(state, row.id).await {
        if refresh_channel_on_fail {
            let _ = sync_managed_channel_with_row(state, &fresh).await;
        }
        let detail = fresh.last_sync_error.trim();
        if !detail.is_empty() {
            return Err(AppError::BadRequest(format!("{fail_msg}：{detail}")));
        }
    }
    Err(AppError::BadRequest(fail_msg.to_string()))
}

/// 解析镜像模型排序值：优先采用源站返回的 `sort_order`，老上游未返回时按列表顺序生成确定性降序权重。
pub(crate) fn resolve_mirror_model_sort_order(
    remote_model: &Value,
    index: usize,
    total: usize,
) -> i64 {
    if let Some(v) = remote_model.get("sort_order").and_then(Value::as_i64) {
        return v;
    }
    total.saturating_sub(index).saturating_mul(10) as i64
}

fn billing_snapshots_equal(a: &LocalBillingSnapshot, b: &LocalBillingSnapshot) -> bool {
    a.billing_type == b.billing_type
        && a.billing_rule == b.billing_rule
        && (a.prompt_rate - b.prompt_rate).abs() <= 1e-12
        && (a.completion_rate - b.completion_rate).abs() <= 1e-12
        && (a.cached_rate - b.cached_rate).abs() <= 1e-12
        && (a.claude_cache_creation_rate - b.claude_cache_creation_rate).abs() <= 1e-12
        && (a.claude_cache_read_rate - b.claude_cache_read_rate).abs() <= 1e-12
        && (a.fixed_rate - b.fixed_rate).abs() <= 1e-12
        && (a.duration_rate - b.duration_rate).abs() <= 1e-12
        && a.pricing_tiers == b.pricing_tiers
        && a.extended_config == b.extended_config
}

// ── 全局镜像门禁（SSOT） ──

pub async fn find_active_mirror_source(db: &crate::db::Database) -> Option<ActiveMirrorInfo> {
    let row: Option<(i64, String, String)> = sqlx::query_as(&db.format_query(
        "SELECT id, name, COALESCE(source_code, '') \
         FROM tkeapi_model_sources \
         WHERE mirror_enabled = 1 \
         LIMIT 1",
    ))
    .fetch_optional(&db.pool)
    .await
    .ok()
    .flatten();
    row.map(|(source_id, source_name, source_code)| ActiveMirrorInfo {
        source_id,
        source_name,
        source_code,
    })
}

pub(crate) async fn reject_if_mirror_locks_other_source(
    db: &crate::db::Database,
    source_id: i64,
) -> AppResult<()> {
    if let Some(active) = find_active_mirror_source(db).await {
        if active.source_id != source_id {
            return Err(AppError::Forbidden(format!(
                "当前站点已由「{}」开启源站镜像，其他模型源已自动失效锁定；请先关闭源站镜像后再操作",
                active.source_name
            )));
        }
    }
    Ok(())
}

pub async fn reject_if_mirror_blocks_local_model_mutation(
    db: &crate::db::Database,
    action: &str,
) -> AppResult<()> {
    if let Some(active) = find_active_mirror_source(db).await {
        return Err(AppError::Forbidden(format!(
            "当前站点已开启「源站镜像」（来源：{}），暂不支持{}；如需手工管理站点模型，请先前往「TKEAPI模型源运营」关闭源站镜像",
            active.source_name, action
        )));
    }
    Ok(())
}

// ── 任务持久化、查询与重启恢复 ──

pub async fn recover_stale_mirror_jobs_on_startup(db: &crate::db::Database) {
    let res = sqlx::query(
        "UPDATE tkeapi_model_source_mirror_jobs \
         SET status = 'failed', phase = 'done', \
             error_message = CASE WHEN error_message = '' THEN '服务重启中断，请重新触发镜像同步' ELSE error_message END, \
             finished_at = CURRENT_TIMESTAMP \
         WHERE status IN ('queued', 'running')",
    )
    .execute(&db.pool)
    .await;
    if let Err(e) = res {
        tracing::warn!("[TkeapiModelSource][Mirror] 启动恢复中断镜像任务失败: {}", e);
    }
}

async fn recover_timed_out_mirror_jobs(db: &crate::db::Database) {
    if MIRROR_JOB_RUNNING.load(Ordering::Acquire) {
        return;
    }
    let _ = sqlx::query(
        "UPDATE tkeapi_model_source_mirror_jobs \
         SET status = 'failed', phase = 'done', \
             error_message = CASE WHEN error_message = '' THEN '后台同步任务心跳超时中断，请重新触发' ELSE error_message END, \
             finished_at = CURRENT_TIMESTAMP \
         WHERE status IN ('queued', 'running') \
           AND COALESCE(heartbeat_at, created_at) < CURRENT_TIMESTAMP - INTERVAL '3 minutes'",
    )
    .execute(&db.pool)
    .await;
}

pub(crate) async fn load_active_mirror_job_global(
    db: &crate::db::Database,
) -> Option<MirrorJobView> {
    recover_timed_out_mirror_jobs(db).await;
    let sql = format!(
        "SELECT {MIRROR_JOB_SELECT_COLS} FROM tkeapi_model_source_mirror_jobs \
         WHERE status IN ('queued', 'running') ORDER BY id DESC LIMIT 1"
    );
    sqlx::query_as::<_, MirrorJobRow>(&sql)
        .fetch_optional(&db.pool)
        .await
        .ok()
        .flatten()
        .map(MirrorJobView::from)
}

async fn load_recent_mirror_jobs(
    db: &crate::db::Database,
    source_id: i64,
    limit: i64,
) -> AppResult<Vec<MirrorJobView>> {
    let sql = format!(
        "SELECT {MIRROR_JOB_SELECT_COLS} FROM tkeapi_model_source_mirror_jobs \
         WHERE source_id = $1 ORDER BY id DESC LIMIT $2"
    );
    let rows: Vec<MirrorJobRow> = sqlx::query_as(&sql)
        .bind(source_id)
        .bind(limit)
        .fetch_all(&db.pool)
        .await?;
    Ok(rows.into_iter().map(MirrorJobView::from).collect())
}

async fn insert_mirror_job(
    db: &crate::db::Database,
    source_id: i64,
    action: &str,
    trigger_type: &str,
) -> AppResult<MirrorJobView> {
    let sql = format!(
        "INSERT INTO tkeapi_model_source_mirror_jobs \
            (source_id, action, trigger_type, status, phase, started_at, heartbeat_at) \
         VALUES ($1, $2, $3, 'queued', 'queued', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
         RETURNING {MIRROR_JOB_SELECT_COLS}"
    );
    let row: MirrorJobRow = sqlx::query_as(&sql)
        .bind(source_id)
        .bind(action)
        .bind(trigger_type)
        .fetch_one(&db.pool)
        .await?;
    Ok(MirrorJobView::from(row))
}

#[derive(Default)]
struct JobProgressDelta {
    status: &'static str,
    phase: &'static str,
    total_items: i64,
    processed_items: i64,
    created_count: i64,
    relisted_count: i64,
    updated_count: i64,
    delisted_count: i64,
    excluded_count: i64,
    skipped_count: i64,
    cleared_local_models: i64,
    disabled_other_sources: i64,
    disabled_manual_channels: i64,
    guard_triggered: i64,
    error_message: String,
    warnings: Vec<String>,
    finished: bool,
}

async fn flush_job_progress(db: &crate::db::Database, job_id: i64, p: &JobProgressDelta) {
    let warnings_json = serde_json::to_string(&p.warnings).unwrap_or_else(|_| "[]".to_string());
    let _ = sqlx::query(
        "UPDATE tkeapi_model_source_mirror_jobs SET \
            status = $1, phase = $2, total_items = $3, processed_items = $4, \
            created_count = $5, relisted_count = $6, updated_count = $7, delisted_count = $8, \
            excluded_count = $9, skipped_count = $10, cleared_local_models = $11, \
            disabled_other_sources = $12, disabled_manual_channels = $13, \
            guard_triggered = $14, error_message = $15, warnings_json = $16, \
            heartbeat_at = CURRENT_TIMESTAMP, \
            finished_at = CASE WHEN $17 THEN CURRENT_TIMESTAMP ELSE finished_at END \
         WHERE id = $18",
    )
    .bind(p.status)
    .bind(p.phase)
    .bind(p.total_items)
    .bind(p.processed_items)
    .bind(p.created_count)
    .bind(p.relisted_count)
    .bind(p.updated_count)
    .bind(p.delisted_count)
    .bind(p.excluded_count)
    .bind(p.skipped_count)
    .bind(p.cleared_local_models)
    .bind(p.disabled_other_sources)
    .bind(p.disabled_manual_channels)
    .bind(p.guard_triggered)
    .bind(&p.error_message)
    .bind(&warnings_json)
    .bind(p.finished)
    .bind(job_id)
    .execute(&db.pool)
    .await;
}

async fn prune_old_mirror_jobs(db: &crate::db::Database, source_id: i64) {
    let _ = sqlx::query(
        "DELETE FROM tkeapi_model_source_mirror_jobs \
         WHERE source_id = $1 \
           AND id NOT IN ( \
               SELECT id FROM tkeapi_model_source_mirror_jobs \
               WHERE source_id = $1 ORDER BY id DESC LIMIT $2 \
           )",
    )
    .bind(source_id)
    .bind(MIRROR_KEEP_RECENT_JOBS)
    .execute(&db.pool)
    .await;
}

// ── 预览与对外控制接口逻辑 ──

pub(crate) async fn preview_mirror(
    state: &AppState,
    source_id: i64,
) -> AppResult<MirrorPreviewResponse> {
    let row = load_source_by_id(state, source_id).await?;
    let active_mirror = find_active_mirror_source(&state.db).await;

    let local_listed_models_to_unlist: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM models m \
         WHERE m.is_listed = 1 \
           AND NOT EXISTS ( \
               SELECT 1 FROM tkeapi_model_source_bindings b \
               WHERE b.source_id = $1 AND b.local_model_id = m.id \
           )",
    )
    .bind(source_id)
    .fetch_one(&state.db.pool)
    .await?;

    let other_enabled_source_names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM tkeapi_model_sources \
         WHERE id <> $1 AND is_enabled = 1 \
         ORDER BY sort_order DESC, id DESC",
    )
    .bind(source_id)
    .fetch_all(&state.db.pool)
    .await?;
    let other_enabled_sources_count = other_enabled_source_names.len() as i64;

    let manual_channels: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, COALESCE(models, '[]') FROM channels \
         WHERE status = 1 AND NOT starts_with(COALESCE(group_aid, ''), $1)",
    )
    .bind(MANAGED_CHANNEL_GROUP_AID_PREFIX)
    .fetch_all(&state.db.pool)
    .await?;
    let active_manual_channels_count = manual_channels.len() as i64;
    let wildcard_manual_channels_count = manual_channels
        .iter()
        .filter(|(_, mjson)| {
            serde_json::from_str::<Vec<String>>(mjson)
                .ok()
                .is_some_and(|list| list.iter().any(|x| x.trim() == "*"))
        })
        .count() as i64;

    let backup = parse_mirror_backup(&row.mirror_backup_json);
    let has_backup_snapshot = !backup.is_empty();
    let backup_summary = backup.summary();

    Ok(MirrorPreviewResponse {
        active_mirror,
        local_listed_models_to_unlist,
        other_enabled_sources_count,
        other_enabled_source_names,
        active_manual_channels_count,
        wildcard_manual_channels_count,
        has_backup_snapshot,
        backup_summary,
    })
}

pub(crate) async fn get_mirror_status(
    state: &AppState,
    source_id: i64,
) -> AppResult<Value> {
    recover_timed_out_mirror_jobs(&state.db).await;
    let row = load_source_by_id(state, source_id).await?;
    let active_mirror = find_active_mirror_source(&state.db).await;
    let recent_jobs = load_recent_mirror_jobs(&state.db, source_id, MIRROR_KEEP_RECENT_JOBS).await?;
    let active_job = recent_jobs
        .iter()
        .find(|j| j.status == "queued" || j.status == "running")
        .cloned()
        .or_else(|| None);
    let global_active_job = if active_job.is_some() {
        active_job.clone()
    } else {
        load_active_mirror_job_global(&state.db).await
    };
    let backup = parse_mirror_backup(&row.mirror_backup_json);
    let pricing_mode = normalize_mirror_pricing_mode(Some(&row.mirror_pricing_mode));
    let markup_value = normalize_mirror_markup_value(&pricing_mode, row.mirror_markup_value);
    Ok(json!({
        "source_id": row.id,
        "mirror_enabled": i64::from(row.mirror_enabled == 1),
        "mirror_pricing_mode": pricing_mode,
        "mirror_markup_value": markup_value,
        "mirror_sync_metadata": i64::from(row.mirror_sync_metadata != 0),
        "mirror_excluded_mids": parse_mirror_excluded_mids(&row.mirror_excluded_mids),
        "mirror_empty_strike": row.mirror_empty_strike.max(0),
        "auto_sync_interval_minutes": row.auto_sync_interval_minutes,
        "has_backup_snapshot": !backup.is_empty(),
        "backup_summary": backup.summary(),
        "active_mirror": active_mirror,
        "active_job": global_active_job,
        "recent_jobs": recent_jobs,
    }))
}

pub(crate) async fn enable_mirror(
    state: &Arc<AppState>,
    source_id: i64,
    req: EnableMirrorRequest,
) -> AppResult<Value> {
    recover_timed_out_mirror_jobs(&state.db).await;
    let mut row = load_source_by_id(state, source_id).await?;
    let _ = ensure_source_code(state, &mut row).await?;

    if row.account_api_key.trim().is_empty() {
        return Err(AppError::BadRequest(
            "该模型源尚未配置账户权限密钥，请先编辑补全后再开启源站镜像".to_string(),
        ));
    }
    if row.llm_api_key.trim().is_empty() || row.llm_key_verified != 1 {
        return Err(AppError::BadRequest(
            "该模型源专用调用密钥未就绪或已失效，请先刷新同步密钥状态后再开启源站镜像".to_string(),
        ));
    }

    let prev_active_mirror = find_active_mirror_source(&state.db).await;
    let switching_from = prev_active_mirror
        .as_ref()
        .filter(|m| m.source_id != source_id)
        .cloned();
    if let Some(ref prev) = switching_from {
        if !req.confirm_switch_from_other {
            return Err(AppError::Conflict(format!(
                "当前站点已由「{}」开启源站镜像，请确认切换镜像源后再提交",
                prev.source_name
            )));
        }
    }

    let Some(lock_guard) = MirrorLockGuard::try_acquire() else {
        return Err(AppError::Conflict(
            "当前已有源站镜像后台任务正在执行，请等待完成后再操作".to_string(),
        ));
    };

    // 先拉取上游快照并校验有效可售模型，失败或为空时原站点状态不变
    let remote_models =
        fetch_mirror_snapshot_or_err(state, &row, false, "拉取源站模型失败，未开启镜像").await?;
    let row = load_source_by_id(state, source_id).await?;
    let allowed_models = parse_allowed_models(&row.llm_token_allowed_models);
    let excluded_list = parse_mirror_excluded_mids(&row.mirror_excluded_mids);
    let excluded_set: HashSet<&str> = excluded_list.iter().map(String::as_str).collect();
    let eligible_count =
        filter_eligible_mirror_models(&remote_models, &allowed_models, &excluded_set, None).len()
            as i64;
    if eligible_count <= 0 {
        return Err(AppError::BadRequest(
            "源站无可售模型，未开启镜像".to_string(),
        ));
    }
    let current_active_count = count_active_source_models(&state.db, source_id).await?;
    if should_trigger_empty_drop_guard(current_active_count, eligible_count, false).is_some() {
        return Err(AppError::BadRequest(format!(
            "源站可售模型骤降（{current_active_count} -> {eligible_count}），未开启镜像"
        )));
    }

    let pricing_mode = normalize_mirror_pricing_mode(req.pricing_mode.as_deref());
    let markup_value = normalize_mirror_markup_value(
        &pricing_mode,
        req.markup_value.unwrap_or(row.mirror_markup_value),
    );
    let sync_metadata = i64::from(req.sync_metadata.unwrap_or(true));
    let disable_manual_channels = req.disable_manual_channels.unwrap_or(true);
    let next_interval = clamp_mirror_sync_interval(
        req.auto_sync_interval_minutes
            .unwrap_or(row.auto_sync_interval_minutes),
    );
    let next_auto_price_sync = i64::from(pricing_mode == MARKUP_SYNC);
    let next_guard_mode = if pricing_mode == MARKUP_SYNC {
        row.price_guard_mode.clone()
    } else {
        PRICE_GUARD_AUTO_RAISE_BOTH.to_string()
    };

    // 短事务内原子切换唯一 mirror_enabled 标志，切换 A -> B 时继承原始备份快照防丢失
    let mut tx = state.db.pool.begin().await?;
    let mut inherited_backup = row.mirror_backup_json.clone();
    if let Some(ref prev) = switching_from {
        let prev_backup: String = sqlx::query_scalar(
            "SELECT COALESCE(mirror_backup_json, '') FROM tkeapi_model_sources WHERE id = $1",
        )
        .bind(prev.source_id)
        .fetch_optional(&mut *tx)
        .await?
        .unwrap_or_default();
        if inherited_backup.trim().is_empty() && !prev_backup.trim().is_empty() {
            inherited_backup = prev_backup;
        }
        sqlx::query(
            "UPDATE tkeapi_model_sources \
             SET mirror_enabled = 0, is_enabled = 0, mirror_empty_strike = 0, \
                 mirror_backup_json = '', updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(prev.source_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        "UPDATE tkeapi_model_sources SET \
            is_enabled = 1, mirror_enabled = 1, \
            mirror_pricing_mode = $1, mirror_markup_value = $2, \
            mirror_sync_metadata = $3, mirror_empty_strike = 0, \
            mirror_backup_json = $4, \
            auto_price_sync = $5, price_guard_mode = $6, \
            auto_sync_interval_minutes = $7, \
            updated_at = CURRENT_TIMESTAMP \
         WHERE id = $8",
    )
    .bind(&pricing_mode)
    .bind(markup_value)
    .bind(sync_metadata)
    .bind(&inherited_backup)
    .bind(next_auto_price_sync)
    .bind(&next_guard_mode)
    .bind(next_interval)
    .bind(source_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    let action = if switching_from.is_some() {
        "switch_mirror"
    } else {
        "enable_mirror"
    };
    let job = insert_mirror_job(&state.db, source_id, action, "manual").await?;
    let job_id = job.id;
    let state_clone = Arc::clone(state);
    tokio::spawn(async move {
        let _guard = lock_guard;
        run_mirror_sync_job(
            state_clone,
            job_id,
            source_id,
            action.to_string(),
            "manual".to_string(),
            true,
            disable_manual_channels,
            false,
            Some(remote_models),
        )
        .await;
    });

    let updated_row = load_source_by_id(state, source_id).await?;
    let counts = load_source_binding_counts(state).await?;
    let fx = resolve_source_currency_context(state, &updated_row).await;
    let view = TkeapiModelSourceView::from_row_with_fx(
        updated_row,
        counts.get(&source_id),
        Some(&fx),
    )
    .with_active_mirror(Some(source_id));

    Ok(json!({
        "ok": true,
        "source": view,
        "job": job,
    }))
}

pub(crate) async fn disable_mirror(
    state: &Arc<AppState>,
    source_id: i64,
    req: DisableMirrorRequest,
) -> AppResult<Value> {
    recover_timed_out_mirror_jobs(&state.db).await;
    let row = load_source_by_id(state, source_id).await?;
    if row.mirror_enabled != 1 {
        return Err(AppError::BadRequest("该模型源当前未开启源站镜像".to_string()));
    }

    let backup = parse_mirror_backup(&row.mirror_backup_json);
    let should_restore = req.restore_backup && !backup.is_empty();
    let unlist_mirror_models = req.unlist_mirror_models.unwrap_or(true);

    if !should_restore {
        if MIRROR_JOB_RUNNING.load(Ordering::Acquire) {
            return Err(AppError::Conflict(
                "当前镜像后台同步任务正在执行中，请稍候完成后再关闭源站镜像".to_string(),
            ));
        }
        sqlx::query(
            "UPDATE tkeapi_model_sources \
             SET mirror_enabled = 0, mirror_empty_strike = 0, mirror_backup_json = '', \
                 updated_at = CURRENT_TIMESTAMP \
             WHERE id = $1",
        )
        .bind(source_id)
        .execute(&state.db.pool)
        .await?;

        let updated_row = load_source_by_id(state, source_id).await?;
        let counts = load_source_binding_counts(state).await?;
        let fx = resolve_source_currency_context(state, &updated_row).await;
        let view = TkeapiModelSourceView::from_row_with_fx(
            updated_row,
            counts.get(&source_id),
            Some(&fx),
        );
        return Ok(json!({
            "ok": true,
            "restoring": false,
            "source": view,
            "job": Value::Null,
        }));
    }

    let Some(lock_guard) = MirrorLockGuard::try_acquire() else {
        return Err(AppError::Conflict(
            "当前已有源站镜像后台任务正在执行，请等待完成后再操作".to_string(),
        ));
    };

    sqlx::query(
        "UPDATE tkeapi_model_sources \
         SET mirror_enabled = 0, mirror_empty_strike = 0, updated_at = CURRENT_TIMESTAMP \
         WHERE id = $1",
    )
    .bind(source_id)
    .execute(&state.db.pool)
    .await?;

    let job = insert_mirror_job(&state.db, source_id, "disable_mirror", "manual").await?;
    let job_id = job.id;
    let state_clone = Arc::clone(state);
    tokio::spawn(async move {
        let _guard = lock_guard;
        run_mirror_restore_job(
            state_clone,
            job_id,
            source_id,
            backup,
            unlist_mirror_models,
        )
        .await;
    });

    let updated_row = load_source_by_id(state, source_id).await?;
    let counts = load_source_binding_counts(state).await?;
    let fx = resolve_source_currency_context(state, &updated_row).await;
    let view = TkeapiModelSourceView::from_row_with_fx(
        updated_row,
        counts.get(&source_id),
        Some(&fx),
    );
    Ok(json!({
        "ok": true,
        "restoring": true,
        "source": view,
        "job": job,
    }))
}

pub(crate) async fn update_mirror_config(
    state: &Arc<AppState>,
    source_id: i64,
    req: UpdateMirrorConfigRequest,
) -> AppResult<Value> {
    let row = load_source_by_id(state, source_id).await?;
    if row.mirror_enabled != 1 {
        return Err(AppError::BadRequest("该模型源未开启源站镜像".to_string()));
    }
    let pricing_mode = match req.pricing_mode.as_deref() {
        Some(m) => normalize_mirror_pricing_mode(Some(m)),
        None => normalize_mirror_pricing_mode(Some(&row.mirror_pricing_mode)),
    };
    let markup_value = normalize_mirror_markup_value(
        &pricing_mode,
        req.markup_value.unwrap_or(row.mirror_markup_value),
    );
    let sync_metadata = match req.sync_metadata {
        Some(v) => i64::from(v),
        None => i64::from(row.mirror_sync_metadata != 0),
    };
    let interval = clamp_mirror_sync_interval(
        req.auto_sync_interval_minutes
            .unwrap_or(row.auto_sync_interval_minutes),
    );
    let next_auto_price_sync = i64::from(pricing_mode == MARKUP_SYNC);
    let next_guard_mode = if pricing_mode == MARKUP_SYNC {
        row.price_guard_mode.clone()
    } else {
        PRICE_GUARD_AUTO_RAISE_BOTH.to_string()
    };

    sqlx::query(
        "UPDATE tkeapi_model_sources SET \
            mirror_pricing_mode = $1, mirror_markup_value = $2, \
            mirror_sync_metadata = $3, auto_sync_interval_minutes = $4, \
            auto_price_sync = $5, price_guard_mode = $6, \
            updated_at = CURRENT_TIMESTAMP \
         WHERE id = $7",
    )
    .bind(&pricing_mode)
    .bind(markup_value)
    .bind(sync_metadata)
    .bind(interval)
    .bind(next_auto_price_sync)
    .bind(&next_guard_mode)
    .bind(source_id)
    .execute(&state.db.pool)
    .await?;

    // 同步对齐已有绑定的定价公式口径
    sqlx::query(
        "UPDATE tkeapi_model_source_bindings SET \
            markup_mode = $1, markup_value = $2, sync_discount_schedule = 1, \
            auto_raise_both_mode = $3, updated_at = CURRENT_TIMESTAMP \
         WHERE source_id = $4",
    )
    .bind(&pricing_mode)
    .bind(markup_value)
    .bind(AUTO_RAISE_BOTH_INHERIT)
    .bind(source_id)
    .execute(&state.db.pool)
    .await?;

    let job_opt = if req.trigger_sync.unwrap_or(true) {
        trigger_mirror_sync(state, source_id, "manual", false)
            .await
            .ok()
            .map(|(j, _)| j)
    } else {
        None
    };

    let updated_row = load_source_by_id(state, source_id).await?;
    let counts = load_source_binding_counts(state).await?;
    let fx = resolve_source_currency_context(state, &updated_row).await;
    let view = TkeapiModelSourceView::from_row_with_fx(
        updated_row,
        counts.get(&source_id),
        Some(&fx),
    )
    .with_active_mirror(Some(source_id));

    Ok(json!({
        "ok": true,
        "source": view,
        "job": job_opt,
    }))
}

/// 触发一次异步源站镜像同步；若已有镜像任务在跑，直接短路返回现有任务进度（单飞防重入）。
pub(crate) async fn trigger_mirror_sync(
    state: &Arc<AppState>,
    source_id: i64,
    trigger_type: &str,
    force_allow_empty: bool,
) -> AppResult<(MirrorJobView, bool)> {
    recover_timed_out_mirror_jobs(&state.db).await;
    let row = load_source_by_id(state, source_id).await?;
    if row.mirror_enabled != 1 {
        return Err(AppError::BadRequest("该模型源未开启源站镜像".to_string()));
    }
    if let Some(lock_guard) = MirrorLockGuard::try_acquire() {
        let job = insert_mirror_job(&state.db, source_id, "sync_mirror", trigger_type).await?;
        let job_id = job.id;
        let state_clone = Arc::clone(state);
        let trig = trigger_type.to_string();
        tokio::spawn(async move {
            let _guard = lock_guard;
            run_mirror_sync_job(
                state_clone,
                job_id,
                source_id,
                "sync_mirror".to_string(),
                trig,
                false,
                false,
                force_allow_empty,
                None,
            )
            .await;
        });
        Ok((job, false))
    } else if let Some(running) = load_active_mirror_job_global(&state.db).await {
        Ok((running, true))
    } else {
        Err(AppError::Conflict(
            "当前已有源站镜像后台任务正在执行，请稍候重试".to_string(),
        ))
    }
}

/// 单模型/批量镜像屏蔽与取消屏蔽（Decision 2-A）：
/// - `excluded = true`：加入 `mirror_excluded_mids` 并立即批量软下架（`bindings.is_active = 0`, `models.is_listed = 0, is_active = 0`）；
/// - `excluded = false`：移出 `mirror_excluded_mids`，对已有且上游仍有效的绑定立即原位复架，若尚未建行则后台异步同步补齐。
pub(crate) async fn set_mirror_excluded_models(
    state: &Arc<AppState>,
    source_id: i64,
    req: SetMirrorExcludedRequest,
) -> AppResult<Value> {
    let row = load_source_by_id(state, source_id).await?;
    if row.mirror_enabled != 1 {
        return Err(AppError::BadRequest("该模型源未开启源站镜像".to_string()));
    }
    let clean_mids: Vec<String> = req
        .remote_mids
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect::<BTreeSet<String>>()
        .into_iter()
        .collect();
    if clean_mids.is_empty() {
        return Err(AppError::BadRequest("请至少选择一个模型".to_string()));
    }

    let current = parse_mirror_excluded_mids(&row.mirror_excluded_mids);
    let next_excluded = merge_mirror_excluded_mids(&current, &clean_mids, req.excluded);
    let next_json = serde_json::to_string(&next_excluded).unwrap_or_else(|_| "[]".to_string());

    sqlx::query(
        "UPDATE tkeapi_model_sources \
         SET mirror_excluded_mids = $1, updated_at = CURRENT_TIMESTAMP \
         WHERE id = $2",
    )
    .bind(&next_json)
    .bind(source_id)
    .execute(&state.db.pool)
    .await?;

    let mut affected = 0_i64;
    let mut needs_async_sync = false;

    if req.excluded {
        // 批量软下架被屏蔽的模型（保留记录，保护在途异步任务结算）
        let pairs: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT id, local_model_id FROM tkeapi_model_source_bindings \
             WHERE source_id = $1 AND remote_mid = ANY($2)",
        )
        .bind(source_id)
        .bind(&clean_mids)
        .fetch_all(&state.db.pool)
        .await?;
        let binding_ids: Vec<i64> = pairs.iter().map(|(bid, _)| *bid).collect();
        let model_ids: Vec<i64> = pairs.iter().map(|(_, mid)| *mid).collect();
        if !binding_ids.is_empty() {
            affected = sqlx::query(
                "UPDATE tkeapi_model_source_bindings \
                 SET is_active = 0, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ANY($1)",
            )
            .bind(&binding_ids)
            .execute(&state.db.pool)
            .await?
            .rows_affected() as i64;
        }
        if !model_ids.is_empty() {
            sqlx::query(
                "UPDATE models SET is_listed = 0, is_active = 0, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ANY($1)",
            )
            .bind(&model_ids)
            .execute(&state.db.pool)
            .await?;
        }
    } else {
        // 取消屏蔽：已有绑定且在当前快照中未失效的立即复架；尚未创建绑定的触发轻量异步同步补齐
        let snapshot: Vec<Value> =
            serde_json::from_str(&row.models_snapshot_json).unwrap_or_default();
        let allowed_models = parse_allowed_models(&row.llm_token_allowed_models);
        let valid_remote_mids: HashSet<String> = snapshot
            .iter()
            .filter_map(|m| {
                let mid = m.get("mid").and_then(Value::as_str)?.trim();
                let model_id = m.get("model_id").and_then(Value::as_str)?.trim();
                let billing_invalid = m
                    .get("billing_invalid")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !mid.is_empty()
                    && !model_id.is_empty()
                    && !billing_invalid
                    && allowed_models_match(&allowed_models, model_id)
                {
                    Some(mid.to_string())
                } else {
                    None
                }
            })
            .collect();

        let existing_pairs: Vec<(i64, i64, String)> = sqlx::query_as(
            "SELECT id, local_model_id, remote_mid FROM tkeapi_model_source_bindings \
             WHERE source_id = $1 AND remote_mid = ANY($2)",
        )
        .bind(source_id)
        .bind(&clean_mids)
        .fetch_all(&state.db.pool)
        .await?;

        let existing_mids: HashSet<&str> =
            existing_pairs.iter().map(|(_, _, r)| r.as_str()).collect();
        let mut restore_bids: Vec<i64> = Vec::new();
        let mut restore_mids: Vec<i64> = Vec::new();
        for (bid, lid, rmid) in &existing_pairs {
            if valid_remote_mids.contains(rmid) {
                restore_bids.push(*bid);
                restore_mids.push(*lid);
            }
        }
        if !restore_bids.is_empty() {
            affected = sqlx::query(
                "UPDATE tkeapi_model_source_bindings \
                 SET is_active = 1, remote_missing = 0, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ANY($1)",
            )
            .bind(&restore_bids)
            .execute(&state.db.pool)
            .await?
            .rows_affected() as i64;
        }
        if !restore_mids.is_empty() {
            sqlx::query(
                "UPDATE models SET is_listed = 1, is_active = 1, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ANY($1)",
            )
            .bind(&restore_mids)
            .execute(&state.db.pool)
            .await?;
        }
        if clean_mids
            .iter()
            .any(|m| valid_remote_mids.contains(m) && !existing_mids.contains(m.as_str()))
        {
            needs_async_sync = true;
        }
    }

    let fresh_row = load_source_by_id(state, source_id).await?;
    sync_managed_channel_with_row(state, &fresh_row).await?;
    crate::api::plugins::notify_marketplace_data_changed(state).await;

    let job_opt = if needs_async_sync {
        trigger_mirror_sync(state, source_id, "manual", false)
            .await
            .ok()
            .map(|(j, _)| j)
    } else {
        None
    };

    Ok(json!({
        "ok": true,
        "excluded": req.excluded,
        "affected": affected,
        "mirror_excluded_mids": next_excluded,
        "job": job_opt,
    }))
}

// ── 异步分批核心执行器（防死机 / 零长事务 / 预加载内存字典） ──

#[derive(sqlx::FromRow)]
struct ExistingMirrorBindingRow {
    binding_id: i64,
    remote_mid: String,
    remote_model_id: String,
    local_model_id: i64,
    local_mid: String,
    markup_mode: String,
    markup_value: f64,
    last_remote_effective_discount: Option<f64>,
    cost_inverted: i64,
    remote_missing: i64,
    binding_active: i64,
    sync_discount_schedule: i64,
    auto_raise_both_mode: i64,
    billing_currency_version: i64,
    model_exists: Option<i64>,
    model_name: String,
    model_key: String,
    model_is_active: i64,
    model_is_listed: i64,
    provider_id: Option<i64>,
    api_provider_id: Option<i64>,
    type_id: Option<i64>,
    billing_rule_id: Option<i64>,
    pre_deduction: f64,
    logo: String,
    description: String,
    feature_attributes: String,
    sort_order: i64,
    site_discount: f64,
    site_discount_enabled: i64,
    global_discount: f64,
    global_discount_enabled: i64,
    voucher_site_discount: f64,
    voucher_site_discount_enabled: i64,
    cache_read_site_discount: f64,
    cache_read_site_discount_enabled: i64,
    cache_read_global_discount: f64,
    cache_read_global_discount_enabled: i64,
    cache_read_voucher_site_discount: f64,
    cache_read_voucher_site_discount_enabled: i64,
    discount_schedule: String,
}

async fn load_class_name_map(
    db: &crate::db::Database,
    table: &str,
) -> AppResult<HashMap<String, i64>> {
    let sql = format!("SELECT id, name FROM {table} ORDER BY id ASC");
    let rows: Vec<(i64, String)> = sqlx::query_as(&sql).fetch_all(&db.pool).await?;
    let mut map = HashMap::with_capacity(rows.len());
    for (id, name) in rows {
        let key = name.trim().to_string();
        if !key.is_empty() {
            map.entry(key).or_insert(id);
        }
    }
    Ok(map)
}

async fn ensure_cached_class_id(
    db: &crate::db::Database,
    table: &str,
    cache: &mut HashMap<String, i64>,
    name: &str,
) -> AppResult<Option<i64>> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Some(&id) = cache.get(trimmed) {
        return Ok(Some(id));
    }
    let sql = if table == "model_types" {
        format!(
            "INSERT INTO {table} (name, name_en, sort_order, is_active, default_features) \
             VALUES ($1, '', 0, 1, '[]') RETURNING id"
        )
    } else {
        format!(
            "INSERT INTO {table} (name, name_en, sort_order, is_active) \
             VALUES ($1, '', 0, 1) RETURNING id"
        )
    };
    let id: i64 = sqlx::query_scalar(&sql)
        .bind(trimmed)
        .fetch_one(&db.pool)
        .await?;
    cache.insert(trimmed.to_string(), id);
    Ok(Some(id))
}

async fn load_source_billing_rules_cache(
    db: &crate::db::Database,
    source_code: &str,
) -> AppResult<HashMap<String, (i64, i64, LocalBillingSnapshot)>> {
    let code = source_code.trim().to_ascii_uppercase();
    if code.is_empty() {
        return Ok(HashMap::new());
    }
    let prefix_like = format!("{code}-%");
    let rows = sqlx::query(
        "SELECT id, COALESCE(pid, '') AS pid, COALESCE(is_active, 1) AS is_active, \
                COALESCE(billing_type, 'tokens') AS billing_type, \
                COALESCE(billing_rule, 'standard') AS billing_rule, \
                COALESCE(prompt_rate, 0.0) AS prompt_rate, \
                COALESCE(completion_rate, 0.0) AS completion_rate, \
                COALESCE(cached_rate, 0.0) AS cached_rate, \
                COALESCE(claude_cache_creation_rate, 0.0) AS claude_cache_creation_rate, \
                COALESCE(claude_cache_read_rate, 0.0) AS claude_cache_read_rate, \
                COALESCE(fixed_rate, 0.0) AS fixed_rate, \
                COALESCE(duration_rate, 0.0) AS duration_rate, \
                COALESCE(pricing_tiers, '[]') AS pricing_tiers, \
                COALESCE(extended_config, '{}') AS extended_config \
         FROM billing_rules \
         WHERE is_system = 0 AND pid LIKE $1",
    )
    .bind(&prefix_like)
    .fetch_all(&db.pool)
    .await?;

    let mut map = HashMap::with_capacity(rows.len());
    for r in rows {
        let pid: String = r.get("pid");
        let key = pid.trim().to_ascii_uppercase();
        if key.is_empty() {
            continue;
        }
        let snap = LocalBillingSnapshot {
            billing_type: r.get("billing_type"),
            billing_rule: r.get("billing_rule"),
            prompt_rate: r.get("prompt_rate"),
            completion_rate: r.get("completion_rate"),
            cached_rate: r.get("cached_rate"),
            claude_cache_creation_rate: r.get("claude_cache_creation_rate"),
            claude_cache_read_rate: r.get("claude_cache_read_rate"),
            fixed_rate: r.get("fixed_rate"),
            duration_rate: r.get("duration_rate"),
            pricing_tiers: r.get("pricing_tiers"),
            extended_config: r.get("extended_config"),
        };
        map.insert(key, (r.get("id"), r.get("is_active"), snap));
    }
    Ok(map)
}

#[allow(clippy::too_many_arguments)]
async fn ensure_cached_source_billing_rule(
    db: &crate::db::Database,
    source_code: &str,
    cache: &mut HashMap<String, (i64, i64, LocalBillingSnapshot)>,
    remote_model: &Value,
    provider_id: Option<i64>,
    type_id: Option<i64>,
    local_tz: &str,
    effective_fx: f64,
) -> AppResult<Option<(i64, LocalBillingSnapshot)>> {
    let Some(b) = remote_model.get("billing").filter(|v| v.is_object()) else {
        return Ok(None);
    };
    let remote_mid = remote_model
        .get("mid")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let remote_pid = b
        .get("pid")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let pid = format_source_billing_pid(source_code, remote_pid, remote_mid);
    if pid.is_empty() {
        return Ok(None);
    }
    let pid_key = pid.to_ascii_uppercase();
    let remote_tz = remote_model
        .pointer("/discounts/site_timezone")
        .and_then(Value::as_str)
        .unwrap_or("Asia/Shanghai");
    let f = extract_upstream_billing_fields(b, remote_tz, local_tz, effective_fx);

    if let Some((existing_id, is_active, cached_snap)) = cache.get_mut(&pid_key) {
        if *is_active != 1 || !billing_snapshots_equal(cached_snap, &f) {
            sqlx::query(
                "UPDATE billing_rules SET \
                    billing_type = $1, prompt_rate = $2, completion_rate = $3, cached_rate = $4, \
                    claude_cache_creation_rate = $5, claude_cache_read_rate = $6, \
                    fixed_rate = $7, duration_rate = $8, billing_rule = $9, \
                    pricing_tiers = $10, extended_config = $11, \
                    is_active = 1, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = $12",
            )
            .bind(&f.billing_type)
            .bind(f.prompt_rate)
            .bind(f.completion_rate)
            .bind(f.cached_rate)
            .bind(f.claude_cache_creation_rate)
            .bind(f.claude_cache_read_rate)
            .bind(f.fixed_rate)
            .bind(f.duration_rate)
            .bind(&f.billing_rule)
            .bind(&f.pricing_tiers)
            .bind(&f.extended_config)
            .bind(*existing_id)
            .execute(&db.pool)
            .await?;
            *is_active = 1;
            *cached_snap = f.clone();
        }
        return Ok(Some((*existing_id, f)));
    }

    let display_name = remote_model
        .get("display_name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| remote_model.get("model_id").and_then(Value::as_str))
        .unwrap_or("上游模型");
    let raw_name = b
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(display_name);
    let name_exists: Option<i64> =
        sqlx::query_scalar("SELECT id FROM billing_rules WHERE name = $1 LIMIT 1")
            .bind(raw_name)
            .fetch_optional(&db.pool)
            .await?;
    let final_name = if name_exists.is_some() {
        format!("{raw_name} · {pid}")
    } else {
        raw_name.to_string()
    };

    let new_id: i64 = sqlx::query_scalar(
        "INSERT INTO billing_rules \
            (name, billing_type, prompt_rate, completion_rate, cached_rate, \
             claude_cache_creation_rate, claude_cache_read_rate, fixed_rate, duration_rate, \
             billing_rule, pricing_tiers, extended_config, is_active, is_system, pid, \
             provider_id, type_id, pricing_type, sort_order) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 1, 0, $13, $14, $15, 'custom', 0) \
         RETURNING id",
    )
    .bind(&final_name)
    .bind(&f.billing_type)
    .bind(f.prompt_rate)
    .bind(f.completion_rate)
    .bind(f.cached_rate)
    .bind(f.claude_cache_creation_rate)
    .bind(f.claude_cache_read_rate)
    .bind(f.fixed_rate)
    .bind(f.duration_rate)
    .bind(&f.billing_rule)
    .bind(&f.pricing_tiers)
    .bind(&f.extended_config)
    .bind(&pid)
    .bind(provider_id)
    .bind(type_id)
    .fetch_one(&db.pool)
    .await?;

    cache.insert(pid_key, (new_id, 1, f.clone()));
    Ok(Some((new_id, f)))
}

async fn load_taken_mids_for_source(
    db: &crate::db::Database,
    source_code: &str,
) -> AppResult<HashSet<String>> {
    let code = source_code.trim().to_ascii_uppercase();
    if code.is_empty() {
        return Ok(HashSet::new());
    }
    let prefix_like = format!("{code}-%");
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT mid FROM models WHERE mid LIKE $1 \
         UNION \
         SELECT mid FROM model_library WHERE mid LIKE $1",
    )
    .bind(&prefix_like)
    .fetch_all(&db.pool)
    .await?;
    Ok(rows.into_iter().collect())
}

fn allocate_cached_local_mid(
    taken: &mut HashSet<String>,
    source_code: &str,
    remote_mid: &str,
) -> String {
    let base = format_source_local_mid(source_code, remote_mid);
    if !base.is_empty() && !taken.contains(&base) {
        taken.insert(base.clone());
        return base;
    }
    for seq in 2..=1000_i64 {
        let candidate = format!("{base}-{seq}");
        if !taken.contains(&candidate) {
            taken.insert(candidate.clone());
            return candidate;
        }
    }
    let fallback = format!("{base}-{}", Utc::now().timestamp_millis() % 1_000_000);
    taken.insert(fallback.clone());
    fallback
}

struct MirrorComputedPricing {
    site_discount: f64,
    site_discount_enabled: i64,
    global_discount: f64,
    global_discount_enabled: i64,
    voucher_site_discount: f64,
    cache_read_site_discount: f64,
    cache_read_site_discount_enabled: i64,
    cache_read_global_discount: f64,
    cache_read_global_discount_enabled: i64,
    cache_read_voucher_site_discount: f64,
    cache_read_voucher_site_discount_enabled: i64,
    discount_schedule: String,
    cost_inverted: i64,
    remote_effective_discount: f64,
}

#[allow(clippy::too_many_arguments)]
fn compute_mirror_target_pricing(
    remote_model: &Value,
    billing_snap: &LocalBillingSnapshot,
    pricing_mode: &str,
    markup_value: f64,
    guard_mode: &str,
    existing_voucher_disc: f64,
    existing_voucher_en: i64,
    existing_cr_voucher_disc: f64,
    existing_cr_voucher_en: i64,
    site_tz: &str,
    current_dt: chrono::NaiveDateTime,
    current_weekday: chrono::Weekday,
) -> MirrorComputedPricing {
    let profile = extract_upstream_discount_profile(remote_model);
    let remote_eff = profile.current_effective_discount;
    let base_inflation = Some(1.0_f64);
    let is_chat_cr = is_remote_chat_cache_read(remote_model, billing_snap);
    let eff_guard = resolve_effective_price_guard(guard_mode, pricing_mode, AUTO_RAISE_BOTH_INHERIT);

    let (site_disc, site_en, mut global_disc, mut global_en) = if is_price_sync_mode(pricing_mode) {
        let (s, g) = compute_price_sync_targets(&profile, true, 1.0, 1.0);
        (s, 1_i64, g, 1_i64)
    } else {
        let eff_cost = compute_local_cost_rate(profile.regular_effective_discount, 1.0);
        let target = compute_guarded_discount(eff_cost, pricing_mode, markup_value);
        (target, 1_i64, target, 1_i64)
    };

    let voucher_disc = if existing_voucher_en == 1 && existing_voucher_disc < site_disc - 1e-6 {
        site_disc
    } else {
        existing_voucher_disc
    };

    let discount_schedule = if profile.has_dynamic_schedule() {
        if global_en != 1 {
            global_en = 1;
            global_disc = site_disc;
        }
        build_local_discount_schedule_from_upstream(
            &profile,
            1.0,
            1.0,
            site_disc,
            global_disc,
            pricing_mode,
            markup_value,
            site_tz,
        )
    } else {
        String::new()
    };

    let (cr_site_en, cr_site, cr_global_en, cr_global, cr_voucher_en, cr_voucher) =
        if is_price_sync_mode(pricing_mode) && is_chat_cr {
            let t = compute_price_sync_cache_read_target(&profile, 1.0, 1.0, site_disc, global_disc);
            let next_v = if existing_voucher_en == 1 {
                voucher_disc.max(t.site_discount)
            } else {
                existing_cr_voucher_disc
            };
            let next_v_en = if existing_voucher_en == 1 && next_v > voucher_disc + 1e-6 {
                1_i64
            } else {
                existing_cr_voucher_en
            };
            (
                t.site_enabled,
                t.site_discount,
                t.global_enabled,
                t.global_discount,
                next_v_en,
                next_v,
            )
        } else if is_chat_cr {
            let cr_guard = compute_cache_read_guard_floor(
                &profile,
                base_inflation,
                1.0,
                eff_guard,
                pricing_mode,
                markup_value,
            );
            let (cs, cg, cv) =
                compute_cache_read_floors(site_disc, site_en, global_disc, voucher_disc, cr_guard);
            let need_s = cs > site_disc + 1e-6;
            let need_g = global_en == 1 && cg > global_disc + 1e-6;
            let need_v = existing_voucher_en == 1 && cv > voucher_disc + 1e-6;
            (
                i64::from(need_s),
                if need_s { cs } else { site_disc },
                i64::from(need_g),
                if need_g { cg } else { global_disc },
                if need_v { 1 } else { existing_cr_voucher_en },
                if need_v { cv } else { existing_cr_voucher_disc },
            )
        } else {
            (
                0_i64,
                site_disc,
                0_i64,
                global_disc,
                0_i64,
                voucher_disc,
            )
        };

    let pricing_for_guard = LocalPricingRow {
        site_discount: site_disc,
        site_discount_enabled: site_en,
        global_discount: global_disc,
        global_discount_enabled: global_en,
        discount_schedule: discount_schedule.clone(),
        voucher_site_discount: voucher_disc,
        voucher_site_discount_enabled: existing_voucher_en,
    };
    let (_, _, inv) = evaluate_local_pricing_guard(
        &profile,
        true,
        base_inflation,
        1.0,
        &pricing_for_guard,
        current_dt,
        current_weekday,
    );

    MirrorComputedPricing {
        site_discount: site_disc,
        site_discount_enabled: site_en,
        global_discount: global_disc,
        global_discount_enabled: global_en,
        voucher_site_discount: voucher_disc,
        cache_read_site_discount: cr_site,
        cache_read_site_discount_enabled: cr_site_en,
        cache_read_global_discount: cr_global,
        cache_read_global_discount_enabled: cr_global_en,
        cache_read_voucher_site_discount: cr_voucher,
        cache_read_voucher_site_discount_enabled: cr_voucher_en,
        discount_schedule,
        cost_inverted: i64::from(inv),
        remote_effective_discount: remote_eff,
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_mirror_sync_job(
    state: Arc<AppState>,
    job_id: i64,
    source_id: i64,
    action: String,
    trigger_type: String,
    clear_site_first: bool,
    disable_manual_channels: bool,
    force_allow_empty: bool,
    prefetched_models: Option<Vec<Value>>,
) {
    let mut progress = JobProgressDelta {
        status: "running",
        phase: "fetching",
        ..Default::default()
    };
    flush_job_progress(&state.db, job_id, &progress).await;

    let res = execute_mirror_sync_pipeline(
        &state,
        job_id,
        source_id,
        &action,
        &trigger_type,
        clear_site_first,
        disable_manual_channels,
        force_allow_empty,
        prefetched_models,
        &mut progress,
    )
    .await;

    match res {
        Ok(()) => {
            if progress.guard_triggered == 1 {
                progress.status = "completed";
                progress.phase = "aborted_guard";
            } else {
                progress.status = "completed";
                progress.phase = "done";
            }
            progress.finished = true;
            flush_job_progress(&state.db, job_id, &progress).await;
            prune_old_mirror_jobs(&state.db, source_id).await;
        }
        Err(err) => {
            tracing::warn!(
                "[TkeapiModelSource][Mirror] 镜像异步任务失败(source_id={}, job_id={}, action={}): {}",
                source_id,
                job_id,
                action,
                err
            );
            progress.status = "failed";
            progress.phase = "done";
            progress.error_message = err.to_string();
            progress.finished = true;
            flush_job_progress(&state.db, job_id, &progress).await;
            prune_old_mirror_jobs(&state.db, source_id).await;
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn execute_mirror_sync_pipeline(
    state: &Arc<AppState>,
    job_id: i64,
    source_id: i64,
    _action: &str,
    trigger_type: &str,
    clear_site_first: bool,
    disable_manual_channels: bool,
    force_allow_empty: bool,
    prefetched_models: Option<Vec<Value>>,
    progress: &mut JobProgressDelta,
) -> AppResult<()> {
    let mut row = load_source_by_id(state, source_id).await?;
    let source_code = ensure_source_code(state, &mut row).await?;

    let is_prefetched = prefetched_models.is_some();
    // 1. 拉取源站最新账户余额、密钥状态与全量模型快照（开启镜像前置已拉取时直接复用）
    let (remote_models, row) = match prefetched_models {
        Some(models) => (models, row),
        None => {
            let models = fetch_mirror_snapshot_or_err(
                state,
                &row,
                true,
                "拉取源站模型失败，现有镜像不变",
            )
            .await?;
            // 重新读取已落库的最新源信息（含更新后的币种、白名单与余额）
            (models, load_source_by_id(state, source_id).await?)
        }
    };
    if row.mirror_enabled != 1 {
        return Ok(());
    }

    let allowed_models = parse_allowed_models(&row.llm_token_allowed_models);
    let excluded_list = parse_mirror_excluded_mids(&row.mirror_excluded_mids);
    let excluded_set: HashSet<&str> = excluded_list.iter().map(String::as_str).collect();

    // 筛选上游有效可售模型
    let eligible_models = filter_eligible_mirror_models(
        &remote_models,
        &allowed_models,
        &excluded_set,
        Some(progress),
    );

    // 2. 防误杀空列表 / 骤降熔断检查（开启镜像前置已校验并已清零 mirror_empty_strike）
    if !is_prefetched {
        let current_active_count = count_active_source_models(&state.db, source_id).await?;
        if let Some(guard_reason) = should_trigger_empty_drop_guard(
            current_active_count,
            eligible_models.len() as i64,
            force_allow_empty,
        ) {
            let next_strike = row.mirror_empty_strike.saturating_add(1);
            let allow_proceed = trigger_type == "patrol" && next_strike >= 2;
            if !allow_proceed {
                sqlx::query(
                    "UPDATE tkeapi_model_sources SET mirror_empty_strike = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2",
                )
                .bind(next_strike)
                .bind(source_id)
                .execute(&state.db.pool)
                .await?;
                progress.guard_triggered = 1;
                progress.warnings.push(guard_reason);
                let _ = sync_managed_channel_with_row(state, &row).await;
                return Ok(());
            }
        }
        if row.mirror_empty_strike != 0 {
            let _ = sqlx::query(
                "UPDATE tkeapi_model_sources SET mirror_empty_strike = 0, updated_at = CURRENT_TIMESTAMP WHERE id = $1",
            )
            .bind(source_id)
            .execute(&state.db.pool)
            .await;
        }
    }

    // 3. 开启/切换镜像时的 Set-Based 批量清场（每类仅 1 条 SQL，毫秒级，不硬删，保在途任务）
    if clear_site_first {
        progress.phase = "clearing_site";
        flush_job_progress(&state.db, job_id, progress).await;

        let existing_backup = parse_mirror_backup(&row.mirror_backup_json);
        let mut captured_backup = MirrorBackupSnapshot::default();

        // 3a. 下架所有不属于本镜像源的当前已上架模型
        let non_mirror_listed_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT m.id FROM models m \
             WHERE m.is_listed = 1 \
               AND NOT EXISTS ( \
                   SELECT 1 FROM tkeapi_model_source_bindings b \
                   WHERE b.source_id = $1 AND b.local_model_id = m.id \
               )",
        )
        .bind(source_id)
        .fetch_all(&state.db.pool)
        .await?;
        if !non_mirror_listed_ids.is_empty() {
            // 仅把非其他模型源独占的本地模型记入可恢复列表；其他源专属模型由其源恢复逻辑接管
            let pure_local_ids: Vec<i64> = sqlx::query_scalar(
                "SELECT m.id FROM models m \
                 WHERE m.id = ANY($1) \
                   AND (COALESCE(m.library_mid, '') <> '' \
                        OR NOT EXISTS (SELECT 1 FROM tkeapi_model_source_bindings b WHERE b.local_model_id = m.id))",
            )
            .bind(&non_mirror_listed_ids)
            .fetch_all(&state.db.pool)
            .await?;
            captured_backup.unlisted_local_model_ids = pure_local_ids;

            for chunk in non_mirror_listed_ids.chunks(MIRROR_DELIST_BATCH_SIZE) {
                let affected = sqlx::query(
                    "UPDATE models SET is_listed = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ANY($1)",
                )
                .bind(chunk)
                .execute(&state.db.pool)
                .await?
                .rows_affected() as i64;
                progress.cleared_local_models += affected;
                tokio::task::yield_now().await;
            }
        }

        // 3b. 停用所有其他 TKEAPI 模型源、其绑定、其独占模型及其托管渠道/配置
        let other_enabled_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM tkeapi_model_sources WHERE id <> $1 AND is_enabled = 1",
        )
        .bind(source_id)
        .fetch_all(&state.db.pool)
        .await?;
        captured_backup.disabled_other_source_ids = other_enabled_ids.clone();

        let disabled_sources = sqlx::query(
            "UPDATE tkeapi_model_sources \
             SET is_enabled = 0, mirror_enabled = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE id <> $1 AND (is_enabled <> 0 OR mirror_enabled <> 0)",
        )
        .bind(source_id)
        .execute(&state.db.pool)
        .await?
        .rows_affected() as i64;
        progress.disabled_other_sources = disabled_sources;

        let disabled_binding_ids: Vec<i64> = sqlx::query_scalar(
            "UPDATE tkeapi_model_source_bindings \
             SET is_active = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE source_id <> $1 AND is_active <> 0 \
             RETURNING id",
        )
        .bind(source_id)
        .fetch_all(&state.db.pool)
        .await?;
        captured_backup.disabled_other_binding_ids = Some(disabled_binding_ids);

        let _ = sqlx::query(
            "UPDATE models m SET is_active = 0, is_listed = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE COALESCE(m.library_mid, '') = '' \
               AND EXISTS (SELECT 1 FROM tkeapi_model_source_bindings b WHERE b.local_model_id = m.id AND b.source_id <> $1) \
               AND NOT EXISTS (SELECT 1 FROM tkeapi_model_source_bindings b WHERE b.local_model_id = m.id AND b.source_id = $1)",
        )
        .bind(source_id)
        .execute(&state.db.pool)
        .await;

        let own_yid = format!("{MANAGED_CONFIG_YID_PREFIX}{source_id}");
        let own_group_aid = managed_channel_group_aid(source_id);
        let own_bucket_prefix = managed_channel_bucket_prefix(source_id);
        let _ = sqlx::query(
            "UPDATE channel_configs SET status = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE starts_with(COALESCE(yid, ''), $1) AND yid <> $2 AND status <> 0",
        )
        .bind(MANAGED_CONFIG_YID_PREFIX)
        .bind(&own_yid)
        .execute(&state.db.pool)
        .await;
        let _ = sqlx::query(
            "UPDATE channels SET status = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE starts_with(COALESCE(group_aid, ''), $1) \
               AND group_aid <> $2 \
               AND NOT starts_with(COALESCE(group_aid, ''), $3) \
               AND status <> 0",
        )
        .bind(MANAGED_CHANNEL_GROUP_AID_PREFIX)
        .bind(&own_group_aid)
        .bind(&own_bucket_prefix)
        .execute(&state.db.pool)
        .await;

        // 3c. 可选暂停非托管手动渠道分组（默认开启，防止通配符 "*" 或同名 model_id 抢流）
        if disable_manual_channels {
            let manual_ids: Vec<i64> = sqlx::query_scalar(
                "SELECT id FROM channels \
                 WHERE status = 1 AND NOT starts_with(COALESCE(group_aid, ''), $1)",
            )
            .bind(MANAGED_CHANNEL_GROUP_AID_PREFIX)
            .fetch_all(&state.db.pool)
            .await?;
            if !manual_ids.is_empty() {
                captured_backup.disabled_manual_channel_ids = manual_ids.clone();
                let affected = sqlx::query(
                    "UPDATE channels SET status = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ANY($1)",
                )
                .bind(&manual_ids)
                .execute(&state.db.pool)
                .await?
                .rows_affected() as i64;
                progress.disabled_manual_channels = affected;
            }
        }

        // 仅在尚未存有原站点备份快照时落库（切换镜像 A -> B 时保留最初站点快照）
        if existing_backup.is_empty() && !captured_backup.is_empty() {
            let backup_json =
                serde_json::to_string(&captured_backup).unwrap_or_else(|_| "{}".to_string());
            let _ = sqlx::query(
                "UPDATE tkeapi_model_sources SET mirror_backup_json = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2",
            )
            .bind(&backup_json)
            .bind(source_id)
            .execute(&state.db.pool)
            .await;
        }
    }

    // 4. 预加载内存字典 + 增量 Diff + 分批短执行同步源站模型
    progress.phase = "syncing_models";
    progress.total_items = eligible_models.len() as i64;
    progress.processed_items = 0;
    flush_job_progress(&state.db, job_id, progress).await;

    let tkeapi_fwd_id = ensure_tkeapi_passthrough_forward_rule_id(state).await?;
    let fwd_json = serde_json::to_string(&vec![tkeapi_fwd_id]).unwrap_or_else(|_| "[]".into());
    let mut providers_map = load_class_name_map(&state.db, "model_providers").await?;
    let mut api_providers_map = load_class_name_map(&state.db, "model_api_providers").await?;
    let mut types_map = load_class_name_map(&state.db, "model_types").await?;
    let mut billing_rules_cache = load_source_billing_rules_cache(&state.db, &source_code).await?;
    let mut taken_mids = load_taken_mids_for_source(&state.db, &source_code).await?;

    let existing_rows: Vec<ExistingMirrorBindingRow> = sqlx::query_as(
        "SELECT b.id AS binding_id, b.remote_mid, COALESCE(b.remote_model_id, '') AS remote_model_id, \
                b.local_model_id, COALESCE(b.local_mid, '') AS local_mid, \
                COALESCE(b.markup_mode, 'sync') AS markup_mode, COALESCE(b.markup_value, 0.0) AS markup_value, \
                b.last_remote_effective_discount, b.cost_inverted, b.remote_missing, \
                b.is_active AS binding_active, COALESCE(b.sync_discount_schedule, 1) AS sync_discount_schedule, \
                COALESCE(b.auto_raise_both_mode, 0) AS auto_raise_both_mode, \
                COALESCE(b.billing_currency_version, 0) AS billing_currency_version, \
                m.id AS model_exists, COALESCE(m.name, '') AS model_name, \
                COALESCE(m.model_id, '') AS model_key, COALESCE(m.is_active, 0) AS model_is_active, \
                COALESCE(m.is_listed, 0) AS model_is_listed, \
                m.provider_id, m.api_provider_id, m.type_id, m.billing_rule_id, \
                COALESCE(m.pre_deduction, 1.0) AS pre_deduction, \
                COALESCE(m.logo, '') AS logo, COALESCE(m.description, '') AS description, \
                COALESCE(m.feature_attributes, '') AS feature_attributes, \
                COALESCE(m.sort_order, 0) AS sort_order, \
                COALESCE(m.site_discount, 1.0) AS site_discount, \
                COALESCE(m.site_discount_enabled, 0) AS site_discount_enabled, \
                COALESCE(m.global_discount, 1.0) AS global_discount, \
                COALESCE(m.global_discount_enabled, 0) AS global_discount_enabled, \
                COALESCE(m.voucher_site_discount, 1.0) AS voucher_site_discount, \
                COALESCE(m.voucher_site_discount_enabled, 0) AS voucher_site_discount_enabled, \
                COALESCE(m.cache_read_site_discount, 1.0) AS cache_read_site_discount, \
                COALESCE(m.cache_read_site_discount_enabled, 0)::bigint AS cache_read_site_discount_enabled, \
                COALESCE(m.cache_read_global_discount, 1.0) AS cache_read_global_discount, \
                COALESCE(m.cache_read_global_discount_enabled, 0)::bigint AS cache_read_global_discount_enabled, \
                COALESCE(m.cache_read_voucher_site_discount, 1.0) AS cache_read_voucher_site_discount, \
                COALESCE(m.cache_read_voucher_site_discount_enabled, 0)::bigint AS cache_read_voucher_site_discount_enabled, \
                COALESCE(m.discount_schedule, '') AS discount_schedule \
         FROM tkeapi_model_source_bindings b \
         LEFT JOIN models m ON m.id = b.local_model_id \
         WHERE b.source_id = $1 \
         ORDER BY b.id ASC",
    )
    .bind(source_id)
    .fetch_all(&state.db.pool)
    .await?;

    let mut existing_by_remote_mid: HashMap<String, ExistingMirrorBindingRow> =
        HashMap::with_capacity(existing_rows.len());
    let mut dead_binding_ids: Vec<i64> = Vec::new();
    for r in existing_rows {
        if r.model_exists.is_none() {
            dead_binding_ids.push(r.binding_id);
        } else {
            existing_by_remote_mid.insert(r.remote_mid.trim().to_string(), r);
        }
    }
    if !dead_binding_ids.is_empty() {
        let _ = sqlx::query("DELETE FROM tkeapi_model_source_bindings WHERE id = ANY($1)")
            .bind(&dead_binding_ids)
            .execute(&state.db.pool)
            .await;
    }

    let currency_ctx = resolve_source_currency_context(state, &row).await;
    let effective_fx = currency_ctx.effective_currency_rate;
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let current_dt = crate::models::site_now_naive(site_tz.as_ref());
    let current_weekday = current_dt.weekday();

    let pricing_mode = normalize_mirror_pricing_mode(Some(&row.mirror_pricing_mode));
    let markup_value = normalize_mirror_markup_value(&pricing_mode, row.mirror_markup_value);
    let sync_metadata = row.mirror_sync_metadata != 0;
    let total_remote = remote_models.len();
    let mut any_br_rebound = false;
    let mut processed_remote_mids: HashSet<&str> = HashSet::with_capacity(eligible_models.len());

    for chunk in eligible_models.chunks(MIRROR_SYNC_BATCH_SIZE) {
        for &(orig_idx, rm, remote_mid, remote_model_id) in chunk {
            processed_remote_mids.insert(remote_mid);

            let provider_name = rm.get("provider").and_then(Value::as_str).unwrap_or("");
            let api_provider_name = rm.get("api_provider").and_then(Value::as_str).unwrap_or("");
            let category_name = rm.get("category").and_then(Value::as_str).unwrap_or("");

            let provider_id =
                ensure_cached_class_id(&state.db, "model_providers", &mut providers_map, provider_name)
                    .await?;
            let api_provider_id = ensure_cached_class_id(
                &state.db,
                "model_api_providers",
                &mut api_providers_map,
                api_provider_name,
            )
            .await?;
            let type_id =
                ensure_cached_class_id(&state.db, "model_types", &mut types_map, category_name)
                    .await?;

            let Some((br_id, br_snap)) = ensure_cached_source_billing_rule(
                &state.db,
                &source_code,
                &mut billing_rules_cache,
                rm,
                provider_id,
                type_id,
                site_tz.as_ref(),
                effective_fx,
            )
            .await?
            else {
                progress.skipped_count += 1;
                progress.processed_items += 1;
                continue;
            };

            let display_name = rm
                .get("display_name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(remote_model_id);
            let original_id = rm
                .get("original_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let raw_pre_deduction = rm
                .get("pre_deduction")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.0);
            let pre_deduction =
                sanitize_positive_f64(raw_pre_deduction * effective_fx, raw_pre_deduction);
            let logo = rm
                .get("logo")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let description = rm
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let feature_attributes = rm
                .get("feature_attributes")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("");
            let sort_order = resolve_mirror_model_sort_order(rm, orig_idx, total_remote);

            if let Some(ex) = existing_by_remote_mid.get(remote_mid) {
                let computed = compute_mirror_target_pricing(
                    rm,
                    &br_snap,
                    &pricing_mode,
                    markup_value,
                    &row.price_guard_mode,
                    ex.voucher_site_discount,
                    ex.voucher_site_discount_enabled,
                    ex.cache_read_voucher_site_discount,
                    ex.cache_read_voucher_site_discount_enabled,
                    site_tz.as_ref(),
                    current_dt,
                    current_weekday,
                );

                // 判断是否原位恢复上架
                let was_offline = ex.model_is_listed != 1
                    || ex.model_is_active != 1
                    || ex.binding_active != 1
                    || ex.remote_missing != 0;

                // 若原绑定挂的是本源旧 PID 规则且本次变更为新 PID，标记清理旧规则
                if ex.billing_rule_id != Some(br_id) {
                    let expected_pid = resolve_expected_source_billing_pid(&source_code, rm);
                    if is_source_owned_billing_pid(&source_code, &expected_pid, 0) {
                        any_br_rebound = true;
                    }
                }

                let next_name = if sync_metadata {
                    display_name
                } else {
                    ex.model_name.as_str()
                };
                let next_model_key = if sync_metadata {
                    remote_model_id
                } else {
                    ex.model_key.as_str()
                };
                let next_provider_id = if sync_metadata { provider_id } else { ex.provider_id };
                let next_api_provider_id = if sync_metadata {
                    api_provider_id
                } else {
                    ex.api_provider_id
                };
                let next_type_id = if sync_metadata { type_id } else { ex.type_id };
                let next_pre = if sync_metadata {
                    pre_deduction
                } else {
                    ex.pre_deduction
                };
                let next_logo = if sync_metadata {
                    logo
                } else {
                    ex.logo.as_str()
                };
                let next_desc = if sync_metadata {
                    description
                } else {
                    ex.description.as_str()
                };
                let next_feat = if sync_metadata {
                    feature_attributes
                } else {
                    ex.feature_attributes.as_str()
                };
                let next_sort = if sync_metadata {
                    sort_order
                } else {
                    ex.sort_order
                };

                let model_dirty = was_offline
                    || ex.billing_rule_id != Some(br_id)
                    || ex.model_name != next_name
                    || ex.model_key != next_model_key
                    || ex.provider_id != next_provider_id
                    || ex.api_provider_id != next_api_provider_id
                    || ex.type_id != next_type_id
                    || (ex.pre_deduction - next_pre).abs() > 1e-6
                    || ex.logo != next_logo
                    || ex.description != next_desc
                    || ex.feature_attributes != next_feat
                    || ex.sort_order != next_sort
                    || (ex.site_discount - computed.site_discount).abs() > 1e-6
                    || ex.site_discount_enabled != computed.site_discount_enabled
                    || (ex.global_discount - computed.global_discount).abs() > 1e-6
                    || ex.global_discount_enabled != computed.global_discount_enabled
                    || (ex.voucher_site_discount - computed.voucher_site_discount).abs() > 1e-6
                    || (ex.cache_read_site_discount - computed.cache_read_site_discount).abs() > 1e-6
                    || ex.cache_read_site_discount_enabled != computed.cache_read_site_discount_enabled
                    || (ex.cache_read_global_discount - computed.cache_read_global_discount).abs()
                        > 1e-6
                    || ex.cache_read_global_discount_enabled
                        != computed.cache_read_global_discount_enabled
                    || (ex.cache_read_voucher_site_discount
                        - computed.cache_read_voucher_site_discount)
                        .abs()
                        > 1e-6
                    || ex.cache_read_voucher_site_discount_enabled
                        != computed.cache_read_voucher_site_discount_enabled
                    || ex.discount_schedule != computed.discount_schedule;

                let binding_dirty = was_offline
                    || ex.remote_model_id != remote_model_id
                    || ex.markup_mode != pricing_mode
                    || (ex.markup_value - markup_value).abs() > 1e-6
                    || ex.sync_discount_schedule != 1
                    || ex.auto_raise_both_mode != AUTO_RAISE_BOTH_INHERIT
                    || ex.cost_inverted != computed.cost_inverted
                    || ex.billing_currency_version != 1
                    || ex.last_remote_effective_discount
                        .is_none_or(|d| (d - computed.remote_effective_discount).abs() > 1e-6);

                if model_dirty {
                    let logo_opt = (!next_logo.is_empty()).then_some(next_logo);
                    let desc_opt = (!next_desc.is_empty()).then_some(next_desc);
                    let feat_opt = (!next_feat.is_empty()).then_some(next_feat);
                    sqlx::query(
                        "UPDATE models SET \
                            name = $1, model_id = $2, provider_id = $3, api_provider_id = $4, type_id = $5, \
                            billing_rule_id = $6, pre_deduction = $7, \
                            logo = $8, description = $9, feature_attributes = $10, sort_order = $11, \
                            site_discount = $12, site_discount_enabled = $13, \
                            global_discount = $14, global_discount_enabled = $15, \
                            voucher_site_discount = $16, \
                            cache_read_site_discount = $17, cache_read_site_discount_enabled = $18, \
                            cache_read_global_discount = $19, cache_read_global_discount_enabled = $20, \
                            cache_read_voucher_site_discount = $21, cache_read_voucher_site_discount_enabled = $22, \
                            discount_schedule = $23, \
                            is_active = 1, is_listed = 1, updated_at = CURRENT_TIMESTAMP \
                         WHERE id = $24",
                    )
                    .bind(next_name)
                    .bind(next_model_key)
                    .bind(next_provider_id)
                    .bind(next_api_provider_id)
                    .bind(next_type_id)
                    .bind(br_id)
                    .bind(next_pre)
                    .bind(logo_opt)
                    .bind(desc_opt)
                    .bind(feat_opt)
                    .bind(next_sort)
                    .bind(computed.site_discount)
                    .bind(computed.site_discount_enabled)
                    .bind(computed.global_discount)
                    .bind(computed.global_discount_enabled)
                    .bind(computed.voucher_site_discount)
                    .bind(computed.cache_read_site_discount)
                    .bind(computed.cache_read_site_discount_enabled)
                    .bind(computed.cache_read_global_discount)
                    .bind(computed.cache_read_global_discount_enabled)
                    .bind(computed.cache_read_voucher_site_discount)
                    .bind(computed.cache_read_voucher_site_discount_enabled)
                    .bind(&computed.discount_schedule)
                    .bind(ex.local_model_id)
                    .execute(&state.db.pool)
                    .await?;

                    if next_model_key != ex.model_key {
                        crate::api::plugins::lock_pg2026_model_scheme_by_mid(
                            state,
                            ex.local_model_id,
                            &ex.local_mid,
                            None,
                            &ex.model_key,
                        )
                        .await;
                    }
                }

                if binding_dirty {
                    sqlx::query(
                        "UPDATE tkeapi_model_source_bindings SET \
                            remote_model_id = $1, markup_mode = $2, markup_value = $3, \
                            last_remote_effective_discount = $4, cost_inverted = $5, \
                            remote_missing = 0, is_active = 1, sync_discount_schedule = 1, \
                            auto_raise_both_mode = $6, billing_currency_version = 1, \
                            last_price_synced_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
                         WHERE id = $7",
                    )
                    .bind(remote_model_id)
                    .bind(&pricing_mode)
                    .bind(markup_value)
                    .bind(computed.remote_effective_discount)
                    .bind(computed.cost_inverted)
                    .bind(AUTO_RAISE_BOTH_INHERIT)
                    .bind(ex.binding_id)
                    .execute(&state.db.pool)
                    .await?;
                }

                if model_dirty || binding_dirty {
                    if ex.remote_model_id != remote_model_id || next_model_key != ex.model_key {
                        let _ = sync_model_alias_for_local_model(
                            &state.db,
                            ex.local_model_id,
                            Some(&ex.remote_model_id),
                        )
                        .await;
                    }
                    if was_offline {
                        progress.relisted_count += 1;
                    } else {
                        progress.updated_count += 1;
                    }
                }
            } else {
                // 新模型：无锁分配本地 MID 并建行 + 绑定
                let computed = compute_mirror_target_pricing(
                    rm,
                    &br_snap,
                    &pricing_mode,
                    markup_value,
                    &row.price_guard_mode,
                    1.0,
                    0,
                    1.0,
                    0,
                    site_tz.as_ref(),
                    current_dt,
                    current_weekday,
                );
                let new_mid = allocate_cached_local_mid(&mut taken_mids, &source_code, remote_mid);
                let logo_opt = (!logo.is_empty()).then_some(logo);
                let desc_opt = (!description.is_empty()).then_some(description);
                let feat_opt = (!feature_attributes.is_empty()).then_some(feature_attributes);
                let remark = format!("源自 TKEAPI 源站镜像「{}」", row.name);

                let local_model_id: i64 = sqlx::query_scalar(
                    "INSERT INTO models \
                        (mid, name, model_id, original_id, model_id_alias, provider_id, api_provider_id, \
                         type_id, forward_rule_ids, billing_rule_id, pre_deduction, \
                         site_discount, site_discount_enabled, global_discount, global_discount_enabled, \
                         cache_read_site_discount, cache_read_site_discount_enabled, \
                         cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled, \
                         cache_read_global_discount, cache_read_global_discount_enabled, \
                         discount_schedule, is_active, enable_log_content, is_listed, sort_order, \
                         logo, remark, description, feature_attributes) \
                     VALUES ($1, $2, $3, $4, '', $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, \
                             $15, $16, $17, $18, $19, $20, $21, 1, 0, 1, $22, $23, $24, $25, $26) \
                     RETURNING id",
                )
                .bind(&new_mid)
                .bind(display_name)
                .bind(remote_model_id)
                .bind(original_id)
                .bind(provider_id)
                .bind(api_provider_id)
                .bind(type_id)
                .bind(&fwd_json)
                .bind(br_id)
                .bind(pre_deduction)
                .bind(computed.site_discount)
                .bind(computed.site_discount_enabled)
                .bind(computed.global_discount)
                .bind(computed.global_discount_enabled)
                .bind(computed.cache_read_site_discount)
                .bind(computed.cache_read_site_discount_enabled)
                .bind(computed.cache_read_voucher_site_discount)
                .bind(computed.cache_read_voucher_site_discount_enabled)
                .bind(computed.cache_read_global_discount)
                .bind(computed.cache_read_global_discount_enabled)
                .bind(&computed.discount_schedule)
                .bind(sort_order)
                .bind(logo_opt)
                .bind(&remark)
                .bind(desc_opt)
                .bind(feat_opt)
                .fetch_one(&state.db.pool)
                .await?;

                crate::api::plugins::lock_pg2026_model_scheme_by_mid(
                    state,
                    local_model_id,
                    &new_mid,
                    None,
                    remote_model_id,
                )
                .await;

                sqlx::query(
                    "INSERT INTO tkeapi_model_source_bindings \
                        (source_id, remote_mid, remote_model_id, local_model_id, local_mid, \
                         markup_mode, markup_value, last_remote_effective_discount, \
                         cost_inverted, remote_missing, is_active, sync_discount_schedule, \
                         auto_raise_both_mode, auto_sync_minutes, last_price_synced_at, \
                         access_scope_mode, user_groups, exclude_user_groups, billing_currency_version) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 0, 1, 1, $10, $11, CURRENT_TIMESTAMP, $12, '[]', '[]', 1) \
                     ON CONFLICT (source_id, remote_mid) DO UPDATE SET \
                         remote_model_id = EXCLUDED.remote_model_id, \
                         local_model_id = EXCLUDED.local_model_id, \
                         local_mid = EXCLUDED.local_mid, \
                         markup_mode = EXCLUDED.markup_mode, \
                         markup_value = EXCLUDED.markup_value, \
                         last_remote_effective_discount = EXCLUDED.last_remote_effective_discount, \
                         cost_inverted = EXCLUDED.cost_inverted, \
                         remote_missing = 0, is_active = 1, sync_discount_schedule = 1, \
                         auto_raise_both_mode = EXCLUDED.auto_raise_both_mode, \
                         billing_currency_version = 1, \
                         last_price_synced_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP",
                )
                .bind(source_id)
                .bind(remote_mid)
                .bind(remote_model_id)
                .bind(local_model_id)
                .bind(&new_mid)
                .bind(&pricing_mode)
                .bind(markup_value)
                .bind(computed.remote_effective_discount)
                .bind(computed.cost_inverted)
                .bind(AUTO_RAISE_BOTH_INHERIT)
                .bind(BINDING_AUTO_SYNC_FOLLOW_SOURCE)
                .bind(BINDING_ACCESS_ALL)
                .execute(&state.db.pool)
                .await?;

                progress.created_count += 1;
            }

            progress.processed_items += 1;
        }

        // 每批结束后刷进度心跳并主动让渡线程/连接给线上中继热路径
        flush_job_progress(&state.db, job_id, progress).await;
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    // 5. 批量软下架源站已下架或被屏蔽的模型（按 50 条分批 ANY($1) 更新）
    progress.phase = "delisting_removed";
    flush_job_progress(&state.db, job_id, progress).await;

    let mut missing_binding_ids: Vec<i64> = Vec::new();
    let mut excluded_binding_ids: Vec<i64> = Vec::new();
    let mut delist_model_ids: Vec<i64> = Vec::new();
    for (rmid, ex) in &existing_by_remote_mid {
        if processed_remote_mids.contains(rmid.as_str()) {
            continue;
        }
        let is_admin_excluded = excluded_set.contains(rmid.as_str());
        let expected_missing = i64::from(!is_admin_excluded);
        let needs_binding_update =
            ex.binding_active != 0 || ex.remote_missing != expected_missing;
        let needs_model_update = ex.model_is_listed != 0 || ex.model_is_active != 0;
        if needs_binding_update {
            if is_admin_excluded {
                excluded_binding_ids.push(ex.binding_id);
            } else {
                missing_binding_ids.push(ex.binding_id);
            }
        }
        if needs_model_update {
            delist_model_ids.push(ex.local_model_id);
        }
    }

    for chunk in missing_binding_ids.chunks(MIRROR_DELIST_BATCH_SIZE) {
        let _ = sqlx::query(
            "UPDATE tkeapi_model_source_bindings \
             SET is_active = 0, remote_missing = 1, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ANY($1)",
        )
        .bind(chunk)
        .execute(&state.db.pool)
        .await?;
        tokio::task::yield_now().await;
    }
    for chunk in excluded_binding_ids.chunks(MIRROR_DELIST_BATCH_SIZE) {
        let _ = sqlx::query(
            "UPDATE tkeapi_model_source_bindings \
             SET is_active = 0, remote_missing = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ANY($1)",
        )
        .bind(chunk)
        .execute(&state.db.pool)
        .await?;
        tokio::task::yield_now().await;
    }
    for chunk in delist_model_ids.chunks(MIRROR_DELIST_BATCH_SIZE) {
        let affected = sqlx::query(
            "UPDATE models SET is_listed = 0, is_active = 0, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ANY($1)",
        )
        .bind(chunk)
        .execute(&state.db.pool)
        .await?
        .rows_affected() as i64;
        progress.delisted_count += affected;
        flush_job_progress(&state.db, job_id, progress).await;
        tokio::task::yield_now().await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // 6. 尾部统一 1 次刷新受管渠道、清理无引用镜像计费规则与全局缓存
    progress.phase = "refreshing_cache";
    flush_job_progress(&state.db, job_id, progress).await;

    let fresh_row = load_source_by_id(state, source_id).await?;
    sync_managed_channel_with_row(state, &fresh_row).await?;
    if any_br_rebound {
        let _ = cleanup_unused_source_billing_rules(&state.db, &source_code, false).await;
    }
    crate::relay::router::invalidate_channel_cache();
    crate::relay::router::invalidate_channel_configs_cache();
    crate::api::plugins::notify_marketplace_data_changed(state).await;

    Ok(())
}

async fn run_mirror_restore_job(
    state: Arc<AppState>,
    job_id: i64,
    source_id: i64,
    backup: MirrorBackupSnapshot,
    unlist_mirror_models: bool,
) {
    let total = backup.unlisted_local_model_ids.len()
        + backup.disabled_other_source_ids.len()
        + backup.disabled_manual_channel_ids.len();
    let mut progress = JobProgressDelta {
        status: "running",
        phase: "restoring_backup",
        total_items: total as i64,
        ..Default::default()
    };
    flush_job_progress(&state.db, job_id, &progress).await;

    let res: AppResult<()> = async {
        // 1. 可选软下架本次镜像源名下模型
        if unlist_mirror_models {
            let mirror_model_ids: Vec<i64> = sqlx::query_scalar(
                "SELECT local_model_id FROM tkeapi_model_source_bindings WHERE source_id = $1",
            )
            .bind(source_id)
            .fetch_all(&state.db.pool)
            .await?;
            let _ = sqlx::query(
                "UPDATE tkeapi_model_source_bindings \
                 SET is_active = 0, updated_at = CURRENT_TIMESTAMP \
                 WHERE source_id = $1 AND is_active <> 0",
            )
            .bind(source_id)
            .execute(&state.db.pool)
            .await;
            for chunk in mirror_model_ids.chunks(MIRROR_DELIST_BATCH_SIZE) {
                let affected = sqlx::query(
                    "UPDATE models SET is_listed = 0, is_active = 0, updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ANY($1)",
                )
                .bind(chunk)
                .execute(&state.db.pool)
                .await?
                .rows_affected() as i64;
                progress.delisted_count += affected;
                tokio::task::yield_now().await;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            if let Ok(fresh) = load_source_by_id(&state, source_id).await {
                let _ = sync_managed_channel_with_row(&state, &fresh).await;
            }
        }

        // 2. 分批重新上架原本地模型
        for chunk in backup
            .unlisted_local_model_ids
            .chunks(MIRROR_DELIST_BATCH_SIZE)
        {
            let affected = sqlx::query(
                "UPDATE models SET is_listed = 1, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ANY($1) AND is_listed = 0",
            )
            .bind(chunk)
            .execute(&state.db.pool)
            .await?
            .rows_affected() as i64;
            progress.relisted_count += affected;
            progress.processed_items += chunk.len() as i64;
            flush_job_progress(&state.db, job_id, &progress).await;
            tokio::task::yield_now().await;
            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        // 3. 恢复原先启用的其他模型源及其有效绑定与托管渠道
        if !backup.disabled_other_source_ids.is_empty() {
            let _ = sqlx::query(
                "UPDATE tkeapi_model_sources SET is_enabled = 1, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ANY($1)",
            )
            .bind(&backup.disabled_other_source_ids)
            .execute(&state.db.pool)
            .await?;

            let restore_all_bindings = backup.disabled_other_binding_ids.is_none();
            let binding_ids = backup.disabled_other_binding_ids.as_deref().unwrap_or(&[]);
            for &sid in &backup.disabled_other_source_ids {
                let restored_mids: Vec<i64> = sqlx::query_scalar(
                    "UPDATE tkeapi_model_source_bindings \
                     SET is_active = 1, updated_at = CURRENT_TIMESTAMP \
                     WHERE source_id = $1 AND ($2 OR id = ANY($3)) \
                       AND remote_missing = 0 AND cost_inverted = 0 \
                     RETURNING local_model_id",
                )
                .bind(sid)
                .bind(restore_all_bindings)
                .bind(binding_ids)
                .fetch_all(&state.db.pool)
                .await
                .unwrap_or_default();
                if !restored_mids.is_empty() {
                    let _ = sqlx::query(
                        "UPDATE models SET is_listed = 1, is_active = 1, updated_at = CURRENT_TIMESTAMP \
                         WHERE id = ANY($1)",
                    )
                    .bind(&restored_mids)
                    .execute(&state.db.pool)
                    .await;
                }
                let _ = sync_managed_channel_for_source(&state, sid).await;
                progress.processed_items += 1;
                flush_job_progress(&state.db, job_id, &progress).await;
                tokio::task::yield_now().await;
            }
        }

        // 4. 恢复原先启用的非托管手动渠道分组
        for chunk in backup
            .disabled_manual_channel_ids
            .chunks(MIRROR_DELIST_BATCH_SIZE)
        {
            let _ = sqlx::query(
                "UPDATE channels SET status = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ANY($1)",
            )
            .bind(chunk)
            .execute(&state.db.pool)
            .await?;
            progress.processed_items += chunk.len() as i64;
            flush_job_progress(&state.db, job_id, &progress).await;
            tokio::task::yield_now().await;
        }

        // 5. 清空恢复快照并统一 1 次刷缓存
        progress.phase = "refreshing_cache";
        flush_job_progress(&state.db, job_id, &progress).await;
        let _ = sqlx::query(
            "UPDATE tkeapi_model_sources SET mirror_backup_json = '', updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(source_id)
        .execute(&state.db.pool)
        .await;
        crate::relay::router::invalidate_channel_cache();
        crate::relay::router::invalidate_channel_configs_cache();
        crate::api::plugins::notify_marketplace_data_changed(&state).await;
        Ok(())
    }
    .await;

    match res {
        Ok(()) => {
            progress.status = "completed";
            progress.phase = "done";
            progress.finished = true;
            flush_job_progress(&state.db, job_id, &progress).await;
            prune_old_mirror_jobs(&state.db, source_id).await;
        }
        Err(err) => {
            tracing::warn!(
                "[TkeapiModelSource][Mirror] 退出镜像还原任务失败(source_id={}, job_id={}): {}",
                source_id,
                job_id,
                err
            );
            progress.status = "failed";
            progress.phase = "done";
            progress.error_message = err.to_string();
            progress.finished = true;
            flush_job_progress(&state.db, job_id, &progress).await;
            prune_old_mirror_jobs(&state.db, source_id).await;
        }
    }
}
