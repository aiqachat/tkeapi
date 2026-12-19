/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::api::plugins::manager::recorded_public_discount;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub(super) struct Baseline {
    model_id: i64,
    discount: f64,
    created_at: i64,
}

#[derive(Serialize)]
pub(super) struct Change {
    id: i64,
    model_id: i64,
    previous_discount: f64,
    current_discount: f64,
    created_at: i64,
}

// Prefer the last observation at/before the cutoff, otherwise the first one inside the window.
fn observe(points: &mut BTreeMap<i64, Baseline>, start: i64, id: i64, at: i64, discount: f64) {
    if let Some(old) = points.get(&id) {
        let closer = if at <= start {
            old.created_at > start || at >= old.created_at
        } else {
            old.created_at > start && at < old.created_at
        };
        if !closer { return; }
    }
    points.insert(id, Baseline { model_id: id, discount, created_at: at });
}

pub(super) async fn load(
    pool: &sqlx::PgPool,
    ids: &[i64],
    current_discounts: &BTreeMap<i64, f64>,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
) -> Result<(Vec<Change>, Vec<Baseline>), sqlx::Error> {
    if ids.is_empty() { return Ok((Vec::new(), Vec::new())); }
    let start_ms = start.timestamp_millis();
    let mut points = BTreeMap::new();
    let mut coverage = BTreeMap::new();
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let entries: Vec<(i64, DateTime<Utc>, Option<Value>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "WITH stored AS MATERIALIZED (
            SELECT config_value::jsonb AS entries, updated_at FROM plugin_configs
            WHERE plugin_name = 'model_marketplace' AND config_key = 'mp_price_history_baseline'
         )
         SELECT m.id, GREATEST(m.created_at, m.updated_at), s.entries -> m.id::text, s.updated_at
         FROM models m LEFT JOIN stored s ON true WHERE m.id = ANY($1)",
    ).bind(ids).fetch_all(&mut *tx).await?;
    for (id, updated, entry, written_at) in entries {
        let updated = updated.timestamp_millis();
        let entry = entry.unwrap_or(Value::Null);
        // Legacy snapshots don't record schedule transitions. The last model edit establishes
        // how far back its present, unscheduled configuration is known to have applied.
        let since = entry["public_since"].as_i64().unwrap_or(updated);
        coverage.insert(id, since);
        if let (Some(at), Some(discount)) = (
            entry["observed_at"].as_i64().or_else(|| written_at.map(|dt| dt.timestamp_millis())),
            recorded_public_discount(&entry["snap"]),
        ) {
            // An unchanged model row corroborates its stored rate even when another model
            // has more recently rewritten the shared legacy baseline configuration.
            let at = if current_discounts.get(&id) == Some(&discount) {
                at.min(updated).max(since)
            } else {
                at
            };
            if at >= since && at <= end.timestamp_millis() {
                observe(&mut points, start_ms, id, at, discount);
            }
        }
    }

    // The native live-quotes API has a display limit. A rolling window needs every change plus
    // one older observation per visible model, including a free (zero-multiplier) baseline.
    let rows: Vec<(i64, i64, String, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, model_id, previous_snapshot, current_snapshot, created_at FROM (
            (SELECT DISTINCT ON (model_id) model_id, previous_snapshot, current_snapshot, created_at, id
             FROM model_price_history WHERE model_id = ANY($1) AND created_at < $2
             ORDER BY model_id, created_at DESC, id DESC)
            UNION ALL
            SELECT model_id, CASE WHEN change_type = 'initial' THEN '' ELSE previous_snapshot END, current_snapshot, created_at, id
            FROM model_price_history WHERE model_id = ANY($1) AND created_at BETWEEN $2 AND $3
         ) observations ORDER BY created_at, id",
    ).bind(ids).bind(start).bind(end).fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let mut events = Vec::new();
    for (id, model_id, previous, current, created_at) in rows {
        let Some(&since) = coverage.get(&model_id) else { continue };
        let at = created_at.timestamp_millis();
        let current = serde_json::from_str::<Value>(&current).ok();
        let Some(current_discount) = current.as_ref().and_then(recorded_public_discount) else { continue };
        // public_since bounds continuous coverage. An older recorded change can still
        // establish both rates at its timestamp without extending the baseline.
        if at >= since {
            observe(&mut points, start_ms, model_id, at, current_discount);
        }
        if created_at < start { continue; }
        let Ok(previous) = serde_json::from_str::<Value>(&previous) else { continue };
        if previous["public_comparable"] == false { continue; }
        let Some(previous_discount) = recorded_public_discount(&previous) else { continue };
        if let Some(previous_at) = previous["observed_at"].as_i64().filter(|&t| since <= t && t < at) {
            observe(&mut points, start_ms, model_id, previous_at, previous_discount);
        }
        if previous_discount != current_discount {
            events.push(Change { id, model_id, previous_discount, current_discount, created_at: at });
        }
    }
    Ok((events, points.into_values().collect()))
}
