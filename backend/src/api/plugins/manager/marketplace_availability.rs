/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型广场：模型可用度 5 分钟分时增量汇总、内存快照缓存、状态判定与管理/公开 API。

use crate::{
    auth,
    error::{AppError, AppResult},
    models::Plugin,
    AppState,
};
use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use chrono::{DateTime, Duration, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tokio::sync::RwLock;

use super::{
    load_plugin_configs,
    marketplace::{
        get_marketplace_cache, get_or_build_marketplace_internal_cache,
        marketplace_viewer_for_user_id, resolve_admin_level_switch_payload,
        resolve_marketplace_request_auth,
    },
    marketplace_visibility::{
        mp_admin_open_all, mp_module_access_allowed, mp_open_all_level_ids, mp_priority_mode,
        mp_visible_to_with_priority, parse_level_id_list, parse_mp_level_mode,
        parse_mp_model_priority_mode, MarketplaceViewer, MpLevelSwitchPolicy,
    },
    upsert_config,
};

pub const AVAILABILITY_CONFIG_KEY: &str = "mp_availability_config";
const DEFAULT_WINDOW_MINUTES: i64 = 30;
const DEFAULT_HISTORY_HOURS: i64 = 24;
const DEFAULT_MIN_SAMPLES: i64 = 5;
const DEFAULT_HEALTHY_MIN_RATE: i64 = 95;
const DEFAULT_ERROR_MAX_RATE: i64 = 70;
const DEFAULT_RATE_LIMIT_BUSY_PCT: i64 = 15;
const BUCKET_SECONDS: i64 = 300;
const SNAPSHOT_CACHE_TTL_SECS: u64 = 30;
const RETENTION_DAYS: i64 = 3;
const MAX_DETAIL_MIDS: usize = 30;

static SYNC_RUNNING: AtomicBool = AtomicBool::new(false);
static BACKFILL_DONE: AtomicBool = AtomicBool::new(false);
static LAST_MED_RECONCILE_UNIX: AtomicI64 = AtomicI64::new(0);
static LAST_LONG_RECONCILE_UNIX: AtomicI64 = AtomicI64::new(0);
static LAST_CLEANUP_UNIX: AtomicI64 = AtomicI64::new(0);
static LAST_SYNC_UNIX: AtomicI64 = AtomicI64::new(0);

/// 配置由关闭重新切为开启时重置回填标志，确保重开后补全停开期间的 24h 分桶。
pub fn reset_backfill_flag() {
    BACKFILL_DONE.store(false, Ordering::Release);
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AvailabilityConfig {
    pub enabled: bool,
    pub show_in_list: bool,
    pub show_in_detail: bool,
    pub show_status_filter: bool,
    pub show_avg_latency: bool,
    pub show_history_bar: bool,
    pub window_minutes: i64,
    pub history_hours: i64,
    pub min_samples: i64,
    pub healthy_min_rate: i64,
    pub error_max_rate: i64,
    pub rate_limit_busy_pct: i64,
    pub manual_overrides: BTreeMap<String, String>,
}

impl Default for AvailabilityConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            show_in_list: true,
            show_in_detail: true,
            show_status_filter: true,
            show_avg_latency: true,
            show_history_bar: true,
            window_minutes: DEFAULT_WINDOW_MINUTES,
            history_hours: DEFAULT_HISTORY_HOURS,
            min_samples: DEFAULT_MIN_SAMPLES,
            healthy_min_rate: DEFAULT_HEALTHY_MIN_RATE,
            error_max_rate: DEFAULT_ERROR_MAX_RATE,
            rate_limit_busy_pct: DEFAULT_RATE_LIMIT_BUSY_PCT,
            manual_overrides: BTreeMap::new(),
        }
    }
}

pub fn get_default_availability_config() -> Value {
    serde_json::to_value(AvailabilityConfig::default())
        .unwrap_or_else(|_| json!({"enabled": false}))
}

fn normalize_window_minutes(raw: Option<i64>) -> i64 {
    match raw.unwrap_or(DEFAULT_WINDOW_MINUTES) {
        v if v <= 15 => 15,
        v if v <= 30 => 30,
        _ => 60,
    }
}

fn normalize_history_hours(raw: Option<i64>) -> i64 {
    match raw.unwrap_or(DEFAULT_HISTORY_HOURS) {
        v if v <= 6 => 6,
        v if v <= 12 => 12,
        _ => 24,
    }
}

fn normalize_override_mode(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "force_available" => Some("force_available"),
        "force_unavailable" => Some("force_unavailable"),
        _ => None,
    }
}

fn parse_availability_config(raw: &Value) -> AvailabilityConfig {
    let def = AvailabilityConfig::default();
    let Some(obj) = raw.as_object() else {
        return def;
    };
    let bool_or =
        |key: &str, fallback: bool| obj.get(key).and_then(Value::as_bool).unwrap_or(fallback);
    let i64_or = |key: &str| {
        obj.get(key).and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_f64().map(|f| f.round() as i64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        })
    };

    let healthy_min_rate = i64_or("healthy_min_rate")
        .unwrap_or(def.healthy_min_rate)
        .clamp(50, 99);
    let max_err_bound = (healthy_min_rate - 1).max(10);
    let error_max_rate = i64_or("error_max_rate")
        .unwrap_or(def.error_max_rate)
        .clamp(10, max_err_bound);
    let min_samples = i64_or("min_samples")
        .unwrap_or(def.min_samples)
        .clamp(1, 100);
    let rate_limit_busy_pct = i64_or("rate_limit_busy_pct")
        .unwrap_or(def.rate_limit_busy_pct)
        .clamp(5, 80);

    let mut manual_overrides = BTreeMap::new();
    if let Some(map) = obj.get("manual_overrides").and_then(Value::as_object) {
        for (mid, mode_val) in map {
            let trimmed_mid = mid.trim();
            if trimmed_mid.is_empty() {
                continue;
            }
            if let Some(mode_str) = mode_val.as_str().and_then(normalize_override_mode) {
                manual_overrides.insert(trimmed_mid.to_string(), mode_str.to_string());
            }
        }
    }

    AvailabilityConfig {
        enabled: bool_or("enabled", def.enabled),
        show_in_list: bool_or("show_in_list", def.show_in_list),
        show_in_detail: bool_or("show_in_detail", def.show_in_detail),
        show_status_filter: bool_or("show_status_filter", def.show_status_filter),
        show_avg_latency: bool_or("show_avg_latency", def.show_avg_latency),
        show_history_bar: bool_or("show_history_bar", def.show_history_bar),
        window_minutes: normalize_window_minutes(i64_or("window_minutes")),
        history_hours: normalize_history_hours(i64_or("history_hours")),
        min_samples,
        healthy_min_rate,
        error_max_rate,
        rate_limit_busy_pct,
        manual_overrides,
    }
}

pub fn normalize_availability_config(raw: &Value) -> Value {
    serde_json::to_value(parse_availability_config(raw))
        .unwrap_or_else(|_| get_default_availability_config())
}

/// 合并保存配置：若请求未显式传入 `manual_overrides` 字段，则保留库中既有人工覆盖。
pub fn normalize_availability_config_preserving_overrides(
    incoming: &Value,
    existing_raw: Option<&str>,
) -> Value {
    let mut cfg = parse_availability_config(incoming);
    let has_overrides_field = incoming
        .as_object()
        .is_some_and(|obj| obj.contains_key("manual_overrides"));
    if !has_overrides_field {
        if let Some(raw_str) = existing_raw {
            if let Ok(prev_val) = serde_json::from_str::<Value>(raw_str) {
                cfg.manual_overrides = parse_availability_config(&prev_val).manual_overrides;
            }
        }
    }
    serde_json::to_value(cfg).unwrap_or_else(|_| get_default_availability_config())
}

pub fn load_availability_config_from_map(configs: &HashMap<String, String>) -> Value {
    configs
        .get(AVAILABILITY_CONFIG_KEY)
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .map(|v| normalize_availability_config(&v))
        .unwrap_or_else(get_default_availability_config)
}

/// 公开白名单配置（严禁暴露 `manual_overrides` 与内部阈值）。
pub fn sanitize_public_availability_config(raw: &Value) -> Value {
    let cfg = parse_availability_config(raw);
    json!({
        "enabled": cfg.enabled,
        "show_in_list": cfg.show_in_list,
        "show_in_detail": cfg.show_in_detail,
        "show_status_filter": cfg.show_status_filter,
        "show_avg_latency": cfg.show_avg_latency,
        "show_history_bar": cfg.show_history_bar,
        "window_minutes": cfg.window_minutes,
        "history_hours": cfg.history_hours,
    })
}

#[derive(Debug, Clone, Default)]
struct BucketStats {
    total_count: i64,
    success_count: i64,
    rate_limit_count: i64,
    timeout_count: i64,
    upstream_error_count: i64,
    latency_sum_ms: i64,
    latency_count: i64,
}

impl BucketStats {
    fn add_entry(&mut self, row: &BucketEntry) {
        self.total_count += row.total_count;
        self.success_count += row.success_count;
        self.rate_limit_count += row.rate_limit_count;
        self.timeout_count += row.timeout_count;
        self.upstream_error_count += row.upstream_error_count;
        self.latency_sum_ms += row.latency_sum_ms;
        self.latency_count += row.latency_count;
    }

    fn avg_latency_ms(&self) -> Option<i64> {
        if self.latency_count > 0 {
            Some(self.latency_sum_ms / self.latency_count)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct BucketEntry {
    bucket_start: DateTime<Utc>,
    total_count: i64,
    success_count: i64,
    rate_limit_count: i64,
    timeout_count: i64,
    upstream_error_count: i64,
    latency_sum_ms: i64,
    latency_count: i64,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct BucketRow {
    bucket_start: DateTime<Utc>,
    model_mid: String,
    total_count: i64,
    success_count: i64,
    rate_limit_count: i64,
    timeout_count: i64,
    upstream_error_count: i64,
    latency_sum_ms: i64,
    latency_count: i64,
}

impl From<&BucketRow> for BucketEntry {
    fn from(r: &BucketRow) -> Self {
        Self {
            bucket_start: r.bucket_start,
            total_count: r.total_count,
            success_count: r.success_count,
            rate_limit_count: r.rate_limit_count,
            timeout_count: r.timeout_count,
            upstream_error_count: r.upstream_error_count,
            latency_sum_ms: r.latency_sum_ms,
            latency_count: r.latency_count,
        }
    }
}

/// 单模型在 30s 快照缓存中的紧凑预归并结构：
/// - `recent_5m` 仅留近 65 分钟的 5 分钟桶（供 15/30/60m 实时判定逆序短路扫描，省 ~95% 内存）
/// - `by_hour` 在构建缓存时一次性按整点小时归并（最多 25 项），彻底消灭每次 HTTP 请求重扫 288 桶
#[derive(Debug, Clone, Default)]
struct MidBuckets {
    recent_5m: Vec<BucketEntry>,
    by_hour: HashMap<i64, BucketStats>,
}

impl MidBuckets {
    fn push_entry(&mut self, entry: BucketEntry, recent_cutoff: DateTime<Utc>) {
        let hour_ts =
            entry.bucket_start.timestamp() - entry.bucket_start.timestamp().rem_euclid(3600);
        self.by_hour.entry(hour_ts).or_default().add_entry(&entry);
        if entry.bucket_start >= recent_cutoff {
            self.recent_5m.push(entry);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvaluatedAvailability {
    pub status: &'static str,
    pub reason: &'static str,
    pub avg_latency_ms: Option<i64>,
    pub rate_limit_signal: &'static str,
    pub timeout_signal: &'static str,
    pub upstream_error_signal: &'static str,
}

fn signal_level_for_count(count: i64, total: i64) -> &'static str {
    if count <= 0 || total <= 0 {
        return "none";
    }
    let pct = (count as f64) * 100.0 / (total as f64);
    if pct >= 15.0 {
        "frequent"
    } else {
        "occasional"
    }
}

fn primary_failure_reason(rate_limit: i64, timeout: i64, upstream_error: i64) -> &'static str {
    if rate_limit <= 0 && timeout <= 0 && upstream_error <= 0 {
        return "none";
    }
    if rate_limit >= timeout && rate_limit >= upstream_error {
        "rate_limit"
    } else if timeout >= upstream_error {
        "timeout"
    } else {
        "upstream_error"
    }
}

/// 纯函数：根据窗口统计量、配置、人工三态覆盖与静态渠道状态计算当前可用度。
fn evaluate_availability(
    stats: &BucketStats,
    cfg: &AvailabilityConfig,
    manual_override: Option<&str>,
    has_active_channel: bool,
    billing_invalid: bool,
) -> EvaluatedAvailability {
    if !has_active_channel || billing_invalid {
        return EvaluatedAvailability {
            status: "unavailable",
            reason: "none",
            avg_latency_ms: None,
            rate_limit_signal: "none",
            timeout_signal: "none",
            upstream_error_signal: "none",
        };
    }

    if manual_override == Some("force_unavailable") {
        return EvaluatedAvailability {
            status: "unavailable",
            reason: "manual",
            avg_latency_ms: None,
            rate_limit_signal: "none",
            timeout_signal: "none",
            upstream_error_signal: "none",
        };
    }

    if manual_override == Some("force_available") {
        return EvaluatedAvailability {
            status: "normal",
            reason: "none",
            avg_latency_ms: stats.avg_latency_ms(),
            rate_limit_signal: "none",
            timeout_signal: "none",
            upstream_error_signal: "none",
        };
    }

    evaluate_auto_stats(stats, cfg)
}

fn evaluate_auto_stats(stats: &BucketStats, cfg: &AvailabilityConfig) -> EvaluatedAvailability {
    if stats.total_count < cfg.min_samples {
        return EvaluatedAvailability {
            status: "normal",
            reason: "none",
            avg_latency_ms: stats.avg_latency_ms(),
            rate_limit_signal: "none",
            timeout_signal: "none",
            upstream_error_signal: "none",
        };
    }

    let total_f = stats.total_count as f64;
    let success_pct = (stats.success_count as f64) * 100.0 / total_f;
    let rl_pct = (stats.rate_limit_count as f64) * 100.0 / total_f;
    let primary = primary_failure_reason(
        stats.rate_limit_count,
        stats.timeout_count,
        stats.upstream_error_count,
    );

    let (status, reason) = if success_pct < (cfg.error_max_rate as f64) {
        ("error", primary)
    } else if rl_pct >= (cfg.rate_limit_busy_pct as f64) {
        ("busy", "rate_limit")
    } else if success_pct < (cfg.healthy_min_rate as f64) {
        if primary == "rate_limit" {
            ("busy", "rate_limit")
        } else {
            ("degraded", primary)
        }
    } else {
        ("normal", "none")
    };

    EvaluatedAvailability {
        status,
        reason,
        avg_latency_ms: stats.avg_latency_ms(),
        rate_limit_signal: signal_level_for_count(stats.rate_limit_count, stats.total_count),
        timeout_signal: signal_level_for_count(stats.timeout_count, stats.total_count),
        upstream_error_signal: signal_level_for_count(
            stats.upstream_error_count,
            stats.total_count,
        ),
    }
}

/// 公开白名单 DTO（编译期物理排除真实请求数、成功率小数、渠道与错误原文）。
#[derive(Debug, Clone, Serialize)]
pub struct PublicAvailabilitySummary {
    pub status: &'static str,
    pub reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_latency_ms: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bars: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicAvailabilitySignals {
    pub rate_limit: &'static str,
    pub timeout: &'static str,
    pub upstream_error: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicAvailabilityHourBucket {
    pub hour_start: String,
    pub status: &'static str,
    pub reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_latency_ms: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicAvailabilityDetailVariant {
    pub mid: String,
    pub model_id: String,
    pub name: String,
    pub status: &'static str,
    pub reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_latency_ms: Option<i64>,
    pub signals: PublicAvailabilitySignals,
    pub buckets: Vec<PublicAvailabilityHourBucket>,
}

fn build_hour_slots(now: DateTime<Utc>, cfg: &AvailabilityConfig) -> Vec<String> {
    if !cfg.show_history_bar {
        return Vec::new();
    }
    let Some(current_hour) = now
        .with_minute(0)
        .and_then(|dt| dt.with_second(0))
        .and_then(|dt| dt.with_nanosecond(0))
    else {
        return Vec::new();
    };
    let hours = cfg.history_hours.clamp(6, 24);
    let start_hour = current_hour - Duration::hours(hours - 1);
    (0..hours)
        .map(|idx| (start_hour + Duration::hours(idx)).to_rfc3339())
        .collect()
}

fn encode_hourly_bars(buckets: &[PublicAvailabilityHourBucket]) -> String {
    let mut out = String::with_capacity(buckets.len());
    for b in buckets {
        let ch = match b.status {
            "busy" => 'b',
            "degraded" => 'd',
            "error" => 'e',
            _ => 'n',
        };
        out.push(ch);
    }
    out
}

fn build_hourly_buckets(
    per_hour: Option<&HashMap<i64, BucketStats>>,
    now: DateTime<Utc>,
    cfg: &AvailabilityConfig,
    manual_override: Option<&str>,
    has_active_channel: bool,
    billing_invalid: bool,
) -> Vec<PublicAvailabilityHourBucket> {
    if !cfg.show_history_bar
        || !has_active_channel
        || billing_invalid
        || manual_override == Some("force_unavailable")
    {
        return Vec::new();
    }

    let Some(current_hour) = now
        .with_minute(0)
        .and_then(|dt| dt.with_second(0))
        .and_then(|dt| dt.with_nanosecond(0))
    else {
        return Vec::new();
    };

    let hours = cfg.history_hours.clamp(6, 24);
    let start_hour = current_hour - Duration::hours(hours - 1);
    let force_ok = manual_override == Some("force_available");
    let mut out = Vec::with_capacity(hours as usize);
    for idx in 0..hours {
        let h_dt = start_hour + Duration::hours(idx);
        let h_ts = h_dt.timestamp();
        let st = per_hour.and_then(|m| m.get(&h_ts));
        let (status, reason, avg_latency_ms) = match st {
            Some(s) if s.total_count >= cfg.min_samples => {
                let ev = evaluate_auto_stats(s, cfg);
                let lat = if cfg.show_avg_latency {
                    ev.avg_latency_ms
                } else {
                    None
                };
                if force_ok && ev.status != "normal" {
                    ("normal", "none", lat)
                } else {
                    (ev.status, ev.reason, lat)
                }
            }
            Some(s) => {
                let lat = if cfg.show_avg_latency {
                    s.avg_latency_ms()
                } else {
                    None
                };
                ("normal", "none", lat)
            }
            None => ("normal", "none", None),
        };
        out.push(PublicAvailabilityHourBucket {
            hour_start: h_dt.to_rfc3339(),
            status,
            reason,
            avg_latency_ms,
        });
    }
    out
}

// ── 读快照缓存（Arc 零拷贝 + 单飞防击穿，仅查 5 分钟汇总小表，不碰 logs） ────

struct AvailabilitySnapshotCache {
    buckets_by_mid: Arc<HashMap<String, MidBuckets>>,
    loaded_at: Option<Instant>,
    updated_at_rfc3339: Option<String>,
}

impl AvailabilitySnapshotCache {
    fn new() -> Self {
        Self {
            buckets_by_mid: Arc::new(HashMap::new()),
            loaded_at: None,
            updated_at_rfc3339: None,
        }
    }

    fn is_valid(&self) -> bool {
        self.loaded_at
            .is_some_and(|t| t.elapsed().as_secs() < SNAPSHOT_CACHE_TTL_SECS)
    }

    fn invalidate(&mut self) {
        self.loaded_at = None;
    }
}

static AVAILABILITY_SNAPSHOT_CACHE: OnceLock<RwLock<AvailabilitySnapshotCache>> = OnceLock::new();
static AVAILABILITY_CACHE_LOAD_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

fn get_availability_cache() -> &'static RwLock<AvailabilitySnapshotCache> {
    AVAILABILITY_SNAPSHOT_CACHE.get_or_init(|| RwLock::new(AvailabilitySnapshotCache::new()))
}

fn get_cache_load_lock() -> &'static tokio::sync::Mutex<()> {
    AVAILABILITY_CACHE_LOAD_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

pub async fn invalidate_availability_cache_async() {
    get_availability_cache().write().await.invalidate();
}

async fn load_buckets_24h_cached(
    state: &AppState,
) -> AppResult<(Arc<HashMap<String, MidBuckets>>, Option<String>)> {
    {
        let cache = get_availability_cache().read().await;
        if cache.is_valid() {
            return Ok((
                Arc::clone(&cache.buckets_by_mid),
                cache.updated_at_rfc3339.clone(),
            ));
        }
    }

    // 单飞互斥锁 + double-check：30s TTL 过期瞬间无论多少并发请求，只放行 1 次 DB 查询
    let _load_guard = get_cache_load_lock().lock().await;
    {
        let cache = get_availability_cache().read().await;
        if cache.is_valid() {
            return Ok((
                Arc::clone(&cache.buckets_by_mid),
                cache.updated_at_rfc3339.clone(),
            ));
        }
    }

    let now = Utc::now();
    let cutoff = now - Duration::hours(25);
    let recent_cutoff = now - Duration::minutes(65);
    let rows: Vec<BucketRow> = sqlx::query_as(&state.db.format_query(
        "SELECT bucket_start, model_mid, total_count, success_count, rate_limit_count, \
         timeout_count, upstream_error_count, latency_sum_ms, latency_count \
         FROM marketplace_model_availability_buckets \
         WHERE bucket_start >= ? \
         ORDER BY bucket_start ASC",
    ))
    .bind(cutoff)
    .fetch_all(&state.db.pool)
    .await?;

    let mut by_mid: HashMap<String, MidBuckets> = HashMap::new();
    for r in rows {
        let entry = BucketEntry::from(&r);
        by_mid
            .entry(r.model_mid)
            .or_default()
            .push_entry(entry, recent_cutoff);
    }
    let shared = Arc::new(by_mid);

    let last_sync = LAST_SYNC_UNIX.load(Ordering::Relaxed);
    let updated_at_rfc3339 = if last_sync > 0 {
        DateTime::<Utc>::from_timestamp(last_sync, 0).map(|dt| dt.to_rfc3339())
    } else {
        Some(now.to_rfc3339())
    };

    {
        let mut cache = get_availability_cache().write().await;
        cache.buckets_by_mid = Arc::clone(&shared);
        cache.loaded_at = Some(Instant::now());
        cache.updated_at_rfc3339 = updated_at_rfc3339.clone();
    }

    Ok((shared, updated_at_rfc3339))
}

/// 按 `bucket_start ASC` 有序数组从尾部逆序短路累加窗口内统计（30m 窗口最多扫 6 项）。
fn aggregate_window_stats(rows: &[BucketEntry], cutoff: DateTime<Utc>) -> BucketStats {
    let mut agg = BucketStats::default();
    for row in rows.iter().rev() {
        if row.bucket_start < cutoff {
            break;
        }
        agg.add_entry(row);
    }
    agg
}

// ── 增量汇总引擎（单例 Leader Worker + 手动触发） ───────────────────────────

fn floor_to_bucket(dt: DateTime<Utc>) -> DateTime<Utc> {
    let ts = dt.timestamp();
    let floored = ts - ts.rem_euclid(BUCKET_SECONDS);
    DateTime::<Utc>::from_timestamp(floored, 0).unwrap_or(dt)
}

async fn aggregate_logs_range(
    state: &AppState,
    range_start: DateTime<Utc>,
    range_end: DateTime<Utc>,
) -> Result<i64, sqlx::Error> {
    let sql = state.db.format_query(
        "INSERT INTO marketplace_model_availability_buckets (
            bucket_start, model_mid, total_count, success_count,
            rate_limit_count, timeout_count, upstream_error_count,
            latency_sum_ms, latency_count, updated_at
        )
        SELECT
            to_timestamp(floor(extract(epoch from created_at) / 300.0) * 300.0) AS bucket_start,
            model_mid,
            COUNT(*) FILTER (
                WHERE (status_code >= 200 AND status_code < 300)
                   OR status_code IN (401, 402, 408, 429)
                   OR status_code >= 500
            )::BIGINT AS total_count,
            COUNT(*) FILTER (
                WHERE status_code >= 200 AND status_code < 300
            )::BIGINT AS success_count,
            COUNT(*) FILTER (
                WHERE status_code = 429
            )::BIGINT AS rate_limit_count,
            COUNT(*) FILTER (
                WHERE status_code IN (408, 504, 524)
            )::BIGINT AS timeout_count,
            COUNT(*) FILTER (
                WHERE (status_code >= 500 AND status_code NOT IN (504, 524))
                   OR status_code IN (401, 402)
            )::BIGINT AS upstream_error_count,
            COALESCE(
                SUM(latency_ms) FILTER (
                    WHERE status_code >= 200 AND status_code < 300 AND latency_ms > 0
                ),
                0
            )::BIGINT AS latency_sum_ms,
            COUNT(*) FILTER (
                WHERE status_code >= 200 AND status_code < 300 AND latency_ms > 0
            )::BIGINT AS latency_count,
            CURRENT_TIMESTAMP
        FROM logs
        WHERE created_at >= ?
          AND created_at < ?
          AND is_completed = 1
          AND model_mid <> ''
          AND status_code NOT IN (400, 403, 404, 422, 499)
        GROUP BY 1, 2
        HAVING COUNT(*) FILTER (
            WHERE (status_code >= 200 AND status_code < 300)
               OR status_code IN (401, 402, 408, 429)
               OR status_code >= 500
        ) > 0
        ON CONFLICT (bucket_start, model_mid)
        DO UPDATE SET
            total_count = EXCLUDED.total_count,
            success_count = EXCLUDED.success_count,
            rate_limit_count = EXCLUDED.rate_limit_count,
            timeout_count = EXCLUDED.timeout_count,
            upstream_error_count = EXCLUDED.upstream_error_count,
            latency_sum_ms = EXCLUDED.latency_sum_ms,
            latency_count = EXCLUDED.latency_count,
            updated_at = CURRENT_TIMESTAMP",
    );

    let done = sqlx::query(&sql)
        .bind(range_start)
        .bind(range_end)
        .execute(&state.db.pool)
        .await?;
    Ok(done.rows_affected() as i64)
}

async fn cleanup_expired_buckets(state: &AppState) {
    let expire_before = Utc::now() - Duration::days(RETENTION_DAYS);
    let sql = state
        .db
        .format_query("DELETE FROM marketplace_model_availability_buckets WHERE bucket_start < ?");
    if let Err(e) = sqlx::query(&sql)
        .bind(expire_before)
        .execute(&state.db.pool)
        .await
    {
        tracing::warn!("[ModelAvailabilitySync] 清理过期分桶失败: {:?}", e);
    }
}

async fn backfill_last_24h(state: &AppState, now: DateTime<Utc>) -> Result<i64, sqlx::Error> {
    let end = floor_to_bucket(now) + Duration::seconds(BUCKET_SECONDS);
    let start = end - Duration::hours(24);
    let mut cursor = start;
    let mut total_rows = 0i64;
    // 1 小时/批 + 80ms 礼让连接池，避免大站首次开启回填抖动在线业务
    while cursor < end {
        let next = (cursor + Duration::hours(1)).min(end);
        total_rows += aggregate_logs_range(state, cursor, next).await?;
        cursor = next;
        if cursor < end {
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        }
    }
    Ok(total_rows)
}

/// 立即执行一次增量汇总（支持开启时/手动按钮触发 24h 回填）。
pub async fn sync_availability_now(state: &AppState, backfill_24h: bool) -> AppResult<i64> {
    if SYNC_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(0);
    }
    struct ResetGuard;
    impl Drop for ResetGuard {
        fn drop(&mut self) {
            SYNC_RUNNING.store(false, Ordering::Release);
        }
    }
    let _guard = ResetGuard;

    let now = Utc::now();
    let end = floor_to_bucket(now) + Duration::seconds(BUCKET_SECONDS);
    let affected = if backfill_24h {
        let rows = backfill_last_24h(state, now).await?;
        BACKFILL_DONE.store(true, Ordering::Release);
        LAST_MED_RECONCILE_UNIX.store(now.timestamp(), Ordering::Relaxed);
        LAST_LONG_RECONCILE_UNIX.store(now.timestamp(), Ordering::Relaxed);
        rows
    } else {
        // 常规刷新最近 15 分钟（3~4 个 5 分钟桶）
        let start = floor_to_bucket(now - Duration::minutes(15));
        aggregate_logs_range(state, start, end).await?
    };

    LAST_SYNC_UNIX.store(now.timestamp(), Ordering::Relaxed);
    invalidate_availability_cache_async().await;
    Ok(affected)
}

/// 定时巡检入口（每 60 秒由 `workers/mod.rs` 单例 leader 调度）。
/// 单行点查插件与开关状态：插件停用或可用度关闭时直接短路返回，0 扫 `logs` 表、0 拉全量 `plugin_configs`。
pub async fn run_availability_sync_tick(state: Arc<AppState>) {
    let raw_cfg: Option<Option<String>> = match sqlx::query_scalar(&state.db.format_query(
        "SELECT c.config_value \
         FROM plugins p \
         LEFT JOIN plugin_configs c \
           ON c.plugin_name = p.name AND c.config_key = ? \
         WHERE p.name = 'model_marketplace' AND p.is_enabled = 1",
    ))
    .bind(AVAILABILITY_CONFIG_KEY)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(row) => row,
        Err(e) => {
            tracing::warn!("[ModelAvailabilitySync] 点查可用度开关失败: {:?}", e);
            return;
        }
    };
    let Some(Some(cfg_str)) = raw_cfg else {
        return;
    };
    let cfg = serde_json::from_str::<Value>(&cfg_str)
        .map(|v| parse_availability_config(&v))
        .unwrap_or_default();
    if !cfg.enabled {
        return;
    }

    if SYNC_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    struct ResetGuard;
    impl Drop for ResetGuard {
        fn drop(&mut self) {
            SYNC_RUNNING.store(false, Ordering::Release);
        }
    }
    let _guard = ResetGuard;

    let now = Utc::now();
    let now_unix = now.timestamp();
    let end = floor_to_bucket(now) + Duration::seconds(BUCKET_SECONDS);

    // 首次开启或重开且近 24h 无汇总桶时自动按 1h 分批回填近 24h
    if !BACKFILL_DONE.load(Ordering::Acquire) {
        let has_recent: bool = sqlx::query_scalar(&state.db.format_query(
            "SELECT EXISTS(SELECT 1 FROM marketplace_model_availability_buckets WHERE bucket_start >= ? LIMIT 1)",
        ))
        .bind(now - Duration::hours(24))
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or(true);

        if !has_recent {
            match backfill_last_24h(&state, now).await {
                Ok(n) => {
                    crate::relay_debug!(
                        "[ModelAvailabilitySync] 首次 24h 回填完成，写入分桶 {} 行",
                        n
                    );
                    BACKFILL_DONE.store(true, Ordering::Release);
                    LAST_MED_RECONCILE_UNIX.store(now_unix, Ordering::Relaxed);
                    LAST_LONG_RECONCILE_UNIX.store(now_unix, Ordering::Relaxed);
                    LAST_SYNC_UNIX.store(now_unix, Ordering::Relaxed);
                    invalidate_availability_cache_async().await;
                    return;
                }
                Err(e) => {
                    tracing::warn!("[ModelAvailabilitySync] 首次 24h 回填失败: {:?}", e);
                    return;
                }
            }
        } else {
            BACKFILL_DONE.store(true, Ordering::Release);
        }
    }

    // 常规每 60s 刷新最近 15 分钟
    let fast_start = floor_to_bucket(now - Duration::minutes(15));
    if let Err(e) = aggregate_logs_range(&state, fast_start, end).await {
        tracing::warn!("[ModelAvailabilitySync] 近 15 分钟增量汇总失败: {:?}", e);
        return;
    }

    // 分级异步慢任务回补：每 5 分钟补 15~45m（覆盖绝大多数视频/生图），每 15 分钟补 45~90m（长尾兜底）
    let med_start = floor_to_bucket(now - Duration::minutes(45));
    let last_med = LAST_MED_RECONCILE_UNIX.load(Ordering::Relaxed);
    if now_unix - last_med >= 300 {
        match aggregate_logs_range(&state, med_start, fast_start).await {
            Ok(_) => {
                LAST_MED_RECONCILE_UNIX.store(now_unix, Ordering::Relaxed);
            }
            Err(e) => {
                tracing::warn!("[ModelAvailabilitySync] 15~45m 异步任务补算失败: {:?}", e);
            }
        }
    }

    let last_long = LAST_LONG_RECONCILE_UNIX.load(Ordering::Relaxed);
    if now_unix - last_long >= 900 {
        let long_start = floor_to_bucket(now - Duration::minutes(90));
        match aggregate_logs_range(&state, long_start, med_start).await {
            Ok(_) => {
                LAST_LONG_RECONCILE_UNIX.store(now_unix, Ordering::Relaxed);
            }
            Err(e) => {
                tracing::warn!(
                    "[ModelAvailabilitySync] 45~90m 长尾异步任务补算失败: {:?}",
                    e
                );
            }
        }
    }

    // 每小时清理 3 天前旧桶
    let last_cleanup = LAST_CLEANUP_UNIX.load(Ordering::Relaxed);
    if now_unix - last_cleanup >= 3600 {
        cleanup_expired_buckets(&state).await;
        LAST_CLEANUP_UNIX.store(now_unix, Ordering::Relaxed);
    }

    LAST_SYNC_UNIX.store(now_unix, Ordering::Relaxed);
    invalidate_availability_cache_async().await;
    crate::relay_debug!("[ModelAvailabilitySync] 增量刷新完成");
}

/// 仅点查公开可用度鉴权与配置所需的固定小键，避免每次请求拉取数百行 `mp_model_id_*` JSON。
async fn load_availability_meta_configs(state: &AppState) -> AppResult<HashMap<String, String>> {
    let rows: Vec<(String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT config_key, config_value FROM plugin_configs \
         WHERE plugin_name = 'model_marketplace' \
           AND config_key IN (?, 'mp_allow_guest', 'mp_allowed_admin_levels', \
                              'mp_level_switch_enabled', 'mp_admin_level_switch_levels', \
                              'mp_user_level_switch_levels', 'mp_admin_open_all', \
                              'mp_open_all_level_ids', 'mp_priority_mode')",
    ))
    .bind(AVAILABILITY_CONFIG_KEY)
    .fetch_all(&state.db.pool)
    .await?;
    Ok(rows.into_iter().collect())
}

async fn get_marketplace_internal_fast(state: &AppState) -> AppResult<Value> {
    {
        let cache = get_marketplace_cache().read().await;
        if cache.is_valid() {
            if let Some(data) = cache.peek_internal() {
                return Ok(data);
            }
        }
    }
    let full_configs = load_plugin_configs(state, "model_marketplace").await?;
    get_or_build_marketplace_internal_cache(state, &full_configs).await
}

// ── 观察者权限与可见模型抽取（复用 marketplace.rs 契约） ─────────────────────

struct VisibleModelMeta {
    mid: String,
    model_id: String,
    name: String,
    has_active_channel: bool,
    billing_invalid: bool,
}

async fn resolve_public_availability_context(
    state: &AppState,
    headers: &HeaderMap,
    preview_level_id: Option<&str>,
) -> AppResult<Option<(AvailabilityConfig, Vec<VisibleModelMeta>)>> {
    let plugin: Option<Plugin> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM plugins WHERE name = ? AND is_enabled = 1"),
    )
    .bind("model_marketplace")
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(plugin) = plugin else {
        return Ok(None);
    };

    let configs = load_availability_meta_configs(state).await?;
    let cfg = parse_availability_config(&load_availability_config_from_map(&configs));
    if !cfg.enabled {
        return Ok(None);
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

    let auth_ctx = resolve_marketplace_request_auth(state, headers).await;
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

    let internal = get_marketplace_internal_fast(state).await?;
    let requested_preview = preview_level_id
        .map(str::trim)
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|&id| id > 0);
    let admin_switch = resolve_admin_level_switch_payload(
        &internal,
        viewer,
        viewer_group_key,
        requested_preview,
        switch_policy,
        allow_guest,
        &plugin.allowed_levels,
        allowed_admin_levels,
    );
    let preview_id = admin_switch.as_ref().and_then(|(id, _)| *id);

    let mut effective_viewer = viewer;
    let mut team_scope: Option<crate::relay::proxy::team_wallet::TeamModelScope> = None;
    if let Some(target_level_id) = preview_id {
        effective_viewer = MarketplaceViewer {
            is_admin: false,
            level_id: Some(target_level_id),
        };
    } else if let Some(ref auth) = auth_ctx {
        let team_id = match auth.team_view_team_id {
            Some(tid) if tid > 0 => tid,
            _ => crate::api::user_teams::log_view(state, &auth.user_id)
                .await
                .map(|v| v.team_id)
                .unwrap_or(0),
        };
        if team_id > 0 {
            if let Ok(perm) = crate::relay::proxy::team_wallet::resolve_team_model_permission(
                state,
                team_id,
                &auth.user_id,
            )
            .await
            {
                effective_viewer = marketplace_viewer_for_user_id(state, &perm.owner_user_id).await;
                team_scope = Some(perm.scope);
            }
        }
    }

    let admin_open_all = mp_admin_open_all(&configs);
    let open_all_level_ids = mp_open_all_level_ids(&configs);
    let global_priority_mode = mp_priority_mode(&configs);

    let mut visible = Vec::new();
    if let Some(raw_models) = internal.get("models").and_then(Value::as_array) {
        for raw_m in raw_models {
            let model_id = raw_m.get("model_id").and_then(Value::as_str).unwrap_or("");
            if let Some(ref scope) = team_scope {
                if !scope.is_model_allowed(model_id) {
                    continue;
                }
            }
            let mp_enabled = raw_m
                .get("_mp_enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let level_ids = parse_level_id_list(raw_m.get("_mp_level_ids"));
            let level_mode = parse_mp_level_mode(raw_m);
            let eff_priority = parse_mp_model_priority_mode(raw_m).unwrap_or(global_priority_mode);
            if !mp_visible_to_with_priority(
                mp_enabled,
                &level_ids,
                level_mode,
                effective_viewer,
                admin_open_all,
                open_all_level_ids.as_deref(),
                eff_priority,
            ) {
                continue;
            }
            let mid = raw_m
                .get("mid")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if mid.is_empty() {
                continue;
            }
            let name = raw_m
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(model_id)
                .to_string();
            let has_active_channel = raw_m
                .get("ha_subchannels")
                .and_then(Value::as_array)
                .is_some_and(|subs| !subs.is_empty());
            let billing_invalid = raw_m
                .get("billing_invalid")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            visible.push(VisibleModelMeta {
                mid,
                model_id: model_id.to_string(),
                name,
                has_active_channel,
                billing_invalid,
            });
        }
    }

    Ok(Some((cfg, visible)))
}

// ── 公开 API：列表摘要 & 详情明细 ──────────────────────────────────────────

#[derive(Debug, Deserialize, Default)]
pub struct PublicAvailabilityQuery {
    #[serde(default)]
    pub preview_level_id: Option<String>,
}

/// 公开接口：获取当前观察者可见模型的轻量可用度摘要 Map（白名单字段，不暴露百分比与请求数）。
pub async fn get_marketplace_availability_public(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<PublicAvailabilityQuery>,
) -> AppResult<Json<Value>> {
    let Some((cfg, visible_models)) =
        resolve_public_availability_context(&state, &headers, query.preview_level_id.as_deref())
            .await?
    else {
        return Ok(Json(json!({
            "enabled": false,
            "items": {},
        })));
    };

    let (buckets_by_mid, updated_at) = load_buckets_24h_cached(&state).await?;
    let now = Utc::now();
    let cutoff = now - Duration::minutes(cfg.window_minutes);
    let bucket_hours = build_hour_slots(now, &cfg);

    let mut items: HashMap<String, PublicAvailabilitySummary> =
        HashMap::with_capacity(visible_models.len());
    for m in &visible_models {
        let mb = buckets_by_mid.get(&m.mid);
        let stats = mb
            .map(|b| aggregate_window_stats(&b.recent_5m, cutoff))
            .unwrap_or_default();
        let override_mode = cfg.manual_overrides.get(&m.mid).map(String::as_str);
        let ev = evaluate_availability(
            &stats,
            &cfg,
            override_mode,
            m.has_active_channel,
            m.billing_invalid,
        );
        let avg_latency_ms = if cfg.show_avg_latency && ev.status != "unavailable" {
            ev.avg_latency_ms
        } else {
            None
        };
        let bars = if cfg.show_history_bar && ev.status != "unavailable" {
            let hourly = build_hourly_buckets(
                mb.map(|b| &b.by_hour),
                now,
                &cfg,
                override_mode,
                m.has_active_channel,
                m.billing_invalid,
            );
            encode_hourly_bars(&hourly)
        } else {
            String::new()
        };
        items.insert(
            m.mid.clone(),
            PublicAvailabilitySummary {
                status: ev.status,
                reason: ev.reason,
                avg_latency_ms,
                bars,
            },
        );
    }

    Ok(Json(json!({
        "enabled": true,
        "window_minutes": cfg.window_minutes,
        "history_hours": cfg.history_hours,
        "bucket_hours": bucket_hours,
        "updated_at": updated_at,
        "items": items,
    })))
}

#[derive(Debug, Deserialize, Default)]
pub struct PublicAvailabilityDetailQuery {
    #[serde(default)]
    pub mids: Option<String>,
    #[serde(default)]
    pub preview_level_id: Option<String>,
}

/// 公开接口：获取指定模型变体列表的可用度详情与分时健康条（白名单字段）。
pub async fn get_marketplace_availability_detail_public(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<PublicAvailabilityDetailQuery>,
) -> AppResult<Json<Value>> {
    let Some((cfg, visible_models)) =
        resolve_public_availability_context(&state, &headers, query.preview_level_id.as_deref())
            .await?
    else {
        return Ok(Json(json!({
            "enabled": false,
            "variants": [],
        })));
    };

    if !cfg.show_in_detail {
        return Ok(Json(json!({
            "enabled": false,
            "variants": [],
        })));
    }

    let requested_mids: Vec<String> = query
        .mids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(MAX_DETAIL_MIDS)
        .map(ToString::to_string)
        .collect();
    if requested_mids.is_empty() {
        return Ok(Json(json!({
            "enabled": true,
            "window_minutes": cfg.window_minutes,
            "history_hours": cfg.history_hours,
            "variants": [],
        })));
    }

    let visible_by_mid: HashMap<&str, &VisibleModelMeta> =
        visible_models.iter().map(|m| (m.mid.as_str(), m)).collect();

    let (buckets_by_mid, updated_at) = load_buckets_24h_cached(&state).await?;
    let now = Utc::now();
    let cutoff = now - Duration::minutes(cfg.window_minutes);

    let mut seen: HashSet<String> = HashSet::new();
    let mut variants: Vec<PublicAvailabilityDetailVariant> = Vec::new();
    for req_mid in requested_mids {
        if !seen.insert(req_mid.clone()) {
            continue;
        }
        let Some(meta) = visible_by_mid.get(req_mid.as_str()) else {
            continue;
        };
        let mb = buckets_by_mid.get(&meta.mid);
        let stats = mb
            .map(|b| aggregate_window_stats(&b.recent_5m, cutoff))
            .unwrap_or_default();
        let override_mode = cfg.manual_overrides.get(&meta.mid).map(String::as_str);
        let ev = evaluate_availability(
            &stats,
            &cfg,
            override_mode,
            meta.has_active_channel,
            meta.billing_invalid,
        );
        let avg_latency_ms = if cfg.show_avg_latency && ev.status != "unavailable" {
            ev.avg_latency_ms
        } else {
            None
        };
        let buckets = build_hourly_buckets(
            mb.map(|b| &b.by_hour),
            now,
            &cfg,
            override_mode,
            meta.has_active_channel,
            meta.billing_invalid,
        );
        variants.push(PublicAvailabilityDetailVariant {
            mid: meta.mid.clone(),
            model_id: meta.model_id.clone(),
            name: meta.name.clone(),
            status: ev.status,
            reason: ev.reason,
            avg_latency_ms,
            signals: PublicAvailabilitySignals {
                rate_limit: ev.rate_limit_signal,
                timeout: ev.timeout_signal,
                upstream_error: ev.upstream_error_signal,
            },
            buckets,
        });
    }

    Ok(Json(json!({
        "enabled": true,
        "window_minutes": cfg.window_minutes,
        "history_hours": cfg.history_hours,
        "updated_at": updated_at,
        "variants": variants,
    })))
}

// ── 管理端 API：监控列表 / 立即刷新 / 三态覆盖 ───────────────────────────────

#[derive(Debug, Deserialize, Default)]
pub(crate) struct AdminAvailabilityQuery {
    #[serde(default)]
    pub keyword: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub override_mode: Option<String>,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub page_size: Option<i64>,
}

/// 管理员：查看全部上架模型的真实可用度统计与人工干预状态。
pub(crate) async fn admin_list_availability(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Query(query): Query<AdminAvailabilityQuery>,
) -> AppResult<Json<Value>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(
        &ctx,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    ) {
        return Err(AppError::Forbidden("无权查看模型可用度配置".to_string()));
    }

    let configs = load_plugin_configs(&state, &name).await?;
    let cfg = parse_availability_config(&load_availability_config_from_map(&configs));
    let internal = get_or_build_marketplace_internal_cache(&state, &configs).await?;
    let (buckets_by_mid, updated_at) = load_buckets_24h_cached(&state).await?;
    let cutoff = Utc::now() - Duration::minutes(cfg.window_minutes);

    let keyword = query
        .keyword
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    let status_filter = query.status.as_deref().map(str::trim).unwrap_or("");
    let override_filter = query.override_mode.as_deref().map(str::trim).unwrap_or("");

    let mut summary_total = 0i64;
    let mut summary_normal = 0i64;
    let mut summary_busy = 0i64;
    let mut summary_degraded = 0i64;
    let mut summary_error = 0i64;
    let mut summary_unavailable = 0i64;
    let mut summary_forced_unavailable = 0i64;

    let mut all_rows: Vec<Value> = Vec::new();
    if let Some(raw_models) = internal.get("models").and_then(Value::as_array) {
        for raw_m in raw_models {
            let mid = raw_m
                .get("mid")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            if mid.is_empty() {
                continue;
            }
            let id = raw_m.get("id").and_then(Value::as_i64).unwrap_or(0);
            let model_id = raw_m
                .get("model_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let model_name = raw_m
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or(&model_id)
                .to_string();
            let provider_name = raw_m
                .get("provider_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let type_name = raw_m
                .get("type_name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let has_active_channel = raw_m
                .get("ha_subchannels")
                .and_then(Value::as_array)
                .is_some_and(|subs| !subs.is_empty());
            let billing_invalid = raw_m
                .get("billing_invalid")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let stats = buckets_by_mid
                .get(&mid)
                .map(|b| aggregate_window_stats(&b.recent_5m, cutoff))
                .unwrap_or_default();
            let override_mode = cfg
                .manual_overrides
                .get(&mid)
                .map(String::as_str)
                .unwrap_or("auto");
            let auto_ev =
                evaluate_availability(&stats, &cfg, None, has_active_channel, billing_invalid);
            let eff_ev = evaluate_availability(
                &stats,
                &cfg,
                (override_mode != "auto").then_some(override_mode),
                has_active_channel,
                billing_invalid,
            );

            summary_total += 1;
            match eff_ev.status {
                "normal" => summary_normal += 1,
                "busy" => summary_busy += 1,
                "degraded" => summary_degraded += 1,
                "error" => summary_error += 1,
                _ => summary_unavailable += 1,
            }
            if override_mode == "force_unavailable" {
                summary_forced_unavailable += 1;
            }

            if !keyword.is_empty() {
                let matched = mid.to_ascii_lowercase().contains(&keyword)
                    || model_id.to_ascii_lowercase().contains(&keyword)
                    || model_name.to_ascii_lowercase().contains(&keyword)
                    || provider_name.to_ascii_lowercase().contains(&keyword);
                if !matched {
                    continue;
                }
            }
            if !status_filter.is_empty() && status_filter != "all" && eff_ev.status != status_filter
            {
                continue;
            }
            if !override_filter.is_empty()
                && override_filter != "all"
                && override_mode != override_filter
            {
                continue;
            }

            let success_rate = if stats.total_count > 0 {
                Some(
                    ((stats.success_count as f64) * 1000.0 / (stats.total_count as f64)).round()
                        / 10.0,
                )
            } else {
                None
            };

            all_rows.push(json!({
                "id": id,
                "mid": mid,
                "name": model_name,
                "model_id": model_id,
                "provider_name": provider_name,
                "type_name": type_name,
                "has_active_channel": has_active_channel,
                "billing_invalid": billing_invalid,
                "total_count": stats.total_count,
                "success_count": stats.success_count,
                "success_rate": success_rate,
                "rate_limit_count": stats.rate_limit_count,
                "timeout_count": stats.timeout_count,
                "upstream_error_count": stats.upstream_error_count,
                "avg_latency_ms": stats.avg_latency_ms(),
                "auto_status": auto_ev.status,
                "effective_status": eff_ev.status,
                "reason": eff_ev.reason,
                "override_mode": override_mode,
            }));
        }
    }

    // 异常/繁忙/强制不可用靠前，其次按调用量降序，便于管理员快速发现波动模型
    let status_rank = |s: &str| -> i64 {
        match s {
            "error" => 0,
            "busy" => 1,
            "degraded" => 2,
            "unavailable" => 3,
            _ => 4,
        }
    };
    all_rows.sort_by(|a, b| {
        let sa = status_rank(
            a.get("effective_status")
                .and_then(Value::as_str)
                .unwrap_or("normal"),
        );
        let sb = status_rank(
            b.get("effective_status")
                .and_then(Value::as_str)
                .unwrap_or("normal"),
        );
        sa.cmp(&sb).then_with(|| {
            let ca = a.get("total_count").and_then(Value::as_i64).unwrap_or(0);
            let cb = b.get("total_count").and_then(Value::as_i64).unwrap_or(0);
            cb.cmp(&ca)
        })
    });

    let total = all_rows.len() as i64;
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(10, 100);
    let start = ((page - 1) * page_size) as usize;
    let items: Vec<Value> = all_rows
        .into_iter()
        .skip(start)
        .take(page_size as usize)
        .collect();

    Ok(Json(json!({
        "items": items,
        "total": total,
        "page": page,
        "page_size": page_size,
        "window_minutes": cfg.window_minutes,
        "last_sync_at": updated_at,
        "summary": {
            "total": summary_total,
            "normal": summary_normal,
            "busy": summary_busy,
            "degraded": summary_degraded,
            "error": summary_error,
            "unavailable": summary_unavailable,
            "forced_unavailable": summary_forced_unavailable,
        },
    })))
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct AdminRefreshAvailabilityRequest {
    #[serde(default)]
    pub backfill_24h: bool,
}

/// 管理员：立即触发增量汇总（可选 24h 全量回填）。
pub(crate) async fn admin_trigger_availability_refresh(
    State(state): State<Arc<AppState>>,
    Path(_name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    body: Option<Json<AdminRefreshAvailabilityRequest>>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    let backfill = body.map(|b| b.0.backfill_24h).unwrap_or(false);
    let rows = sync_availability_now(&state, backfill).await?;
    Ok(Json(json!({
        "refreshed_at": Utc::now().to_rfc3339(),
        "bucket_rows": rows,
        "backfill_24h": backfill,
    })))
}

#[derive(Debug, Deserialize)]
pub(crate) struct AdminSetAvailabilityOverrideRequest {
    pub mid: String,
    pub mode: String,
}

/// 管理员：快捷切换单模型三态人工覆盖（`auto` / `force_available` / `force_unavailable`）。
pub(crate) async fn admin_set_availability_override(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<AdminSetAvailabilityOverrideRequest>,
) -> AppResult<Json<Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    let mid = payload.mid.trim();
    if mid.is_empty() {
        return Err(AppError::BadRequest("模型 MID 不能为空".to_string()));
    }
    let mode = payload.mode.trim();
    if !matches!(mode, "auto" | "force_available" | "force_unavailable") {
        return Err(AppError::BadRequest("无效的覆盖状态".to_string()));
    }

    let configs = load_plugin_configs(&state, &name).await?;
    let mut cfg = parse_availability_config(&load_availability_config_from_map(&configs));
    if mode == "auto" {
        cfg.manual_overrides.remove(mid);
    } else {
        cfg.manual_overrides
            .insert(mid.to_string(), mode.to_string());
    }

    let serialized =
        serde_json::to_value(&cfg).unwrap_or_else(|_| get_default_availability_config());
    upsert_config(
        &state,
        &name,
        AVAILABILITY_CONFIG_KEY,
        &serialized.to_string(),
    )
    .await?;
    get_marketplace_cache().write().await.invalidate();
    invalidate_availability_cache_async().await;

    let mut overrides_obj = Map::new();
    for (k, v) in &cfg.manual_overrides {
        overrides_obj.insert(k.clone(), json!(v));
    }

    Ok(Json(json!({
        "message": "已更新模型可用度状态",
        "mid": mid,
        "mode": mode,
        "availability_config": serialized,
        "manual_overrides": overrides_obj,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_disabled_and_sanitized_public_hides_internal_fields() {
        let def = get_default_availability_config();
        assert_eq!(def.get("enabled").and_then(Value::as_bool), Some(false));
        assert_eq!(def.get("window_minutes").and_then(Value::as_i64), Some(30));
        assert_eq!(def.get("history_hours").and_then(Value::as_i64), Some(24));

        let raw = json!({
            "enabled": true,
            "healthy_min_rate": 92,
            "error_max_rate": 65,
            "manual_overrides": { "m_1": "force_unavailable" }
        });
        let pub_cfg = sanitize_public_availability_config(&raw);
        let obj = pub_cfg.as_object().expect("public config must be object");
        assert_eq!(obj.get("enabled").and_then(Value::as_bool), Some(true));
        assert!(!obj.contains_key("manual_overrides"));
        assert!(!obj.contains_key("healthy_min_rate"));
        assert!(!obj.contains_key("error_max_rate"));
        assert!(!obj.contains_key("min_samples"));
    }

    #[test]
    fn low_or_zero_samples_default_to_normal() {
        let cfg = AvailabilityConfig::default();
        let zero = BucketStats::default();
        let ev0 = evaluate_availability(&zero, &cfg, None, true, false);
        assert_eq!(ev0.status, "normal");
        assert_eq!(ev0.reason, "none");

        let few_failed = BucketStats {
            total_count: 4,
            success_count: 1,
            rate_limit_count: 3,
            ..Default::default()
        };
        let ev4 = evaluate_availability(&few_failed, &cfg, None, true, false);
        assert_eq!(ev4.status, "normal");
        assert_eq!(ev4.rate_limit_signal, "none");
    }

    #[test]
    fn status_classification_handles_busy_degraded_and_error() {
        let cfg = AvailabilityConfig::default();

        // 429 占比 20% (>= 15%) 且成功率 80% (>= 70%) -> busy / rate_limit
        let busy_stats = BucketStats {
            total_count: 20,
            success_count: 16,
            rate_limit_count: 4,
            latency_sum_ms: 32000,
            latency_count: 16,
            ..Default::default()
        };
        let ev_busy = evaluate_availability(&busy_stats, &cfg, None, true, false);
        assert_eq!(ev_busy.status, "busy");
        assert_eq!(ev_busy.reason, "rate_limit");
        assert_eq!(ev_busy.avg_latency_ms, Some(2000));
        assert_eq!(ev_busy.rate_limit_signal, "frequent");

        // 超时导致成功率 85% (< 95%, >= 70%) -> degraded / timeout
        let degraded_stats = BucketStats {
            total_count: 20,
            success_count: 17,
            timeout_count: 3,
            ..Default::default()
        };
        let ev_deg = evaluate_availability(&degraded_stats, &cfg, None, true, false);
        assert_eq!(ev_deg.status, "degraded");
        assert_eq!(ev_deg.reason, "timeout");
        assert_eq!(ev_deg.timeout_signal, "frequent");

        // 上游 5xx 导致成功率 50% (< 70%) -> error / upstream_error
        let err_stats = BucketStats {
            total_count: 20,
            success_count: 10,
            upstream_error_count: 10,
            ..Default::default()
        };
        let ev_err = evaluate_availability(&err_stats, &cfg, None, true, false);
        assert_eq!(ev_err.status, "error");
        assert_eq!(ev_err.reason, "upstream_error");
    }

    #[test]
    fn manual_overrides_control_status_and_hourly_buckets_consistently() {
        let cfg = AvailabilityConfig::default();
        let now = Utc::now();
        let mut mb = MidBuckets::default();
        let recent_cutoff = now - Duration::minutes(65);
        mb.push_entry(
            BucketEntry {
                bucket_start: now - Duration::minutes(10),
                total_count: 20,
                success_count: 4,
                rate_limit_count: 16,
                timeout_count: 0,
                upstream_error_count: 0,
                latency_sum_ms: 4000,
                latency_count: 4,
            },
            recent_cutoff,
        );
        let stats = aggregate_window_stats(&mb.recent_5m, now - Duration::minutes(30));

        // 强制不可用：标 unavailable / manual，且隐藏历史健康条与耗时
        let ev_down = evaluate_availability(&stats, &cfg, Some("force_unavailable"), true, false);
        assert_eq!(ev_down.status, "unavailable");
        assert_eq!(ev_down.reason, "manual");
        assert_eq!(ev_down.avg_latency_ms, None);
        let down_buckets = build_hourly_buckets(
            Some(&mb.by_hour),
            now,
            &cfg,
            Some("force_unavailable"),
            true,
            false,
        );
        assert!(down_buckets.is_empty());

        // 强制可用：标 normal / none，异常信号清空，且历史异常小时柔化为 normal
        let ev_up = evaluate_availability(&stats, &cfg, Some("force_available"), true, false);
        assert_eq!(ev_up.status, "normal");
        assert_eq!(ev_up.reason, "none");
        assert_eq!(ev_up.rate_limit_signal, "none");
        let up_buckets = build_hourly_buckets(
            Some(&mb.by_hour),
            now,
            &cfg,
            Some("force_available"),
            true,
            false,
        );
        assert_eq!(up_buckets.len(), 24);
        assert!(up_buckets.iter().all(|b| b.status == "normal"));
        let up_bars = encode_hourly_bars(&up_buckets);
        assert_eq!(up_bars.len(), 24);
        assert!(up_bars.chars().all(|c| c == 'n'));
        assert!(encode_hourly_bars(&down_buckets).is_empty());
    }

    #[test]
    fn public_dtos_whitelist_excludes_sensitive_metrics() {
        let summary = PublicAvailabilitySummary {
            status: "busy",
            reason: "rate_limit",
            avg_latency_ms: Some(1500),
            bars: "iiinnnb".to_string(),
        };
        let summary_val = serde_json::to_value(&summary).unwrap();
        let keys: HashSet<&str> = summary_val
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            HashSet::from(["status", "reason", "avg_latency_ms", "bars"])
        );

        let detail = PublicAvailabilityDetailVariant {
            mid: "m_1".to_string(),
            model_id: "gpt-test".to_string(),
            name: "GPT Test".to_string(),
            status: "normal",
            reason: "none",
            avg_latency_ms: Some(1200),
            signals: PublicAvailabilitySignals {
                rate_limit: "none",
                timeout: "none",
                upstream_error: "none",
            },
            buckets: vec![],
        };
        let detail_json = serde_json::to_string(&detail).unwrap();
        for forbidden in [
            "total_count",
            "success_count",
            "success_rate",
            "channel_id",
            "channel_name",
            "error_message",
            "manual_overrides",
        ] {
            assert!(
                !detail_json.contains(forbidden),
                "public detail must not expose {forbidden}"
            );
        }
    }
}
