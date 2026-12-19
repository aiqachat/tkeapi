/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：视频二级功能属性增加「对口型」，并绑到已有可用模型。

use serde_json::{json, Value};

const ATTR: &str = "对口型";

const BINDINGS: &[(&str, &str)] = &[
    ("minimax-h3", "minimax-h3"),
    ("wan3.0-video", "wan3.0"),
];

fn append_label(raw: Option<&str>) -> String {
    let mut list: Vec<String> = raw
        .and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok())
        .map(|arr| {
            arr.into_iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    if !list.iter().any(|s| s == ATTR) {
        list.push(ATTR.to_string());
    }
    serde_json::to_string(&list).unwrap_or_else(|_| format!("[\"{ATTR}\"]"))
}

pub(crate) async fn seed_playground_2026_lipsync_attr(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let current: Option<(i64, Option<String>)> = sqlx::query_as(
        "SELECT id, default_features FROM model_types WHERE name = '视频'",
    )
    .fetch_optional(pool)
    .await?;
    if let Some((id, features)) = current {
        let next = append_label(features.as_deref());
        if features.as_deref() != Some(next.as_str()) {
            sqlx::query(
                "UPDATE model_types SET default_features = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2",
            )
            .bind(&next)
            .bind(id)
            .execute(pool)
            .await?;
        }
    }

    let mut touched = 0u64;
    for (name, scheme_id) in BINDINGS {
        let rows: Vec<(i64, Option<String>)> = sqlx::query_as(
            "SELECT id, feature_attributes FROM models \
             WHERE lower(btrim(model_id)) = $1 \
                OR lower(btrim(name)) = $1 \
                OR lower(btrim(COALESCE(model_id_alias, ''))) = $1",
        )
        .bind(name)
        .fetch_all(pool)
        .await?;
        for (id, attrs) in rows {
            let next_attrs = append_label(attrs.as_deref());
            if attrs.as_deref() != Some(next_attrs.as_str()) {
                sqlx::query(
                    "UPDATE models SET feature_attributes = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2",
                )
                .bind(&next_attrs)
                .bind(id)
                .execute(pool)
                .await?;
            }

            let key = format!("pg_model_id_{id}");
            let existing: Option<String> = sqlx::query_scalar(
                "SELECT config_value FROM plugin_configs \
                 WHERE plugin_name = 'playground_2026' AND config_key = $1",
            )
            .bind(&key)
            .fetch_optional(pool)
            .await?;
            let mut cfg = existing
                .as_deref()
                .and_then(|s| serde_json::from_str::<Value>(s).ok())
                .filter(|v| v.is_object())
                .unwrap_or_else(|| json!({ "enabled": true, "feature_keys": [], "sort_order": 0 }));
            let prev = cfg.get("scheme_id").and_then(|v| v.as_str()).unwrap_or("");
            let enabled = cfg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            if prev == *scheme_id && enabled {
                continue;
            }
            if prev == "seedance1.5pro" {
                if let Some(obj) = cfg.as_object_mut() {
                    obj.remove("param_overrides");
                }
            }
            cfg["scheme_id"] = json!(*scheme_id);
            cfg["enabled"] = json!(true);
            let value = serde_json::to_string(&cfg)?;
            sqlx::query(
                "INSERT INTO plugin_configs (plugin_name, config_key, config_value, updated_at) \
                 VALUES ('playground_2026', $1, $2, CURRENT_TIMESTAMP) \
                 ON CONFLICT (plugin_name, config_key) DO UPDATE \
                 SET config_value = EXCLUDED.config_value, updated_at = CURRENT_TIMESTAMP",
            )
            .bind(&key)
            .bind(&value)
            .execute(pool)
            .await?;
            touched += 1;
        }
    }
    Ok(touched)
}
