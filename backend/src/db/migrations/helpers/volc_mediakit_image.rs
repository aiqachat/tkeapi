/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 火山 MediaKit 图像工具：计费、转发、模型行。幂等，迁移与插件开启共用。

use sqlx::PgPool;

const ENHANCE_BILLING: &str = "火山 MediaKit 图像画质增强";
const REMOVE_BG_BILLING: &str = "火山 MediaKit 图像背景移除";
const VFI_BILLING: &str = "火山 MediaKit 视频插帧";
const DEPTH_BILLING: &str = "火山 MediaKit 视频深度动作捕捉";
const ENHANCE_BILLING_PID: &str = "78243";
const REMOVE_BG_BILLING_PID: &str = "78244";
const VFI_BILLING_PID: &str = "78251";
const DEPTH_BILLING_PID: &str = "78252";

/// 火山 MediaKit 官方计费单位扩展配置：视频工具按分钟（元/分钟），图像工具按千次（元/千次）
pub const DURATION_UNIT_MINUTE_EXT: &str = r#"{"duration_unit":"minute"}"#;
pub const REQUEST_UNIT_PER_1K_EXT: &str = r#"{"request_unit":"per_1k"}"#;
/// 火山 MediaKit 图像画质增强分档默认配置（元/千次：standard=6、professional=36、max=240）
pub const VIE_ENHANCE_EXT_CONFIG: &str = r#"{"request_unit":"per_1k","price_table":{"standard":6,"professional":36,"max":240}}"#;

/// 火山 MediaKit 视频画质增强默认阶梯（与官方计费文档 100% 一致，单位：元/分钟）
/// - 标准版（基准 0.75 元/分钟）与专业版（基准 7.5 元/分钟）：720p/1080p/2k/4k/6k/8k × ≤30 / 30-60 / >60（18 档）
/// - 极速版（基准 0.2 元/分钟）与大模型版（基准 2.5 元/分钟）：720p/1080p/2k/4k × ≤30 / 30-60 / >60（12 档）
pub const VVE_STANDARD_PRICING_TIERS: &str = r#"[{"resolution":"720p","fps_range":"<=30","rate":0.75,"enabled":true},{"resolution":"720p","fps_range":"30-60","rate":1.5,"enabled":true},{"resolution":"720p","fps_range":">60","rate":3,"enabled":true},{"resolution":"1080p","fps_range":"<=30","rate":1.5,"enabled":true},{"resolution":"1080p","fps_range":"30-60","rate":3,"enabled":true},{"resolution":"1080p","fps_range":">60","rate":6,"enabled":true},{"resolution":"2k","fps_range":"<=30","rate":3,"enabled":true},{"resolution":"2k","fps_range":"30-60","rate":6,"enabled":true},{"resolution":"2k","fps_range":">60","rate":12,"enabled":true},{"resolution":"4k","fps_range":"<=30","rate":6,"enabled":true},{"resolution":"4k","fps_range":"30-60","rate":12,"enabled":true},{"resolution":"4k","fps_range":">60","rate":24,"enabled":true},{"resolution":"6k","fps_range":"<=30","rate":12,"enabled":true},{"resolution":"6k","fps_range":"30-60","rate":24,"enabled":true},{"resolution":"6k","fps_range":">60","rate":48,"enabled":true},{"resolution":"8k","fps_range":"<=30","rate":24,"enabled":true},{"resolution":"8k","fps_range":"30-60","rate":48,"enabled":true},{"resolution":"8k","fps_range":">60","rate":96,"enabled":true}]"#;
pub const VVE_PRO_PRICING_TIERS: &str = r#"[{"resolution":"720p","fps_range":"<=30","rate":7.5,"enabled":true},{"resolution":"720p","fps_range":"30-60","rate":15,"enabled":true},{"resolution":"720p","fps_range":">60","rate":30,"enabled":true},{"resolution":"1080p","fps_range":"<=30","rate":15,"enabled":true},{"resolution":"1080p","fps_range":"30-60","rate":30,"enabled":true},{"resolution":"1080p","fps_range":">60","rate":60,"enabled":true},{"resolution":"2k","fps_range":"<=30","rate":30,"enabled":true},{"resolution":"2k","fps_range":"30-60","rate":60,"enabled":true},{"resolution":"2k","fps_range":">60","rate":120,"enabled":true},{"resolution":"4k","fps_range":"<=30","rate":60,"enabled":true},{"resolution":"4k","fps_range":"30-60","rate":120,"enabled":true},{"resolution":"4k","fps_range":">60","rate":240,"enabled":true},{"resolution":"6k","fps_range":"<=30","rate":120,"enabled":true},{"resolution":"6k","fps_range":"30-60","rate":240,"enabled":true},{"resolution":"6k","fps_range":">60","rate":480,"enabled":true},{"resolution":"8k","fps_range":"<=30","rate":240,"enabled":true},{"resolution":"8k","fps_range":"30-60","rate":480,"enabled":true},{"resolution":"8k","fps_range":">60","rate":960,"enabled":true}]"#;
pub const VVE_FAST_PRICING_TIERS: &str = r#"[{"resolution":"720p","fps_range":"<=30","rate":0.2,"enabled":true},{"resolution":"720p","fps_range":"30-60","rate":0.4,"enabled":true},{"resolution":"720p","fps_range":">60","rate":0.8,"enabled":true},{"resolution":"1080p","fps_range":"<=30","rate":0.4,"enabled":true},{"resolution":"1080p","fps_range":"30-60","rate":0.8,"enabled":true},{"resolution":"1080p","fps_range":">60","rate":1.6,"enabled":true},{"resolution":"2k","fps_range":"<=30","rate":0.8,"enabled":true},{"resolution":"2k","fps_range":"30-60","rate":1.6,"enabled":true},{"resolution":"2k","fps_range":">60","rate":3.2,"enabled":true},{"resolution":"4k","fps_range":"<=30","rate":1.6,"enabled":true},{"resolution":"4k","fps_range":"30-60","rate":3.2,"enabled":true},{"resolution":"4k","fps_range":">60","rate":6.4,"enabled":true}]"#;
pub const VVE_GEN_PRICING_TIERS: &str = r#"[{"resolution":"720p","fps_range":"<=30","rate":2.5,"enabled":true},{"resolution":"720p","fps_range":"30-60","rate":5,"enabled":true},{"resolution":"720p","fps_range":">60","rate":10,"enabled":true},{"resolution":"1080p","fps_range":"<=30","rate":5,"enabled":true},{"resolution":"1080p","fps_range":"30-60","rate":10,"enabled":true},{"resolution":"1080p","fps_range":">60","rate":20,"enabled":true},{"resolution":"2k","fps_range":"<=30","rate":10,"enabled":true},{"resolution":"2k","fps_range":"30-60","rate":20,"enabled":true},{"resolution":"2k","fps_range":">60","rate":40,"enabled":true},{"resolution":"4k","fps_range":"<=30","rate":20,"enabled":true},{"resolution":"4k","fps_range":"30-60","rate":40,"enabled":true},{"resolution":"4k","fps_range":">60","rate":80,"enabled":true}]"#;

/// 火山 MediaKit 视频插帧默认阶梯（基准 0.6 元/分钟，720p/1080p/2k/4k × ≤30 / 30-60 / >60 三档帧率）
pub const VFI_PRICING_TIERS: &str = r#"[{"resolution":"720p","fps_range":"<=30","rate":0.6,"enabled":true},{"resolution":"720p","fps_range":"30-60","rate":1.2,"enabled":true},{"resolution":"720p","fps_range":">60","rate":2.4,"enabled":true},{"resolution":"1080p","fps_range":"<=30","rate":1.2,"enabled":true},{"resolution":"1080p","fps_range":"30-60","rate":2.4,"enabled":true},{"resolution":"1080p","fps_range":">60","rate":4.8,"enabled":true},{"resolution":"2k","fps_range":"<=30","rate":2.4,"enabled":true},{"resolution":"2k","fps_range":"30-60","rate":4.8,"enabled":true},{"resolution":"2k","fps_range":">60","rate":9.6,"enabled":true},{"resolution":"4k","fps_range":"<=30","rate":4.8,"enabled":true},{"resolution":"4k","fps_range":"30-60","rate":9.6,"enabled":true},{"resolution":"4k","fps_range":">60","rate":19.2,"enabled":true}]"#;

pub const VIDEO_ENHANCE_FORWARD: &str = "火山 MediaKit 视频画质增强";
const VIDEO_ENHANCE_FORWARD_DESC: &str =
    "火山视频画质增强（标准/专业/极速/大模型版）、视频插帧与深度动作捕捉通用转发规则，支持官方多路由调用及异步任务轮询。";
pub const VIDEO_ENHANCE_FORWARD_JSON: &str = r#"{"target_type":"volcengine_media_enhance","path_rewrites":[{"old":"/v1/video/generations","new":"/api/v1/tools/enhance-video"},{"old":"/api/v1/tools/enhance-video-fast","new":"/api/v1/tools/enhance-video-fast"},{"old":"/api/v1/tools/enhance-video-generative","new":"/api/v1/tools/enhance-video-generative"},{"old":"/api/v1/tools/video-frame-interpolation","new":"/api/v1/tools/video-frame-interpolation"},{"old":"/api/v1/tools/video-depth","new":"/api/v1/tools/video-depth"}],"poll_path":"/api/v1/tasks/${task_id}","auth_type":"bearer"}"#;

pub const SUBTITLE_ERASE_FORWARD: &str = "火山 MediaKit 视频字幕擦除";
const SUBTITLE_ERASE_FORWARD_DESC: &str =
    "火山视频字幕擦除（标准/精细版）通用转发规则，支持 OpenAI 与官方多路由调用及异步任务轮询。";
pub const SUBTITLE_ERASE_FORWARD_JSON: &str = r#"{"target_type":"volcengine_media_enhance","path_rewrites":[{"old":"/v1/video/generations","new":"/api/v1/tools/erase-video-subtitle"},{"old":"/api/v1/tools/erase-video-subtitle-pro","new":"/api/v1/tools/erase-video-subtitle-pro"}],"poll_path":"/api/v1/tasks/${task_id}","auth_type":"bearer"}"#;

const ENHANCE_FORWARD: &str = "火山 MediaKit 图像画质增强";
const ENHANCE_FORWARD_DESC: &str =
    "火山图像画质增强同步转发，改写为 MediaKit tools-sync/enhance-image。";
const ENHANCE_FORWARD_JSON: &str = r#"{"target_type":"volcengine_media_enhance","path_rewrite":{"old":"/v1/images/generations","new":"/api/v1/tools-sync/enhance-image"},"auth_type":"bearer"}"#;

const REMOVE_BG_FORWARD: &str = "火山 MediaKit 图像背景移除";
const REMOVE_BG_FORWARD_DESC: &str =
    "火山图像背景移除同步转发，改写为 MediaKit tools-sync/remove-image-background。";
const REMOVE_BG_FORWARD_JSON: &str = r#"{"target_type":"volcengine_media_enhance","path_rewrite":{"old":"/v1/images/generations","new":"/api/v1/tools-sync/remove-image-background"},"auth_type":"bearer"}"#;

const LEGACY_VIDEO_ENHANCE_FORWARDS: [&str; 3] = [
    "火山 MediaKit 视频画质增强 (标准/专业版)",
    "火山 MediaKit 视频画质增强 (极速版)",
    "火山 MediaKit 视频画质增强 (大模型版)",
];

const TYPE_NAME: &str = "媒体工具";
const TYPE_NAME_EN: &str = "Media Tools";
const TYPE_REMARK: &str = "图片增强、视频增强、声音增强、字幕编辑与流畅超帧等媒体处理工具模型";
const TYPE_DEFAULT_FEATURES: &str = r#"["图片增强","视频增强","声音增强","字幕编辑","流畅超帧"]"#;

/// 将旧「封装 / 画质增强 / 视频增强 / 图像增强」模型类型统一并入系统类型「媒体工具」，
/// 同步迁移 models / model_library / billing_rules 外键与预置分组名，并回填空白二级功能属性。
pub async fn unify_enhance_type(pool: &PgPool) -> anyhow::Result<()> {
    sqlx::query(
        r#"INSERT INTO model_types (name, name_en, sort_order, is_active, is_system, remark, default_features)
           VALUES ($1, $2, 36, 1, 1, $3, $4)
           ON CONFLICT (name) DO UPDATE SET
               is_system = 1,
               name_en = CASE WHEN COALESCE(model_types.name_en, '') = '' THEN EXCLUDED.name_en ELSE model_types.name_en END,
               remark = CASE WHEN COALESCE(model_types.remark, '') = '' THEN EXCLUDED.remark ELSE model_types.remark END,
               default_features = EXCLUDED.default_features,
               updated_at = CURRENT_TIMESTAMP"#,
    )
    .bind(TYPE_NAME)
    .bind(TYPE_NAME_EN)
    .bind(TYPE_REMARK)
    .bind(TYPE_DEFAULT_FEATURES)
    .execute(pool)
    .await?;

    let media_tools_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM model_types WHERE name = $1 LIMIT 1")
            .bind(TYPE_NAME)
            .fetch_optional(pool)
            .await?;
    let Some(media_tools_id) = media_tools_id else {
        return Ok(());
    };
    for table in ["models", "model_library", "billing_rules"] {
        let sql = format!(
            "UPDATE {table} SET type_id = $1 \
             WHERE type_id IN ( \
                 SELECT id FROM model_types \
                 WHERE id <> $1 \
                   AND (name IN ('封装', '画质增强', '图像增强', '视频增强') \
                        OR name LIKE '%封装%' \
                        OR LOWER(COALESCE(name_en, '')) LIKE '%encapsulation%') \
             )"
        );
        sqlx::query(&sql).bind(media_tools_id).execute(pool).await?;
    }
    sqlx::query(
        "UPDATE models SET original_id = $1 \
         WHERE original_id IN ('封装', '画质增强', '视频增强', '图像增强') \
            OR original_id LIKE '%封装%'",
    )
    .bind(TYPE_NAME)
    .execute(pool)
    .await?;
    sqlx::query(
        "UPDATE model_library SET original_id = $1 \
         WHERE original_id IN ('封装', '画质增强', '视频增强', '图像增强') \
            OR original_id LIKE '%封装%'",
    )
    .bind(TYPE_NAME)
    .execute(pool)
    .await?;
    sqlx::query(
        "DELETE FROM model_types \
         WHERE id <> $1 \
           AND (name IN ('封装', '画质增强', '图像增强', '视频增强') \
                OR name LIKE '%封装%' \
                OR LOWER(COALESCE(name_en, '')) LIKE '%encapsulation%')",
    )
    .bind(media_tools_id)
    .execute(pool)
    .await?;
    let img_mids: Vec<String> = IMAGE_TOOL_MIDS.iter().map(|m| (*m).to_string()).collect();
    let vid_mids: Vec<String> = ENHANCE_MIDS
        .iter()
        .filter(|m| !IMAGE_TOOL_MIDS.contains(m))
        .map(|m| (*m).to_string())
        .collect();
    for table in ["models", "model_library"] {
        let img_sql = format!(
            "UPDATE {table} SET feature_attributes = '[\"图片增强\"]' \
             WHERE mid = ANY($1) AND (feature_attributes IS NULL OR BTRIM(feature_attributes) IN ('', '[]'))"
        );
        sqlx::query(&img_sql).bind(&img_mids).execute(pool).await?;
        let vid_sql = format!(
            "UPDATE {table} SET feature_attributes = '[\"视频增强\"]' \
             WHERE mid = ANY($1) AND (feature_attributes IS NULL OR BTRIM(feature_attributes) IN ('', '[]'))"
        );
        sqlx::query(&vid_sql).bind(&vid_mids).execute(pool).await?;
    }
    sqlx::query(
        "UPDATE billing_rules SET name = '火山级联封装默认计费' WHERE pid = '78242' OR name = '火山级联画质增强默认计费'",
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn seed(pool: &PgPool) -> anyhow::Result<()> {
    unify_enhance_type(pool).await?;
    let volc_provider_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM model_providers WHERE name = '火山引擎' LIMIT 1")
            .fetch_optional(pool)
            .await?;
    let _volc_api_provider_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM model_api_providers WHERE name ILIKE '%火山%' OR name ILIKE '%volcengine%' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    let image_enhance_type_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM model_types WHERE name = $1 LIMIT 1")
            .bind(TYPE_NAME)
            .fetch_optional(pool)
            .await?;

    // (name, billing_type, fixed_rate, duration_rate, billing_rule, pricing_tiers, extended_config, pid)
    for (name, btype, fixed, dur, brule, ptiers, ext_cfg, pid) in [
        (
            ENHANCE_BILLING,
            "requests",
            240.0_f64,
            0.0_f64,
            "volc_image_enhance",
            "[]",
            VIE_ENHANCE_EXT_CONFIG,
            ENHANCE_BILLING_PID,
        ),
        (
            REMOVE_BG_BILLING,
            "requests",
            1.38_f64,
            0.0_f64,
            "standard",
            "[]",
            REQUEST_UNIT_PER_1K_EXT,
            REMOVE_BG_BILLING_PID,
        ),
        (
            VFI_BILLING,
            "duration",
            0.0_f64,
            0.6_f64,
            "video_quality",
            VFI_PRICING_TIERS,
            DURATION_UNIT_MINUTE_EXT,
            VFI_BILLING_PID,
        ),
        (
            DEPTH_BILLING,
            "duration",
            0.0_f64,
            0.1_f64,
            "standard",
            "[]",
            DURATION_UNIT_MINUTE_EXT,
            DEPTH_BILLING_PID,
        ),
    ] {
        sqlx::query(
            r#"INSERT INTO billing_rules (
                name, billing_type, prompt_rate, completion_rate, fixed_rate, duration_rate,
                billing_rule, pricing_tiers, extended_config, is_system, pid, provider_id, type_id
            ) SELECT $1, $2, 0.0, 0.0, $3, $4, $5, $6, $7, 1, $8, $9, $10
            WHERE NOT EXISTS (SELECT 1 FROM billing_rules WHERE name = $1)"#,
        )
        .bind(name)
        .bind(btype)
        .bind(fixed)
        .bind(dur)
        .bind(brule)
        .bind(ptiers)
        .bind(ext_cfg)
        .bind(pid)
        .bind(volc_provider_id)
        .bind(image_enhance_type_id)
        .execute(pool)
        .await?;
        sqlx::query(
            r#"UPDATE billing_rules SET pid = $1
               WHERE name = $2 AND (pid LIKE '6%' OR pid = '' OR pid IS NULL)"#,
        )
        .bind(pid)
        .bind(name)
        .execute(pool)
        .await?;
    }
    if let Some(tid) = image_enhance_type_id {
        sqlx::query("UPDATE billing_rules SET type_id = $1 WHERE name IN ($2, $3, $4, $5)")
            .bind(tid)
            .bind(ENHANCE_BILLING)
            .bind(REMOVE_BG_BILLING)
            .bind(VFI_BILLING)
            .bind(DEPTH_BILLING)
            .execute(pool)
            .await?;
    }

    sync_mediakit_forward_rules(pool).await?;
    ensure_enhance_library_catalog(pool).await?;

    Ok(())
}

/// 一次性幂等升级存量 10 条火山 MediaKit 系统计费规则，与官方最新文档 100% 对齐：
/// - 8 条视频工具统一为 `duration_unit: "minute"`（元/分钟），补齐标准版/专业版 6K & 8K 共 18 档；
/// - 2 条图像工具统一为 `request_unit: "per_1k"`（元/千次），修正图像背景移除为官方 1.38 元/千次；
/// - 合并 `extended_config` 时保留管理员已配置的税率/时段倍率等扩展字段。
pub async fn upgrade_mediakit_official_billing_units(pool: &PgPool) -> anyhow::Result<()> {
    seed(pool).await?;
    for (_, name, pid) in PRESET_BILLING {
        let Some(def) = crate::api::billing_rules::get_default_by_name(name) else {
            continue;
        };
        sqlx::query(
            r#"UPDATE billing_rules
               SET billing_type = $1,
                   fixed_rate = $2,
                   duration_rate = $3,
                   billing_rule = $4,
                   pricing_tiers = $5,
                   extended_config = (
                       (CASE WHEN BTRIM(COALESCE(extended_config, '')) LIKE '{%}'
                             THEN extended_config::jsonb
                             ELSE '{}'::jsonb
                        END) || $6::jsonb
                   )::text,
                   pid = CASE WHEN pid LIKE '6%' OR pid = '' OR pid IS NULL THEN $7 ELSE pid END,
                   updated_at = CURRENT_TIMESTAMP
               WHERE name = $8 AND is_system = 1"#,
        )
        .bind(def.billing_type)
        .bind(def.fixed_rate)
        .bind(def.duration_rate)
        .bind(def.billing_rule)
        .bind(def.pricing_tiers)
        .bind(def.extended_config)
        .bind(*pid)
        .bind(*name)
        .execute(pool)
        .await?;
    }
    Ok(())
}

const IMAGE_TOOL_MIDS: [&str; 2] = ["vie-en", "vir-bg"];

fn models_json_is_open(raw: &str) -> bool {
    raw.trim() == "[]"
}

fn channel_hosts_mediakit(models_json: &str, base_url: &str, config_json: &str) -> bool {
    let models = models_json.to_ascii_lowercase();
    if ENHANCE_MIDS.iter().any(|mid| models.contains(mid)) {
        return true;
    }
    if base_url.to_ascii_lowercase().contains("mediakit") {
        return true;
    }
    config_json.contains("volcengine_enhance_credential_id")
}

fn append_image_tool_mids(models_json: &str) -> Option<String> {
    if models_json_is_open(models_json) {
        return None;
    }
    let mut list: Vec<String> = serde_json::from_str(models_json).ok()?;
    let mut changed = false;
    for mid in IMAGE_TOOL_MIDS {
        if !list.iter().any(|m| m == mid) {
            list.push(mid.to_string());
            changed = true;
        }
    }
    if !changed {
        return None;
    }
    serde_json::to_string(&list).ok()
}

/// 创作中心2026 图片编辑页：激活两条图像工具、打开编辑入口、把 mid 写进已有 MediaKit 渠道。
pub async fn activate_for_pg2026_edit(pool: &PgPool) -> anyhow::Result<()> {
    seed(pool).await?;

    sqlx::query(
        r#"INSERT INTO plugin_configs (plugin_name, config_key, config_value, created_at, updated_at)
           VALUES ('playground_2026', 'image_edit_enabled', 'true', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
           ON CONFLICT (plugin_name, config_key) DO UPDATE
           SET config_value = 'true', updated_at = CURRENT_TIMESTAMP"#,
    )
    .execute(pool)
    .await?;

    let channels: Vec<(i64, String, String, String)> =
        sqlx::query_as("SELECT id, models, base_url, config FROM channels")
            .fetch_all(pool)
            .await?;

    let mut patched = 0usize;
    for (id, models, base_url, config) in &channels {
        if !channel_hosts_mediakit(models, base_url, config) {
            continue;
        }
        let Some(next) = append_image_tool_mids(models) else {
            if models_json_is_open(models) || IMAGE_TOOL_MIDS.iter().all(|mid| models.contains(mid))
            {
                patched += 1;
            }
            continue;
        };
        sqlx::query(
            "UPDATE channels SET models = $1, updated_at = CURRENT_TIMESTAMP WHERE id = $2",
        )
        .bind(&next)
        .bind(id)
        .execute(pool)
        .await?;
        patched += 1;
    }

    if patched == 0 {
        ensure_mediakit_image_channel(pool).await?;
    }

    Ok(())
}

async fn ensure_mediakit_image_channel(pool: &PgPool) -> anyhow::Result<()> {
    let keys_raw: Option<String> = sqlx::query_scalar(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'volcengine_enhance' AND config_key = 'keys'",
    )
    .fetch_optional(pool)
    .await?;
    let Some(keys_raw) = keys_raw else {
        tracing::warn!(
            "pg2026_volc_image_edit_ready：没有 MediaKit 渠道，也没有插件凭证，未自动建渠"
        );
        return Ok(());
    };
    let keys: Vec<serde_json::Value> = serde_json::from_str(&keys_raw).unwrap_or_default();
    let Some(first) = keys.first() else {
        tracing::warn!("pg2026_volc_image_edit_ready：插件 keys 为空，未自动建渠");
        return Ok(());
    };
    let cred_id = first.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if cred_id.is_empty() {
        tracing::warn!("pg2026_volc_image_edit_ready：插件凭证缺少 id，未自动建渠");
        return Ok(());
    }
    let base_url = first
        .get("base_url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://mediakit.cn-beijing.volces.com");
    let models = serde_json::to_string(&IMAGE_TOOL_MIDS)?;
    let config = serde_json::json!({ "volcengine_enhance_credential_id": cred_id }).to_string();
    sqlx::query(
        r#"INSERT INTO channels (
                name, provider_type, base_url, api_key, models, model_mapping,
                user_groups, exclude_user_groups, config, status, weight, priority, sort_order, rate,
                created_at, updated_at
           )
           SELECT
                '火山 MediaKit 图像工具', 'volcengine', $1, '', $2, '{}',
                '[]', '[]', $3, 1, 1, 0, 10, 1.0,
                CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
           WHERE NOT EXISTS (
                SELECT 1 FROM channels
                WHERE models LIKE '%vie-en%'
                   OR models LIKE '%vir-bg%'
                   OR config LIKE '%volcengine_enhance_credential_id%'
                   OR lower(base_url) LIKE '%mediakit%'
           )"#,
    )
    .bind(base_url)
    .bind(&models)
    .bind(&config)
    .execute(pool)
    .await?;
    Ok(())
}

pub const ENHANCE_MIDS: &[&str] = &[
    "vve-sd", "vve-pf", "vve-ft", "vve-gt", "vvs-er", "vvs-ep", "vvi-fi", "vvd-mc", "vie-en",
    "vir-bg",
];

/// mid、计费规则名、稳定 PID。空 pid / 6 开头才回填，已有 7 开头不改。
pub const PRESET_BILLING: &[(&str, &str, &str)] = &[
    ("vve-sd", "火山 MediaKit 视频画质增强 (标准版)", "78245"),
    ("vve-pf", "火山 MediaKit 视频画质增强 (专业版)", "78246"),
    ("vve-ft", "火山 MediaKit 视频画质增强 (极速版)", "78247"),
    ("vve-gt", "火山 MediaKit 视频画质增强 (大模型版)", "78248"),
    ("vvs-er", "火山 MediaKit 视频字幕擦除 (标准版)", "78249"),
    ("vvs-ep", "火山 MediaKit 视频字幕擦除 (精细版)", "78250"),
    ("vvi-fi", VFI_BILLING, VFI_BILLING_PID),
    ("vvd-mc", DEPTH_BILLING, DEPTH_BILLING_PID),
    ("vie-en", ENHANCE_BILLING, ENHANCE_BILLING_PID),
    ("vir-bg", REMOVE_BG_BILLING, REMOVE_BG_BILLING_PID),
];

/// 计费配置列表：插件关闭时仅收起系统内置（`is_system = 1`）的 MediaKit / 级联规则；
/// 非系统规则（如 TKEAPI 模型源镜像规则或管理员自定义/复制规则）不受本地插件开关限制。
/// 插件开启时全部留下，规则自身禁用也不收起。
/// `include_key` 是编辑页带上的 pid 或 id，插件关闭时仍能打开被收起的那一条。
pub fn billing_rule_listed(
    name: &str,
    pid: &str,
    rule_kind: &str,
    rule_id: i64,
    is_system: i64,
    plugin_on: bool,
    include_key: Option<&str>,
) -> bool {
    if let Some(key) = include_key.map(str::trim).filter(|s| !s.is_empty()) {
        if key == pid || key == rule_id.to_string() {
            return true;
        }
    }
    if plugin_on || is_system == 0 {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    !(lower.contains("mediakit")
        || rule_kind == "volc_enhance_cascade"
        || pid == "78242"
        || name == "火山级联封装默认计费")
}

pub async fn backfill_preset_billing_pids(pool: &PgPool) -> anyhow::Result<()> {
    for (_, name, pid) in PRESET_BILLING {
        sqlx::query(
            r#"UPDATE billing_rules SET pid = $1
               WHERE name = $2 AND (pid LIKE '6%' OR pid = '' OR pid IS NULL)"#,
        )
        .bind(*pid)
        .bind(*name)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// 八条预置模型对应的计费 PID。规则还没落库时用稳定 PID，编辑页仍能打开。
pub async fn load_preset_billing_pids(pool: &PgPool) -> anyhow::Result<serde_json::Value> {
    let _ = backfill_preset_billing_pids(pool).await;
    let names: Vec<String> = PRESET_BILLING.iter().map(|row| row.1.to_string()).collect();
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT name, COALESCE(pid, '') FROM billing_rules WHERE name = ANY($1)")
            .bind(&names)
            .fetch_all(pool)
            .await?;
    let mut map = serde_json::Map::new();
    for (mid, name, fallback) in PRESET_BILLING {
        let pid = rows
            .iter()
            .find(|(rule_name, _)| rule_name == name)
            .map(|(_, pid)| pid.trim())
            .filter(|pid| !pid.is_empty())
            .unwrap_or(fallback);
        map.insert(
            (*mid).to_string(),
            serde_json::Value::String(pid.to_string()),
        );
    }
    Ok(serde_json::Value::Object(map))
}

const ENHANCE_PRESETS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "vve-sd",
        "火山画质增强-标准版",
        "volc_video_enhance_standard",
        VIDEO_ENHANCE_FORWARD,
        "火山 MediaKit 视频画质增强 (标准版)",
    ),
    (
        "vve-pf",
        "火山画质增强-专业版",
        "volc_video_enhance_professional",
        VIDEO_ENHANCE_FORWARD,
        "火山 MediaKit 视频画质增强 (专业版)",
    ),
    (
        "vve-ft",
        "火山画质增强-极速版",
        "volc_video_enhance_fast",
        VIDEO_ENHANCE_FORWARD,
        "火山 MediaKit 视频画质增强 (极速版)",
    ),
    (
        "vve-gt",
        "火山画质增强-大模型版",
        "volc_video_enhance_generative",
        VIDEO_ENHANCE_FORWARD,
        "火山 MediaKit 视频画质增强 (大模型版)",
    ),
    (
        "vvs-er",
        "火山字幕擦除-标准版",
        "volc_video_subtitle_erase",
        SUBTITLE_ERASE_FORWARD,
        "火山 MediaKit 视频字幕擦除 (标准版)",
    ),
    (
        "vvs-ep",
        "火山字幕擦除-精细版",
        "volc_video_subtitle_erase_pro",
        SUBTITLE_ERASE_FORWARD,
        "火山 MediaKit 视频字幕擦除 (精细版)",
    ),
    (
        "vvi-fi",
        "火山视频插帧",
        "volc_video_frame_interpolation",
        VIDEO_ENHANCE_FORWARD,
        VFI_BILLING,
    ),
    (
        "vvd-mc",
        "火山深度动作捕捉",
        "volc_video_depth",
        VIDEO_ENHANCE_FORWARD,
        DEPTH_BILLING,
    ),
    (
        "vie-en",
        "火山图像画质增强",
        "volc_image_enhance",
        ENHANCE_FORWARD,
        ENHANCE_BILLING,
    ),
    (
        "vir-bg",
        "火山图像背景移除",
        "volc_image_remove_bg",
        REMOVE_BG_FORWARD,
        REMOVE_BG_BILLING,
    ),
];

async fn lookup_named_id(pool: &PgPool, sql: &str, name: &str) -> Option<i64> {
    sqlx::query_scalar::<_, i64>(sql)
        .bind(name)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
}

/// MediaKit 预置模型补进模型仓库，分类固定为「媒体工具」。已有目录行不覆盖。
pub async fn ensure_enhance_library_catalog(pool: &PgPool) -> anyhow::Result<()> {
    unify_enhance_type(pool).await?;
    let type_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM model_types WHERE name = $1 LIMIT 1")
            .bind(TYPE_NAME)
            .fetch_optional(pool)
            .await?;
    let provider_id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM model_providers WHERE name = '火山引擎' LIMIT 1")
            .fetch_optional(pool)
            .await?;
    let api_provider_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM model_api_providers WHERE name ILIKE '%火山%' OR name ILIKE '%volcengine%' LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;

    for &mid in ENHANCE_MIDS {
        sqlx::query(
            r#"INSERT INTO model_library (
                    mid, name, model_id, original_id, model_id_alias,
                    provider_id, api_provider_id, type_id, billing_rule_id,
                    pre_deduction, is_active, forward_rule_ids, enable_log_content,
                    site_discount, site_discount_enabled, global_discount, global_discount_enabled,
                    logo, remark, description, feature_attributes, sort_order,
                    created_at, updated_at
               )
               SELECT
                    mid, name, model_id, COALESCE(NULLIF(original_id, ''), '媒体工具'), model_id_alias,
                    provider_id, api_provider_id, type_id, billing_rule_id,
                    pre_deduction, is_active, forward_rule_ids, enable_log_content,
                    site_discount, site_discount_enabled, global_discount, global_discount_enabled,
                    logo, remark, description, feature_attributes, sort_order,
                    created_at, updated_at
               FROM models
               WHERE mid = $1
                 AND NOT EXISTS (SELECT 1 FROM model_library WHERE mid = $1)"#,
        )
        .bind(mid)
        .execute(pool)
        .await?;
    }

    for (mid, name, model_id, forward_name, billing_name) in ENHANCE_PRESETS {
        let exists: bool = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS (SELECT 1 FROM model_library WHERE mid = $1)",
        )
        .bind(mid)
        .fetch_one(pool)
        .await?;
        if exists {
            continue;
        }
        let billing_id = lookup_named_id(
            pool,
            "SELECT id FROM billing_rules WHERE name = $1 LIMIT 1",
            billing_name,
        )
        .await;
        let forward_id = lookup_named_id(
            pool,
            "SELECT id FROM forward_rules WHERE name = $1 LIMIT 1",
            forward_name,
        )
        .await;
        let forward_ids = forward_id.map(|id| format!("[{id}]"));
        let default_feat = if IMAGE_TOOL_MIDS.contains(mid) {
            r#"["图片增强"]"#
        } else {
            r#"["视频增强"]"#
        };
        sqlx::query(
            r#"INSERT INTO model_library (
                    mid, name, model_id, original_id, provider_id, api_provider_id, type_id,
                    billing_rule_id, forward_rule_ids, pre_deduction, is_active, logo, remark,
                    feature_attributes, created_at, updated_at
               )
               VALUES (
                    $1, $2, $3, '媒体工具', $4, $5, $6, $7, $8, 1.0, 0, 'volcengine', '系统预设',
                    $9, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP
               )
               ON CONFLICT (mid) DO NOTHING"#,
        )
        .bind(mid)
        .bind(name)
        .bind(model_id)
        .bind(provider_id)
        .bind(api_provider_id)
        .bind(type_id)
        .bind(billing_id)
        .bind(forward_ids)
        .bind(default_feat)
        .execute(pool)
        .await?;
    }

    let mids: Vec<String> = ENHANCE_MIDS.iter().map(|m| (*m).to_string()).collect();
    sqlx::query(
        r#"UPDATE model_library
           SET type_id = COALESCE($1, type_id),
               original_id = '媒体工具',
               updated_at = CURRENT_TIMESTAMP
           WHERE mid = ANY($2)"#,
    )
    .bind(type_id)
    .bind(&mids)
    .execute(pool)
    .await?;
    sqlx::query(
        r#"UPDATE models
           SET type_id = COALESCE($1, type_id),
               original_id = '媒体工具',
               updated_at = CURRENT_TIMESTAMP
           WHERE mid = ANY($2)"#,
    )
    .bind(type_id)
    .bind(&mids)
    .execute(pool)
    .await?;
    Ok(())
}

const PRESET_FORWARDS: &[(&str, &str, &str)] = &[
    (
        VIDEO_ENHANCE_FORWARD,
        VIDEO_ENHANCE_FORWARD_DESC,
        VIDEO_ENHANCE_FORWARD_JSON,
    ),
    (
        SUBTITLE_ERASE_FORWARD,
        SUBTITLE_ERASE_FORWARD_DESC,
        SUBTITLE_ERASE_FORWARD_JSON,
    ),
    (ENHANCE_FORWARD, ENHANCE_FORWARD_DESC, ENHANCE_FORWARD_JSON),
    (
        REMOVE_BG_FORWARD,
        REMOVE_BG_FORWARD_DESC,
        REMOVE_BG_FORWARD_JSON,
    ),
];

/// 统一同步与合并火山 MediaKit 转发规则（单一事实来源）：
/// 1. 将原 3 条视频画质增强规则（标准/专业版、极速版、大模型版）合并为 1 条 `火山 MediaKit 视频画质增强`；
/// 2. 升级 `火山 MediaKit 视频字幕擦除` 支持 `/api/v1/tools/erase-video-subtitle` 与 `-pro` 多路由；
/// 3. 将所有火山 MediaKit 转发规则的 `category` 统一设为 `媒体工具`，并平滑重定向存量模型绑定。
pub async fn sync_mediakit_forward_rules(pool: &PgPool) -> anyhow::Result<()> {
    // 1. 若尚无合并后的主规则，优先将旧「标准/专业版」原地改名升级（保留原 ID 与 EID）
    sqlx::query(
        r#"UPDATE forward_rules
           SET name = $1,
               description = $2,
               config_json = $3,
               category = '媒体工具',
               is_system = 1,
               updated_at = CURRENT_TIMESTAMP
           WHERE id = (
               SELECT id FROM forward_rules
               WHERE name = '火山 MediaKit 视频画质增强 (标准/专业版)'
                 AND NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = $1)
               ORDER BY id ASC LIMIT 1
           )"#,
    )
    .bind(VIDEO_ENHANCE_FORWARD)
    .bind(VIDEO_ENHANCE_FORWARD_DESC)
    .bind(VIDEO_ENHANCE_FORWARD_JSON)
    .execute(pool)
    .await?;

    // 2. 保障 4 条标准 MediaKit 转发规则存在且配置、分类、描述对齐
    for (name, desc, config) in PRESET_FORWARDS {
        sqlx::query(
            r#"INSERT INTO forward_rules (name, rule_type, description, config_json, category, is_system, eid)
               SELECT $1, 'volcengine', $2, $3, '媒体工具', 1,
                      '1' || lpad((floor(random() * 10000)::int)::text, 4, '0')
               WHERE NOT EXISTS (SELECT 1 FROM forward_rules WHERE name = $1)"#,
        )
        .bind(*name)
        .bind(*desc)
        .bind(*config)
        .execute(pool)
        .await?;

        sqlx::query(
            r#"UPDATE forward_rules
               SET description = $1,
                   config_json = $2,
                   category = '媒体工具',
                   is_system = 1,
                   updated_at = CURRENT_TIMESTAMP
               WHERE name = $3"#,
        )
        .bind(*desc)
        .bind(*config)
        .bind(*name)
        .execute(pool)
        .await?;
    }

    // 3. 将仍绑定旧视频画质增强规则的模型平滑重绑至合并后的主规则，并清理冗余旧规则
    let legacy_ids: Vec<i64> =
        sqlx::query_scalar("SELECT id FROM forward_rules WHERE name = ANY($1)")
            .bind(&LEGACY_VIDEO_ENHANCE_FORWARDS[..])
            .fetch_all(pool)
            .await?;

    if !legacy_ids.is_empty() {
        if let Some(main_id) = lookup_named_id(
            pool,
            "SELECT id FROM forward_rules WHERE name = $1 LIMIT 1",
            VIDEO_ENHANCE_FORWARD,
        )
        .await
        {
            for table in ["models", "model_library"] {
                let sql = format!(
                    r#"UPDATE {table}
                       SET forward_rule_ids = (
                           SELECT json_agg(DISTINCT CASE WHEN elem::bigint = ANY($2) THEN $1 ELSE elem::bigint END)::text
                           FROM jsonb_array_elements_text(forward_rule_ids::jsonb) AS elem
                       ),
                       updated_at = CURRENT_TIMESTAMP
                       WHERE forward_rule_ids LIKE '[%]'
                         AND EXISTS (
                             SELECT 1 FROM jsonb_array_elements_text(forward_rule_ids::jsonb) AS e
                             WHERE e::bigint = ANY($2)
                         )"#
                );
                sqlx::query(&sql)
                    .bind(main_id)
                    .bind(&legacy_ids)
                    .execute(pool)
                    .await?;
            }
            sqlx::query("DELETE FROM forward_rules WHERE id = ANY($1)")
                .bind(&legacy_ids)
                .execute(pool)
                .await?;
        }
    }

    // 4. 统一将所有火山 MediaKit 及旧封装/画质/视频/图像增强分类的转发规则归入「媒体工具」
    sqlx::query(
        r#"UPDATE forward_rules
           SET category = '媒体工具', updated_at = CURRENT_TIMESTAMP
           WHERE (category IN ('封装', '画质增强', '视频增强', '图像增强')
                  OR name LIKE '火山 MediaKit%'
                  OR config_json LIKE '%"volcengine_media_enhance"%')
             AND category <> '媒体工具'"#,
    )
    .execute(pool)
    .await?;

    Ok(())
}

/// 插件关掉再打开：八条模型回到模型仓库，计费和转发写回各自那一条预设，不另建副本。
pub async fn refresh_presets_on_enable(pool: &PgPool) -> anyhow::Result<()> {
    crate::api::billing_rules::restore_volc_preset_billing(pool).await?;
    backfill_preset_billing_pids(pool).await?;
    sync_mediakit_forward_rules(pool).await?;
    let forward_names: Vec<&str> = PRESET_FORWARDS.iter().map(|(n, _, _)| *n).collect();
    sqlx::query("UPDATE forward_rules SET is_active = 1, updated_at = CURRENT_TIMESTAMP WHERE name = ANY($1)")
        .bind(&forward_names)
        .execute(pool)
        .await?;
    let preset_model_ids: Vec<&str> = ENHANCE_PRESETS.iter().map(|row| row.2).collect();
    sqlx::query(
        r#"UPDATE models
           SET is_active = 1,
               is_listed = 0,
               updated_at = CURRENT_TIMESTAMP
           WHERE (mid = ANY($1) OR library_mid = ANY($1) OR model_id = ANY($2))
             AND NOT EXISTS (SELECT 1 FROM tkeapi_model_source_bindings b WHERE b.local_model_id = models.id)"#,
    )
    .bind(&ENHANCE_MIDS[..])
    .bind(&preset_model_ids)
    .execute(pool)
    .await?;

    for (mid, _, model_id, forward_name, billing_name) in ENHANCE_PRESETS {
        let billing_id = lookup_named_id(
            pool,
            "SELECT id FROM billing_rules WHERE name = $1 LIMIT 1",
            billing_name,
        )
        .await;
        let forward_id = lookup_named_id(
            pool,
            "SELECT id FROM forward_rules WHERE name = $1 LIMIT 1",
            forward_name,
        )
        .await;
        let forward_ids = forward_id.map(|id| format!("[{id}]"));
        sqlx::query(
            r#"UPDATE model_library
               SET billing_rule_id = COALESCE($1, billing_rule_id),
                   forward_rule_ids = COALESCE($2, forward_rule_ids),
                   is_active = 1,
                   updated_at = CURRENT_TIMESTAMP
               WHERE mid = $3"#,
        )
        .bind(billing_id)
        .bind(&forward_ids)
        .bind(mid)
        .execute(pool)
        .await?;
        sqlx::query(
            r#"UPDATE models
               SET billing_rule_id = COALESCE($1, billing_rule_id),
                   forward_rule_ids = COALESCE($2, forward_rule_ids),
                   updated_at = CURRENT_TIMESTAMP
               WHERE (mid = $3 OR library_mid = $3 OR model_id = $4)
                 AND NOT EXISTS (SELECT 1 FROM tkeapi_model_source_bindings b WHERE b.local_model_id = models.id)"#,
        )
        .bind(billing_id)
        .bind(&forward_ids)
        .bind(mid)
        .bind(model_id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{append_image_tool_mids, channel_hosts_mediakit};

    #[test]
    fn append_adds_missing_mids() {
        let next = append_image_tool_mids(r#"["vve-sd","vve-pf"]"#).expect("changed");
        assert!(next.contains("vie-en"));
        assert!(next.contains("vir-bg"));
        assert!(next.contains("vve-sd"));
    }

    #[test]
    fn append_skips_open_list() {
        assert_eq!(append_image_tool_mids("[]"), None);
    }

    #[test]
    fn append_skips_already_present() {
        assert_eq!(
            append_image_tool_mids(r#"["vie-en","vir-bg","vve-sd"]"#),
            None
        );
    }

    #[test]
    fn plugin_on_lists_billing_even_when_disabled() {
        assert!(super::billing_rule_listed(
            "火山 MediaKit 视频画质增强 (专业版)",
            "78246",
            "video_quality",
            9,
            1,
            true,
            None,
        ));
        assert!(super::billing_rule_listed(
            "火山 MediaKit 官方视频超分计费",
            "70001",
            "video_quality",
            3,
            1,
            true,
            None,
        ));
    }

    #[test]
    fn include_key_opens_hidden_billing_rule() {
        assert!(super::billing_rule_listed(
            "火山 MediaKit 图像画质增强",
            "78243",
            "standard",
            12,
            1,
            false,
            Some("78243"),
        ));
        assert!(super::billing_rule_listed(
            "火山级联封装默认计费",
            "78242",
            "volc_enhance_cascade",
            4,
            1,
            false,
            Some("4"),
        ));
        assert!(!super::billing_rule_listed(
            "火山 MediaKit 图像背景移除",
            "78244",
            "standard",
            13,
            1,
            false,
            None,
        ));
    }

    #[test]
    fn non_system_mediakit_and_cascade_rules_remain_listed_when_plugin_off() {
        // TKEAPI 模型源镜像计费规则（is_system = 0）即使本地火山 MediaKit 插件关闭也必须可见
        assert!(super::billing_rule_listed(
            "火山 MediaKit 视频画质增强 (大模型版) · WY-78248",
            "WY-78248",
            "video_quality",
            99,
            0,
            false,
            None,
        ));
        assert!(super::billing_rule_listed(
            "火山级联封装默认计费 · WY-78242",
            "WY-78242",
            "volc_enhance_cascade",
            100,
            0,
            false,
            None,
        ));
    }

    #[test]
    fn host_detects_credential_and_video_mids() {
        assert!(channel_hosts_mediakit(
            r#"["vve-sd"]"#,
            "",
            r#"{"volcengine_enhance_credential_id":"abc"}"#
        ));
        assert!(channel_hosts_mediakit(
            "[]",
            "https://mediakit.cn-beijing.volces.com",
            "{}"
        ));
        assert!(!channel_hosts_mediakit(
            r#"["305432"]"#,
            "https://ark.cn-beijing.volces.com",
            "{}"
        ));
    }
}
