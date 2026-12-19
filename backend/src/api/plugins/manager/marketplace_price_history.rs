/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型广场：模型价格变动巡检记录、历史查询与后台管理 API。

use crate::{
    auth,
    error::{AppError, AppResult},
    models::Plugin,
    time_system::DbTs,
    AppState,
};
use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use super::{
    load_plugin_configs,
    marketplace::{
        get_marketplace_cache, marketplace_viewer_for_user_id, resolve_marketplace_request_auth,
    },
    marketplace_visibility::{
        mp_admin_open_all, mp_enabled, mp_module_access_allowed, mp_open_all_level_ids,
        mp_priority_mode, mp_visible_to_with_priority, parse_mp_level_ids, parse_mp_level_mode,
        parse_mp_model_priority_mode, MarketplaceViewer, MpLevelMode, MpLevelSwitchPolicy,
    },
    upsert_config,
};

pub const DEFAULT_PRICE_HISTORY_INTERVAL_HOURS: i64 = 12;
pub const MIN_PRICE_HISTORY_INTERVAL_HOURS: i64 = 1;
pub const MAX_PRICE_HISTORY_INTERVAL_HOURS: i64 = 720;
pub const DEFAULT_LIVE_QUOTES_DAYS: i64 = 30;
pub const MAX_LIVE_QUOTES_DAYS: i64 = 365;
pub const DEFAULT_LIVE_QUOTES_LIMIT: i64 = 50;
pub const MIN_LIVE_QUOTES_LIMIT: i64 = 10;
pub const MAX_LIVE_QUOTES_LIMIT: i64 = 200;

static PRICE_CHECK_RUNNING: AtomicBool = AtomicBool::new(false);
static PRICE_CHECK_DIRTY: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PriceCheckMode {
    Scheduled,
    DataChanged,
    Manual,
}

fn price_check_skip_reason(
    mode: PriceCheckMode,
    enabled: bool,
    plugin_on: Option<i64>,
    last_ts: Option<i64>,
    now_unix: i64,
    interval_hours: i64,
) -> Option<&'static str> {
    if mode == PriceCheckMode::Manual {
        return None;
    }
    if !enabled {
        return Some("disabled");
    }
    if plugin_on != Some(1) {
        return Some("plugin_disabled");
    }
    if mode == PriceCheckMode::Scheduled {
        if let Some(last_ts) = last_ts {
            if now_unix - last_ts < interval_hours * 3600 {
                return Some("not_due");
            }
        }
    }
    None
}

#[inline]
fn should_write_last_check(mode: PriceCheckMode, changed_count: i64) -> bool {
    mode != PriceCheckMode::DataChanged || changed_count > 0
}

fn parse_cfg_i64(raw: &Value, key: &str, default: i64) -> i64 {
    raw.get(key)
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_f64().map(|n| n.round() as i64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        })
        .unwrap_or(default)
}

pub(crate) fn get_default_price_history_config() -> Value {
    json!({
        "enabled": true,
        "interval_hours": DEFAULT_PRICE_HISTORY_INTERVAL_HOURS,
        "live_quotes_enabled": false,
        "live_quotes_days": DEFAULT_LIVE_QUOTES_DAYS,
        "live_quotes_limit": DEFAULT_LIVE_QUOTES_LIMIT,
        "live_quotes_change_scope": "all",
        "live_quotes_dedup_model": false,
        "live_quotes_default_view": "list",
    })
}

pub(crate) fn normalize_price_history_config(raw: &Value) -> Value {
    let enabled = raw.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let interval_hours = parse_cfg_i64(raw, "interval_hours", DEFAULT_PRICE_HISTORY_INTERVAL_HOURS)
        .clamp(
            MIN_PRICE_HISTORY_INTERVAL_HOURS,
            MAX_PRICE_HISTORY_INTERVAL_HOURS,
        );
    let live_quotes_enabled = raw
        .get("live_quotes_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let live_quotes_days = parse_cfg_i64(raw, "live_quotes_days", DEFAULT_LIVE_QUOTES_DAYS)
        .clamp(0, MAX_LIVE_QUOTES_DAYS);
    let live_quotes_limit = parse_cfg_i64(raw, "live_quotes_limit", DEFAULT_LIVE_QUOTES_LIMIT)
        .clamp(MIN_LIVE_QUOTES_LIMIT, MAX_LIVE_QUOTES_LIMIT);
    let live_quotes_change_scope = match raw
        .get("live_quotes_change_scope")
        .and_then(Value::as_str)
        .map(str::trim)
    {
        Some("down_only") => "down_only",
        _ => "all",
    };
    let live_quotes_dedup_model = raw
        .get("live_quotes_dedup_model")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let live_quotes_default_view = match raw
        .get("live_quotes_default_view")
        .and_then(Value::as_str)
        .map(str::trim)
    {
        Some("card") => "card",
        _ => "list",
    };
    json!({
        "enabled": enabled,
        "interval_hours": interval_hours,
        "live_quotes_enabled": live_quotes_enabled,
        "live_quotes_days": live_quotes_days,
        "live_quotes_limit": live_quotes_limit,
        "live_quotes_change_scope": live_quotes_change_scope,
        "live_quotes_dedup_model": live_quotes_dedup_model,
        "live_quotes_default_view": live_quotes_default_view,
    })
}

pub(crate) fn load_price_history_config_from_map(configs: &HashMap<String, String>) -> Value {
    configs
        .get("mp_price_history_config")
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .map(|v| normalize_price_history_config(&v))
        .unwrap_or_else(get_default_price_history_config)
}

/// 剥离纯后台巡检调度字段（`interval_hours`）及未启用实时报价时的后台参数，仅向公开接口下发前端展示所需配置
pub(crate) fn sanitize_public_price_history_config(raw: &Value) -> Value {
    let cfg = normalize_price_history_config(raw);
    let enabled = cfg.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let live_quotes_enabled = cfg
        .get("live_quotes_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !live_quotes_enabled {
        return json!({
            "enabled": enabled,
            "live_quotes_enabled": false,
        });
    }
    json!({
        "enabled": enabled,
        "live_quotes_enabled": true,
        "live_quotes_days": cfg["live_quotes_days"],
        "live_quotes_limit": cfg["live_quotes_limit"],
        "live_quotes_change_scope": cfg["live_quotes_change_scope"],
        "live_quotes_dedup_model": cfg["live_quotes_dedup_model"],
        "live_quotes_default_view": cfg["live_quotes_default_view"],
    })
}

fn parse_last_check_at(configs: &HashMap<String, String>) -> Option<String> {
    configs
        .get("mp_price_history_last_check")
        .and_then(|s| s.trim().parse::<i64>().ok())
        .and_then(|ts| chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0))
        .map(|dt| dt.to_rfc3339())
}

#[inline]
fn round6(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let r = (v * 1_000_000.0).round() / 1_000_000.0;
    if r.abs() < 1e-9 {
        0.0
    } else {
        r
    }
}

fn fmt_num(v: f64) -> String {
    let s = format!("{:.6}", round6(v));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() {
        "0".to_string()
    } else {
        s.to_string()
    }
}

/// 从历史快照或当前快照中提取折算后的公开折扣倍率（`1.0` 代表原价无折扣）
pub(crate) fn extract_effective_discount(snap: &Value) -> f64 {
    recorded_public_discount(snap).unwrap_or(1.0)
}

/// 首页的缺失观测须保留为空；旧版广场接口保持原价缺省契约。
pub(crate) fn recorded_public_discount(snap: &Value) -> Option<f64> {
    if let Some(d) = snap
        .get("discount")
        .and_then(Value::as_f64)
        .filter(|&x| x.is_finite() && x >= 0.0)
    {
        return Some(round6(d));
    }
    match snap.get("global_discount_enabled").and_then(Value::as_i64) {
        Some(0) => Some(1.0),
        Some(1) => snap.get("global_discount")
            .and_then(Value::as_f64)
            .filter(|&d| d.is_finite() && d >= 0.0)
            .map(round6),
        _ => None,
    }
}

fn build_discount_snapshot_value(discount: f64) -> Value {
    let disc = round6(discount.max(0.0));
    let enabled = if (disc - 1.0).abs() > 1e-6 { 1_i64 } else { 0_i64 };
    json!({
        "global_discount_enabled": enabled,
        "global_discount": disc,
        "base_global_discount": disc,
        "discount": disc,
    })
}

// 取同一条基准记录的值和写入时间。旧基准无逐模型时间，只能证明该配置落库时已存在。
async fn marketplace_price_baselines(
    pool: &sqlx::PgPool,
) -> Result<BTreeMap<String, Value>, sqlx::Error> {
    let record: Option<(String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT config_value, updated_at FROM plugin_configs \
         WHERE plugin_name = 'model_marketplace' AND config_key = 'mp_price_history_baseline'",
    ).fetch_optional(pool).await?;
    let Some((raw, written_at)) = record else { return Ok(BTreeMap::new()) };
    let mut entries: BTreeMap<String, Value> = serde_json::from_str(&raw).unwrap_or_default();
    for entry in entries.values_mut().filter_map(Value::as_object_mut) {
        entry.entry("observed_at").or_insert_with(|| json!(written_at.timestamp_millis()));
    }
    Ok(entries)
}

/// 构建单模型的脱敏公开折扣快照与唯一指纹（仅记录折扣变化，不记录固定基础单价）
pub(crate) fn build_model_price_snapshot(m: &crate::models::Model) -> (Value, String) {
    let base_site = if m.site_discount.is_finite() && m.site_discount >= 0.0 {
        m.site_discount
    } else {
        1.0
    };
    let base_global = if m.global_discount.is_finite() && m.global_discount >= 0.0 {
        m.global_discount
    } else {
        1.0
    };
    let site_en = m.site_discount_enabled;
    let global_en = m.global_discount_enabled;
    let clamp = |g: f64, s: f64| if site_en == 1 { g.max(s) } else { g };
    let discount = if global_en == 1 {
        round6(clamp(base_global, base_site))
    } else if site_en == 1 && base_site > 1.0 + 1e-6 {
        round6(base_site)
    } else {
        1.0
    };

    let snapshot = build_discount_snapshot_value(discount);
    let fingerprint = format!("disc:{}", fmt_num(discount));
    (snapshot, fingerprint)
}

fn fmt_discount_label(disc: f64) -> String {
    let d = round6(disc);
    if d <= 0.0 {
        "免费 (0x)".to_string()
    } else if (d - 1.0).abs() <= 1e-6 {
        "原价 (10折)".to_string()
    } else if d < 1.0 {
        format!("{}折 ({}x)", fmt_num(d * 10.0), fmt_num(d))
    } else {
        format!("{}x", fmt_num(d))
    }
}

/// 判定前后两次折扣快照的变动方向（`down` 折扣下调 / `up` 折扣上调 / `changed` 调整）与变动摘要
pub(crate) fn classify_price_change(prev: &Value, curr: &Value) -> (&'static str, String) {
    let prev_disc = extract_effective_discount(prev);
    let curr_disc = extract_effective_discount(curr);

    let change_type = if curr_disc < prev_disc - 1e-6 {
        "down"
    } else if curr_disc > prev_disc + 1e-6 {
        "up"
    } else {
        "changed"
    };

    let summary = format!(
        "折扣调整: {} → {}",
        fmt_discount_label(prev_disc),
        fmt_discount_label(curr_disc)
    );

    (change_type, summary)
}

/// 执行模型广场全量价格巡检与变动入库（`force = true` 为后台手动立即触发，`force = false` 为定时巡检）
pub async fn record_marketplace_price_changes(
    state: &AppState,
    force: bool,
) -> AppResult<Value> {
    if PRICE_CHECK_RUNNING.swap(true, Ordering::SeqCst) {
        return Ok(json!({
            "skipped": true,
            "message": "当前已有价格变动检测任务正在执行中"
        }));
    }
    let mode = if force {
        PriceCheckMode::Manual
    } else {
        PriceCheckMode::Scheduled
    };
    let res = record_marketplace_price_changes_inner(state, mode).await;
    while PRICE_CHECK_DIRTY.swap(false, Ordering::SeqCst) {
        let _ = record_marketplace_price_changes_inner(state, PriceCheckMode::DataChanged).await;
    }
    PRICE_CHECK_RUNNING.store(false, Ordering::SeqCst);
    res
}

/// 后台保存模型/广场配置时触发即时折扣变动对比：
/// 严格遵守价格记录开关与插件启用状态（关闭时零入库），跳过定时冷却间隔，且仅在实际产生折扣变动时更新 `mp_price_history_last_check`；
/// 若恰逢巡检正在运行，标记脏位在当前巡检收尾后补跑一轮，杜绝并发修改漏记。
pub async fn record_marketplace_price_changes_on_data_changed(state: &AppState) {
    if PRICE_CHECK_RUNNING.swap(true, Ordering::SeqCst) {
        PRICE_CHECK_DIRTY.store(true, Ordering::SeqCst);
        return;
    }
    loop {
        PRICE_CHECK_DIRTY.store(false, Ordering::SeqCst);
        let _ = record_marketplace_price_changes_inner(state, PriceCheckMode::DataChanged).await;
        if !PRICE_CHECK_DIRTY.swap(false, Ordering::SeqCst) {
            break;
        }
    }
    PRICE_CHECK_RUNNING.store(false, Ordering::SeqCst);
}

async fn record_marketplace_price_changes_inner(
    state: &AppState,
    mode: PriceCheckMode,
) -> AppResult<Value> {
    let configs = load_plugin_configs(state, "model_marketplace").await?;
    let ph_cfg = load_price_history_config_from_map(&configs);
    let enabled = ph_cfg.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let live_quotes_enabled = ph_cfg
        .get("live_quotes_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let recording_enabled = enabled || live_quotes_enabled;
    let interval_hours = ph_cfg
        .get("interval_hours")
        .and_then(Value::as_i64)
        .unwrap_or(DEFAULT_PRICE_HISTORY_INTERVAL_HOURS)
        .clamp(
            MIN_PRICE_HISTORY_INTERVAL_HOURS,
            MAX_PRICE_HISTORY_INTERVAL_HOURS,
        );

    let now_utc = chrono::Utc::now();
    let now_unix = now_utc.timestamp();

    if mode != PriceCheckMode::Manual {
        if !recording_enabled {
            return Ok(json!({ "skipped": true, "reason": "disabled" }));
        }
        let plugin_on: Option<i64> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT is_enabled FROM plugins WHERE name = 'model_marketplace'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let last_ts = configs
            .get("mp_price_history_last_check")
            .and_then(|s| s.trim().parse::<i64>().ok());
        if let Some(reason) = price_check_skip_reason(
            mode,
            recording_enabled,
            plugin_on,
            last_ts,
            now_unix,
            interval_hours,
        ) {
            return Ok(json!({ "skipped": true, "reason": reason }));
        }
    }

    let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
    let models_sql = format!(
        "SELECT * FROM models WHERE is_active = 1 AND is_listed = 1{volc_filter} ORDER BY id ASC"
    );
    let models: Vec<crate::models::Model> = sqlx::query_as(&state.db.format_query(&models_sql))
        .fetch_all(&state.db.pool)
        .await?;

    let providers: Vec<crate::models::ModelProvider> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_providers WHERE is_active = 1"),
    )
    .fetch_all(&state.db.pool)
    .await?;
    let provider_map: HashMap<i64, String> = providers
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();

    let types: Vec<crate::models::ModelType> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_types WHERE is_active = 1"),
    )
    .fetch_all(&state.db.pool)
    .await?;
    let type_map: HashMap<i64, String> = types.into_iter().map(|t| (t.id, t.name)).collect();

    let mut baseline_map = marketplace_price_baselines(&state.db.pool).await?;
    let mut baseline_dirty = false;

    // 清理可能遗留的 initial 记录，仅保留真实发生折扣变动的记录
    let legacy_initial_rows: Vec<(i64, String, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT DISTINCT ON (model_id) model_id, fingerprint, current_snapshot, created_at \
         FROM model_price_history \
         WHERE change_type = 'initial' \
         ORDER BY model_id, id DESC",
    )
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    if !legacy_initial_rows.is_empty() {
        for (mid_num, fp, snap_str, at) in legacy_initial_rows {
            let key = mid_num.to_string();
            if !baseline_map.contains_key(&key) {
                if let Ok(snap_val) = serde_json::from_str::<Value>(&snap_str) {
                    baseline_map.insert(key, json!({ "fp": fp, "snap": snap_val, "observed_at": at.timestamp_millis() }));
                    baseline_dirty = true;
                }
            }
        }
        let _ = sqlx::query("DELETE FROM model_price_history WHERE change_type = 'initial'")
            .execute(&state.db.pool)
            .await;
    }

    let latest_rows: Vec<(i64, String, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT DISTINCT ON (model_id) model_id, fingerprint, current_snapshot, created_at \
         FROM model_price_history \
         WHERE change_type != 'initial' \
         ORDER BY model_id, id DESC",
    )
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    for (mid_num, fp, snap_str, at) in latest_rows {
        let key = mid_num.to_string();
        if !baseline_map.contains_key(&key) {
            if let Ok(snap_val) = serde_json::from_str::<Value>(&snap_str) {
                baseline_map.insert(key, json!({ "fp": fp, "snap": snap_val, "observed_at": at.timestamp_millis() }));
                baseline_dirty = true;
            }
        }
    }

    let mut checked_count = 0_i64;
    let mut changed_count = 0_i64;

    for m in &models {
        if m.billing_rule_id.is_none() {
            continue;
        }
        checked_count += 1;

        let (snapshot, fingerprint) = build_model_price_snapshot(m);
        let entry = baseline_map.entry(m.id.to_string()).or_default();
        // 基础折扣只在没有生效规划的配置期间可与展示价比较。关停规划时从新配置重新建立覆盖。
        let scheduled = m.global_discount_enabled == 1 && crate::models::discount_schedule_enabled(&m.discount_schedule);
        let public_since = (!scheduled).then(|| {
            entry["public_since"].as_i64().unwrap_or_else(|| {
                m.updated_at.to_utc().unwrap_or(now_utc).timestamp_millis()
            })
        });
        let previous_static = entry["public_since"].as_i64().is_some();
        if entry.get("fp").and_then(Value::as_str) == Some(fingerprint.as_str()) {
            if entry.get("public_since") != Some(&json!(public_since)) {
                entry["public_since"] = json!(public_since);
                baseline_dirty = true;
            }
            continue;
        }
        // 首次收录只建立基准。快照结构升级时沿用观测时间，只为真实折扣变化写历史。
        let mut observed_at = now_utc.timestamp_millis();
        if let Some(prev_val) = entry["fp"].as_str().and(entry.get("snap")) {
            let prev_disc = extract_effective_discount(prev_val);
            let curr_disc = extract_effective_discount(&snapshot);
            if (curr_disc - prev_disc).abs() <= 1e-6 {
                observed_at = entry["observed_at"].as_i64().unwrap_or(observed_at);
            } else {
                let mut prev_clean_snap = build_discount_snapshot_value(prev_disc);
                if let Some(at) = entry["observed_at"].as_i64() {
                    prev_clean_snap["observed_at"] = json!(at);
                }
                prev_clean_snap["public_comparable"] = json!(previous_static && !scheduled);
                let snapshot_str = snapshot.to_string();
                let last_snap_str = prev_clean_snap.to_string();
                let provider_name = m
                    .provider_id
                    .and_then(|pid| provider_map.get(&pid))
                    .cloned()
                    .unwrap_or_default();
                let type_name = m
                    .type_id
                    .and_then(|tid| type_map.get(&tid))
                    .cloned()
                    .unwrap_or_default();
                let (change_type, change_summary) = classify_price_change(&prev_clean_snap, &snapshot);
                let changed_at: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
                    &state.db.format_query(
                        "INSERT INTO model_price_history (
                            model_id, mid, model_key, original_id, model_name,
                            provider_name, type_name, change_type, change_summary,
                            previous_snapshot, current_snapshot, fingerprint
                        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING created_at",
                    ),
                )
                .bind(m.id)
                .bind(&m.mid)
                .bind(&m.model_id)
                .bind(&m.original_id)
                .bind(&m.name)
                .bind(&provider_name)
                .bind(&type_name)
                .bind(change_type)
                .bind(&change_summary)
                .bind(&last_snap_str)
                .bind(&snapshot_str)
                .bind(&fingerprint)
                .fetch_one(&state.db.pool)
                .await?;
                observed_at = changed_at.timestamp_millis();
                changed_count += 1;
            }
        }
        *entry = json!({ "fp": fingerprint, "snap": snapshot, "observed_at": observed_at, "public_since": public_since });
        baseline_dirty = true;
    }

    if baseline_dirty {
        if let Ok(baseline_json) = serde_json::to_string(&baseline_map) {
            upsert_config(
                state,
                "model_marketplace",
                "mp_price_history_baseline",
                &baseline_json,
            )
            .await?;
        }
    }

    if should_write_last_check(mode, changed_count) {
        upsert_config(
            state,
            "model_marketplace",
            "mp_price_history_last_check",
            &now_unix.to_string(),
        )
        .await?;
    }

    if changed_count > 0 {
        get_marketplace_cache().write().await.invalidate();
    }

    Ok(json!({
        "skipped": false,
        "checked_count": checked_count,
        "changed_count": changed_count,
        "last_check_at": now_utc.to_rfc3339(),
    }))
}

/// 后台定时巡检入口（每 60 秒 tick，按配置的 `interval_hours` 判断是否到期执行）
pub async fn run_price_history_check_tick(state: Arc<AppState>) {
    if let Err(e) = record_marketplace_price_changes(&state, false).await {
        tracing::warn!("❌ [CronModelPriceHistory] 模型价格变动巡检失败: {:?}", e);
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct PriceHistoryRow {
    id: i64,
    model_id: i64,
    mid: String,
    model_key: String,
    original_id: String,
    model_name: String,
    provider_name: String,
    type_name: String,
    change_type: String,
    change_summary: String,
    previous_snapshot: String,
    current_snapshot: String,
    created_at: DbTs,
}

fn resolve_row_discounts(row: &PriceHistoryRow) -> (f64, f64) {
    let prev_snap = if row.previous_snapshot.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str::<Value>(&row.previous_snapshot).unwrap_or(Value::Null)
    };
    let curr_snap =
        serde_json::from_str::<Value>(&row.current_snapshot).unwrap_or_else(|_| json!({}));
    let prev_disc = if prev_snap.is_null() {
        extract_effective_discount(&curr_snap)
    } else {
        extract_effective_discount(&prev_snap)
    };
    let curr_disc = extract_effective_discount(&curr_snap);
    (prev_disc, curr_disc)
}

/// 公开接口精简行格式：剥离仅管理后台使用的中文 `change_summary` 与冗余快照对象
fn format_public_history_row(row: PriceHistoryRow) -> Value {
    let (prev_disc, curr_disc) = resolve_row_discounts(&row);
    json!({
        "id": row.id,
        "model_id": row.model_id,
        "mid": row.mid,
        "model_key": row.model_key,
        "original_id": row.original_id,
        "model_name": row.model_name,
        "provider_name": row.provider_name,
        "type_name": row.type_name,
        "change_type": row.change_type,
        "previous_discount": prev_disc,
        "current_discount": curr_disc,
        "created_at": row.created_at,
    })
}

pub(crate) fn format_history_row(row: PriceHistoryRow) -> Value {
    let (prev_disc, curr_disc) = resolve_row_discounts(&row);
    json!({
        "id": row.id,
        "model_id": row.model_id,
        "mid": row.mid,
        "model_key": row.model_key,
        "original_id": row.original_id,
        "model_name": row.model_name,
        "provider_name": row.provider_name,
        "type_name": row.type_name,
        "change_type": row.change_type,
        "change_summary": row.change_summary,
        "previous_discount": prev_disc,
        "current_discount": curr_disc,
        "previous_snapshot": build_discount_snapshot_value(prev_disc),
        "current_snapshot": build_discount_snapshot_value(curr_disc),
        "created_at": row.created_at,
    })
}

#[derive(Deserialize)]
pub struct PublicPriceHistoryQuery {
    pub scope: Option<String>,
    pub mid: Option<String>,
    pub model_id: Option<String>,
    pub ids: Option<String>,
    pub change_type: Option<String>,
    pub limit: Option<i64>,
    #[serde(default)]
    pub preview_level_id: Option<String>,
}

pub(crate) async fn query_price_history_for_model_ids(
    pool: &sqlx::Pool<sqlx::Postgres>,
    model_ids: &[i64],
    change_type: Option<&str>,
    limit: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    if model_ids.is_empty() {
        return Ok(Vec::new());
    }
    let clamped_limit = limit.clamp(1, 200);
    let ct_filter = change_type
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .unwrap_or("");

    let rows: Vec<PriceHistoryRow> = sqlx::query_as(
        "SELECT id, model_id, mid, model_key, original_id, model_name, \
                provider_name, type_name, change_type, change_summary, \
                previous_snapshot, current_snapshot, created_at \
         FROM model_price_history \
         WHERE model_id = ANY($1) \
           AND change_type != 'initial' \
           AND ($2 = '' OR change_type = $2) \
         ORDER BY created_at DESC, id DESC \
         LIMIT $3",
    )
    .bind(model_ids)
    .bind(ct_filter)
    .bind(clamped_limit)
    .fetch_all(pool)
    .await?;

    Ok(rows.into_iter().map(format_public_history_row).collect())
}

async fn query_live_quotes_price_history(
    pool: &sqlx::Pool<sqlx::Postgres>,
    model_ids: &[i64],
    change_type: Option<&str>,
    days: i64,
    dedup_model: bool,
    limit: i64,
) -> Result<Vec<Value>, sqlx::Error> {
    if model_ids.is_empty() {
        return Ok(Vec::new());
    }
    let clamped_limit = limit.clamp(1, MAX_LIVE_QUOTES_LIMIT);
    let clamped_days = days.clamp(0, MAX_LIVE_QUOTES_DAYS);
    let ct_filter = change_type
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .unwrap_or("");

    let sql = if dedup_model {
        "SELECT id, model_id, mid, model_key, original_id, model_name, \
                provider_name, type_name, change_type, change_summary, \
                previous_snapshot, current_snapshot, created_at \
         FROM ( \
             SELECT DISTINCT ON (model_id) \
                    id, model_id, mid, model_key, original_id, model_name, \
                    provider_name, type_name, change_type, change_summary, \
                    previous_snapshot, current_snapshot, created_at \
             FROM model_price_history \
             WHERE model_id = ANY($1) \
               AND change_type != 'initial' \
               AND ($2 = '' OR change_type = $2) \
               AND ($3::bigint <= 0 OR created_at >= CURRENT_TIMESTAMP - ($3::bigint * INTERVAL '1 day')) \
             ORDER BY model_id, id DESC \
         ) latest \
         ORDER BY created_at DESC, id DESC \
         LIMIT $4"
    } else {
        "SELECT id, model_id, mid, model_key, original_id, model_name, \
                provider_name, type_name, change_type, change_summary, \
                previous_snapshot, current_snapshot, created_at \
         FROM model_price_history \
         WHERE model_id = ANY($1) \
           AND change_type != 'initial' \
           AND ($2 = '' OR change_type = $2) \
           AND ($3::bigint <= 0 OR created_at >= CURRENT_TIMESTAMP - ($3::bigint * INTERVAL '1 day')) \
         ORDER BY created_at DESC, id DESC \
         LIMIT $4"
    };

    let rows: Vec<PriceHistoryRow> = sqlx::query_as(sql)
        .bind(model_ids)
        .bind(ct_filter)
        .bind(clamped_days)
        .bind(clamped_limit)
        .fetch_all(pool)
        .await?;

    Ok(rows.into_iter().map(format_public_history_row).collect())
}

async fn query_sparklines_for_models(
    pool: &sqlx::Pool<sqlx::Postgres>,
    model_ids: &[i64],
    change_type: Option<&str>,
) -> Result<BTreeMap<String, Vec<f64>>, sqlx::Error> {
    if model_ids.is_empty() {
        return Ok(BTreeMap::new());
    }
    let ct_filter = change_type
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .unwrap_or("");

    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT model_id, previous_snapshot, current_snapshot \
         FROM ( \
             SELECT model_id, previous_snapshot, current_snapshot, id, \
                    ROW_NUMBER() OVER (PARTITION BY model_id ORDER BY id DESC) AS rn \
             FROM model_price_history \
             WHERE model_id = ANY($1) \
               AND change_type != 'initial' \
               AND ($2 = '' OR change_type = $2) \
         ) sub \
         WHERE rn <= 12::bigint \
         ORDER BY model_id ASC, id ASC",
    )
    .bind(model_ids)
    .bind(ct_filter)
    .fetch_all(pool)
    .await?;

    let mut map: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for (mid, prev_raw, curr_raw) in rows {
        let key = mid.to_string();
        let curr_val = serde_json::from_str::<Value>(&curr_raw).unwrap_or_else(|_| json!({}));
        let curr_disc = extract_effective_discount(&curr_val);
        let entry = map.entry(key).or_insert_with(|| {
            let prev_disc = if prev_raw.trim().is_empty() {
                curr_disc
            } else {
                serde_json::from_str::<Value>(&prev_raw)
                    .map(|v| extract_effective_discount(&v))
                    .unwrap_or(curr_disc)
            };
            vec![prev_disc]
        });
        entry.push(curr_disc);
    }
    Ok(map)
}

/// 公开接口：获取指定模型（及同组变体）的价格变动历史，或全站「实时报价」价格变动汇总（`scope=live_quotes`）
pub async fn get_marketplace_price_history_public(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<PublicPriceHistoryQuery>,
) -> AppResult<Json<Value>> {
    let plugin: Option<Plugin> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM plugins WHERE name = ? AND is_enabled = 1"),
    )
    .bind("model_marketplace")
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(plugin) = plugin else {
        return Ok(Json(json!({
            "enabled": false,
            "items": [],
        })));
    };

    let configs = load_plugin_configs(&state, "model_marketplace").await?;
    let ph_cfg = load_price_history_config_from_map(&configs);
    let ph_enabled = ph_cfg.get("enabled").and_then(Value::as_bool).unwrap_or(true);
    let live_quotes_enabled = ph_cfg
        .get("live_quotes_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let is_live_quotes = query
        .scope
        .as_deref()
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("live_quotes"));

    if is_live_quotes {
        if !live_quotes_enabled {
            return Ok(Json(json!({
                "enabled": false,
                "live_quotes_enabled": false,
                "items": [],
            })));
        }
    } else if !ph_enabled {
        return Ok(Json(json!({
            "enabled": false,
            "items": [],
        })));
    }

    let allow_guest = configs
        .get("mp_allow_guest")
        .map(String::as_str)
        .unwrap_or("false")
        == "true";
    let allowed_admin_levels = configs
        .get("mp_allowed_admin_levels")
        .map(String::as_str)
        .unwrap_or("all");
    let switch_policy = MpLevelSwitchPolicy::from_configs(&configs);
    let auth_ctx = resolve_marketplace_request_auth(&state, &headers).await;
    let is_guest = auth_ctx.is_none();
    let viewer = auth_ctx
        .as_ref()
        .map(|a| a.viewer)
        .unwrap_or_else(MarketplaceViewer::guest);
    let viewer_group_key = auth_ctx.as_ref().map(|a| a.user_group.as_str());
    if !mp_module_access_allowed(
        viewer,
        viewer_group_key,
        allow_guest,
        &plugin.allowed_levels,
        allowed_admin_levels,
    ) {
        return if is_guest {
            Err(AppError::Unauthorized)
        } else {
            Err(AppError::Forbidden(
                "您当前的用户等级无权访问模型广场".to_string(),
            ))
        };
    }

    // 管理员或获授权普通用户切入目标普通用户等级预览时，实时报价与价格历史同步按目标等级过滤
    let mut effective_viewer = viewer;
    let mut team_scope: Option<crate::relay::proxy::team_wallet::TeamModelScope> = None;
    let requested_preview_id = switch_policy
        .allows(viewer, viewer_group_key)
        .then(|| {
            query
                .preview_level_id
                .as_deref()
                .map(str::trim)
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|&id| id > 0)
        })
        .flatten();
    let valid_preview_id = if let Some(target_id) = requested_preview_id {
        let exists: bool = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT EXISTS(SELECT 1 FROM user_levels WHERE id = ?)"),
        )
        .bind(target_id)
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(false);
        exists.then_some(target_id)
    } else {
        None
    };
    if let Some(target_level_id) = valid_preview_id {
        effective_viewer = MarketplaceViewer {
            is_admin: false,
            level_id: Some(target_level_id),
        };
    } else if let Some(ref auth) = auth_ctx {
        // 若已切入团队空间，则展示权限继承团队创建者并受团队/成员模型白名单约束
        let team_id = match auth.team_view_team_id {
            Some(tid) if tid > 0 => tid,
            _ => crate::api::user_teams::log_view(&state, &auth.user_id)
                .await
                .map(|v| v.team_id)
                .unwrap_or(0),
        };
        if team_id > 0 {
            if let Ok(perm) = crate::relay::proxy::team_wallet::resolve_team_model_permission(
                &state,
                team_id,
                &auth.user_id,
            )
            .await
            {
                effective_viewer =
                    marketplace_viewer_for_user_id(&state, &perm.owner_user_id).await;
                team_scope = Some(perm.scope);
            }
        }
    }

    let admin_open_all = mp_admin_open_all(&configs);
    let open_all_level_ids = mp_open_all_level_ids(&configs);
    let global_priority_mode = mp_priority_mode(&configs);
    let display_mode = configs
        .get("mp_display_mode")
        .map(|s| s.as_str())
        .unwrap_or("blacklist");
    let is_blacklist = display_mode == "blacklist";

    let requested_ids: Vec<i64> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .filter(|&id| id > 0)
        .collect();
    let target_mid = query
        .mid
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    let target_key = query
        .model_id
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();

    if !is_live_quotes && requested_ids.is_empty() && target_mid.is_empty() && target_key.is_empty()
    {
        return Ok(Json(json!({
            "enabled": true,
            "items": [],
        })));
    }

    let mut last_check_at = parse_last_check_at(&configs);

    let volc_filter = crate::api::models::volc_preset_hide_sql(&state, "mid", true).await;
    let all_models_sql = format!(
        "SELECT id, mid, model_id, original_id, name FROM models WHERE is_active = 1 AND is_listed = 1{volc_filter}"
    );
    let all_models: Vec<(i64, String, String, String, String)> =
        sqlx::query_as(&state.db.format_query(&all_models_sql))
            .fetch_all(&state.db.pool)
            .await?;

    let mut allowed_model_ids: Vec<i64> = Vec::with_capacity(all_models.len());
    for (m_id, m_mid, m_model_id, m_original_id, m_name) in &all_models {
        if let Some(ref scope) = team_scope {
            if !scope.is_model_allowed(m_model_id) {
                continue;
            }
        }
        let matches_target = if is_live_quotes {
            true
        } else if !requested_ids.is_empty() {
            requested_ids.contains(m_id)
        } else if !target_mid.is_empty() {
            m_mid.eq_ignore_ascii_case(&target_mid)
        } else {
            !target_key.is_empty()
                && (m_id.to_string() == target_key
                    || m_mid.eq_ignore_ascii_case(&target_key)
                    || m_model_id.eq_ignore_ascii_case(&target_key)
                    || (!m_original_id.is_empty()
                        && m_original_id.eq_ignore_ascii_case(&target_key))
                    || m_name.eq_ignore_ascii_case(&target_key))
        };
        if !matches_target {
            continue;
        }

        let config_key = format!("mp_model_id_{m_id}");
        let visible = if let Some(model_conf) = configs
            .get(&config_key)
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
        {
            let is_enabled = mp_enabled(&model_conf, is_blacklist);
            let level_ids = parse_mp_level_ids(&model_conf);
            let level_mode = parse_mp_level_mode(&model_conf);
            let model_priority =
                parse_mp_model_priority_mode(&model_conf).unwrap_or(global_priority_mode);
            mp_visible_to_with_priority(
                is_enabled,
                &level_ids,
                level_mode,
                effective_viewer,
                admin_open_all,
                open_all_level_ids.as_deref(),
                model_priority,
            )
        } else {
            mp_visible_to_with_priority(
                is_blacklist,
                &[],
                MpLevelMode::Exclude,
                effective_viewer,
                admin_open_all,
                open_all_level_ids.as_deref(),
                global_priority_mode,
            )
        };
        if !visible {
            continue;
        }
        allowed_model_ids.push(*m_id);
    }

    if allowed_model_ids.is_empty() {
        return if is_live_quotes {
            Ok(Json(json!({
                "enabled": true,
                "live_quotes_enabled": live_quotes_enabled,
                "last_check_at": last_check_at,
                "sparklines": {},
                "items": [],
            })))
        } else {
            Ok(Json(json!({
                "enabled": true,
                "items": [],
            })))
        };
    }

    if !configs.contains_key("mp_price_history_baseline") {
        if let Ok(init_res) = record_marketplace_price_changes(&state, true).await {
            if last_check_at.is_none() {
                last_check_at = init_res
                    .get("last_check_at")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            }
        }
    }

    if is_live_quotes {
        let live_days = ph_cfg
            .get("live_quotes_days")
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_LIVE_QUOTES_DAYS);
        let live_limit_cap = ph_cfg
            .get("live_quotes_limit")
            .and_then(Value::as_i64)
            .unwrap_or(DEFAULT_LIVE_QUOTES_LIMIT)
            .clamp(MIN_LIVE_QUOTES_LIMIT, MAX_LIVE_QUOTES_LIMIT);
        let live_scope = ph_cfg
            .get("live_quotes_change_scope")
            .and_then(Value::as_str)
            .unwrap_or("all");
        let live_dedup = ph_cfg
            .get("live_quotes_dedup_model")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let eff_change_type = if live_scope == "down_only" {
            Some("down")
        } else {
            query.change_type.as_deref()
        };
        let limit = query
            .limit
            .unwrap_or(live_limit_cap)
            .clamp(1, live_limit_cap);
        let items = query_live_quotes_price_history(
            &state.db.pool,
            &allowed_model_ids,
            eff_change_type,
            live_days,
            live_dedup,
            limit,
        )
        .await?;
        let mut item_model_ids: Vec<i64> = items
            .iter()
            .filter_map(|it| it.get("model_id").and_then(Value::as_i64))
            .filter(|&id| id > 0)
            .collect();
        item_model_ids.sort_unstable();
        item_model_ids.dedup();
        let sparklines =
            query_sparklines_for_models(&state.db.pool, &item_model_ids, eff_change_type)
                .await
                .unwrap_or_default();

        return Ok(Json(json!({
            "enabled": true,
            "live_quotes_enabled": true,
            "last_check_at": last_check_at,
            "sparklines": sparklines,
            "items": items,
        })));
    }

    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let items =
        query_price_history_for_model_ids(&state.db.pool, &allowed_model_ids, None, limit).await?;

    Ok(Json(json!({
        "enabled": true,
        "items": items,
    })))
}

#[derive(Deserialize)]
pub(crate) struct AdminPriceHistoryQuery {
    pub keyword: Option<String>,
    pub change_type: Option<String>,
    pub model_id: Option<i64>,
    pub page: Option<i64>,
    pub page_size: Option<i64>,
}

/// 管理员：分页查询模型价格变动历史记录与当前巡检配置
pub(crate) async fn admin_list_price_history(
    State(state): State<Arc<AppState>>,
    Path(_name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<AdminPriceHistoryQuery>,
) -> AppResult<Json<Value>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(
        &ctx,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    ) {
        return Err(AppError::Forbidden(
            "无权查看模型价格变动记录".to_string(),
        ));
    }

    let mut configs = load_plugin_configs(&state, "model_marketplace").await?;
    if !configs.contains_key("mp_price_history_baseline") {
        let _ = record_marketplace_price_changes(&state, true).await;
        configs = load_plugin_configs(&state, "model_marketplace").await?;
    }
    let ph_cfg = load_price_history_config_from_map(&configs);
    let last_check_at = parse_last_check_at(&configs);

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let offset = (page - 1) * page_size;
    let kw = query
        .keyword
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let kw_like = format!("%{}%", kw.to_lowercase());
    let change_type = query
        .change_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all")
        .unwrap_or("")
        .to_string();
    let filter_model_id = query.model_id.unwrap_or(0);

    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(*)::bigint FROM model_price_history \
         WHERE change_type != 'initial' \
           AND ($1 = '' OR LOWER(model_name) LIKE $2 OR LOWER(model_key) LIKE $2 OR LOWER(original_id) LIKE $2 OR LOWER(mid) LIKE $2) \
           AND ($3 = '' OR change_type = $3) \
           AND ($4 = 0::bigint OR model_id = $4)",
    )
    .bind(&kw)
    .bind(&kw_like)
    .bind(&change_type)
    .bind(filter_model_id)
    .fetch_one(&state.db.pool)
    .await?;

    let rows: Vec<PriceHistoryRow> = sqlx::query_as(
        "SELECT id, model_id, mid, model_key, original_id, model_name, \
                provider_name, type_name, change_type, change_summary, \
                previous_snapshot, current_snapshot, created_at \
         FROM model_price_history \
         WHERE change_type != 'initial' \
           AND ($1 = '' OR LOWER(model_name) LIKE $2 OR LOWER(model_key) LIKE $2 OR LOWER(original_id) LIKE $2 OR LOWER(mid) LIKE $2) \
           AND ($3 = '' OR change_type = $3) \
           AND ($4 = 0::bigint OR model_id = $4) \
         ORDER BY created_at DESC, id DESC \
         LIMIT $5 OFFSET $6",
    )
    .bind(&kw)
    .bind(&kw_like)
    .bind(&change_type)
    .bind(filter_model_id)
    .bind(page_size)
    .bind(offset)
    .fetch_all(&state.db.pool)
    .await?;

    let items: Vec<Value> = rows.into_iter().map(format_history_row).collect();

    Ok(Json(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "config": ph_cfg,
        "last_check_at": last_check_at,
    })))
}

/// 管理员：手动立即执行一次全站模型价格变动检测与记录
pub(crate) async fn admin_trigger_price_history_record(
    State(state): State<Arc<AppState>>,
    Path(_name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    let result = record_marketplace_price_changes(&state, true).await?;
    Ok(Json(result))
}

/// 管理员：删除单条价格变动记录
pub(crate) async fn admin_delete_price_history(
    State(state): State<Arc<AppState>>,
    Path((_name, id)): Path<(String, i64)>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    sqlx::query(&state.db.format_query("DELETE FROM model_price_history WHERE id = ?"))
        .bind(id)
        .execute(&state.db.pool)
        .await?;

    Ok(Json(json!({ "message": "记录已删除" })))
}

#[derive(Deserialize)]
pub(crate) struct ClearPriceHistoryRequest {
    pub model_id: Option<i64>,
}

/// 管理员：清空价格变动记录（支持按单模型清空或全量清空）
pub(crate) async fn admin_clear_price_history(
    State(state): State<Arc<AppState>>,
    Path(_name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<ClearPriceHistoryRequest>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    if let Some(mid) = payload.model_id.filter(|&id| id > 0) {
        sqlx::query(
            &state
                .db
                .format_query("DELETE FROM model_price_history WHERE model_id = ?"),
        )
        .bind(mid)
        .execute(&state.db.pool)
        .await?;
    } else {
        sqlx::query("DELETE FROM model_price_history")
            .execute(&state.db.pool)
            .await?;
    }

    Ok(Json(json!({ "message": "价格变动历史记录已清空" })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_price_history_config_clamps_and_defaults() {
        let def = normalize_price_history_config(&json!({}));
        assert_eq!(def["enabled"], true);
        assert_eq!(def["interval_hours"], 12);
        assert_eq!(def["live_quotes_enabled"], false);
        assert_eq!(def["live_quotes_days"], 30);
        assert_eq!(def["live_quotes_limit"], 50);
        assert_eq!(def["live_quotes_change_scope"], "all");
        assert_eq!(def["live_quotes_dedup_model"], false);
        assert_eq!(def["live_quotes_default_view"], "list");

        let custom = normalize_price_history_config(&json!({
            "enabled": false,
            "interval_hours": 24,
            "live_quotes_enabled": true,
            "live_quotes_days": 0,
            "live_quotes_limit": 100,
            "live_quotes_change_scope": "down_only",
            "live_quotes_dedup_model": true,
            "live_quotes_default_view": "card",
        }));
        assert_eq!(custom["enabled"], false);
        assert_eq!(custom["interval_hours"], 24);
        assert_eq!(custom["live_quotes_enabled"], true);
        assert_eq!(custom["live_quotes_days"], 0);
        assert_eq!(custom["live_quotes_limit"], 100);
        assert_eq!(custom["live_quotes_change_scope"], "down_only");
        assert_eq!(custom["live_quotes_dedup_model"], true);
        assert_eq!(custom["live_quotes_default_view"], "card");

        let clamped_low = normalize_price_history_config(&json!({
            "interval_hours": 0,
            "live_quotes_days": -5,
            "live_quotes_limit": 2,
            "live_quotes_change_scope": "invalid",
            "live_quotes_default_view": "invalid",
        }));
        assert_eq!(clamped_low["interval_hours"], 1);
        assert_eq!(clamped_low["live_quotes_days"], 0);
        assert_eq!(clamped_low["live_quotes_limit"], 10);
        assert_eq!(clamped_low["live_quotes_change_scope"], "all");
        assert_eq!(clamped_low["live_quotes_default_view"], "list");

        let clamped_high = normalize_price_history_config(&json!({
            "interval_hours": 9999,
            "live_quotes_days": 9999,
            "live_quotes_limit": 9999,
        }));
        assert_eq!(clamped_high["interval_hours"], 720);
        assert_eq!(clamped_high["live_quotes_days"], 365);
        assert_eq!(clamped_high["live_quotes_limit"], 200);
    }

    #[test]
    fn test_classify_price_change_detects_discount_down_and_up() {
        let snap_base = json!({
            "global_discount_enabled": 0,
            "global_discount": 1.0,
            "discount": 1.0,
        });
        let snap_70 = json!({
            "global_discount_enabled": 1,
            "global_discount": 0.7,
            "discount": 0.7,
        });
        let snap_58 = json!({
            "global_discount_enabled": 1,
            "global_discount": 0.58,
            "discount": 0.58,
        });

        let (kind_down, summary_down) = classify_price_change(&snap_70, &snap_58);
        assert_eq!(kind_down, "down");
        assert!(summary_down.contains("7折 (0.7x) → 5.8折 (0.58x)"));

        let (kind_up, summary_up) = classify_price_change(&snap_58, &snap_base);
        assert_eq!(kind_up, "up");
        assert!(summary_up.contains("5.8折 (0.58x) → 原价 (10折)"));
    }

    #[test]
    fn test_price_check_mode_respects_switches_and_avoids_idle_last_check_writes() {
        let now = 100_000_i64;
        let recent = Some(now - 60);

        // DataChanged（保存模型/广场配置触发）：开关或插件关闭时必须跳过，开启时跳过定时冷却但无变动不刷写 last_check
        assert_eq!(
            price_check_skip_reason(PriceCheckMode::DataChanged, false, Some(1), recent, now, 12),
            Some("disabled")
        );
        assert_eq!(
            price_check_skip_reason(PriceCheckMode::DataChanged, true, Some(0), recent, now, 12),
            Some("plugin_disabled")
        );
        assert_eq!(
            price_check_skip_reason(PriceCheckMode::DataChanged, true, Some(1), recent, now, 12),
            None
        );
        assert!(!should_write_last_check(PriceCheckMode::DataChanged, 0));
        assert!(should_write_last_check(PriceCheckMode::DataChanged, 1));

        // Scheduled（后台定时巡检）：未到冷却间隔时跳过，执行后始终更新 last_check
        assert_eq!(
            price_check_skip_reason(PriceCheckMode::Scheduled, true, Some(1), recent, now, 12),
            Some("not_due")
        );
        assert!(should_write_last_check(PriceCheckMode::Scheduled, 0));

        // Manual（后台管理员手动点击立即检测）：强制立即执行并更新 last_check
        assert_eq!(
            price_check_skip_reason(PriceCheckMode::Manual, false, Some(0), recent, now, 12),
            None
        );
        assert!(should_write_last_check(PriceCheckMode::Manual, 0));
    }

    #[test]
    fn test_sanitize_public_price_history_config_strips_admin_fields() {
        let disabled_quotes = sanitize_public_price_history_config(&json!({
            "enabled": true,
            "interval_hours": 6,
            "live_quotes_enabled": false,
            "live_quotes_days": 15,
            "live_quotes_limit": 80,
            "live_quotes_change_scope": "down_only",
        }));
        assert_eq!(disabled_quotes["enabled"], true);
        assert_eq!(disabled_quotes["live_quotes_enabled"], false);
        assert!(disabled_quotes.get("interval_hours").is_none());
        assert!(disabled_quotes.get("live_quotes_days").is_none());
        assert!(disabled_quotes.get("live_quotes_limit").is_none());

        let enabled_quotes = sanitize_public_price_history_config(&json!({
            "enabled": false,
            "interval_hours": 6,
            "live_quotes_enabled": true,
            "live_quotes_days": 15,
            "live_quotes_limit": 80,
            "live_quotes_change_scope": "down_only",
            "live_quotes_dedup_model": true,
            "live_quotes_default_view": "card",
        }));
        assert_eq!(enabled_quotes["enabled"], false);
        assert_eq!(enabled_quotes["live_quotes_enabled"], true);
        assert!(enabled_quotes.get("interval_hours").is_none());
        assert_eq!(enabled_quotes["live_quotes_days"], 15);
        assert_eq!(enabled_quotes["live_quotes_limit"], 80);
        assert_eq!(enabled_quotes["live_quotes_change_scope"], "down_only");
        assert_eq!(enabled_quotes["live_quotes_dedup_model"], true);
        assert_eq!(enabled_quotes["live_quotes_default_view"], "card");
    }
}
