/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 接入火山豆包语音合成 3.0（doubao-seed-tts-3.0）：
//! 系统转发规则、计费规则（1.5 元/万字符）、模型库预设（mid=310011），以及创作中心 2026 方案（模型绑定由系统按 MID 自动锁定）。

use crate::api::plugins::manager::doubao_tts_3_seed::seed_doubao_tts_3_scheme;
use serde_json::{json, Value};

const FORWARD_NAME: &str = "火山豆包 语音合成 3.0";
const BILLING_NAME: &str = "Doubao-语音合成-3.0";
const MODEL_ID: &str = "doubao-seed-tts-3.0";
const MODEL_NAME: &str = "Doubao-语音合成-3.0";
const LIBRARY_MID: &str = "310011";
const PRE_DEDUCTION: f64 = 0.5;
const DEFAULT_CHAR_RATE: f64 = 1.5;

pub(crate) async fn seed_doubao_tts_3(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let forward_id = ensure_forward_rule(pool).await?;
    let (provider_id, api_provider_id, type_id) = resolve_volc_audio_meta(pool).await?;
    let billing_id = ensure_char_billing_rule(pool, provider_id, type_id).await?;
    ensure_library_model(pool, forward_id, billing_id, provider_id, api_provider_id, type_id)
        .await?;
    seed_playground_scheme(pool).await?;
    Ok(())
}

async fn resolve_volc_audio_meta(
    pool: &sqlx::PgPool,
) -> anyhow::Result<(Option<i64>, Option<i64>, i64)> {
    let template: Option<(Option<i64>, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT provider_id, api_provider_id, type_id FROM models WHERE model_id IN ('seed-tts-2.0', 'seed-audio-1.0') LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    let (mut provider_id, api_provider_id, mut type_id) = template.unwrap_or((None, None, None));
    if type_id.is_none() {
        type_id = sqlx::query_scalar("SELECT id FROM model_types WHERE name = '音频' LIMIT 1")
            .fetch_optional(pool)
            .await?;
    }
    if provider_id.is_none() {
        provider_id =
            sqlx::query_scalar("SELECT id FROM model_providers WHERE name = '火山引擎' LIMIT 1")
                .fetch_optional(pool)
                .await?;
    }
    let type_id = type_id
        .ok_or_else(|| anyhow::anyhow!("没有「音频」模型类型，无法创建 {MODEL_ID}"))?;
    Ok((provider_id, api_provider_id, type_id))
}

async fn ensure_forward_rule(pool: &sqlx::PgPool) -> anyhow::Result<i64> {
    let config = json!({
        "target_type": "volcengine_tts_v3",
        "auth_type": "volcengine_tts",
        "path_rewrites": [
            { "old": "/v1/audio/speech", "new": "/api/v3/text-to-speech/${voice_id}/streaming" }
        ]
    })
    .to_string();
    let description = "适用模型 doubao-seed-tts-3.0。支持 OpenAI（/v1/audio/speech）与官方原生（/api/v3/text-to-speech/{voice_id}/streaming）单向流式 JSONL。渠道地址 voice.cn-beijing.volces.com，鉴权 X-Api-Key，模型号在正文 model_id。";

    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM forward_rules WHERE name = $1 AND category = '音频' LIMIT 1",
    )
    .bind(FORWARD_NAME)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = existing {
        sqlx::query(
            "UPDATE forward_rules SET config_json = $2, description = $3, is_system = 1, is_active = 1 WHERE id = $1",
        )
        .bind(id)
        .bind(&config)
        .bind(description)
        .execute(pool)
        .await?;
        return Ok(id);
    }

    let id: i64 = sqlx::query_scalar(
        r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
           VALUES (
             $1, 'volcengine', $2, $3, '音频', 1,
             '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0')
           )
           RETURNING id"#,
    )
    .bind(FORWARD_NAME)
    .bind(description)
    .bind(&config)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

fn is_manual_billing_pid(pid: &str) -> bool {
    pid.len() == 5 && pid.starts_with('6') && pid.chars().all(|c| c.is_ascii_digit())
}

async fn alloc_manual_billing_pid(pool: &sqlx::PgPool) -> anyhow::Result<String> {
    for _ in 0..32 {
        let n: i64 = sqlx::query_scalar("SELECT floor(random() * 10000)::bigint")
            .fetch_one(pool)
            .await?;
        let pid = format!("6{n:04}");
        let taken: Option<i64> =
            sqlx::query_scalar("SELECT id FROM billing_rules WHERE pid = $1 LIMIT 1")
                .bind(&pid)
                .fetch_optional(pool)
                .await?;
        if taken.is_none() {
            return Ok(pid);
        }
    }
    anyhow::bail!("无法为 {BILLING_NAME} 分配未占用的手动计费 PID");
}

async fn ensure_char_billing_rule(
    pool: &sqlx::PgPool,
    provider_id: Option<i64>,
    type_id: i64,
) -> anyhow::Result<i64> {
    let ext_config = json!({ "supported_models": [MODEL_ID] }).to_string();
    let existing: Option<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, pid FROM billing_rules WHERE name = $1 LIMIT 1")
            .bind(BILLING_NAME)
            .fetch_optional(pool)
            .await?;
    if let Some((id, pid)) = existing {
        let next_pid = match pid.filter(|p| is_manual_billing_pid(p)) {
            Some(p) => p,
            None => alloc_manual_billing_pid(pool).await?,
        };
        sqlx::query(
            "UPDATE billing_rules SET billing_type = 'requests', billing_rule = 'characters', \
             fixed_rate = $2, is_system = 0, is_active = 1, pid = $3, \
             provider_id = COALESCE(provider_id, $4), type_id = COALESCE(type_id, $5), \
             extended_config = CASE WHEN extended_config IS NULL OR extended_config = '' OR extended_config = '{}' THEN $6 ELSE extended_config END, \
             updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(DEFAULT_CHAR_RATE)
        .bind(&next_pid)
        .bind(provider_id)
        .bind(type_id)
        .bind(&ext_config)
        .execute(pool)
        .await?;
        return Ok(id);
    }

    let pid = alloc_manual_billing_pid(pool).await?;
    let id: i64 = sqlx::query_scalar(
        r#"INSERT INTO billing_rules (
               name, billing_type, billing_rule, fixed_rate,
               is_system, pid, provider_id, type_id, extended_config
           )
           VALUES ($1, 'requests', 'characters', $2, 0, $3, $4, $5, $6)
           RETURNING id"#,
    )
    .bind(BILLING_NAME)
    .bind(DEFAULT_CHAR_RATE)
    .bind(&pid)
    .bind(provider_id)
    .bind(type_id)
    .bind(&ext_config)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

async fn ensure_library_model(
    pool: &sqlx::PgPool,
    forward_id: i64,
    billing_id: i64,
    provider_id: Option<i64>,
    api_provider_id: Option<i64>,
    type_id: i64,
) -> anyhow::Result<()> {
    let forward_ids = format!("[{forward_id}]");
    sqlx::query(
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
               1, 1, 'doubao', '', $2, '["语音合成"]',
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
               updated_at = CURRENT_TIMESTAMP"#,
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
    .execute(pool)
    .await?;
    Ok(())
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
    seed_doubao_tts_3_scheme(&mut schemes);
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
