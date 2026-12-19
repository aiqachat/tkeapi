/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

pub(crate) async fn seed_playground_2026_quick_bar(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    use crate::api::plugins::manager::quick_bar_seed::{
        seed_imagine_quick_bar_overrides, seed_imagine_quick_bar_schemes,
    };

    let mut updated = 0u64;
    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;

    let mut scheme_params_by_id: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
    if let Some(raw) = schemes_raw {
        if let Ok(mut schemes) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            let changed = seed_imagine_quick_bar_schemes(&mut schemes);
            for s in &schemes {
                if let (Some(id), Some(params)) = (
                    s.get("id").and_then(|v| v.as_str()),
                    s.get("params").and_then(|v| v.as_array()),
                ) {
                    scheme_params_by_id.insert(id.to_string(), params.clone());
                }
            }
            if changed {
                let next = serde_json::to_string(&schemes)?;
                sqlx::query(
                    "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                     WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
                )
                .bind(&next)
                .execute(pool)
                .await?;
                updated += 1;
            }
        }
    }

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT config_key, config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' \
           AND (config_key LIKE 'pg_model_id_%' OR (config_key LIKE 'pg_model_%' AND config_key NOT LIKE 'pg_model_id_%'))",
    )
    .fetch_all(pool)
    .await?;

    for (key, val) in rows {
        let Ok(mut conf) = serde_json::from_str::<serde_json::Value>(&val) else {
            continue;
        };
        if !conf.get("param_overrides").is_some_and(|v| v.is_object()) {
            continue;
        }
        let scheme_id = conf.get("scheme_id").and_then(|v| v.as_str()).unwrap_or("");
        let scheme_params = scheme_params_by_id
            .get(scheme_id)
            .cloned()
            .unwrap_or_default();
        let changed = conf
            .get_mut("param_overrides")
            .is_some_and(|overrides| seed_imagine_quick_bar_overrides(overrides, &scheme_params));
        if !changed {
            continue;
        }
        let next = serde_json::to_string(&conf)?;
        sqlx::query(
            "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
             WHERE plugin_name = 'playground_2026' AND config_key = $2",
        )
        .bind(&next)
        .bind(&key)
        .execute(pool)
        .await?;
        updated += 1;
    }

    Ok(updated)
}

/// 创作中心2026：历史迁移占位（Seedream 5.0 不支持图层拆分）
pub(crate) async fn seed_playground_2026_layer_decomposition(
    _pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    Ok(0)
}

/// 创作中心2026：移除 Seedream 5.0 方案中的 layer_decomposition（图层拆分仅 Pro 支持）
pub(crate) async fn remove_playground_2026_seedream_5_0_layer_decomposition(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let mut updated = 0u64;
    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;

    if let Some(raw) = schemes_raw {
        if let Ok(mut schemes) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            let mut changed = false;
            for s in schemes.iter_mut() {
                if s.get("id").and_then(|v| v.as_str()) == Some("seedream_5_0") {
                    if let Some(params) = s.get_mut("params").and_then(|v| v.as_array_mut()) {
                        let len_before = params.len();
                        params.retain(|p| {
                            p.get("key").and_then(|v| v.as_str()) != Some("layer_decomposition")
                        });
                        if params.len() != len_before {
                            changed = true;
                        }
                    }
                }
            }
            if changed {
                let next = serde_json::to_string(&schemes)?;
                sqlx::query(
                    "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                     WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
                )
                .bind(&next)
                .execute(pool)
                .await?;
                updated += 1;
            }
        }
    }

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT config_key, config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' \
           AND (config_key LIKE 'pg_model_id_%' OR (config_key LIKE 'pg_model_%' AND config_key NOT LIKE 'pg_model_id_%'))",
    )
    .fetch_all(pool)
    .await?;

    for (key, val) in rows {
        let Ok(mut conf) = serde_json::from_str::<serde_json::Value>(&val) else {
            continue;
        };
        let scheme_id = conf.get("scheme_id").and_then(|v| v.as_str()).unwrap_or("");
        if scheme_id != "seedream_5_0" {
            continue;
        }
        let Some(overrides) = conf
            .get_mut("param_overrides")
            .and_then(|v| v.as_object_mut())
        else {
            continue;
        };
        let mut model_changed = false;
        if let Some(modify) = overrides.get_mut("modify").and_then(|v| v.as_object_mut()) {
            if modify.remove("layer_decomposition").is_some() {
                model_changed = true;
            }
        }
        if let Some(remove) = overrides.get_mut("remove").and_then(|v| v.as_array_mut()) {
            let before_len = remove.len();
            remove.retain(|v| v.as_str() != Some("layer_decomposition"));
            if remove.len() != before_len {
                model_changed = true;
            }
        }
        if let Some(add) = overrides.get_mut("add").and_then(|v| v.as_array_mut()) {
            let before_len = add.len();
            add.retain(|p| p.get("key").and_then(|v| v.as_str()) != Some("layer_decomposition"));
            if add.len() != before_len {
                model_changed = true;
            }
        }
        if model_changed {
            let next = serde_json::to_string(&conf)?;
            sqlx::query(
                "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                 WHERE plugin_name = 'playground_2026' AND config_key = $2",
            )
            .bind(&next)
            .bind(&key)
            .execute(pool)
            .await?;
            updated += 1;
        }
    }

    Ok(updated)
}

/// 创作中心：Seedance 2.0 方案时长默认改为 slider 滑块（min: 4, max: 15, step: 1, default: 5, unit: "秒"）
pub(crate) async fn seed_playground_seedance2_slider(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let mut updated = 0u64;
    for plugin_name in &["playground_2026", "playground"] {
        let schemes_raw: Option<String> = sqlx::query_scalar(
            "SELECT config_value FROM plugin_configs \
             WHERE plugin_name = $1 AND config_key = 'pg_schemes'",
        )
        .bind(plugin_name)
        .fetch_optional(pool)
        .await?;

        if let Some(raw) = schemes_raw {
            if let Ok(mut schemes) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
                let mut changed = false;
                for s in &mut schemes {
                    if s.get("id").and_then(|v| v.as_str()) == Some("seedance2.0") {
                        if let Some(params) = s.get_mut("params").and_then(|p| p.as_array_mut()) {
                            for p in params {
                                if p.get("key").and_then(|v| v.as_str()) == Some("duration") {
                                    if let Some(obj) = p.as_object_mut() {
                                        obj.insert("type".into(), serde_json::json!("slider"));
                                        obj.insert(
                                            "data_type".into(),
                                            serde_json::json!("integer"),
                                        );
                                        obj.insert("min".into(), serde_json::json!(4));
                                        obj.insert("max".into(), serde_json::json!(15));
                                        obj.insert("step".into(), serde_json::json!(1));
                                        obj.insert("default".into(), serde_json::json!(5));
                                        obj.insert("unit".into(), serde_json::json!("秒"));
                                        obj.remove("options");
                                        changed = true;
                                    }
                                }
                                if p.get("key").and_then(|v| v.as_str()) == Some("resolution") {
                                    if let Some(obj) = p.as_object_mut() {
                                        obj.insert("default".into(), serde_json::json!("480p"));
                                        changed = true;
                                    }
                                }
                            }
                        }
                    }
                }
                if changed {
                    let next = serde_json::to_string(&schemes)?;
                    sqlx::query(
                        "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                         WHERE plugin_name = $2 AND config_key = 'pg_schemes'",
                    )
                    .bind(&next)
                    .bind(plugin_name)
                    .execute(pool)
                    .await?;
                    updated += 1;
                }
            }
        }
    }
    Ok(updated)
}

/// 创作中心：Seedance 2.0 方案删除反向提示词（不显示且不支持）
pub(crate) async fn strip_playground_seedance2_negative_prompt(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let mut updated = 0u64;
    for plugin_name in &["playground_2026", "playground"] {
        let schemes_raw: Option<String> = sqlx::query_scalar(
            "SELECT config_value FROM plugin_configs \
             WHERE plugin_name = $1 AND config_key = 'pg_schemes'",
        )
        .bind(plugin_name)
        .fetch_optional(pool)
        .await?;

        if let Some(raw) = schemes_raw {
            if let Ok(mut schemes) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
                let mut changed = false;
                for s in &mut schemes {
                    if s.get("id").and_then(|v| v.as_str()) == Some("seedance2.0") {
                        if let Some(inputs) = s.get_mut("inputs").and_then(|p| p.as_array_mut()) {
                            let len_before = inputs.len();
                            inputs.retain(|p| {
                                let key = p.get("key").and_then(|v| v.as_str());
                                let bind_key = p.get("bind_key").and_then(|v| v.as_str());
                                key != Some("negative_prompt")
                                    && bind_key != Some("negative_prompt")
                            });
                            if inputs.len() != len_before {
                                changed = true;
                            }
                        }
                    }
                }
                if changed {
                    let next = serde_json::to_string(&schemes)?;
                    sqlx::query(
                        "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                         WHERE plugin_name = $2 AND config_key = 'pg_schemes'",
                    )
                    .bind(&next)
                    .bind(plugin_name)
                    .execute(pool)
                    .await?;
                    updated += 1;
                }
            }
        }
    }
    Ok(updated)
}

/// 创作中心2026：四个 Seedream 图片方案写入火山文档「图像输出尺寸」
pub(crate) async fn seed_playground_2026_seedream_pro_image_special(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    use crate::api::plugins::manager::seedream_5_0_pro_seed::seed_seedream_official_image_special;

    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;

    let Some(raw) = schemes_raw else {
        return Ok(0);
    };
    let mut schemes: Vec<serde_json::Value> = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Ok(0),
    };
    if !seed_seedream_official_image_special(&mut schemes) {
        return Ok(0);
    }
    let next = serde_json::to_string(&schemes)?;
    sqlx::query(
        "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .bind(&next)
    .execute(pool)
    .await?;
    Ok(1)
}

/// 创作中心2026：gpt-image-2 模型属性中文对照与描述菜单本地化同步
pub(crate) async fn seed_playground_2026_gpt_image_2_localization(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    use crate::api::plugins::manager::gpt_image_2_seed::seed_gpt_image_2_scheme;

    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;

    let Some(raw) = schemes_raw else {
        return Ok(0);
    };
    let mut schemes: Vec<serde_json::Value> = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(_) => return Ok(0),
    };
    if !seed_gpt_image_2_scheme(&mut schemes) {
        return Ok(0);
    }
    let next = serde_json::to_string(&schemes)?;
    sqlx::query(
        "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .bind(&next)
    .execute(pool)
    .await?;
    Ok(1)
}

#[cfg(feature = "commercial_plugins")]
fn push_feature_attr(raw: Option<&str>, plugin_keys: &[String], label: &str) -> (String, bool) {
    use crate::api::plugins::playground_2026::model_features::{
        attributes_from_keys, parse_attr_list,
    };
    let mut attrs = parse_attr_list(raw);
    if attrs.is_empty() {
        attrs = attributes_from_keys(plugin_keys);
    }
    if attrs.iter().any(|item| item == label) {
        return (
            serde_json::to_string(&attrs).unwrap_or_else(|_| "[]".to_string()),
            false,
        );
    }
    attrs.push(label.to_string());
    (
        serde_json::to_string(&attrs).unwrap_or_else(|_| "[]".to_string()),
        true,
    )
}

fn plugin_feature_keys(cfg: &serde_json::Value) -> Vec<String> {
    cfg.get("feature_keys")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// 文档写明 edits 可选 mask 的模型号。渠道别名（-pro / -azure / -official / -xq）不算。
fn is_documented_mask_model(model_id: &str, alias: &str) -> bool {
    const IDS: &[&str] = &["gpt-image-2", "gpt-image-2-2026-04-21"];
    let id = model_id.trim().to_ascii_lowercase();
    let al = alias.trim().to_ascii_lowercase();
    IDS.iter()
        .any(|item| *item == id || (!al.is_empty() && *item == al))
}

/// 创作中心2026：图片类型增加「蒙版」「坐标框」。模型号恰好是 gpt-image-2 的勾蒙版并开启；Seedream 5.0 Pro 勾坐标框。
pub(crate) async fn seed_playground_2026_mark_capabilities(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    #[cfg(feature = "commercial_plugins")]
    {
        return seed_playground_2026_mark_capabilities_inner(pool).await;
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = pool;
        Ok(0)
    }
}

#[cfg(feature = "commercial_plugins")]
async fn seed_playground_2026_mark_capabilities_inner(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    use crate::api::plugins::manager::seedream_5_0_pro_seed::is_seedream_5_0_pro_model;
    use crate::api::plugins::playground_2026::model_features::parse_attr_list;

    let mut updated = 0u64;
    let type_rows: Vec<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, default_features FROM model_types WHERE name = '图片'")
            .fetch_all(pool)
            .await?;
    for (id, raw) in type_rows {
        let mut attrs = parse_attr_list(raw.as_deref());
        let mut changed = false;
        for label in ["蒙版", "坐标框"] {
            if !attrs.iter().any(|item| item == label) {
                attrs.push(label.to_string());
                changed = true;
            }
        }
        if !changed {
            continue;
        }
        let next = serde_json::to_string(&attrs)?;
        sqlx::query("UPDATE model_types SET default_features = $1 WHERE id = $2")
            .bind(&next)
            .bind(id)
            .execute(pool)
            .await?;
        updated += 1;
    }

    let models: Vec<(i64, String, String, String, Option<String>, Option<String>)> =
        sqlx::query_as(
            "SELECT m.id, m.model_id, COALESCE(m.model_id_alias, ''), m.name, \
                m.feature_attributes, pc.config_value \
         FROM models m \
         JOIN model_types t ON t.id = m.type_id \
         LEFT JOIN plugin_configs pc \
           ON pc.plugin_name = 'playground_2026' \
          AND pc.config_key = 'pg_model_id_' || m.id::text \
         WHERE t.name = '图片'",
        )
        .fetch_all(pool)
        .await?;

    for (id, model_id, alias, name, attrs_raw, cfg_raw) in models {
        let cfg = cfg_raw
            .as_deref()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
            .filter(|v| v.is_object())
            .unwrap_or_else(|| serde_json::json!({}));
        let scheme_id = cfg
            .get("scheme_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        let keys = plugin_feature_keys(&cfg);
        let gpt = is_documented_mask_model(&model_id, &alias);
        let seedream = scheme_id == "seedream_5_0_pro"
            || is_seedream_5_0_pro_model(&model_id, &name)
            || is_seedream_5_0_pro_model(&alias, &name);
        if !gpt && !seedream {
            continue;
        }
        let mut next_cfg = cfg;
        let mut cfg_changed = false;
        if gpt {
            if next_cfg.get("enabled").and_then(|v| v.as_bool()) != Some(true) {
                next_cfg["enabled"] = serde_json::json!(true);
                cfg_changed = true;
            }
            if scheme_id.is_empty() {
                next_cfg["scheme_id"] = serde_json::json!("gpt-image-2");
                cfg_changed = true;
            }
        }
        let mut raw = attrs_raw.clone();
        let mut attr_changed = false;
        if seedream {
            let (next, changed) = push_feature_attr(raw.as_deref(), &keys, "坐标框");
            if changed {
                raw = Some(next);
                attr_changed = true;
            }
        }
        if gpt {
            let (next, changed) = push_feature_attr(raw.as_deref(), &keys, "蒙版");
            if changed {
                raw = Some(next);
                attr_changed = true;
            }
        }
        if attr_changed {
            if let Some(next_attrs) = raw {
                sqlx::query("UPDATE models SET feature_attributes = $1 WHERE id = $2")
                    .bind(&next_attrs)
                    .bind(id)
                    .execute(pool)
                    .await?;
                updated += 1;
            }
        }
        if gpt && (cfg_changed || cfg_raw.is_none()) {
            let payload = next_cfg.to_string();
            let key = format!("pg_model_id_{id}");
            sqlx::query(
                "INSERT INTO plugin_configs (plugin_name, config_key, config_value, created_at, updated_at) \
                 VALUES ('playground_2026', $1, $2, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
                 ON CONFLICT (plugin_name, config_key) DO UPDATE \
                 SET config_value = EXCLUDED.config_value, updated_at = CURRENT_TIMESTAMP",
            )
            .bind(&key)
            .bind(&payload)
            .execute(pool)
            .await?;
            updated += 1;
        }
    }
    Ok(updated)
}

/// 去掉渠道别名上误勾的蒙版。只保留文档模型号 gpt-image-2。
pub(crate) async fn restrict_playground_2026_mask_models(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    #[cfg(feature = "commercial_plugins")]
    {
        return restrict_playground_2026_mask_models_inner(pool).await;
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = pool;
        Ok(0)
    }
}

#[cfg(feature = "commercial_plugins")]
async fn restrict_playground_2026_mask_models_inner(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    use crate::api::plugins::playground_2026::model_features::parse_attr_list;

    let models: Vec<(i64, String, String, Option<String>)> = sqlx::query_as(
        "SELECT m.id, m.model_id, COALESCE(m.model_id_alias, ''), m.feature_attributes \
         FROM models m \
         JOIN model_types t ON t.id = m.type_id \
         WHERE t.name = '图片'",
    )
    .fetch_all(pool)
    .await?;
    let mut updated = 0u64;
    for (id, model_id, alias, raw) in models {
        if is_documented_mask_model(&model_id, &alias) {
            continue;
        }
        let mut attrs = parse_attr_list(raw.as_deref());
        if !attrs.iter().any(|item| item == "蒙版") {
            continue;
        }
        attrs.retain(|item| item != "蒙版");
        let next = serde_json::to_string(&attrs)?;
        sqlx::query("UPDATE models SET feature_attributes = $1 WHERE id = $2")
            .bind(&next)
            .bind(id)
            .execute(pool)
            .await?;
        updated += 1;
    }
    Ok(updated)
}

/// 创作中心2026：把视频时长从最小/最大/步长落成允许的秒数清单。
pub(crate) async fn seed_playground_2026_duration_stops(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    use crate::api::plugins::manager::duration_slider_seed::{
        materialize_duration_overrides, seed_video_duration_sliders,
    };

    let mut updated = 0u64;
    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;

    let mut scheme_params_by_id: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
    if let Some(raw) = schemes_raw {
        if let Ok(mut schemes) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            let changed = seed_video_duration_sliders(&mut schemes);
            for s in &schemes {
                if let (Some(id), Some(params)) = (
                    s.get("id").and_then(|v| v.as_str()),
                    s.get("params").and_then(|v| v.as_array()),
                ) {
                    scheme_params_by_id.insert(id.to_string(), params.clone());
                }
            }
            if changed {
                let next = serde_json::to_string(&schemes)?;
                sqlx::query(
                    "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                     WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
                )
                .bind(&next)
                .execute(pool)
                .await?;
                updated += 1;
            }
        }
    }

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT config_key, config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' \
           AND config_key LIKE 'pg_model_%'",
    )
    .fetch_all(pool)
    .await?;

    for (key, val) in rows {
        let Ok(mut conf) = serde_json::from_str::<serde_json::Value>(&val) else {
            continue;
        };
        if !conf.get("param_overrides").is_some_and(|v| v.is_object()) {
            continue;
        }
        let scheme_id = conf.get("scheme_id").and_then(|v| v.as_str()).unwrap_or("");
        let scheme_params = scheme_params_by_id
            .get(scheme_id)
            .cloned()
            .unwrap_or_default();
        let changed = conf
            .get_mut("param_overrides")
            .is_some_and(|overrides| materialize_duration_overrides(overrides, &scheme_params));
        if !changed {
            continue;
        }
        let next = serde_json::to_string(&conf)?;
        sqlx::query(
            "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
             WHERE plugin_name = 'playground_2026' AND config_key = $2",
        )
        .bind(&next)
        .bind(&key)
        .execute(pool)
        .await?;
        updated += 1;
    }

    Ok(updated)
}

const SEEDANCE_DURATION_OPTIONAL_MODELS: &[&str] = &[
    "artsdance-2-0-fast-260801",
    "artsdance-2-0-mini-260801",
    "artsdance-2-0-pro-260801",
    "artsdance2.0-mini-260701",
    "doubao-seedance-2-0-260128",
    "doubao-seedance-2-0-260128-pro",
    "doubao-seedance-2-0-fast-260128",
    "doubao-seedance-2-0-fast-pro",
    "doubao-seedance-2-0-mini-260615",
    "doubao-seedance-2-5-260628",
];

fn mark_seedance_duration_optional(conf: &mut serde_json::Value) -> bool {
    if conf.get("scheme_id").and_then(|v| v.as_str()) != Some("seedance2.0") {
        return false;
    }
    let Some(root) = conf.as_object_mut() else {
        return false;
    };
    let overrides = root
        .entry("param_overrides")
        .or_insert_with(|| serde_json::json!({ "modify": {} }));
    let Some(overrides) = overrides.as_object_mut() else {
        return false;
    };
    let modify = overrides
        .entry("modify")
        .or_insert_with(|| serde_json::json!({}));
    let Some(modify) = modify.as_object_mut() else {
        return false;
    };
    let patch = modify
        .entry("duration")
        .or_insert_with(|| serde_json::json!({}));
    let Some(patch) = patch.as_object_mut() else {
        return false;
    };
    if patch.get("required").and_then(|v| v.as_bool()) == Some(false) {
        return false;
    }
    patch.insert("required".into(), serde_json::json!(false));
    true
}

/// 创作中心2026：列出的 Seedance 2.0 模型，时长留空后火山方舟仍能接单，关闭该字段必填。
pub(crate) async fn seed_playground_2026_seedance_duration_optional(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let model_ids: Vec<String> = SEEDANCE_DURATION_OPTIONAL_MODELS
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT pc.config_key, pc.config_value \
         FROM plugin_configs pc \
         JOIN models m ON pc.config_key = 'pg_model_id_' || m.id::text \
         WHERE pc.plugin_name = 'playground_2026' \
           AND m.model_id = ANY($1)",
    )
    .bind(&model_ids)
    .fetch_all(pool)
    .await?;

    let mut updated = 0u64;
    for (key, val) in rows {
        let Ok(mut conf) = serde_json::from_str::<serde_json::Value>(&val) else {
            continue;
        };
        if !mark_seedance_duration_optional(&mut conf) {
            continue;
        }
        let next = serde_json::to_string(&conf)?;
        sqlx::query(
            "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
             WHERE plugin_name = 'playground_2026' AND config_key = $2",
        )
        .bind(&next)
        .bind(&key)
        .execute(pool)
        .await?;
        updated += 1;
    }
    Ok(updated)
}

struct OfficialOmitRule {
    models: &'static [&'static str],
    /// 官方允许不传、且不传后仍有合法默认或由模型自选。
    optional: &'static [&'static str],
}

const OFFICIAL_OMIT_RULES: &[OfficialOmitRule] = &[
    OfficialOmitRule {
        models: &[
            "artsdance-2-0-fast-260801",
            "artsdance-2-0-mini-260801",
            "artsdance-2-0-pro-260801",
            "artsdance2.0-mini-260701",
            "doubao-seedance-2-0-260128",
            "doubao-seedance-2-0-260128-pro",
            "doubao-seedance-2-0-fast-260128",
            "doubao-seedance-2-0-fast-pro",
            "doubao-seedance-2-0-mini-260615",
        ],
        optional: &["resolution", "ratio"],
    },
    OfficialOmitRule {
        models: &["doubao-seedance-2-5-260628"],
        optional: &["resolution", "ratio", "duration"],
    },
    OfficialOmitRule {
        models: &[
            "doubao-seedance-1-0-pro-250528",
            "doubao-seedance-1-0-pro-fast-251015",
            "doubao-seedance-1-5-pro-251215",
        ],
        optional: &["resolution", "ratio"],
    },
    OfficialOmitRule {
        models: &[
            "kling-3.0-turbo",
            "kling-v3",
            "kling-v3-omni",
            "kling-video-o1",
        ],
        optional: &["duration", "ratio", "sound"],
    },
    OfficialOmitRule {
        models: &[
            "viduq3",
            "viduq3-pro",
            "viduq3-turbo",
            "viduq3-mix",
            "viduq3-drama",
            "viduq4-preview",
        ],
        optional: &["duration", "aspect_ratio", "resolution", "audio"],
    },
    OfficialOmitRule {
        models: &["wan3.0-video"],
        optional: &["duration", "ratio", "resolution", "audio"],
    },
    OfficialOmitRule {
        models: &["gpt-image-2", "gpt-image-2-pro"],
        optional: &["size"],
    },
    OfficialOmitRule {
        models: &["gpt-image-2-azure", "gpt-image-2-xq"],
        optional: &["quality"],
    },
    OfficialOmitRule {
        models: &["seed-tts-2.0"],
        optional: &["sample_rate", "speed"],
    },
    OfficialOmitRule {
        models: &["seed-audio-1.0"],
        optional: &[
            "response_format",
            "sample_rate",
            "speech_rate",
            "loudness_rate",
            "pitch_rate",
        ],
    },
    OfficialOmitRule {
        models: &["qwen-audio-3.1-tts-flash", "qwen-audio-3.1-tts-plus"],
        optional: &["response_format", "sample_rate"],
    },
    OfficialOmitRule {
        models: &["qwen-audio-3.1-tts-next"],
        optional: &["response_format", "sample_rate", "channels"],
    },
];

/// Seedance 2.0（不含 2.5）时长的官方智能选择是传 -1，不适合留空。
const SEEDANCE20_DURATION_REQUIRED_MODELS: &[&str] = &[
    "artsdance-2-0-fast-260801",
    "artsdance-2-0-mini-260801",
    "artsdance-2-0-pro-260801",
    "artsdance2.0-mini-260701",
    "doubao-seedance-2-0-260128",
    "doubao-seedance-2-0-260128-pro",
    "doubao-seedance-2-0-fast-260128",
    "doubao-seedance-2-0-fast-pro",
    "doubao-seedance-2-0-mini-260615",
];

fn set_override_required(conf: &mut serde_json::Value, key: &str, required: bool) -> bool {
    let Some(root) = conf.as_object_mut() else {
        return false;
    };
    let overrides = root
        .entry("param_overrides")
        .or_insert_with(|| serde_json::json!({ "modify": {} }));
    let Some(overrides) = overrides.as_object_mut() else {
        return false;
    };
    let modify = overrides
        .entry("modify")
        .or_insert_with(|| serde_json::json!({}));
    let Some(modify) = modify.as_object_mut() else {
        return false;
    };
    let patch = modify.entry(key).or_insert_with(|| serde_json::json!({}));
    let Some(patch) = patch.as_object_mut() else {
        return false;
    };
    if required && patch.get("required").is_none() {
        return false;
    }
    if patch.get("required").and_then(|v| v.as_bool()) == Some(required) {
        return false;
    }
    patch.insert("required".into(), serde_json::json!(required));
    true
}

/// 创作中心2026：按模型官方可选字段，关闭对应方案参数的必填。
pub(crate) async fn seed_playground_2026_official_omit_optional(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let mut model_ids: Vec<String> = Vec::new();
    for rule in OFFICIAL_OMIT_RULES {
        for id in rule.models {
            model_ids.push((*id).to_string());
        }
    }
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT pc.config_key, pc.config_value, m.model_id \
         FROM plugin_configs pc \
         JOIN models m ON pc.config_key = 'pg_model_id_' || m.id::text \
         WHERE pc.plugin_name = 'playground_2026' \
           AND m.model_id = ANY($1)",
    )
    .bind(&model_ids)
    .fetch_all(pool)
    .await?;

    let mut updated = 0u64;
    for (key, val, model_id) in rows {
        let Ok(mut conf) = serde_json::from_str::<serde_json::Value>(&val) else {
            continue;
        };
        let mut changed = false;
        for rule in OFFICIAL_OMIT_RULES {
            if !rule.models.iter().any(|id| *id == model_id) {
                continue;
            }
            for param_key in rule.optional {
                changed |= set_override_required(&mut conf, param_key, false);
            }
        }
        if SEEDANCE20_DURATION_REQUIRED_MODELS
            .iter()
            .any(|id| *id == model_id)
        {
            changed |= set_override_required(&mut conf, "duration", true);
        }
        if !changed {
            continue;
        }
        let next = serde_json::to_string(&conf)?;
        sqlx::query(
            "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
             WHERE plugin_name = 'playground_2026' AND config_key = $2",
        )
        .bind(&next)
        .bind(&key)
        .execute(pool)
        .await?;
        updated += 1;
    }
    Ok(updated)
}

struct SchemeOptionalParams {
    scheme_id: &'static str,
    keys: &'static [&'static str],
}

/// 创作方案上关闭必填的非开关字段。图片专用参数整组另列。
const SCHEME_OPTIONAL_PARAMS: &[SchemeOptionalParams] = &[
    SchemeOptionalParams { scheme_id: "seedance2.0", keys: &["ratio", "resolution"] },
    SchemeOptionalParams {
        scheme_id: "kling_video",
        keys: &["duration", "ratio", "mode", "sound"],
    },
    SchemeOptionalParams {
        scheme_id: "viduq3-pro",
        keys: &["duration", "aspect_ratio", "resolution"],
    },
    SchemeOptionalParams {
        scheme_id: "viduq3-turbo",
        keys: &["duration", "aspect_ratio", "resolution"],
    },
    SchemeOptionalParams {
        scheme_id: "viduq3-reference",
        keys: &["duration", "aspect_ratio", "resolution"],
    },
    SchemeOptionalParams {
        scheme_id: "viduq3-drama",
        keys: &["duration", "aspect_ratio", "resolution"],
    },
    SchemeOptionalParams {
        scheme_id: "viduq4-preview",
        keys: &["duration", "aspect_ratio", "resolution"],
    },
    SchemeOptionalParams { scheme_id: "wan3.0", keys: &["duration", "ratio", "resolution"] },
    SchemeOptionalParams {
        scheme_id: "dashscope_video",
        keys: &["duration", "ratio", "resolution"],
    },
    SchemeOptionalParams { scheme_id: "tencent_video", keys: &["seed"] },
    SchemeOptionalParams { scheme_id: "gpt-image-2", keys: &["variations", "quality"] },
    SchemeOptionalParams { scheme_id: "openai_image", keys: &["size", "n"] },
    SchemeOptionalParams {
        scheme_id: "gemini_flash_image",
        keys: &["size", "resolution", "n"],
    },
    SchemeOptionalParams { scheme_id: "gemini-nano-banana-2.1", keys: &["variations"] },
    SchemeOptionalParams { scheme_id: "seedream_4_0", keys: &["n"] },
    SchemeOptionalParams { scheme_id: "seedream_4_5", keys: &["n"] },
    SchemeOptionalParams { scheme_id: "seedream_5_0", keys: &["n", "output_format"] },
    SchemeOptionalParams {
        scheme_id: "seedream_5_0_pro",
        keys: &["output_format", "optimize_prompt_mode"],
    },
    SchemeOptionalParams { scheme_id: "dashscope_image", keys: &["size", "n"] },
    SchemeOptionalParams { scheme_id: "kling_image", keys: &["ratio", "resolution", "n"] },
    SchemeOptionalParams {
        scheme_id: "doubao_tts_2_0",
        keys: &["response_format", "sample_rate", "speed"],
    },
    SchemeOptionalParams {
        scheme_id: "doubao_seed_audio_1_0",
        keys: &[
            "response_format",
            "sample_rate",
            "speech_rate",
            "loudness_rate",
            "pitch_rate",
        ],
    },
    SchemeOptionalParams {
        scheme_id: "qwen_audio_tts_3_1",
        keys: &["response_format", "sample_rate"],
    },
    SchemeOptionalParams {
        scheme_id: "qwen_audio_gen_3_1_next",
        keys: &["response_format", "sample_rate", "channels"],
    },
    SchemeOptionalParams {
        scheme_id: "deepseek_v4_pro",
        keys: &["temperature", "max_tokens", "top_p"],
    },
    SchemeOptionalParams {
        scheme_id: "doubao_seed_evolving",
        keys: &["temperature", "max_tokens", "top_p"],
    },
    SchemeOptionalParams { scheme_id: "glm_5_2", keys: &["temperature", "max_tokens", "top_p"] },
    SchemeOptionalParams { scheme_id: "glm_5_3", keys: &["temperature", "max_tokens", "top_p"] },
    SchemeOptionalParams { scheme_id: "grok_4_6", keys: &["temperature", "max_tokens", "top_p"] },
    SchemeOptionalParams {
        scheme_id: "qwen_3_7_max",
        keys: &["temperature", "max_tokens", "top_p"],
    },
    SchemeOptionalParams { scheme_id: "claude_fable_5", keys: &["temperature"] },
    SchemeOptionalParams { scheme_id: "gpt_6_astra", keys: &["max_completion_tokens"] },
];

const SCHEME_IMAGE_SPECIAL_OPTIONAL: &[&str] = &["gpt-image-2", "gemini-nano-banana-2.1"];

fn scheme_optional_keys(scheme_id: &str) -> Option<&'static [&'static str]> {
    SCHEME_OPTIONAL_PARAMS
        .iter()
        .find(|rule| rule.scheme_id == scheme_id)
        .map(|rule| rule.keys)
}

fn mark_scheme_params_optional(scheme: &mut serde_json::Value, keys: &[&str]) -> bool {
    let Some(params) = scheme.get_mut("params").and_then(|v| v.as_array_mut()) else {
        return false;
    };
    let mut changed = false;
    for param in params.iter_mut() {
        let key = param.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if !keys.contains(&key) {
            continue;
        }
        if param.get("type").and_then(|v| v.as_str()) == Some("switch") {
            continue;
        }
        if param.get("required").and_then(|v| v.as_bool()) == Some(false) {
            continue;
        }
        param["required"] = serde_json::json!(false);
        changed = true;
    }
    changed
}

fn mark_image_special_optional(scheme: &mut serde_json::Value) -> bool {
    let Some(isp) = scheme.get_mut("image_special_params") else {
        return false;
    };
    if !isp.is_object() {
        return false;
    }
    if isp.get("required").and_then(|v| v.as_bool()) == Some(false) {
        return false;
    }
    isp["required"] = serde_json::json!(false);
    true
}

fn scheme_param_can_omit(params: &[serde_json::Value], key: &str) -> bool {
    params.iter().any(|param| {
        param.get("key").and_then(|v| v.as_str()) == Some(key)
            && param.get("type").and_then(|v| v.as_str()) != Some("switch")
    })
}

/// 创作中心2026：方案参数按官方可省略字段关闭必填，并同步到已绑定该方案的模型覆写。
/// 开关类不在此列。Seedream 图片专用参数整组保持必填。腾讯云视频只关随机种子。
/// Seedance 2.0 时长保持必填；2.5 的时长留空仍只在该模型覆写上。
pub(crate) async fn seed_playground_2026_scheme_required_preset(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let mut updated = 0u64;
    let mut scheme_params_by_id: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();

    let schemes_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;
    if let Some(raw) = schemes_raw {
        if let Ok(mut schemes) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) {
            let mut changed = false;
            for scheme in &mut schemes {
                let Some(id) = scheme.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()) else {
                    continue;
                };
                if let Some(keys) = scheme_optional_keys(&id) {
                    changed |= mark_scheme_params_optional(scheme, keys);
                }
                if SCHEME_IMAGE_SPECIAL_OPTIONAL.contains(&id.as_str()) {
                    changed |= mark_image_special_optional(scheme);
                }
                if let Some(params) = scheme.get("params").and_then(|v| v.as_array()) {
                    scheme_params_by_id.insert(id, params.clone());
                }
            }
            if changed {
                let next = serde_json::to_string(&schemes)?;
                sqlx::query(
                    "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
                     WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
                )
                .bind(&next)
                .execute(pool)
                .await?;
                updated += 1;
            }
        }
    }

    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT config_key, config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key LIKE 'pg_model_id_%'",
    )
    .fetch_all(pool)
    .await?;
    for (key, val) in rows {
        let Ok(mut conf) = serde_json::from_str::<serde_json::Value>(&val) else {
            continue;
        };
        let scheme_id = conf
            .get("scheme_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let Some(keys) = scheme_optional_keys(&scheme_id) else {
            continue;
        };
        let params = scheme_params_by_id.get(&scheme_id);
        let mut changed = false;
        for param_key in keys {
            if let Some(params) = params {
                if !scheme_param_can_omit(params, param_key) {
                    continue;
                }
            }
            changed |= set_override_required(&mut conf, param_key, false);
        }
        if SCHEME_IMAGE_SPECIAL_OPTIONAL.contains(&scheme_id.as_str()) {
            if let Some(isp) = conf.get_mut("image_special_params") {
                if isp.is_object() && isp.get("required").and_then(|v| v.as_bool()) != Some(false) {
                    isp["required"] = serde_json::json!(false);
                    changed = true;
                }
            }
        }
        if !changed {
            continue;
        }
        let next = serde_json::to_string(&conf)?;
        sqlx::query(
            "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
             WHERE plugin_name = 'playground_2026' AND config_key = $2",
        )
        .bind(&next)
        .bind(&key)
        .execute(pool)
        .await?;
        updated += 1;
    }
    Ok(updated)
}

fn json_i64(v: Option<&serde_json::Value>) -> Option<i64> {
    v.and_then(|n| n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)))
}

fn preset_port_max(config: &serde_json::Value, key: &str) -> Option<i64> {
    json_i64(
        config
            .get("io_overrides")
            .and_then(|v| v.get("inputs"))
            .and_then(|v| v.get("modify"))
            .and_then(|v| v.get(key))
            .and_then(|v| v.get("max")),
    )
}

fn saved_seedance25_preset(config: &serde_json::Value) -> bool {
    let dur = json_i64(
        config
            .get("param_overrides")
            .and_then(|v| v.get("modify"))
            .and_then(|v| v.get("duration"))
            .and_then(|v| v.get("max")),
    );
    if dur.is_some_and(|n| n >= 30) {
        return true;
    }
    preset_port_max(config, "reference_images").is_some_and(|n| n >= 30)
        && preset_port_max(config, "reference_videos").is_some_and(|n| n >= 10)
        && preset_port_max(config, "reference_audio").is_some_and(|n| n >= 10)
}

fn strip_preset_key(obj: &mut serde_json::Map<String, serde_json::Value>, key: &str, floor: i64) {
    let Some(max) = json_i64(obj.get(key).and_then(|v| v.get("max"))) else {
        return;
    };
    if max < floor {
        return;
    }
    let Some(port) = obj.get_mut(key).and_then(|v| v.as_object_mut()) else {
        return;
    };
    port.remove("max");
    if port.is_empty() {
        obj.remove(key);
    }
}

/// 已保存的 Seedance 2.5 预设改绑到 seedance2.5。只认方案 id 和已保存的数字，不看模型名字。
/// 不改方案文档。比例、分辨率、必填等其它覆盖留下。
pub(crate) fn rebind_saved_seedance25_preset(config: &mut serde_json::Value) -> bool {
    let scheme = config.get("scheme_id").and_then(|v| v.as_str()).unwrap_or("");
    if scheme != "seedance2.0" && scheme != "seedance2" {
        return false;
    }
    if !saved_seedance25_preset(config) {
        return false;
    }
    let Some(root) = config.as_object_mut() else {
        return false;
    };
    root.insert("scheme_id".into(), serde_json::json!("seedance2.5"));
    if let Some(modify) = root
        .get_mut("param_overrides")
        .and_then(|v| v.get_mut("modify"))
        .and_then(|v| v.as_object_mut())
    {
        let dur_max = json_i64(modify.get("duration").and_then(|v| v.get("max")));
        if dur_max.is_some_and(|n| n >= 30) {
            if let Some(dur) = modify.get_mut("duration").and_then(|v| v.as_object_mut()) {
                for key in ["min", "max", "step", "options", "default"] {
                    dur.remove(key);
                }
            }
            if modify
                .get("duration")
                .and_then(|v| v.as_object())
                .is_some_and(|o| o.is_empty())
            {
                modify.remove("duration");
            }
        }
    }
    if let Some(modify) = root
        .get_mut("io_overrides")
        .and_then(|v| v.get_mut("inputs"))
        .and_then(|v| v.get_mut("modify"))
        .and_then(|v| v.as_object_mut())
    {
        strip_preset_key(modify, "reference_images", 30);
        strip_preset_key(modify, "reference_videos", 10);
        strip_preset_key(modify, "reference_audio", 10);
    }
    true
}

pub(crate) async fn rebind_playground_2026_seedance25_presets(
    pool: &sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<u64> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT config_key, config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key LIKE 'pg_model_id_%'",
    )
    .fetch_all(pool)
    .await?;
    let mut updated = 0u64;
    for (key, raw) in rows {
        let mut conf: serde_json::Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !rebind_saved_seedance25_preset(&mut conf) {
            continue;
        }
        let next = serde_json::to_string(&conf)?;
        sqlx::query(
            "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
             WHERE plugin_name = 'playground_2026' AND config_key = $2",
        )
        .bind(&next)
        .bind(&key)
        .execute(pool)
        .await?;
        updated += 1;
    }
    Ok(updated)
}

#[cfg(test)]
mod seedance25_preset_rebind_tests {
    use super::rebind_saved_seedance25_preset;
    use serde_json::json;

    #[test]
    fn duration_preset_rebinds_and_keeps_other_overrides() {
        let mut conf = json!({
            "enabled": true,
            "scheme_id": "seedance2.0",
            "param_overrides": {
                "modify": {
                    "duration": { "min": 4, "max": 30, "step": 1, "default": 5, "required": true },
                    "ratio": { "required": false },
                    "resolution": { "options": ["480p", "720p"] }
                },
                "remove": ["tools"]
            },
            "io_overrides": {
                "inputs": {
                    "modify": {
                        "reference_images": { "max": 30 },
                        "reference_videos": { "max": 10, "enabled": true },
                        "reference_audio": { "max": 10 }
                    }
                }
            }
        });
        assert!(rebind_saved_seedance25_preset(&mut conf));
        assert_eq!(conf["scheme_id"], "seedance2.5");
        assert_eq!(conf["param_overrides"]["modify"]["duration"]["required"], true);
        assert!(conf["param_overrides"]["modify"]["duration"].get("max").is_none());
        assert_eq!(conf["param_overrides"]["modify"]["ratio"]["required"], false);
        assert_eq!(conf["param_overrides"]["remove"][0], "tools");
        assert!(conf["io_overrides"]["inputs"]["modify"].get("reference_images").is_none());
        assert_eq!(
            conf["io_overrides"]["inputs"]["modify"]["reference_videos"]["enabled"],
            true
        );
        assert!(conf["io_overrides"]["inputs"]["modify"]["reference_videos"]
            .get("max")
            .is_none());
    }

    #[test]
    fn empty_duration_and_partial_ports_stay() {
        let mut empty = json!({
            "scheme_id": "seedance2.0",
            "param_overrides": { "modify": { "duration": {} } }
        });
        assert!(!rebind_saved_seedance25_preset(&mut empty));
        assert_eq!(empty["scheme_id"], "seedance2.0");

        let mut partial = json!({
            "scheme_id": "seedance2.0",
            "io_overrides": { "inputs": { "modify": { "reference_videos": { "max": 10 } } } }
        });
        assert!(!rebind_saved_seedance25_preset(&mut partial));
    }

    #[test]
    fn other_schemes_and_already_25_stay() {
        let mut chat = json!({
            "scheme_id": "doubao_seed_evolving",
            "param_overrides": { "modify": { "duration": { "max": 30 } } }
        });
        assert!(!rebind_saved_seedance25_preset(&mut chat));
        let mut done = json!({
            "scheme_id": "seedance2.5",
            "param_overrides": { "modify": { "duration": { "max": 30 } } }
        });
        assert!(!rebind_saved_seedance25_preset(&mut done));
        assert_eq!(done["scheme_id"], "seedance2.5");
    }
}
