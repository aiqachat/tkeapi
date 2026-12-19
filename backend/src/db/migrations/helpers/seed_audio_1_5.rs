/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 接入火山方舟音频生成 1.5（doubao-seed-audio-1-5-261128）：
//! 系统转发规则、4 档按分钟计费规则、模型库预设（复用 preset_models SSOT）与创作中心 2026 方案。

use crate::api::plugins::manager::doubao_seed_audio_1_5_seed::seed_doubao_seed_audio_1_5_scheme;
use serde_json::{json, Value};

const FORWARD_NAME: &str = "火山方舟 音频生成 1.5";
const BILLING_NAME: &str = "Doubao-音频生成-1.5";
const MODEL_ID: &str = "doubao-seed-audio-1-5-261128";
const FALLBACK_MAX_RATE: f64 = 6.0;

pub(crate) async fn seed_seed_audio_1_5(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    ensure_forward_rule(pool).await?;
    // 同步对齐火山语音合成 2.0 / 3.0 系统转发规则命名与说明（不动 id / eid / config_json）
    sqlx::query(
        r#"UPDATE forward_rules f
           SET name = v.new_name, description = v.new_desc, updated_at = CURRENT_TIMESTAMP
           FROM (VALUES
               ('火山方舟 语音合成', '火山豆包 语音合成 2.0', '适用模型 seed-tts-2.0。支持 OpenAI（/v1/audio/speech）与官方原生（/api/v3/tts/unidirectional 及 /sse）单向流式合成。渠道地址 openspeech.bytedance.com，鉴权 X-Api-Key，模型号通过 X-Api-Resource-Id 传递。'),
               ('火山豆包 语音合成 3.0', '火山豆包 语音合成 3.0', '适用模型 doubao-seed-tts-3.0。支持 OpenAI（/v1/audio/speech）与官方原生（/api/v3/text-to-speech/{voice_id}/streaming）单向流式 JSONL。渠道地址 voice.cn-beijing.volces.com，鉴权 X-Api-Key，模型号在正文 model_id。')
           ) AS v(old_name, new_name, new_desc)
           WHERE f.name = v.old_name AND f.category = '音频' AND f.is_system = 1"#,
    )
    .execute(pool)
    .await?;
    ensure_billing_rule(pool).await?;
    crate::db::preset_models::seed_system_preset_models(pool).await?;
    seed_playground_scheme(pool).await?;
    Ok(())
}

async fn ensure_forward_rule(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let config = json!({
        "target_type": "volcengine_ark_audio",
        "auth_type": "bearer",
        "path_rewrites": [
            { "old": "/v1/audio/speech", "new": "/api/v3/contents/generations" },
            { "old": "/api/v3/contents/generations", "new": "/api/v3/contents/generations" }
        ]
    })
    .to_string();
    let description = "适用 doubao-seed-audio-1-5-261128，支持 /v1/audio/speech 与原生 POST /api/v3/contents/generations（ark.cn-beijing.volces.com，Bearer）。";

    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM forward_rules WHERE name = $1 AND category = '音频' LIMIT 1",
    )
    .bind(FORWARD_NAME)
    .fetch_optional(pool)
    .await?;
    if let Some(id) = existing {
        sqlx::query(
            "UPDATE forward_rules SET config_json = $2, description = $3, is_system = 1, is_active = 1, updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(&config)
        .bind(description)
        .execute(pool)
        .await?;
        return Ok(());
    }

    sqlx::query(
        "INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid) \
         VALUES ($1, 'volcengine', $2, $3, '音频', 1, '1' || lpad((floor(random() * 10000)::bigint)::text, 4, '0'))",
    )
    .bind(FORWARD_NAME)
    .bind(description)
    .bind(&config)
    .execute(pool)
    .await?;
    Ok(())
}

async fn alloc_manual_billing_pid(pool: &sqlx::PgPool) -> anyhow::Result<String> {
    sqlx::query_scalar(
        "SELECT pid FROM ( \
            SELECT '6' || lpad((floor(random() * 10000)::bigint)::text, 4, '0') AS pid \
            FROM generate_series(1, 32) \
         ) c WHERE NOT EXISTS (SELECT 1 FROM billing_rules b WHERE b.pid = c.pid) LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow::anyhow!("无法为 {BILLING_NAME} 分配手动计费 PID"))
}

async fn ensure_billing_rule(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let (provider_id, type_id): (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT \
            (SELECT id FROM model_providers WHERE name = '火山引擎' LIMIT 1), \
            (SELECT id FROM model_types WHERE name = '音频' LIMIT 1)",
    )
    .fetch_one(pool)
    .await?;
    let ext_config = json!({
        "duration_unit": "minute",
        "price_table": {
            "text": 1.0,
            "ref_no_video": 1.0,
            "ref_video": 6.0,
            "dubbing": 4.0,
            "separate": 0.35
        },
        "supported_models": [MODEL_ID]
    })
    .to_string();

    let existing: Option<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, pid FROM billing_rules WHERE name = $1 LIMIT 1")
            .bind(BILLING_NAME)
            .fetch_optional(pool)
            .await?;
    if let Some((id, pid)) = existing {
        let next_pid = match pid.filter(|p| {
            p.len() == 5 && p.starts_with('6') && p.chars().all(|c| c.is_ascii_digit())
        }) {
            Some(p) => p,
            None => alloc_manual_billing_pid(pool).await?,
        };
        sqlx::query(
            "UPDATE billing_rules SET billing_type = 'duration', billing_rule = 'volc_audio_gen', \
             duration_rate = $2, is_system = 0, is_active = 1, pid = $3, \
             provider_id = COALESCE(provider_id, $4), type_id = COALESCE(type_id, $5), \
             extended_config = CASE WHEN extended_config IS NULL OR extended_config = '' OR extended_config = '{}' THEN $6 ELSE extended_config END, \
             updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(FALLBACK_MAX_RATE)
        .bind(&next_pid)
        .bind(provider_id)
        .bind(type_id)
        .bind(&ext_config)
        .execute(pool)
        .await?;
        return Ok(());
    }

    let pid = alloc_manual_billing_pid(pool).await?;
    sqlx::query(
        "INSERT INTO billing_rules (name, billing_type, billing_rule, duration_rate, is_system, pid, provider_id, type_id, extended_config) \
         VALUES ($1, 'duration', 'volc_audio_gen', $2, 0, $3, $4, $5, $6)",
    )
    .bind(BILLING_NAME)
    .bind(FALLBACK_MAX_RATE)
    .bind(&pid)
    .bind(provider_id)
    .bind(type_id)
    .bind(&ext_config)
    .execute(pool)
    .await?;
    Ok(())
}

pub(crate) async fn upgrade_seed_audio_1_5_scheme_v2(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    seed_playground_scheme(pool).await
}

async fn seed_playground_scheme(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let Some(raw) = sqlx::query_scalar::<_, String>(
        "SELECT config_value FROM plugin_configs WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .fetch_optional(pool)
    .await?
    else {
        return Ok(());
    };
    let Ok(mut schemes) = serde_json::from_str::<Vec<Value>>(&raw) else {
        return Ok(());
    };
    seed_doubao_seed_audio_1_5_scheme(&mut schemes);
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
