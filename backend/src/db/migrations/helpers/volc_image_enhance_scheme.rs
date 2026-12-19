/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：火山图像画质增强。
//! v1/v2 写入并绑定方案。v3 删掉这条方案并解除绑定，启用创作保持打开。

use serde_json::{json, Value};

const SCHEME_ID: &str = "volc_image_enhance";

fn scheme_body() -> Value {
    json!({
        "id": SCHEME_ID,
        "name": "火山图像画质增强",
        "type": "image",
        "is_system": true,
        "description": "仅用于火山图像画质增强。一张图进，一张图出。放大倍数 1、2、4、8，默认 1。不使用生图的尺寸、数量、水印、格式和联网搜索。",
        "max_reference_images": 1,
        "image_special_params": { "enabled": false },
        "inputs": [{
            "key": "reference_images",
            "label": "图片",
            "enabled": true,
            "required": true,
            "modality": "image",
            "handle_prefix": "Image",
            "bind_key": "image_urls",
            "accepts": ["asset", "ai_image", "preview"],
            "accept_asset_kinds": ["image"],
            "max": 1,
            "expandable": false,
            "default_count": 1
        }],
        "outputs": [{
            "key": "image",
            "label": "图片",
            "enabled": true,
            "modality": "image",
            "handle_prefix": "Image",
            "result_key": "image_url",
            "max": 1
        }],
        "params": [{
            "key": "multiple",
            "label": "放大倍数",
            "type": "select",
            "data_type": "integer",
            "options": [1, 2, 4, 8],
            "default": 1
        }]
    })
}

fn upsert_scheme(schemes: &mut Vec<Value>) {
    let next = scheme_body();
    if let Some(pos) = schemes.iter().position(|s| s.get("id").and_then(|v| v.as_str()) == Some(SCHEME_ID)) {
        schemes[pos] = next;
    } else {
        schemes.push(next);
    }
}

async fn model_ids(pool: &sqlx::Pool<sqlx::Postgres>) -> anyhow::Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM models \
         WHERE mid = 'vie-en' OR model_id = 'volc_image_enhance'",
    )
    .fetch_all(pool)
    .await?)
}

async fn write_model_cfg(
    pool: &sqlx::Pool<sqlx::Postgres>,
    id: i64,
    cfg: &Value,
) -> anyhow::Result<()> {
    let key = format!("pg_model_id_{id}");
    let value = serde_json::to_string(cfg)?;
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
    Ok(())
}

async fn read_model_cfg(
    pool: &sqlx::Pool<sqlx::Postgres>,
    id: i64,
) -> anyhow::Result<Value> {
    let key = format!("pg_model_id_{id}");
    let existing: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = $1",
    )
    .bind(&key)
    .fetch_optional(pool)
    .await?;
    Ok(existing
        .as_deref()
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| {
            json!({
                "enabled": true,
                "feature_keys": [],
                "sort_order": 0
            })
        }))
}

pub(crate) async fn seed_playground_2026_volc_image_enhance_scheme(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;
    let Some(raw) = schemes_raw else {
        return Ok(0);
    };
    let mut schemes = serde_json::from_str::<Vec<Value>>(&raw)
        .map_err(|e| anyhow::anyhow!("pg_schemes 不是方案数组: {e}"))?;
    upsert_scheme(&mut schemes);
    let next = serde_json::to_string(&schemes)?;
    if next != raw {
        sqlx::query(
            "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
             WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
        )
        .bind(&next)
        .execute(pool)
        .await?;
    }

    let mut bound = 0u64;
    for id in model_ids(pool).await? {
        let mut cfg = read_model_cfg(pool, id).await?;
        if cfg.get("scheme_id").and_then(|v| v.as_str()) == Some(SCHEME_ID)
            && cfg.get("enabled").and_then(|v| v.as_bool()) == Some(true)
        {
            continue;
        }
        cfg["scheme_id"] = json!(SCHEME_ID);
        cfg["enabled"] = json!(true);
        write_model_cfg(pool, id, &cfg).await?;
        bound += 1;
    }
    Ok(bound)
}

/// 去掉画质增强创作方案，解除绑定。启用创作保持为开。
pub(crate) async fn drop_playground_2026_volc_image_enhance_scheme(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;
    if let Some(raw) = schemes_raw {
        if let Ok(mut schemes) = serde_json::from_str::<Vec<Value>>(&raw) {
            let before = schemes.len();
            schemes.retain(|s| s.get("id").and_then(|v| v.as_str()) != Some(SCHEME_ID));
            if schemes.len() != before {
                sqlx::query(
                    "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                     WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
                )
                .bind(serde_json::to_string(&schemes)?)
                .execute(pool)
                .await?;
            }
        }
    }

    let mut unbound = 0u64;
    for id in model_ids(pool).await? {
        let mut cfg = read_model_cfg(pool, id).await?;
        if cfg.get("scheme_id").and_then(|v| v.as_str()) != Some(SCHEME_ID) {
            continue;
        }
        cfg["scheme_id"] = Value::Null;
        cfg["enabled"] = json!(true);
        write_model_cfg(pool, id, &cfg).await?;
        unbound += 1;
    }
    Ok(unbound)
}
