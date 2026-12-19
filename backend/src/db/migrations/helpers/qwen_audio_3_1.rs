/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 接入阿里百炼 Qwen-Audio-3.1 三款音频模型（qwen-audio-3.1-tts-flash / plus / next）：
//! 系统转发规则、计费规则、模型库预设，以及创作中心 2026 方案与模型绑定。

use crate::api::plugins::manager::qwen_audio_3_1_seed::{
    seed_qwen_audio_3_1_schemes, QWEN_AUDIO_GEN_3_1_NEXT_SCHEME_ID, QWEN_AUDIO_TTS_3_1_SCHEME_ID,
};
use serde_json::{json, Value};

const FORWARD_TTS_NAME: &str = "阿里百炼 语音合成";
const FORWARD_GEN_NAME: &str = "阿里百炼 音频生成";

const BILLING_FLASH_NAME: &str = "Qwen-语音合成-3.1-Flash";
const BILLING_PLUS_NAME: &str = "Qwen-语音合成-3.1-Plus";
const BILLING_NEXT_NAME: &str = "Qwen-音频生成-3.1-Next";

struct QwenModelSeed {
    mid: &'static str,
    name: &'static str,
    model_id: &'static str,
    pre_deduction: f64,
    feature_attrs_json: &'static str,
    scheme_id: &'static str,
    is_audio_gen: bool,
}

const QWEN_MODELS: &[QwenModelSeed] = &[
    QwenModelSeed {
        mid: "310006",
        name: "Qwen-语音合成-3.1-Flash",
        model_id: "qwen-audio-3.1-tts-flash",
        pre_deduction: 0.5,
        feature_attrs_json: "[\"语音合成\"]",
        scheme_id: QWEN_AUDIO_TTS_3_1_SCHEME_ID,
        is_audio_gen: false,
    },
    QwenModelSeed {
        mid: "310007",
        name: "Qwen-语音合成-3.1-Plus",
        model_id: "qwen-audio-3.1-tts-plus",
        pre_deduction: 0.5,
        feature_attrs_json: "[\"语音合成\"]",
        scheme_id: QWEN_AUDIO_TTS_3_1_SCHEME_ID,
        is_audio_gen: false,
    },
    QwenModelSeed {
        mid: "310008",
        name: "Qwen-音频生成-3.1-Next",
        model_id: "qwen-audio-3.1-tts-next",
        pre_deduction: 2.0,
        feature_attrs_json: "[\"音频生成\"]",
        scheme_id: QWEN_AUDIO_GEN_3_1_NEXT_SCHEME_ID,
        is_audio_gen: true,
    },
];

pub(crate) async fn seed_qwen_audio_3_1(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let tts_forward_id = ensure_forward_rule(
        pool,
        FORWARD_TTS_NAME,
        "dashscope_tts",
        "OpenAI 语音接口（/v1/audio/speech）或百炼原生路径转阿里百炼语音合成 POST /api/v1/services/audio/tts/SpeechSynthesizer（适用于 qwen-audio-3.1-tts-flash / plus）。",
    )
    .await?;
    let gen_forward_id = ensure_forward_rule(
        pool,
        FORWARD_GEN_NAME,
        "dashscope_audio_gen",
        "OpenAI 语音接口（/v1/audio/speech）或百炼原生路径转阿里百炼音频生成 POST /api/v1/services/audio/tts/SpeechSynthesizer（适用于 qwen-audio-3.1-tts-next，支持 @音频1～@音频3 自动转 @voice1～@voice3）。",
    )
    .await?;

    let type_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM model_types WHERE name = '音频' LIMIT 1")
            .fetch_optional(pool)
            .await?;
    let provider_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM model_providers WHERE name IN ('阿里云', '阿里云百炼') ORDER BY id LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    let api_provider_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM model_api_providers WHERE name IN ('阿里云百炼', '阿里云') ORDER BY id LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let flash_billing_id = ensure_token_billing_rule(
        pool,
        BILLING_FLASH_NAME,
        "qwen-audio-3.1-tts-flash",
        1.5,
        12.0,
        provider_id,
        type_id,
    )
    .await?;
    let plus_billing_id = ensure_char_billing_rule(
        pool,
        BILLING_PLUS_NAME,
        "qwen-audio-3.1-tts-plus",
        1.4,
        provider_id,
        type_id,
    )
    .await?;
    let next_billing_id = ensure_token_billing_rule(
        pool,
        BILLING_NEXT_NAME,
        "qwen-audio-3.1-tts-next",
        6.0,
        12.0,
        provider_id,
        type_id,
    )
    .await?;

    let billing_ids = [flash_billing_id, plus_billing_id, next_billing_id];
    for (idx, m) in QWEN_MODELS.iter().enumerate() {
        let forward_id = if m.is_audio_gen {
            gen_forward_id
        } else {
            tts_forward_id
        };
        ensure_library_model(
            pool,
            m,
            forward_id,
            billing_ids[idx],
            provider_id,
            api_provider_id,
        )
        .await?;
    }

    seed_playground_schemes(pool).await?;
    bind_playground_models(pool).await?;
    let _ = super::playground::seed_playground_2026_scheme_required_preset(pool).await;
    let _ = super::playground::seed_playground_2026_official_omit_optional(pool).await;
    Ok(())
}

async fn ensure_forward_rule(
    pool: &sqlx::PgPool,
    name: &str,
    target_type: &str,
    description: &str,
) -> anyhow::Result<i64> {
    let config = json!({
        "target_type": target_type,
        "auth_type": "bearer",
        "path_rewrites": [
            { "old": "/v1/audio/speech", "new": "/api/v1/services/audio/tts/SpeechSynthesizer" },
            { "old": "/api/v1/services/audio/tts/SpeechSynthesizer", "new": "/api/v1/services/audio/tts/SpeechSynthesizer" }
        ]
    })
    .to_string();

    let existing: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM forward_rules WHERE name = $1 AND category = '音频' LIMIT 1",
    )
    .bind(name)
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
             $1, 'dashscope', $2, $3, '音频', 1,
             '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
           )
           RETURNING id"#,
    )
    .bind(name)
    .bind(description)
    .bind(&config)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

fn is_manual_billing_pid(pid: &str) -> bool {
    pid.len() == 5 && pid.starts_with('6') && pid.chars().all(|c| c.is_ascii_digit())
}

async fn alloc_manual_billing_pid(pool: &sqlx::PgPool, name: &str) -> anyhow::Result<String> {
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
    anyhow::bail!("无法为 {name} 分配未占用的手动计费 PID");
}

async fn ensure_token_billing_rule(
    pool: &sqlx::PgPool,
    name: &str,
    model_id: &str,
    prompt_rate: f64,
    completion_rate: f64,
    provider_id: Option<i64>,
    type_id: Option<i64>,
) -> anyhow::Result<i64> {
    let ext_config = json!({ "supported_models": [model_id] }).to_string();
    let existing: Option<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, pid FROM billing_rules WHERE name = $1 LIMIT 1")
            .bind(name)
            .fetch_optional(pool)
            .await?;
    if let Some((id, pid)) = existing {
        let next_pid = match pid.filter(|p| is_manual_billing_pid(p)) {
            Some(p) => p,
            None => alloc_manual_billing_pid(pool, name).await?,
        };
        sqlx::query(
            "UPDATE billing_rules SET billing_type = 'tokens', billing_rule = 'standard', \
             prompt_rate = $2, completion_rate = $3, is_system = 0, is_active = 1, pid = $4, \
             provider_id = COALESCE(provider_id, $5), type_id = COALESCE(type_id, $6), \
             extended_config = CASE WHEN extended_config IS NULL OR extended_config = '' OR extended_config = '{}' THEN $7 ELSE extended_config END, \
             updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(prompt_rate)
        .bind(completion_rate)
        .bind(&next_pid)
        .bind(provider_id)
        .bind(type_id)
        .bind(&ext_config)
        .execute(pool)
        .await?;
        return Ok(id);
    }

    let pid = alloc_manual_billing_pid(pool, name).await?;
    let id: i64 = sqlx::query_scalar(
        r#"INSERT INTO billing_rules (
               name, billing_type, billing_rule, prompt_rate, completion_rate,
               is_system, pid, provider_id, type_id, extended_config
           )
           VALUES ($1, 'tokens', 'standard', $2, $3, 0, $4, $5, $6, $7)
           RETURNING id"#,
    )
    .bind(name)
    .bind(prompt_rate)
    .bind(completion_rate)
    .bind(&pid)
    .bind(provider_id)
    .bind(type_id)
    .bind(&ext_config)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

async fn ensure_char_billing_rule(
    pool: &sqlx::PgPool,
    name: &str,
    model_id: &str,
    fixed_rate: f64,
    provider_id: Option<i64>,
    type_id: Option<i64>,
) -> anyhow::Result<i64> {
    let ext_config = json!({ "supported_models": [model_id] }).to_string();
    let existing: Option<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, pid FROM billing_rules WHERE name = $1 LIMIT 1")
            .bind(name)
            .fetch_optional(pool)
            .await?;
    if let Some((id, pid)) = existing {
        let next_pid = match pid.filter(|p| is_manual_billing_pid(p)) {
            Some(p) => p,
            None => alloc_manual_billing_pid(pool, name).await?,
        };
        sqlx::query(
            "UPDATE billing_rules SET billing_type = 'requests', billing_rule = 'characters', \
             fixed_rate = $2, is_system = 0, is_active = 1, pid = $3, \
             provider_id = COALESCE(provider_id, $4), type_id = COALESCE(type_id, $5), \
             extended_config = CASE WHEN extended_config IS NULL OR extended_config = '' OR extended_config = '{}' THEN $6 ELSE extended_config END, \
             updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(fixed_rate)
        .bind(&next_pid)
        .bind(provider_id)
        .bind(type_id)
        .bind(&ext_config)
        .execute(pool)
        .await?;
        return Ok(id);
    }

    let pid = alloc_manual_billing_pid(pool, name).await?;
    let id: i64 = sqlx::query_scalar(
        r#"INSERT INTO billing_rules (
               name, billing_type, billing_rule, fixed_rate,
               is_system, pid, provider_id, type_id, extended_config
           )
           VALUES ($1, 'requests', 'characters', $2, 0, $3, $4, $5, $6)
           RETURNING id"#,
    )
    .bind(name)
    .bind(fixed_rate)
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
    def: &QwenModelSeed,
    forward_id: i64,
    billing_id: i64,
    provider_id: Option<i64>,
    api_provider_id: Option<i64>,
) -> anyhow::Result<i64> {
    let forward_ids = format!("[{forward_id}]");
    let type_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM model_types WHERE name = '音频' LIMIT 1")
            .fetch_optional(pool)
            .await?;
    let type_id =
        type_id.ok_or_else(|| anyhow::anyhow!("没有「音频」模型类型，无法创建 {}", def.model_id))?;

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
               1, 1, 'qwen', '', $2, $10,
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
    .bind(def.mid)
    .bind(def.name)
    .bind(def.model_id)
    .bind(provider_id)
    .bind(api_provider_id)
    .bind(type_id)
    .bind(&forward_ids)
    .bind(billing_id)
    .bind(def.pre_deduction)
    .bind(def.feature_attrs_json)
    .fetch_one(pool)
    .await?;

    Ok(id)
}

async fn seed_playground_schemes(pool: &sqlx::PgPool) -> anyhow::Result<()> {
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
    seed_qwen_audio_3_1_schemes(&mut schemes);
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
    for def in QWEN_MODELS {
        let feature_key = if def.is_audio_gen {
            "audio-gen"
        } else {
            "speech"
        };
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM models WHERE model_id = $1")
            .bind(def.model_id)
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
                .unwrap_or_else(|| {
                    json!({ "enabled": true, "feature_keys": [feature_key], "sort_order": 0 })
                });
            let prev = cfg.get("scheme_id").and_then(|v| v.as_str()).unwrap_or("");
            let enabled = cfg.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
            let has_keys = cfg
                .get("feature_keys")
                .and_then(|v| v.as_array())
                .is_some_and(|a| !a.is_empty());
            if prev == def.scheme_id && enabled && has_keys {
                continue;
            }
            cfg["scheme_id"] = json!(def.scheme_id);
            cfg["enabled"] = json!(true);
            if !has_keys {
                cfg["feature_keys"] = json!([feature_key]);
            }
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
    }
    Ok(())
}
