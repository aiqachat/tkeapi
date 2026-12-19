/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 接入 seed-audio-1.0：计费、转发、模型，以及创作中心 2026 方案。
//! 不挂上游渠道。已挂到「火山语音模型」的，由后续迁移摘掉。

use crate::api::plugins::manager::doubao_seed_audio_1_seed::{
    seed_doubao_seed_audio_1_scheme, DOUBAO_SEED_AUDIO_1_SCHEME_ID,
};
use serde_json::{json, Value};

const FORWARD_NAME: &str = "火山音频生成";
const BILLING_NAME: &str = "Doubao-音频生成-1.0";
const MODEL_ID: &str = "seed-audio-1.0";
const MODEL_NAME: &str = "Doubao-音频生成-1.0";
const LIBRARY_MID: &str = "310005";
const CHANNEL_NAME: &str = "火山语音模型";
const PRE_DEDUCTION: f64 = 2.0;
pub(crate) const DEFAULT_DURATION_RATE: f64 = 0.016667;

pub(crate) async fn seed_seed_audio_1(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let forward_id = ensure_forward_rule(pool).await?;
    let billing_id = ensure_billing_rule(pool).await?;
    ensure_library_model(pool, forward_id, billing_id).await?;
    seed_playground_scheme(pool).await?;
    bind_playground_models(pool).await?;
    Ok(())
}

async fn ensure_forward_rule(pool: &sqlx::PgPool) -> anyhow::Result<i64> {
    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM forward_rules WHERE name = $1 AND category = '音频' LIMIT 1",
    )
    .bind(FORWARD_NAME)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let config = r#"{"target_type":"volcengine_audio_gen","auth_type":"volcengine_tts","path_rewrites":[{"old":"/v1/audio/speech","new":"/api/v3/tts/create"},{"old":"/api/v3/tts/create","new":"/api/v3/tts/create"}]}"#;
    let id: i64 = sqlx::query_scalar(
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
           VALUES (
             $1, 'volcengine',
             'OpenAI 语音接口（/v1/audio/speech）或火山原生路径（/api/v3/tts/create）转豆包音频生成 POST /api/v3/tts/create。渠道地址 openspeech.bytedance.com，鉴权 X-Api-Key，模型号在正文 model。',
             $2, '音频', 1,
             '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
           )
           RETURNING id"#,
    )
    .bind(FORWARD_NAME)
    .bind(config)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

async fn ensure_billing_rule(pool: &sqlx::PgPool) -> anyhow::Result<i64> {
    let existing: Option<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, pid FROM billing_rules WHERE name = $1 LIMIT 1")
            .bind(BILLING_NAME)
            .fetch_optional(pool)
            .await?;
    if let Some((id, pid)) = existing {
        let next_pid = match pid.filter(|p| is_system_billing_pid(p)) {
            Some(p) => p,
            None => alloc_system_billing_pid(pool).await?,
        };
        sqlx::query(
            "UPDATE billing_rules SET billing_type = 'duration', billing_rule = 'standard', \
             duration_rate = $2, is_system = 1, is_active = 1, pid = $3, updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(DEFAULT_DURATION_RATE)
        .bind(&next_pid)
        .execute(pool)
        .await?;
        return Ok(id);
    }
    let pid = alloc_system_billing_pid(pool).await?;
    let id: i64 = sqlx::query_scalar(
        r#"INSERT INTO billing_rules (name, billing_type, billing_rule, duration_rate, is_system, pid)
           VALUES ($1, 'duration', 'standard', $2, 1, $3)
           RETURNING id"#,
    )
    .bind(BILLING_NAME)
    .bind(DEFAULT_DURATION_RATE)
    .bind(&pid)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

fn is_system_billing_pid(pid: &str) -> bool {
    pid.len() == 5 && pid.starts_with('7') && pid.chars().all(|c| c.is_ascii_digit())
}

async fn alloc_system_billing_pid(pool: &sqlx::PgPool) -> anyhow::Result<String> {
    for _ in 0..32 {
        let n: i64 = sqlx::query_scalar("SELECT floor(random() * 10000)::bigint")
            .fetch_one(pool)
            .await?;
        let pid = format!("7{n:04}");
        let taken: Option<i64> =
            sqlx::query_scalar("SELECT id FROM billing_rules WHERE pid = $1 LIMIT 1")
                .bind(&pid)
                .fetch_optional(pool)
                .await?;
        if taken.is_none() {
            return Ok(pid);
        }
    }
    anyhow::bail!("无法为 {BILLING_NAME} 分配未占用的系统计费 PID");
}

/// 将 Doubao-音频生成-1.0 设为系统计费规则（7 开头 PID），并将默认标准计费单价收敛至最多 6 位小数。
pub(crate) async fn mark_seed_audio_billing_manual(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let row: Option<(i64, Option<String>, f64)> = sqlx::query_as(
        "SELECT id, pid, duration_rate FROM billing_rules WHERE name = $1 LIMIT 1",
    )
    .bind(BILLING_NAME)
    .fetch_optional(pool)
    .await?;
    let Some((id, pid, duration_rate)) = row else {
        return Ok(());
    };
    let next_rate = (duration_rate * 1_000_000.0).round() / 1_000_000.0;
    if pid.as_deref().is_some_and(is_system_billing_pid) {
        sqlx::query(
            "UPDATE billing_rules SET is_system = 1, duration_rate = $2, updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(next_rate)
        .execute(pool)
        .await?;
        return Ok(());
    }
    let next = alloc_system_billing_pid(pool).await?;
    sqlx::query(
        "UPDATE billing_rules SET is_system = 1, pid = $2, duration_rate = $3, updated_at = CURRENT_TIMESTAMP WHERE id = $1",
    )
    .bind(id)
    .bind(&next)
    .bind(next_rate)
    .execute(pool)
    .await?;
    Ok(())
}

async fn ensure_library_model(
    pool: &sqlx::PgPool,
    forward_id: i64,
    billing_id: i64,
) -> anyhow::Result<i64> {
    let forward_ids = format!("[{forward_id}]");
    let template: Option<(Option<i64>, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT provider_id, api_provider_id, type_id FROM models WHERE model_id = 'seed-tts-2.0' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    let (provider_id, api_provider_id, type_id) = match template {
        Some(row) => row,
        None => {
            let type_id: Option<i64> =
                sqlx::query_scalar("SELECT id FROM model_types WHERE name = '音频' LIMIT 1")
                    .fetch_optional(pool)
                    .await?;
            let provider_id: Option<i64> =
                sqlx::query_scalar("SELECT id FROM model_providers WHERE name = '火山引擎' LIMIT 1")
                    .fetch_optional(pool)
                    .await?;
            (provider_id, None, type_id)
        }
    };
    let type_id =
        type_id.ok_or_else(|| anyhow::anyhow!("没有「音频」模型类型，无法创建 seed-audio-1.0"))?;
    let id: i64 = sqlx::query_scalar(
        r#"INSERT INTO model_library (
               mid, name, model_id, original_id, model_id_alias,
               provider_id, api_provider_id, type_id, forward_rule_ids, billing_rule_id,
               pre_deduction, site_discount, site_discount_enabled, global_discount, global_discount_enabled,
               is_active, enable_log_content, logo, remark, description, feature_attributes,
               created_at, updated_at
           ) VALUES (
               $1, $2, $3, $3, '',
               $4, $5, $6, $7, $8,
               $9, 1.0, 1, 1.0, 1,
               1, 1, 'doubao', '', $2, '["音频生成"]',
               CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           )
           ON CONFLICT (mid) DO UPDATE SET
               name = EXCLUDED.name,
               model_id = EXCLUDED.model_id,
               original_id = EXCLUDED.original_id,
               provider_id = COALESCE(EXCLUDED.provider_id, model_library.provider_id),
               api_provider_id = COALESCE(EXCLUDED.api_provider_id, model_library.api_provider_id),
               type_id = EXCLUDED.type_id,
               forward_rule_ids = EXCLUDED.forward_rule_ids,
               billing_rule_id = EXCLUDED.billing_rule_id,
               pre_deduction = EXCLUDED.pre_deduction,
               logo = COALESCE(NULLIF(model_library.logo, ''), EXCLUDED.logo),
               feature_attributes = EXCLUDED.feature_attributes,
               updated_at = CURRENT_TIMESTAMP
           RETURNING id"#,
    )
    .bind(LIBRARY_MID)
    .bind(MODEL_NAME)
    .bind(MODEL_ID)
    .bind(provider_id)
    .bind(api_provider_id)
    .bind(type_id)
    .bind(&forward_ids)
    .bind(billing_id)
    .bind(PRE_DEDUCTION)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

/// 从「火山语音模型」渠道摘掉 seed-audio-1.0。渠道不存在或本来就没挂上时不改。
pub(crate) async fn unbind_seed_audio_speech_channel(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let mid: Option<String> =
        sqlx::query_scalar("SELECT mid FROM models WHERE model_id = $1 LIMIT 1")
            .bind(MODEL_ID)
            .fetch_optional(pool)
            .await?;
    let Some(mid) = mid else {
        return Ok(());
    };
    let channel: Option<(i64, String)> = sqlx::query_as(
        "SELECT id, models FROM channels WHERE name = $1 ORDER BY id LIMIT 1",
    )
    .bind(CHANNEL_NAME)
    .fetch_optional(pool)
    .await?;
    let Some((channel_id, models_raw)) = channel else {
        return Ok(());
    };
    let mut mids: Vec<String> = serde_json::from_str(&models_raw).map_err(|e| {
        anyhow::anyhow!("渠道「{CHANNEL_NAME}」的模型列表无法解析: {e}")
    })?;
    let before = mids.len();
    mids.retain(|item| item != &mid);
    if mids.len() == before {
        return Ok(());
    }
    let next = serde_json::to_string(&mids)?;
    sqlx::query("UPDATE channels SET models = $2, updated_at = CURRENT_TIMESTAMP WHERE id = $1")
        .bind(channel_id)
        .bind(next)
        .execute(pool)
        .await?;
    Ok(())
}

pub(crate) async fn refresh_seed_audio_scheme(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    seed_playground_scheme(pool).await
}

async fn seed_playground_scheme(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?;
    let Some(raw) = raw else {
        return Ok(());
    };
    let Ok(mut schemes) = serde_json::from_str::<Vec<Value>>(&raw) else {
        return Ok(());
    };
    seed_doubao_seed_audio_1_scheme(&mut schemes);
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
    Ok(())
}

async fn bind_playground_models(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM models WHERE model_id = $1")
        .bind(MODEL_ID)
        .fetch_all(pool)
        .await?;
    for model_row_id in ids {
        let key = format!("pg_model_id_{model_row_id}");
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
        if prev == DOUBAO_SEED_AUDIO_1_SCHEME_ID && enabled {
            continue;
        }
        cfg["scheme_id"] = json!(DOUBAO_SEED_AUDIO_1_SCHEME_ID);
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
    }
    Ok(())
}

const AUDIO_ATTRS: &[(&str, &str)] = &[
    ("seed-tts-2.0", "语音合成"),
    ("seed-audio-1.0", "音频生成"),
];

fn merge_attr_labels(raw: Option<&str>, required: &[&str]) -> String {
    let mut list: Vec<String> = raw
        .and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok())
        .map(|arr| {
            arr.into_iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    for label in required {
        if !list.iter().any(|s| s == *label) {
            list.push((*label).to_string());
        }
    }
    serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string())
}

/// 音频类型二级属性：语音合成、音频生成。并写到已有的两个豆包音频模型（含模型仓库与运营模型）上。
pub(crate) async fn seed_audio_feature_attrs(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let current: Option<(i64, Option<String>)> = sqlx::query_as(
        "SELECT id, default_features FROM model_types WHERE name = '音频'",
    )
    .fetch_optional(pool)
    .await?;
    if let Some((id, features)) = current {
        let next = merge_attr_labels(features.as_deref(), &["语音合成", "音频生成"]);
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

    for table in ["model_library", "models"] {
        for (model_id, label) in AUDIO_ATTRS {
            let rows: Vec<(i64, Option<String>)> = sqlx::query_as(&format!(
                "SELECT id, feature_attributes FROM {table} WHERE model_id = $1"
            ))
            .bind(model_id)
            .fetch_all(pool)
            .await?;
            for (id, attrs) in rows {
                let next = merge_attr_labels(attrs.as_deref(), &[label]);
                if attrs.as_deref() == Some(next.as_str()) {
                    continue;
                }
                sqlx::query(&format!(
                    "UPDATE {table} SET feature_attributes = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2"
                ))
                .bind(&next)
                .bind(id)
                .execute(pool)
                .await?;
            }
        }
    }
    Ok(())
}
