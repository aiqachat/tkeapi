/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型最近调用时间内存节流聚合器（零热路径写库、非实时批量异步落盘）
//!
//! - 热路径（`record_model_used`）：60 秒节流窗内仅做一次 `DashMap::get` + `AtomicI64::load(Relaxed)`，
//!   零写锁、零堆分配、零 DB I/O；
//! - 后台刷盘（`flush_if_due` / `flush_pending`）：由 `channel_quota` 常驻协程每 5 分钟及停机排空时触发，
//!   单条 `UPDATE models ... FROM unnest($1::bigint[], $2::bigint[])` 完成全站活跃模型 HOT-UPDATE（每小时最多 12 次，闲置 0 次）；
//! - 后台列表读路径（`overlay_pending_last_used`）：纯内存合并尚未刷盘的最新触达时间，0 额外查库。

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use dashmap::DashMap;

use crate::db::Database;
use crate::models::Model;
use crate::time_system::DbTs;

/// 单模型内存更新最小间隔（秒）：60 秒内重复调用直接短路，消除高并发原子写竞争
const RECORD_THROTTLE_SECS: i64 = 60;
/// 后台批量刷盘最小周期（秒）：每 5 分钟合并落库一次（非实时展示，极大降低 DB 写入）
const FLUSH_INTERVAL: Duration = Duration::from_secs(300);
/// 已刷盘且超过 1 小时无新调用的条目从内存淘汰，防止长期删建模型造成内存增长
const EVICT_IDLE_SECS: i64 = 3600;

struct TouchSlot {
    /// 最近一次记录到的调用时刻（UTC 秒，单调不降）
    seen_secs: AtomicI64,
    /// 最近一次已确认落库的调用时刻（UTC 秒）
    flushed_secs: AtomicI64,
}

#[derive(Default)]
struct ModelLastUsedTracker {
    slots: DashMap<i64, TouchSlot>,
}

impl ModelLastUsedTracker {
    fn new() -> Self {
        Self::default()
    }

    fn record_at(&self, model_pk: i64, now_secs: i64) {
        if model_pk <= 0 || now_secs <= 0 {
            return;
        }
        if let Some(slot) = self.slots.get(&model_pk) {
            let prev = slot.seen_secs.load(Ordering::Relaxed);
            if now_secs - prev < RECORD_THROTTLE_SECS {
                return;
            }
            slot.seen_secs.fetch_max(now_secs, Ordering::AcqRel);
            return;
        }
        self.slots
            .entry(model_pk)
            .and_modify(|slot| {
                slot.seen_secs.fetch_max(now_secs, Ordering::AcqRel);
            })
            .or_insert_with(|| TouchSlot {
                seen_secs: AtomicI64::new(now_secs),
                flushed_secs: AtomicI64::new(0),
            });
    }

    fn collect_dirty(&self) -> Vec<(i64, i64)> {
        let mut dirty = Vec::new();
        for entry in self.slots.iter() {
            let seen = entry.seen_secs.load(Ordering::Acquire);
            let flushed = entry.flushed_secs.load(Ordering::Acquire);
            if seen > flushed {
                dirty.push((*entry.key(), seen));
            }
        }
        // 固定按主键升序更新，消除高并发与迁移期锁序反转
        dirty.sort_unstable_by_key(|&(id, _)| id);
        dirty
    }

    fn mark_flushed(&self, flushed_items: &[(i64, i64)]) {
        for &(id, ts_secs) in flushed_items {
            if let Some(slot) = self.slots.get(&id) {
                slot.flushed_secs.fetch_max(ts_secs, Ordering::AcqRel);
            }
        }
    }

    fn evict_stale(&self, now_secs: i64) {
        let stale_keys: Vec<i64> = self
            .slots
            .iter()
            .filter_map(|entry| {
                let seen = entry.seen_secs.load(Ordering::Acquire);
                let flushed = entry.flushed_secs.load(Ordering::Acquire);
                (seen <= flushed && now_secs - seen > EVICT_IDLE_SECS).then_some(*entry.key())
            })
            .collect();
        for key in stale_keys {
            self.slots.remove_if(&key, |_, slot| {
                let seen = slot.seen_secs.load(Ordering::Acquire);
                let flushed = slot.flushed_secs.load(Ordering::Acquire);
                seen <= flushed && now_secs - seen > EVICT_IDLE_SECS
            });
        }
    }

    fn overlay_models(&self, models: &mut [Model]) {
        if models.is_empty() || self.slots.is_empty() {
            return;
        }
        for m in models.iter_mut() {
            let Some(slot) = self.slots.get(&m.id) else {
                continue;
            };
            let mem_secs = slot.seen_secs.load(Ordering::Acquire);
            if mem_secs <= 0 {
                continue;
            }
            let db_secs = m
                .last_used_at
                .as_ref()
                .and_then(DbTs::to_utc)
                .map(|dt| dt.timestamp())
                .unwrap_or(0);
            if mem_secs > db_secs {
                if let Some(dt) = DateTime::<Utc>::from_timestamp(mem_secs, 0) {
                    m.last_used_at = Some(DbTs::from_utc(dt));
                }
            }
        }
    }
}

static TRACKER: LazyLock<ModelLastUsedTracker> = LazyLock::new(ModelLastUsedTracker::new);

const BATCH_FLUSH_SQL: &str = r#"UPDATE models AS m
SET last_used_at = GREATEST(
    COALESCE(m.last_used_at, to_timestamp(v.ts_secs::double precision)),
    to_timestamp(v.ts_secs::double precision)
)
FROM unnest($1::bigint[], $2::bigint[]) AS v(id, ts_secs)
WHERE m.id = v.id
  AND (m.last_used_at IS NULL OR m.last_used_at < to_timestamp(v.ts_secs::double precision))"#;

/// 热路径记录模型调用触达（60 秒节流 + 无锁快速返回）
#[inline]
pub fn record_model_used(model_pk: i64) {
    if model_pk > 0 {
        TRACKER.record_at(model_pk, Utc::now().timestamp());
    }
}

/// 后台模型列表纯内存叠加尚未刷盘的最新调用时间（0 DB 查询）
pub fn overlay_pending_last_used(models: &mut [Model]) {
    TRACKER.overlay_models(models);
}

/// 若已到达 5 分钟刷盘周期则触发一次批量落库（并推进 `last_flush`）
pub async fn flush_if_due(db: &Database, last_flush: &mut Instant) {
    if last_flush.elapsed() < FLUSH_INTERVAL {
        return;
    }
    *last_flush = Instant::now();
    flush_pending(db).await;
}

/// 单条批量 SQL 将内存脏时间戳刷入 `models.last_used_at`（失败时保留脏标记供下次重试）
pub async fn flush_pending(db: &Database) {
    let dirty = TRACKER.collect_dirty();
    let now_secs = Utc::now().timestamp();
    if dirty.is_empty() {
        TRACKER.evict_stale(now_secs);
        return;
    }

    let mut ids = Vec::with_capacity(dirty.len());
    let mut ts_secs = Vec::with_capacity(dirty.len());
    for &(id, ts) in &dirty {
        ids.push(id);
        ts_secs.push(ts);
    }

    match sqlx::query(BATCH_FLUSH_SQL)
        .bind(&ids)
        .bind(&ts_secs)
        .execute(&db.pool)
        .await
    {
        Ok(_) => {
            TRACKER.mark_flushed(&dirty);
            TRACKER.evict_stale(now_secs);
            crate::relay_debug!(
                "[ModelLastUsed] 批量刷盘成功，同步 {} 个活跃模型",
                dirty.len()
            );
        }
        Err(e) => {
            tracing::warn!(
                "[ModelLastUsed] 批量刷盘失败 (count={}): {:?}",
                dirty.len(),
                e
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_model(id: i64, last_used_at: Option<DbTs>) -> Model {
        Model {
            id,
            mid: format!("{id:06}"),
            name: "test".into(),
            model_id: "test-model".into(),
            original_id: String::new(),
            model_id_alias: String::new(),
            provider_id: None,
            type_id: None,
            api_provider_id: None,
            billing_rule_id: None,
            pre_deduction: 0.0,
            is_active: 1,
            forward_rule_ids: None,
            enable_log_content: 0,
            site_discount: 1.0,
            site_discount_enabled: 0,
            voucher_site_discount: 1.0,
            voucher_site_discount_enabled: 0,
            global_discount: 1.0,
            global_discount_enabled: 0,
            cache_read_site_discount: 1.0,
            cache_read_site_discount_enabled: 0,
            cache_read_voucher_site_discount: 1.0,
            cache_read_voucher_site_discount_enabled: 0,
            cache_read_global_discount: 1.0,
            cache_read_global_discount_enabled: 0,
            discount_schedule: String::new(),
            cache_hit_policy: String::new(),
            logo: None,
            remark: None,
            description: None,
            feature_attributes: None,
            library_mid: None,
            is_listed: 1,
            listed_count: 0,
            library_kind: None,
            sort_order: 0,
            created_at: DbTs::default(),
            updated_at: DbTs::default(),
            last_used_at,
            type_name: None,
            tkeapi_sources: Vec::new(),
            plugin_source: None,
            has_channel: None,
        }
    }

    #[test]
    fn tracker_throttles_coalesces_and_evicts_stale_entries() {
        let tracker = ModelLastUsedTracker::new();
        tracker.record_at(0, 1_700_000_000);
        tracker.record_at(-1, 1_700_000_000);
        assert!(tracker.collect_dirty().is_empty());

        // 首次记录进入脏集；60 秒节流窗内的重复调用不改写 seen_secs
        tracker.record_at(10, 1_700_000_000);
        tracker.record_at(10, 1_700_000_030);
        assert_eq!(tracker.collect_dirty(), vec![(10, 1_700_000_000)]);

        // 超过 60 秒节流窗后推进时间戳
        tracker.record_at(10, 1_700_000_065);
        assert_eq!(tracker.collect_dirty(), vec![(10, 1_700_000_065)]);

        // 刷盘确认后不再脏；超过 1 小时未调用被自动淘汰
        let dirty = tracker.collect_dirty();
        tracker.mark_flushed(&dirty);
        assert!(tracker.collect_dirty().is_empty());

        tracker.evict_stale(1_700_000_065 + 100);
        assert_eq!(tracker.slots.len(), 1);
        tracker.evict_stale(1_700_000_065 + EVICT_IDLE_SECS + 1);
        assert!(tracker.slots.is_empty());

        // collect_dirty 按主键升序稳定输出，避免多行批量更新与其它任务锁序反转
        tracker.record_at(30, 1_700_000_100);
        tracker.record_at(5, 1_700_000_100);
        tracker.record_at(12, 1_700_000_100);
        assert_eq!(
            tracker.collect_dirty(),
            vec![(5, 1_700_000_100), (12, 1_700_000_100), (30, 1_700_000_100)]
        );
    }

    #[test]
    fn overlay_keeps_newer_timestamp_between_db_and_memory() {
        let tracker = ModelLastUsedTracker::new();
        tracker.record_at(1, 1_700_000_500);
        tracker.record_at(2, 1_700_000_200);

        let older = DbTs::from_utc(DateTime::<Utc>::from_timestamp(1_700_000_100, 0).unwrap());
        let newer = DbTs::from_utc(DateTime::<Utc>::from_timestamp(1_700_000_900, 0).unwrap());
        let mut models = vec![
            sample_model(1, Some(older)),
            sample_model(2, Some(newer.clone())),
            sample_model(3, None),
        ];
        tracker.overlay_models(&mut models);

        assert_eq!(
            models[0]
                .last_used_at
                .as_ref()
                .and_then(DbTs::to_utc)
                .map(|dt| dt.timestamp()),
            Some(1_700_000_500)
        );
        assert_eq!(models[1].last_used_at.as_ref(), Some(&newer));
        assert!(models[2].last_used_at.is_none());
    }

    #[test]
    fn batch_flush_sql_is_monotonic_and_does_not_touch_updated_at() {
        assert!(BATCH_FLUSH_SQL.contains("unnest($1::bigint[], $2::bigint[])"));
        assert!(BATCH_FLUSH_SQL.contains("GREATEST("));
        assert!(BATCH_FLUSH_SQL.contains("m.last_used_at <"));
        assert!(!BATCH_FLUSH_SQL.contains("updated_at"));
    }
}
