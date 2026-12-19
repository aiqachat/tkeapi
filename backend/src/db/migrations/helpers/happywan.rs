/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 接入阿里百炼 HappyWan（`happywan` / `happywan-prime`）视频生成模型：
//! - 系统官方计费规则模板：`HappyWan 视频生成 (标准版) 官方计费`、`HappyWan-Prime 视频生成 (优速版) 官方计费`
//! - 系统预置模型（落入 `model_library`）：`310013` (`happywan`)、`310014` (`happywan-prime`)
//! - 创作中心 2026 方案：`happywan`

use crate::api::plugins::manager::happywan_video_seed::seed_happywan_video_scheme;
use serde_json::{json, Value};

const BILLING_STD_NAME: &str = "HappyWan 视频生成 (标准版) 官方计费";
const BILLING_PRIME_NAME: &str = "HappyWan-Prime 视频生成 (优速版) 官方计费";

const STD_TIERS: &str = r#"[{"resolution":"480P","input_rate":0.3,"rate":0.3,"enabled":true},{"resolution":"720P","input_rate":0.6,"rate":0.6,"enabled":true},{"resolution":"1080P","input_rate":1.2,"rate":1.2,"enabled":true}]"#;
const PRIME_TIERS: &str = r#"[{"resolution":"480P","input_rate":0.27,"rate":0.45,"enabled":true},{"resolution":"720P","input_rate":0.54,"rate":0.9,"enabled":true},{"resolution":"1080P","input_rate":1.08,"rate":1.8,"enabled":true}]"#;

pub(crate) async fn seed_happywan(pool: &sqlx::PgPool) -> anyhow::Result<()> {
    let (provider_id, type_id): (Option<i64>, Option<i64>) = sqlx::query_as(
        "SELECT \
            (SELECT id FROM model_providers WHERE name IN ('阿里云', '阿里云百炼') ORDER BY id LIMIT 1), \
            (SELECT id FROM model_types WHERE name = '视频' LIMIT 1)",
    )
    .fetch_one(pool)
    .await?;

    for (name, model_id, duration_rate, tiers) in [
        (BILLING_STD_NAME, "happywan", 1.2, STD_TIERS),
        (BILLING_PRIME_NAME, "happywan-prime", 1.8, PRIME_TIERS),
    ] {
        ensure_billing_rule(
            pool,
            name,
            model_id,
            duration_rate,
            tiers,
            provider_id,
            type_id,
        )
        .await?;
    }

    crate::db::preset_models::seed_system_preset_models(pool).await?;
    seed_playground_scheme(pool).await?;
    Ok(())
}

async fn alloc_system_billing_pid(pool: &sqlx::PgPool, name: &str) -> anyhow::Result<String> {
    sqlx::query_scalar(
        "SELECT pid FROM ( \
            SELECT '7' || lpad((floor(random() * 10000)::bigint)::text, 4, '0') AS pid \
            FROM generate_series(1, 32) \
         ) c WHERE NOT EXISTS (SELECT 1 FROM billing_rules b WHERE b.pid = c.pid) LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| anyhow::anyhow!("无法为 {name} 分配系统计费 PID"))
}

async fn ensure_billing_rule(
    pool: &sqlx::PgPool,
    name: &str,
    model_id: &str,
    duration_rate: f64,
    pricing_tiers: &str,
    provider_id: Option<i64>,
    type_id: Option<i64>,
) -> anyhow::Result<()> {
    let ext_config = json!({
        "free_image_count": 0,
        "supported_models": [model_id]
    })
    .to_string();

    let existing: Option<(i64, Option<String>)> =
        sqlx::query_as("SELECT id, pid FROM billing_rules WHERE name = $1 LIMIT 1")
            .bind(name)
            .fetch_optional(pool)
            .await?;
    if let Some((id, pid)) = existing {
        let next_pid = match pid
            .filter(|p| p.len() == 5 && p.starts_with('7') && p.chars().all(|c| c.is_ascii_digit()))
        {
            Some(p) => p,
            None => alloc_system_billing_pid(pool, name).await?,
        };
        sqlx::query(
            "UPDATE billing_rules SET billing_type = 'duration', billing_rule = 'video_seconds_io', \
             prompt_rate = 0.0, duration_rate = $2, pricing_tiers = $3, extended_config = $4, \
             is_system = 1, is_active = 1, pricing_type = 'official', pid = $5, \
             provider_id = COALESCE(provider_id, $6), type_id = COALESCE(type_id, $7), \
             updated_at = CURRENT_TIMESTAMP WHERE id = $1",
        )
        .bind(id)
        .bind(duration_rate)
        .bind(pricing_tiers)
        .bind(&ext_config)
        .bind(&next_pid)
        .bind(provider_id)
        .bind(type_id)
        .execute(pool)
        .await?;
        return Ok(());
    }

    let pid = alloc_system_billing_pid(pool, name).await?;
    sqlx::query(
        r#"INSERT INTO billing_rules (
               name, billing_type, prompt_rate, completion_rate, fixed_rate, duration_rate,
               billing_rule, pricing_tiers, extended_config, is_system, pid, pricing_type, provider_id, type_id
           )
           VALUES ($1, 'duration', 0.0, 0.0, 0.0, $2, 'video_seconds_io', $3, $4, 1, $5, 'official', $6, $7)"#,
    )
    .bind(name)
    .bind(duration_rate)
    .bind(pricing_tiers)
    .bind(&ext_config)
    .bind(&pid)
    .bind(provider_id)
    .bind(type_id)
    .execute(pool)
    .await?;
    Ok(())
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
    if !seed_happywan_video_scheme(&mut schemes) {
        return Ok(());
    }
    let next = serde_json::to_string(&schemes)?;
    sqlx::query(
        "UPDATE plugin_configs SET config_value = $1, updated_at = CURRENT_TIMESTAMP \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes'",
    )
    .bind(&next)
    .execute(pool)
    .await?;
    Ok(())
}
