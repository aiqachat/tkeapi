/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心：schemes 种子/IO、配置与公开 API。插件中心 UI 相关改动放此文件，见 `mod.rs` 模块注释。

use crate::{
    auth,
    error::{AppError, AppResult},
    AppState,
};
use axum::{
    extract::{Extension, Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[cfg(feature = "commercial_plugins")]
use super::detailx_video_sr_seed;
use super::{
    claude_fable_chat_seed, dashscope_video_seed, doubao_seed_audio_1_5_seed,
    doubao_seed_audio_1_seed, doubao_seed_evolving_seed,
    doubao_tts_2_seed, doubao_tts_3_seed,
    duration_slider_seed, gemini_nano_banana_21_seed, glm_deepseek_chat_seed,
    gpt_6_astra_chat_seed, gpt_image_2_seed, grok_4_6_chat_seed, happywan_video_seed,
    is_plugin_enabled, kling4_video_seed,
    load_plugin_configs, magi2_video_seed, minimax_h3_seed, quick_bar_seed, qwen_audio_3_1_seed,
    seedance2_seed, seedream_5_0_pro_seed, upsert_config, viduq3_seed, viduq4_preview_seed,
    volc_video_enhance_seed,
};

/// 创作中心2026 模型配置规范键：统一以不可变模型 MID（`pg_model_mid_{mid}`）持久化绑定，
/// 仅在极老历史行缺少 MID 时回退到 `pg_model_id_{id}`。
pub(crate) fn pg2026_model_config_key(model_pk: i64, mid: &str) -> String {
    let mid = mid.trim();
    if !mid.is_empty() {
        format!("pg_model_mid_{mid}")
    } else {
        format!("pg_model_id_{model_pk}")
    }
}

/// 创作中心2026 模型配置读取优先级：`pg_model_mid_{mid}` > 历史 `pg_model_id_{id}` > 古早 `pg_model_{mid}`。
/// 先读 `pg_model_mid_` 保证 MID 绑定为单一事实来源；再读 `pg_model_id_` 防止被更早遗留的 `pg_model_` 脏行覆盖。
pub(crate) fn lookup_pg2026_model_config<'a>(
    configs: &'a HashMap<String, String>,
    model_pk: i64,
    mid: &str,
) -> Option<&'a String> {
    let mid = mid.trim();
    if !mid.is_empty() {
        if let Some(v) = configs.get(&format!("pg_model_mid_{mid}")) {
            return Some(v);
        }
    }
    if let Some(v) = configs.get(&format!("pg_model_id_{model_pk}")) {
        return Some(v);
    }
    if !mid.is_empty() {
        if let Some(v) = configs.get(&format!("pg_model_{mid}")) {
            return Some(v);
        }
    }
    None
}

/// 单次查询加载指定模型在 `playground_2026` 中的有效配置 `(config_key, config_value)`，遵循同一 MID 优先顺序。
pub(crate) async fn load_pg2026_model_config_raw(
    state: &AppState,
    model_pk: Option<i64>,
    mid: &str,
) -> Option<(String, String)> {
    let mid = mid.trim();
    let mut candidate_keys: Vec<String> = Vec::with_capacity(3);
    if !mid.is_empty() {
        candidate_keys.push(format!("pg_model_mid_{mid}"));
    }
    if let Some(pk) = model_pk {
        candidate_keys.push(format!("pg_model_id_{pk}"));
    }
    if !mid.is_empty() {
        candidate_keys.push(format!("pg_model_{mid}"));
    }
    if candidate_keys.is_empty() {
        return None;
    }
    let rows: Vec<(String, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT config_key, config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = ANY(?)",
    ))
    .bind(&candidate_keys)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    for key in candidate_keys {
        if let Some((_, val)) = rows.iter().find(|(k, _)| k == &key) {
            return Some((key, val.clone()));
        }
    }
    None
}

/// 将解析到的方案 ID 持久化写入模型配置 JSON（保留其余全部字段并移除 `scheme_unbound`）。
fn with_persisted_scheme_id(model_conf: &serde_json::Value, scheme_id: &str) -> serde_json::Value {
    let mut next = if model_conf.is_object() {
        model_conf.clone()
    } else {
        json!({"enabled": false, "scheme_id": null})
    };
    if let Some(obj) = next.as_object_mut() {
        obj.entry("enabled".to_string())
            .or_insert_with(|| json!(false));
        obj.insert("scheme_id".to_string(), json!(scheme_id));
        obj.remove("scheme_unbound");
    }
    next
}

async fn persist_pg2026_model_configs(state: &AppState, entries: &[(String, String)]) {
    for (config_key, config_value) in entries {
        let _ = upsert_config(state, "playground_2026", config_key, config_value).await;
    }
}

/// 模型创建/上架或 `model_id` 变更前/后，将该模型当前生效的创作中心2026绑定方案按不可变 `mid`
/// 持久化至 `pg_model_mid_{mid}`；已持久绑定或显式取消绑定时保持不动，绝不覆盖。
pub async fn lock_pg2026_model_scheme_by_mid(
    state: &AppState,
    model_pk: i64,
    mid: &str,
    library_mid: Option<&str>,
    model_id: &str,
) {
    let mid = mid.trim();
    if mid.is_empty() {
        return;
    }
    let target_key = pg2026_model_config_key(model_pk, mid);
    let loaded = load_pg2026_model_config_raw(state, Some(model_pk), mid).await;
    let (existing_key, existing_conf) = match loaded {
        Some((k, raw)) => (
            Some(k),
            serde_json::from_str::<serde_json::Value>(&raw)
                .unwrap_or_else(|_| json!({"enabled": false, "scheme_id": null})),
        ),
        None => (None, json!({"enabled": false, "scheme_id": null})),
    };

    let has_saved_scheme = existing_conf
        .get("scheme_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let is_unbound = existing_conf
        .get("scheme_unbound")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if has_saved_scheme || is_unbound {
        if existing_key.as_deref() != Some(target_key.as_str()) {
            let _ = upsert_config(
                state,
                "playground_2026",
                &target_key,
                &existing_conf.to_string(),
            )
            .await;
        }
        return;
    }

    let schemes_raw: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT config_value FROM plugin_configs \
         WHERE plugin_name = 'playground_2026' AND config_key = 'pg_schemes' LIMIT 1",
    ))
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or(None);
    let mut scheme_cfg = HashMap::new();
    if let Some(raw) = schemes_raw {
        scheme_cfg.insert("pg_schemes".to_string(), raw);
    }
    let schemes = load_schemes_from_configs(&scheme_cfg, "playground_2026");
    let resolved =
        resolve_pg2026_model_scheme(&schemes, &existing_conf, mid, library_mid, model_id);
    if !resolved.scheme_id.is_empty() {
        let next = with_persisted_scheme_id(&existing_conf, resolved.scheme_id);
        let _ = upsert_config(state, "playground_2026", &target_key, &next.to_string()).await;
    }
}

/// 一次性启动迁移：将存量创作中心2026模型配置迁至 `pg_model_mid_{mid}` 并固化首次自动匹配的方案绑定，
/// 确保后续修改模型名称或模型 ID 时绑定方案永不丢失或漂移（不删旧键以兼容蓝绿零停机切流）。
pub(crate) async fn migrate_pg2026_model_bindings_by_mid(
    pool: &sqlx::PgPool,
) -> anyhow::Result<u64> {
    let cfg_rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT config_key, config_value FROM plugin_configs WHERE plugin_name = 'playground_2026'",
    )
    .fetch_all(pool)
    .await?;
    let configs: HashMap<String, String> = cfg_rows.into_iter().collect();
    let schemes = load_schemes_from_configs(&configs, "playground_2026");

    let model_rows: Vec<(i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT id, COALESCE(mid, ''), library_mid, model_id \
         FROM models WHERE COALESCE(mid, '') <> ''",
    )
    .fetch_all(pool)
    .await?;

    let mut updated = 0u64;
    for (id, mid, library_mid, model_id) in model_rows {
        let mid_trimmed = mid.trim();
        if mid_trimmed.is_empty() {
            continue;
        }
        let target_key = pg2026_model_config_key(id, mid_trimmed);
        let has_mid_key = configs.contains_key(&target_key);
        let existing_raw = lookup_pg2026_model_config(&configs, id, mid_trimmed);
        let model_conf: serde_json::Value = existing_raw
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_else(|| json!({"enabled": false, "scheme_id": null}));
        let resolved = resolve_pg2026_model_scheme(
            &schemes,
            &model_conf,
            mid_trimmed,
            library_mid.as_deref(),
            &model_id,
        );

        let next_conf = if resolved.auto_matched && !resolved.scheme_id.is_empty() {
            Some(with_persisted_scheme_id(&model_conf, resolved.scheme_id))
        } else if !has_mid_key && existing_raw.is_some() {
            Some(model_conf)
        } else {
            None
        };

        let Some(next) = next_conf else {
            continue;
        };
        sqlx::query(
            "INSERT INTO plugin_configs (plugin_name, config_key, config_value, updated_at) \
             VALUES ('playground_2026', $1, $2, CURRENT_TIMESTAMP) \
             ON CONFLICT (plugin_name, config_key) DO UPDATE \
             SET config_value = EXCLUDED.config_value, updated_at = CURRENT_TIMESTAMP",
        )
        .bind(&target_key)
        .bind(next.to_string())
        .execute(pool)
        .await?;
        updated += 1;
    }

    Ok(updated)
}

/// 模型管理或模型广场改了页面排序后，创作中心2026配置里的 sort_order 写成同一个数。
/// 没有该模型的配置行时不新建。
pub async fn sync_playground_2026_page_sort(
    state: &AppState,
    model_id: i64,
    sort_order: i64,
) -> Result<(), sqlx::Error> {
    let mid: String = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COALESCE(mid, '') FROM models WHERE id = ? LIMIT 1"),
    )
    .bind(model_id)
    .fetch_optional(&state.db.pool)
    .await?
    .unwrap_or_default();
    let Some((config_key, raw)) =
        load_pg2026_model_config_raw(state, Some(model_id), &mid).await
    else {
        return Ok(());
    };
    let mut val: serde_json::Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
    let Some(obj) = val.as_object_mut() else {
        return Ok(());
    };
    if obj.get("sort_order").and_then(|v| v.as_i64()) == Some(sort_order) {
        return Ok(());
    }
    obj.insert("sort_order".to_string(), json!(sort_order));
    upsert_config(state, "playground_2026", &config_key, &val.to_string()).await?;
    Ok(())
}

// ========== 体验中心配置 (Playground) ==========

/// 系统内置体验方案默认种子（仅当 DB 中无自定义方案时用作初始化）
fn get_default_schemes() -> Vec<serde_json::Value> {
    let mut schemes = vec![
        json!({
            "id": "seedance2.0",
            "name": "Seedance 2.0 方案",
            "type": "video",
            "is_system": true,
            "description": "支持多种分辨率和时长，适合高品质视频生成",
            "params": [
                {"key": "duration", "label": "视频时长", "type": "slider", "data_type": "integer", "min": 4, "max": 15, "step": 1, "default": 5, "unit": "秒"},
                {"key": "ratio", "label": "画面比例", "type": "radio", "data_type": "string", "options": ["21:9","16:9","4:3","1:1","3:4","9:16","adaptive"], "default": "16:9"},
                {"key": "resolution", "label": "输出分辨率", "type": "select", "data_type": "string", "options": ["480p","720p","1080p","4K"], "default": "480p"},
                {"key": "watermark", "label": "水印", "type": "switch", "data_type": "boolean", "default": false},
                {"key": "return_last_frame", "label": "返回最后一帧", "type": "switch", "data_type": "boolean", "default": false},
                {"key": "generate_audio", "label": "生成音频", "type": "switch", "data_type": "boolean", "default": false},
                {"key": "web_search", "label": "联网搜索", "type": "switch", "data_type": "boolean", "default": false}
            ]
        }),
        json!({
            "id": "seedream_5_0",
            "name": "Seedream 5.0 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "高质量 AI 图片生成，支持 doubao-seedream-5.0-lite 模型",
            "params": [
                {"key": "size", "label": "图片尺寸", "type": "radio", "options": ["2048x2048", "3072x3072", "1728x2304", "2592x3456", "2304x1728", "3456x2592", "2848x1600", "4096x2304", "1600x2848", "2304x4096", "2496x1664", "3744x2496", "1664x2496", "2496x3744", "3136x1344", "4704x2016", "2K", "3K", "4K"], "default": "2048x2048"},
                {"key": "n", "label": "生成数量", "type": "select", "options": [1,2,4], "default": 1, "unit": "张"},
                {"key": "watermark", "label": "水印", "type": "switch", "default": false},
                {"key": "output_format", "label": "输出格式", "type": "select", "options": ["png","jpeg"], "default": "jpeg"},
                {"key": "web_search", "label": "联网搜索", "type": "switch", "default": false}
            ]
        }),
        json!({
            "id": "seedream_4_5",
            "name": "Seedream 4.5 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "高质量 AI 图片生成，支持 doubao-seedream-4.5 模型",
            "params": [
                {"key": "size", "label": "图片尺寸", "type": "radio", "options": ["2048x2048", "4096x4096", "2304x1728", "1728x2304", "3520x4704", "2304x1728", "4704x3520", "2848x1600", "5504x3040", "1600x2848", "3040x5504", "2496x1664", "4992x3328", "1664x2496", "3328x4992", "3136x1344", "6240x2656", "2K", "4K"], "default": "2048x2048"},
                {"key": "n", "label": "生成数量", "type": "select", "options": [1,2,4], "default": 1, "unit": "张"},
                {"key": "watermark", "label": "水印", "type": "switch", "default": false}
            ]
        }),
        json!({
            "id": "seedream_4_0",
            "name": "Seedream 4.0 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "高质量 AI 图片生成，支持 doubao-seedream-4.0 模型",
            "params": [
                {"key": "size", "label": "图片尺寸", "type": "radio", "options": ["1024x1024", "2048x2048", "4096x4096", "864x1152", "1728x2304", "3520x4704", "1152x864", "2304x1728", "4704x3520", "1312x736", "2848x1600", "5504x3040", "736x1312", "1600x2848", "3040x5504", "832x1248", "1664x2496", "3328x4992", "1248x832", "2496x1664", "4992x3328", "1568x672", "3136x1344", "6240x2656", "1K", "2K", "4K"], "default": "1024x1024"},
                {"key": "n", "label": "生成数量", "type": "select", "options": [1,2,4], "default": 1, "unit": "张"},
                {"key": "watermark", "label": "水印", "type": "switch", "default": false}
            ]
        }),
        json!({
            "id": "seedance1.5pro",
            "name": "Seedance 1.5 Pro 方案",
            "type": "video",
            "is_system": true,
            "description": "支持文生视频和图生视频，可生成音频，适用于 doubao-seedance-1-0-pro 系列模型",
            "params": [
                {"key": "duration", "label": "视频时长", "type": "select", "options": [-1,5,10,12], "default": 5, "unit": "秒", "hint": "-1 表示由模型智能选择"},
                {"key": "ratio", "label": "画面比例", "type": "radio", "options": ["21:9","16:9","4:3","1:1","3:4","9:16","adaptive"], "default": "16:9"},
                {"key": "resolution", "label": "输出分辨率", "type": "select", "options": ["480p","720p","1080p"], "default": "720p"},
                {"key": "seed", "label": "随机种子", "type": "number", "default": -1, "min": -1, "max": 4294967295_i64, "hint": "-1 表示随机"},
                {"key": "generate_audio", "label": "生成音频", "type": "switch", "default": true},
                {"key": "camera_fixed", "label": "固定摄像头", "type": "switch", "default": false},
                {"key": "return_last_frame", "label": "返回尾帧图像", "type": "switch", "default": false},
                {"key": "watermark", "label": "水印", "type": "switch", "default": false}
            ]
        }),
        json!({
            "id": "openai_image",
            "name": "OpenAI 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "OpenAI gpt-image / DALL·E 兼容图片方案，支持文生图与图生图（画布参考图自动走 /v1/images/edits）；含尺寸、画质、背景、审核与输出格式等官方参数",
            "params": [
                {"key": "size", "label": "图片尺寸", "type": "radio", "options": ["auto", "1024x1024", "1536x1024", "1024x1536", "1792x1024", "1024x1792", "1536x864", "864x1536", "2560x1440", "1440x2560", "3840x2160", "2160x3840"], "default": "1024x1024"},
                {"key": "n", "label": "生成数量", "type": "radio", "options": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10], "default": 1, "unit": "张"}
            ]
        }),
        json!({
            "id": "openai_video",
            "name": "OpenAI 视频生成方案",
            "type": "video",
            "is_system": true,
            "description": "OpenAI 兼容视频通道（含 Sora 等），支持文生视频与图生视频；画布参考图自动写入 images。字段对齐本站 /v1/video/generations 透传协议",
            "params": [
                {"key": "duration", "label": "视频时长", "type": "radio", "options": [4, 5, 8, 10, 12, 15], "default": 4, "unit": "秒", "hint": "本站 OpenAI 兼容协议使用 duration"},
                {"key": "ratio", "label": "画面比例", "type": "radio", "options": ["16:9", "9:16", "1:1"], "default": "16:9"},
                {"key": "resolution", "label": "输出分辨率", "type": "radio", "options": ["480p", "720p", "1080p"], "default": "480p", "hint": "兼容通道兜底字段，与计费对齐"},
            ],
            "inputs": [
                {
                    "key": "prompt",
                    "label": "提示词",
                    "enabled": true,
                    "modality": "text",
                    "handle_prefix": "Prompt",
                    "bind_key": "prompt",
                    "accepts": ["prompt"],
                    "required": true,
                    "max": 1
                },
                {
                    "key": "start_frame",
                    "label": "图生视频",
                    "enabled": true,
                    "modality": "image",
                    "handle_prefix": "Start Frame",
                    "bind_key": "image_url",
                    "accepts": ["asset", "ai_image", "preview", "director"],
                    "accept_asset_kinds": ["image"],
                    "max": 1
                }
            ],
            "outputs": [
                {
                    "key": "video",
                    "label": "视频",
                    "enabled": true,
                    "modality": "video",
                    "handle_prefix": "Video",
                    "result_key": "video_url",
                    "max": 1
                }
            ]
        }),
        json!({
            "id": "gemini_flash_image",
            "name": "Gemini 3.1 Flash 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "Google Gemini 原生多模态图像生成，支持文生图和图生图(最多14张参考图)，最高 4K 分辨率，支持极端宽高比和 Google 搜索增强",
            "params": [
                {"key": "size", "label": "画面比例", "type": "radio", "options": ["1:1","3:2","2:3","4:3","3:4","16:9","9:16","5:4","4:5","21:9","1:4","4:1","1:8","8:1"], "default": "1:1"},
                {"key": "resolution", "label": "输出分辨率", "type": "select", "options": ["1k","2k","4k"], "default": "1k"},
                {"key": "n", "label": "生成数量", "type": "select", "options": [1,2,3,4], "default": 1, "unit": "张"},
                {"key": "google_search", "label": "搜索增强", "type": "switch", "default": false, "description": "搜索网络文字信息辅助生成图片"},
                {"key": "google_image_search", "label": "图片搜索增强", "type": "switch", "default": false, "description": "搜索参考图片辅助生成，适合需要视觉参考的场景"}
            ]
        }),
        json!({
            "id": "dashscope_image",
            "name": "阿里云 (DashScope) 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "阿里云通义万相系列原生/代理通道配置，支持多尺寸、多样式图像生成及提示词扩写功能",
            "params": [
                {"key": "size", "label": "图片尺寸", "type": "radio", "options": ["1280*1280", "1104*1472", "1472*1104", "960*1696", "1696*960", "2048*2048"], "default": "1280*1280"},
                {"key": "n", "label": "生成数量", "type": "select", "options": [1,2,3,4], "default": 1, "unit": "张"},
                {"key": "watermark", "label": "水印", "type": "switch", "default": false},
                {"key": "prompt_extend", "label": "提示词扩写", "type": "switch", "default": false, "description": "由模型自动丰富提示词细节以获得更好的生成效果"},
            ]
        }),
        json!({
            "id": "dashscope_video",
            "name": "阿里云 (DashScope) 视频生成方案",
            "type": "video",
            "is_system": true,
            "description": "阿里云通义万相视频生成配置，支持多种画面尺寸，适用于视频生成模型",
            "params": [
                {"key": "duration", "label": "视频时长", "type": "select", "options": [3, 5, 10, 15], "default": 5, "unit": "秒"},
                {"key": "ratio", "label": "画面尺寸", "type": "radio", "options": ["1:1", "16:9", "9:16", "4:3", "3:4"], "default": "1:1"},
                {"key": "resolution", "label": "输出分辨率", "type": "select", "options": ["720P","1080P"], "default": "720P"},
                {"key": "prompt_extend", "label": "提示词扩写", "type": "switch", "default": false},
                {"key": "watermark", "label": "水印", "type": "switch", "default": false}
            ]
        }),
        json!({
            "id": "wan3.0",
            "name": "万相 3.0 视频方案",
            "type": "video",
            "is_system": true,
            "description": "阿里云百炼万相 3.0（wan3.0-video）全能参考视频：文生/首尾帧/参考图视频音频。注意：首尾帧与参考素材互斥，不可同请求混用。",
            "params": [
                {"key": "duration", "label": "视频时长", "type": "select", "options": [-1, 2, 3, 5, 10, 15, 20, 25, 30], "default": 5, "unit": "秒", "data_type": "integer", "description": "-1 为智能时长"},
                {"key": "ratio", "label": "画面比例", "type": "radio", "options": ["adaptive", "16:9", "4:3", "1:1", "3:4", "9:16"], "default": "adaptive", "data_type": "string"},
                {"key": "resolution", "label": "输出分辨率", "type": "select", "options": ["480P", "720P", "1080P"], "default": "720P", "data_type": "string"},
                {"key": "audio", "label": "生成音频", "type": "switch", "default": true, "data_type": "boolean"},
                {"key": "watermark", "label": "水印", "type": "switch", "default": false, "data_type": "boolean"}
            ]
        }),
        json!({
            "id": "kling_image",
            "name": "可灵 (Kling) 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "快手可灵原生/代理图像生成配置，支持多比例及参考图",
            "params": [
                {"key": "ratio", "label": "画面比例", "type": "radio", "options": ["1:1", "16:9", "9:16", "4:3", "3:4", "3:2", "2:3", "21:9"], "default": "1:1"},
                {"key": "resolution", "label": "输出分辨率", "type": "select", "options": ["1k","2k","4k"], "default": "1k"},
                {"key": "n", "label": "生成数量", "type": "select", "options": [1,2,3,4,5,6,7,8,9], "default": 1, "unit": "张"},
            ]
        }),
        json!({
            "id": "kling_video",
            "name": "可灵 (Kling) 视频生成方案",
            "type": "video",
            "is_system": true,
            "description": "快手可灵原生/代理视频生成配置，支持文生视频与图生视频，包含多种模式、时长及音频控制",
            "params": [
                {"key": "duration", "label": "视频时长", "type": "select", "options": [3, 5, 10, 15], "default": 5, "unit": "秒"},
                {"key": "ratio", "label": "画面比例", "type": "radio", "options": ["16:9","9:16","1:1"], "default": "16:9", "hint": "文生视频时生效"},
                {"key": "mode", "label": "生成模式", "type": "select", "options": ["std", "pro", "4k"], "default": "std", "hint": "std:标准 pro:专业 4k:超高清 (不同模式计费可能不同)"},
                {"key": "sound", "label": "音频效果", "type": "select", "options": ["off", "on"], "default": "off", "description": "是否同时生成匹配画面的音频"},
            ]
        }),
        // ── 聊天对话方案 ──
        json!({
            "id": "chat_standard",
            "name": "标准对话方案",
            "type": "chat",
            "is_system": true,
            "description": "通用 AI 对话方案，支持温度、最大回复长度、流式输出等核心参数，适用于所有聊天类模型",
            "params": [
                {"key": "temperature", "label": "创意度", "type": "slider", "default": 0.7, "min": 0.0, "max": 2.0, "step": 0.1, "hint": "值越高回答越有创意，越低越精确"},
                {"key": "max_tokens", "label": "最大回复长度", "type": "select", "options": [256, 512, 1024, 2048, 4096, 8192], "default": 4096, "unit": "tokens"},
                {"key": "stream", "label": "流式输出", "type": "switch", "default": true, "hint": "逐字输出回答，提升体验"},
                {"key": "top_p", "label": "核采样", "type": "slider", "default": 1.0, "min": 0.0, "max": 1.0, "step": 0.05}
            ]
        }),
        json!({
            "id": "chat_creative",
            "name": "创意写作方案",
            "type": "chat",
            "is_system": true,
            "description": "适用于创意写作、故事生成等场景，预设较高创意度和更长回复",
            "params": [
                {"key": "temperature", "label": "创意度", "type": "slider", "default": 1.2, "min": 0.0, "max": 2.0, "step": 0.1},
                {"key": "max_tokens", "label": "最大回复长度", "type": "select", "options": [1024, 2048, 4096, 8192, 16384], "default": 8192, "unit": "tokens"},
                {"key": "stream", "label": "流式输出", "type": "switch", "default": true},
                {"key": "top_p", "label": "核采样", "type": "slider", "default": 0.95, "min": 0.0, "max": 1.0, "step": 0.05}
            ]
        }),
        json!({
            "id": "chat_precise",
            "name": "精准问答方案",
            "type": "chat",
            "is_system": true,
            "description": "适用于代码生成、数据分析、精确问答等场景，预设低创意度确保回答准确",
            "params": [
                {"key": "temperature", "label": "创意度", "type": "slider", "default": 0.1, "min": 0.0, "max": 2.0, "step": 0.1},
                {"key": "max_tokens", "label": "最大回复长度", "type": "select", "options": [256, 512, 1024, 2048, 4096], "default": 2048, "unit": "tokens"},
                {"key": "stream", "label": "流式输出", "type": "switch", "default": true},
                {"key": "top_p", "label": "核采样", "type": "slider", "default": 1.0, "min": 0.0, "max": 1.0, "step": 0.05}
            ]
        }),
        json!({
            "id": "tencent_image",
            "name": "腾讯云 (AIGC) 图片生成方案",
            "type": "image",
            "is_system": true,
            "description": "基于腾讯云点播/媒体处理 AIGC 图像生成服务，支持多模型和自定义输出配置 (AigcImageOutputConfig)",
            "params": [
                {"key": "size", "label": "画面比例", "type": "radio", "options": ["1024x1024", "2048x2048", "2304x1728", "2496x1664", "2560x1440", "3024x1296", "4096x4096", "4693x3520", "4992x3328", "5404x3040", "6197x2656"], "default": "1024x1024"},
                {"key": "force_single", "label": "强制单张生成", "type": "switch", "default": false, "hint": "强制生成单张图片"},
            ]
        }),
        json!({
            "id": "tencent_video",
            "name": "腾讯云 (AIGC) 视频生成方案",
            "type": "video",
            "is_system": true,
            "description": "基于腾讯云点播/媒体处理 AIGC 视频生成服务，支持可灵、Vidu等模型和自定义输出配置 (AigcVideoOutputConfig)",
            "params": [
                {"key": "duration", "label": "视频时长", "type": "select", "options": [5, 10], "default": 5, "unit": "秒", "hint": "生成视频的目标时长"},
                {"key": "ratio", "label": "画面比例", "type": "radio", "options": ["1:1", "16:9", "9:16", "4:3", "3:4", "21:9"], "default": "1:1"},
                {"key": "seed", "label": "随机种子", "type": "number", "default": -1, "min": -1, "max": 4294967295_i64, "hint": "-1 表示随机"},
            ]
        }),
    ];
    for s in &mut schemes {
        ensure_scheme_max_reference_images(s);
        ensure_scheme_io(s, "");
    }
    schemes
}

/// 创作中心2026：内置方案默认支持的模型 ID（与「创作模型管理」中的 model_id 完全匹配时自动绑定，仍支持手动改绑）。
fn default_model_ids_for_pg2026_scheme(scheme_id: &str) -> &'static [&'static str] {
    match scheme_id {
        "seedance2.0" => &[
            "doubao-seedance-2-0-260128",
            "doubao-seedance-2-0-260128-pro",
            "doubao-seedance-2-0-fast-260128",
            "doubao-seedance-2-0-fast-pro",
            "doubao-seedance-2-0-mini-260615",
        ],
        "seedance2.5" => &["doubao-seedance-2-5-260628"],
        "happywan" => &["happywan", "happywan-prime"],
        "wan3.0" => &["wan3.0-video"],
        "minimax-h3" => &["MiniMax-H3", "MiniMax-H3-Max"],
        "viduq4-preview" => &["viduq4-preview"],
        "viduq3-pro" => &["viduq3-pro"],
        "viduq3-turbo" => &["viduq3-turbo"],
        "viduq3-reference" => &["viduq3", "viduq3-mix"],
        "viduq3-drama" => &["viduq3-drama"],
        "kling_video" => &[
            "kling-3.0-turbo",
            "kling-v3",
            "kling-v3-omni",
            "kling-video-o1",
        ],
        "magi_2_video" => &["magi-2"],
        "seedream_5_0_pro" => &["doubao-seedream-5-0-pro-260628"],
        "seedream_5_0" => &["doubao-seedream-5-0-lite", "doubao-seedream-5.0-lite"],
        "seedream_4_5" => &["doubao-seedream-4-5", "doubao-seedream-4.5"],
        "seedream_4_0" => &["doubao-seedream-4-0", "doubao-seedream-4.0"],
        "gpt-image-2" => &["gpt-image-2", "gpt-image-2-pro", "gpt-image-2-2026-04-21"],
        "gemini-nano-banana-2.1" => &["gemini-nano-banana-2.1"],
        "doubao_tts_2_0" => &["seed-tts-2.0"],
        "doubao_tts_3_0" => &["doubao-seed-tts-3.0"],
        "doubao_seed_audio_1_0" => &["seed-audio-1.0"],
        "doubao_seed_audio_1_5" => &["doubao-seed-audio-1-5-261128"],
        "qwen_audio_tts_3_1" => &["qwen-audio-3.1-tts-flash", "qwen-audio-3.1-tts-plus"],
        "qwen_audio_gen_3_1_next" => &["qwen-audio-3.1-tts-next"],
        "claude_fable_5" => &["claude-fable-5", "claude-opus-4-8", "claude-opus-4-7"],
        "gpt_6_astra" => &[
            "gpt-6-astra",
            "gpt-5.6-sol",
            "gpt-5.6-luna",
            "gpt-5.6-terra",
            "gpt-5.5",
        ],
        "grok_4_6" => &["grok-4.6"],
        "detailx_video_sr" => &["ark-video-sr-standard", "ark-video-sr-pro"],
        "volc_video_enhance_std" => &["vve-sd", "volc_video_enhance_standard"],
        "volc_video_enhance" => &[
            "vve-pf",
            "vve-ft",
            "vve-gt",
            "volc_video_enhance_professional",
            "volc_video_enhance_fast",
            "volc_video_enhance_generative",
        ],
        "volc_subtitle_erase" => &[
            "vvs-er",
            "vvs-ep",
            "volc_video_subtitle_erase",
            "volc_video_subtitle_erase_pro",
        ],
        _ => &[],
    }
}

/// 规整方案的 `default_model_ids`：去首尾空白、去空项、按 ASCII 忽略大小写去重（保留首次录入大小写）。
fn normalize_scheme_default_model_ids(raw: Option<&serde_json::Value>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    let mut push_one = |s: &str| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            return;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(trimmed.to_string());
        }
    };
    match raw {
        Some(serde_json::Value::Array(arr)) => {
            for item in arr {
                if let Some(s) = item.as_str() {
                    push_one(s);
                }
            }
        }
        Some(serde_json::Value::String(text)) => {
            for part in text.split([',', '，', '\n', '\r']) {
                push_one(part);
            }
        }
        _ => {}
    }
    out
}

/// 创作中心2026：首次缺少 `default_model_ids` 字段时注入内置默认列表；已有字段（含管理员清空的 `[]`）仅做规整。
fn seed_pg2026_scheme_default_model_ids(s: &mut serde_json::Value) {
    let Some(obj) = s.as_object_mut() else {
        return;
    };
    let next = if let Some(existing) = obj.get("default_model_ids") {
        normalize_scheme_default_model_ids(Some(existing))
    } else {
        let id = obj.get("id").and_then(|v| v.as_str()).unwrap_or("");
        default_model_ids_for_pg2026_scheme(id)
            .iter()
            .map(|m| (*m).to_string())
            .collect()
    };
    obj.insert("default_model_ids".to_string(), json!(next));
}

/// 按方案 `default_model_ids` 与模型 `model_id` 完全匹配（忽略首尾空白与 ASCII 大小写）。
fn match_default_scheme_id_by_model_id<'a>(
    schemes: &'a [serde_json::Value],
    model_id: &str,
) -> Option<&'a str> {
    let target = model_id.trim();
    if target.is_empty() {
        return None;
    }
    for scheme in schemes {
        let Some(scheme_id) = scheme
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(ids) = scheme.get("default_model_ids").and_then(|v| v.as_array()) else {
            continue;
        };
        if ids
            .iter()
            .filter_map(|v| v.as_str())
            .any(|candidate| candidate.trim().eq_ignore_ascii_case(target))
        {
            return Some(scheme_id);
        }
    }
    None
}

struct ResolvedModelScheme<'a> {
    scheme_id: &'a str,
    auto_matched: bool,
    unbound: bool,
}

/// 创作中心2026 唯一方案解析入口：已持久绑定（遵循模型 MID）> 显式取消绑定 > 方案 `default_model_ids` 首次自动匹配 > 火山预设兜底。
fn resolve_pg2026_model_scheme<'a>(
    schemes: &'a [serde_json::Value],
    model_conf: &'a serde_json::Value,
    mid: &str,
    library_mid: Option<&str>,
    model_id: &str,
) -> ResolvedModelScheme<'a> {
    let saved_scheme = model_conf
        .get("scheme_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if !saved_scheme.is_empty() {
        if schemes
            .iter()
            .any(|s| s.get("id").and_then(|v| v.as_str()) == Some(saved_scheme))
        {
            return ResolvedModelScheme {
                scheme_id: saved_scheme,
                auto_matched: false,
                unbound: false,
            };
        }
        // 已绑定方案被删除时保持未绑定，避免被其他方案的默认模型 ID 静默改绑
        return ResolvedModelScheme {
            scheme_id: "",
            auto_matched: false,
            unbound: false,
        };
    }
    let scheme_unbound = model_conf
        .get("scheme_unbound")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if scheme_unbound {
        return ResolvedModelScheme {
            scheme_id: "",
            auto_matched: false,
            unbound: true,
        };
    }
    if let Some(matched) = match_default_scheme_id_by_model_id(schemes, model_id) {
        return ResolvedModelScheme {
            scheme_id: matched,
            auto_matched: true,
            unbound: false,
        };
    }
    if let Some(volc) =
        volc_video_enhance_seed::default_scheme_id_for_volc_model(mid, library_mid, model_id)
    {
        return ResolvedModelScheme {
            scheme_id: volc,
            auto_matched: true,
            unbound: false,
        };
    }
    ResolvedModelScheme {
        scheme_id: "",
        auto_matched: false,
        unbound: false,
    }
}

/// 解析方案页面排序值（i64，缺省 0，数值越大越靠前）。
fn parse_scheme_sort_order(raw: Option<&serde_json::Value>) -> i64 {
    match raw {
        Some(serde_json::Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|u| i64::try_from(u).ok()))
            .or_else(|| n.as_f64().map(|f| f.round() as i64))
            .unwrap_or(0),
        Some(serde_json::Value::String(s)) => s.trim().parse::<i64>().unwrap_or(0),
        _ => 0,
    }
}

fn non_empty_trimmed_str(raw: Option<&serde_json::Value>) -> Option<String> {
    raw.and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// 比较两条方案在忽略时间字段（created_at / updated_at）后的内容是否一致，避免单条改动波及未修改方案的最后修改时间。
fn scheme_content_equal_ignoring_timestamps(
    a: &serde_json::Value,
    b: &serde_json::Value,
) -> bool {
    let (Some(ao), Some(bo)) = (a.as_object(), b.as_object()) else {
        return a == b;
    };
    let is_meta = |k: &str| matches!(k, "created_at" | "updated_at");
    let a_count = ao.keys().filter(|k| !is_meta(k)).count();
    let b_count = bo.keys().filter(|k| !is_meta(k)).count();
    if a_count != b_count {
        return false;
    }
    ao.iter()
        .filter(|(k, _)| !is_meta(k))
        .all(|(k, v)| bo.get(k) == Some(v))
}

/// 补齐方案的 `sort_order`（i64）以及历史无单条时间字段时的回退 `created_at` / `updated_at`。
fn ensure_scheme_sort_and_fallback_timestamps(
    schemes: &mut [serde_json::Value],
    fallback_created: Option<&str>,
    fallback_updated: Option<&str>,
) {
    for s in schemes.iter_mut() {
        let Some(obj) = s.as_object_mut() else {
            continue;
        };
        obj.remove("_origIdx");
        let sort_order = parse_scheme_sort_order(obj.get("sort_order"));
        obj.insert("sort_order".to_string(), json!(sort_order));
        if non_empty_trimmed_str(obj.get("created_at")).is_none() {
            if let Some(ts) = fallback_created {
                obj.insert("created_at".to_string(), json!(ts));
            }
        }
        if non_empty_trimmed_str(obj.get("updated_at")).is_none() {
            if let Some(ts) = fallback_updated.or(fallback_created) {
                obj.insert("updated_at".to_string(), json!(ts));
            }
        }
    }
}

/// 保存方案时按 ID 对比变更：仅实际改动的方案刷新 `updated_at`，新建方案同时写入 `created_at` / `updated_at`。
fn apply_scheme_sort_and_timestamps_on_save(
    next_schemes: &mut [serde_json::Value],
    prev_schemes: &[serde_json::Value],
    now_utc: &str,
) {
    let prev_by_id: HashMap<&str, &serde_json::Value> = prev_schemes
        .iter()
        .filter_map(|s| {
            let id = s.get("id").and_then(|v| v.as_str()).map(str::trim)?;
            if id.is_empty() {
                None
            } else {
                Some((id, s))
            }
        })
        .collect();

    for s in next_schemes.iter_mut() {
        let Some(obj) = s.as_object_mut() else {
            continue;
        };
        obj.remove("_origIdx");
        let sort_order = parse_scheme_sort_order(obj.get("sort_order"));
        obj.insert("sort_order".to_string(), json!(sort_order));
        let id = obj
            .get("id")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .unwrap_or("");
        let prev = if id.is_empty() {
            None
        } else {
            prev_by_id.get(id).copied()
        };
        let (created_at, updated_at) = if let Some(prev_val) = prev {
            let created = non_empty_trimmed_str(prev_val.get("created_at"))
                .or_else(|| non_empty_trimmed_str(obj.get("created_at")))
                .unwrap_or_else(|| now_utc.to_string());
            let unchanged = scheme_content_equal_ignoring_timestamps(
                prev_val,
                &serde_json::Value::Object(obj.clone()),
            );
            let updated = if unchanged {
                non_empty_trimmed_str(prev_val.get("updated_at"))
                    .or_else(|| non_empty_trimmed_str(obj.get("updated_at")))
                    .unwrap_or_else(|| created.clone())
            } else {
                now_utc.to_string()
            };
            (created, updated)
        } else {
            let created = non_empty_trimmed_str(obj.get("created_at"))
                .unwrap_or_else(|| now_utc.to_string());
            (created, now_utc.to_string())
        };
        obj.insert("created_at".to_string(), json!(created_at));
        obj.insert("updated_at".to_string(), json!(updated_at));
    }
}

async fn load_pg_schemes_row_timestamps(
    state: &AppState,
    plugin_name: &str,
) -> (Option<String>, Option<String>) {
    let row: Option<(Option<String>, Option<String>)> = sqlx::query_as(&state.db.format_query(
        "SELECT CAST(created_at AS TEXT), CAST(updated_at AS TEXT) \
         FROM plugin_configs WHERE plugin_name = ? AND config_key = 'pg_schemes' LIMIT 1",
    ))
    .bind(plugin_name)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    match row {
        Some((c, u)) => (
            c.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            u.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        ),
        None => (None, None),
    }
}

/// 创作中心2026：视频方案 IO 去掉参考文件/网页链接/源视频，首帧改名为图生视频；OpenAI / Seedance 2.0 / 万相 3.0 视频方案去掉反向提示词
fn sanitize_pg2026_video_scheme_io(s: &mut serde_json::Value) {
    if s.get("type").and_then(|v| v.as_str()) != Some("video") {
        return;
    }
    let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let is_no_negative_prompt = id == "openai_video"
        || seedance2_seed::is_seedance2_scheme_id(id)
        || dashscope_video_seed::is_wan3_family_scheme_id(id)
        || id == happywan_video_seed::HAPPYWAN_SCHEME_ID
        || id == magi2_video_seed::MAGI2_VIDEO_SCHEME_ID;
    let Some(inputs) = s.get_mut("inputs").and_then(|v| v.as_array_mut()) else {
        return;
    };
    inputs.retain(|p| {
        let key = p.get("key").and_then(|v| v.as_str());
        let bind_key = p.get("bind_key").and_then(|v| v.as_str());
        if is_no_negative_prompt
            && (key == Some("negative_prompt") || bind_key == Some("negative_prompt"))
        {
            return false;
        }
        !matches!(
            key,
            Some("reference_file") | Some("webpage_link") | Some("source_video")
        )
    });
    for p in inputs.iter_mut() {
        if p.get("key").and_then(|v| v.as_str()) == Some("start_frame") {
            if let Some(obj) = p.as_object_mut() {
                obj.insert("label".into(), json!("图生视频"));
            }
        }
    }
}

fn get_default_schemes_for(plugin_name: &str) -> Vec<serde_json::Value> {
    let mut schemes = get_default_schemes();
    if plugin_name == "playground_2026" {
        schemes.retain(|s| {
            !matches!(
                s.get("id").and_then(|v| v.as_str()),
                Some("seedance1.5pro" | "chat_standard" | "chat_creative" | "chat_precise")
            )
        });
        minimax_h3_seed::seed_minimax_h3_scheme(&mut schemes);
        dashscope_video_seed::seed_dashscope_video_wan3(&mut schemes);
        dashscope_video_seed::seed_wan3_scheme(&mut schemes);
        happywan_video_seed::seed_happywan_video_scheme(&mut schemes);
        seedance2_seed::seed_seedance2_scheme(&mut schemes);
        seedance2_seed::seed_seedance25_scheme(&mut schemes);
        quick_bar_seed::seed_imagine_quick_bar_schemes(&mut schemes);
        seedream_5_0_pro_seed::seed_seedream_5_0_pro_scheme(&mut schemes);
        seedream_5_0_pro_seed::seed_seedream_official_image_special(&mut schemes);
        seedream_5_0_pro_seed::strip_seedream_scheme_size_params(&mut schemes);
        seedream_5_0_pro_seed::seed_seedream_output_format_radio(&mut schemes);
        gpt_image_2_seed::seed_gpt_image_2_scheme(&mut schemes);
        gemini_nano_banana_21_seed::seed_gemini_nano_banana_21_scheme(&mut schemes);
        viduq4_preview_seed::seed_viduq4_preview_scheme(&mut schemes);
        viduq3_seed::seed_viduq3_schemes(&mut schemes);
        #[cfg(feature = "commercial_plugins")]
        detailx_video_sr_seed::seed_detailx_video_sr_scheme(&mut schemes);
        volc_video_enhance_seed::seed_volc_video_enhance_schemes(&mut schemes);
        kling4_video_seed::seed_kling4_video_scheme(&mut schemes);
        magi2_video_seed::seed_magi2_video_scheme(&mut schemes);
        doubao_tts_2_seed::seed_doubao_tts_2_scheme(&mut schemes);
        doubao_tts_3_seed::seed_doubao_tts_3_scheme(&mut schemes);
        doubao_seed_audio_1_seed::seed_doubao_seed_audio_1_scheme(&mut schemes);
        doubao_seed_audio_1_5_seed::seed_doubao_seed_audio_1_5_scheme(&mut schemes);
        qwen_audio_3_1_seed::seed_qwen_audio_3_1_schemes(&mut schemes);
        doubao_seed_evolving_seed::seed_doubao_seed_evolving_scheme(&mut schemes);
        glm_deepseek_chat_seed::seed_glm_deepseek_chat_schemes(&mut schemes);
        claude_fable_chat_seed::seed_claude_fable_chat_scheme(&mut schemes);
        gpt_6_astra_chat_seed::seed_gpt_6_astra_chat_scheme(&mut schemes);
        grok_4_6_chat_seed::seed_grok_4_6_chat_scheme(&mut schemes);
        duration_slider_seed::seed_video_duration_sliders(&mut schemes);
        for s in &mut schemes {
            sanitize_pg2026_video_scheme_io(s);
            seed_pg2026_scheme_default_model_ids(s);
            #[cfg(feature = "commercial_plugins")]
            crate::api::plugins::playground_2026::prompt_optimize::seed_scheme_prompt_optimize(s);
            super::voice_library::seed_scheme_voice_library(s);
        }
    }
    schemes
}

/// 创作中心2026：保持管理员已保存的参数顺序与自定义配置，种子新增 key 追加至末尾。
fn merge_saved_scheme_params(
    seed: &serde_json::Value,
    saved: &serde_json::Value,
) -> serde_json::Value {
    let Some(seed_arr) = seed.as_array() else {
        return saved.clone();
    };
    let saved_arr = saved.as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    if saved_arr.is_empty() {
        return seed.clone();
    }
    let mut used = HashSet::<String>::new();
    let mut out = Vec::with_capacity(saved_arr.len() + seed_arr.len());
    for p in saved_arr {
        let key = p.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if !key.is_empty() {
            used.insert(key.to_string());
        }
        let mut item = p.clone();
        if item.get("option_labels").is_none() {
            if let Some(seed_p) = seed_arr
                .iter()
                .find(|sp| sp.get("key").and_then(|v| v.as_str()) == Some(key))
            {
                if let Some(labels) = seed_p.get("option_labels") {
                    item["option_labels"] = labels.clone();
                }
            }
        }
        out.push(item);
    }
    for p in seed_arr {
        let key = p.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if !key.is_empty() && !used.contains(key) {
            used.insert(key.to_string());
            out.push(p.clone());
        }
    }
    serde_json::Value::Array(out)
}

/// 方案固定字段：最大参考图数量（与 name / description 同级）
/// 缺省：Gemini 图生 14；MiniMax H3 9；dashscope_video / Seedream 5.0 Pro 10；对话 0；其余图/视频 7
fn ensure_scheme_max_reference_images(s: &mut serde_json::Value) {
    if s.get("max_reference_images").is_some() {
        return;
    }
    let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let ty = s.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let n = if id == "gemini_flash_image" {
        14
    } else if id == minimax_h3_seed::MINIMAX_H3_SCHEME_ID {
        9
    } else if id == dashscope_video_seed::DASHSCOPE_VIDEO_SCHEME_ID
        || id == dashscope_video_seed::WAN3_SCHEME_ID
        || id == seedream_5_0_pro_seed::SEEDREAM_5_0_PRO_SCHEME_ID
    {
        10
    } else if {
        #[cfg(feature = "commercial_plugins")]
        let is_detailx = id == detailx_video_sr_seed::DETAILX_VIDEO_SR_SCHEME_ID;
        #[cfg(not(feature = "commercial_plugins"))]
        let is_detailx = false;
        is_detailx
            || volc_video_enhance_seed::is_volc_video_enhance_scheme_id(id)
            || ty == "chat"
            || ty == "audio"
    } {
        0
    } else {
        7
    };
    if let Some(obj) = s.as_object_mut() {
        obj.insert("max_reference_images".into(), json!(n));
    }
}

/// 图片方案默认工作流 IO（对齐前端 schemeIo.ts defaultImageSchemeIo）
fn default_image_scheme_io() -> serde_json::Value {
    json!({
        "inputs": [
            {
                "key": "prompt",
                "label": "提示词",
                "enabled": true,
                "modality": "text",
                "handle_prefix": "Prompt",
                "bind_key": "prompt",
                "accepts": ["prompt"],
                "required": true,
                "max": 1
            },
            {
                "key": "reference_images",
                "label": "参考图",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Reference Image",
                "bind_key": "image_urls",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 7,
                "expandable": true,
                "default_count": 1
            }
        ],
        "outputs": [
            {
                "key": "images",
                "label": "图片列表",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Image",
                "result_key": "image_url",
                "max": 1
            }
        ]
    })
}

/// OpenAI 兼容视频方案工作流 IO：文生视频 + 图生视频（首帧），无反向提示词
fn openai_video_scheme_io() -> serde_json::Value {
    json!({
        "inputs": [
            {
                "key": "prompt",
                "label": "提示词",
                "enabled": true,
                "modality": "text",
                "handle_prefix": "Prompt",
                "bind_key": "prompt",
                "accepts": ["prompt"],
                "required": true,
                "max": 1
            },
            {
                "key": "start_frame",
                "label": "图生视频",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Start Frame",
                "bind_key": "image_url",
                "accepts": ["asset", "ai_image", "preview", "director"],
                "accept_asset_kinds": ["image"],
                "max": 1
            }
        ],
        "outputs": [
            {
                "key": "video",
                "label": "视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "result_key": "video_url",
                "max": 1
            }
        ]
    })
}

/// 视频方案默认工作流 IO（对齐前端 defaultVideoSchemeIo）
fn default_video_scheme_io() -> serde_json::Value {
    json!({
        "inputs": [
            {
                "key": "prompt",
                "label": "提示词",
                "enabled": true,
                "modality": "text",
                "handle_prefix": "Prompt",
                "bind_key": "prompt",
                "accepts": ["prompt"],
                "required": true,
                "max": 1
            },
            {
                "key": "negative_prompt",
                "label": "反向提示词",
                "enabled": true,
                "modality": "text",
                "handle_prefix": "Negative Prompt",
                "bind_key": "negative_prompt",
                "accepts": ["prompt"],
                "max": 1
            }
        ],
        "outputs": [
            {
                "key": "video",
                "label": "视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "result_key": "video_url",
                "max": 1
            }
        ]
    })
}

/// 首尾帧视频方案 IO（对齐前端 video_start_end 模板）
fn start_end_video_scheme_io() -> serde_json::Value {
    json!({
        "inputs": [
            {
                "key": "prompt",
                "label": "提示词",
                "enabled": true,
                "modality": "text",
                "handle_prefix": "Prompt",
                "bind_key": "prompt",
                "accepts": ["prompt"],
                "required": true,
                "max": 1
            },
            {
                "key": "start_frame",
                "label": "首帧",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Start Frame",
                "bind_key": "image_url",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 1
            },
            {
                "key": "end_frame",
                "label": "尾帧",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "End Frame",
                "bind_key": "end_image_url",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 1
            }
        ],
        "outputs": [
            {
                "key": "video",
                "label": "视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "result_key": "video_url",
                "max": 1
            }
        ]
    })
}

/// Seedance / 多模态视频方案 IO（对齐前端 multimodalVideoSchemeIo）
fn multimodal_video_scheme_io() -> serde_json::Value {
    json!({
        "inputs": [
            {
                "key": "prompt",
                "label": "提示词",
                "enabled": true,
                "modality": "text",
                "handle_prefix": "Prompt",
                "bind_key": "prompt",
                "accepts": ["prompt"],
                "required": true,
                "max": 1
            },
            {
                "key": "reference_images",
                "label": "参考图",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Reference Images",
                "bind_key": "image_urls",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 9,
                "expandable": true,
                "default_count": 1
            },
            {
                "key": "reference_videos",
                "label": "参考视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Reference Videos",
                "bind_key": "video_urls",
                "accepts": ["asset", "ai_video", "preview"],
                "accept_asset_kinds": ["video"],
                "max": 3,
                "expandable": true,
                "default_count": 1
            },
            {
                "key": "reference_audio",
                "label": "参考音频",
                "enabled": true,
                "modality": "audio",
                "handle_prefix": "Reference Audio",
                "bind_key": "audio_urls",
                "accepts": ["asset"],
                "accept_asset_kinds": ["audio"],
                "max": 3,
                "expandable": true,
                "default_count": 1
            }
        ],
        "outputs": [
            {
                "key": "video",
                "label": "视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "result_key": "video_url",
                "max": 1
            }
        ]
    })
}

fn scheme_io_arrays_missing_or_empty(s: &serde_json::Value, field: &str) -> bool {
    match s.get(field) {
        None => true,
        Some(v) => v.as_array().map(|a| a.is_empty()).unwrap_or(true),
    }
}

fn apply_reference_images_max_from_scheme(io: &mut serde_json::Value, max_ref: &serde_json::Value) {
    let Some(inputs) = io.get_mut("inputs").and_then(|v| v.as_array_mut()) else {
        return;
    };
    for port in inputs {
        if port.get("key").and_then(|v| v.as_str()) == Some("reference_images") {
            if let Some(obj) = port.as_object_mut() {
                obj.insert("max".into(), max_ref.clone());
            }
        }
    }
}

/// 若方案缺少 inputs/outputs（或为空数组），按类型填充默认工作流 IO
fn ensure_scheme_io(s: &mut serde_json::Value, plugin_name: &str) {
    let fill_inputs = scheme_io_arrays_missing_or_empty(s, "inputs");
    let fill_outputs = scheme_io_arrays_missing_or_empty(s, "outputs");
    if !fill_inputs && !fill_outputs {
        return;
    }

    let ty = s.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let mut io = match ty {
        "image" => default_image_scheme_io(),
        "video" => {
            if id == "seedance1.5pro" || id == "kling_video" {
                start_end_video_scheme_io()
            } else if id == kling4_video_seed::KLING4_VIDEO_SCHEME_ID {
                kling4_video_seed::kling4_video_scheme_io()
            } else if id == magi2_video_seed::MAGI2_VIDEO_SCHEME_ID {
                magi2_video_seed::magi2_video_scheme_io()
            } else if id == happywan_video_seed::HAPPYWAN_SCHEME_ID {
                happywan_video_seed::happywan_video_scheme_io()
            } else if id == minimax_h3_seed::MINIMAX_H3_SCHEME_ID {
                minimax_h3_seed::minimax_h3_video_scheme_io()
            } else if plugin_name == "playground_2026" && id == seedance2_seed::SEEDANCE25_SCHEME_ID
            {
                seedance2_seed::seedance25_video_scheme_io()
            } else if plugin_name == "playground_2026" && id == seedance2_seed::SEEDANCE2_SCHEME_ID
            {
                seedance2_seed::seedance2_video_scheme_io()
            } else if plugin_name == "playground_2026" && id == dashscope_video_seed::WAN3_SCHEME_ID
            {
                dashscope_video_seed::dashscope_video_wan3_scheme_io()
            } else if id == "wan3.0" || id == "seedance2.0" || id.contains("seedance") {
                multimodal_video_scheme_io()
            } else if id == "openai_video" {
                openai_video_scheme_io()
            } else {
                default_video_scheme_io()
            }
        }
        "media_tool" => {
            #[cfg(feature = "commercial_plugins")]
            if id == detailx_video_sr_seed::DETAILX_VIDEO_SR_SCHEME_ID {
                detailx_video_sr_seed::detailx_video_sr_scheme_io()
            } else if volc_video_enhance_seed::is_volc_video_enhance_scheme_id(id) {
                volc_video_enhance_seed::volc_video_enhance_scheme_io()
            } else {
                return;
            }
            #[cfg(not(feature = "commercial_plugins"))]
            if volc_video_enhance_seed::is_volc_video_enhance_scheme_id(id) {
                volc_video_enhance_seed::volc_video_enhance_scheme_io()
            } else {
                return;
            }
        }
        "audio" => doubao_tts_2_seed::doubao_tts_2_scheme_io(),
        "chat" if plugin_name == "playground_2026" => {
            if glm_deepseek_chat_seed::is_thinking_on_chat_scheme_id(id)
                || gpt_6_astra_chat_seed::is_gpt_6_astra_scheme_id(id)
            {
                doubao_seed_evolving_seed::doubao_chat_scheme_io()
            } else {
                doubao_seed_evolving_seed::default_chat_scheme_io()
            }
        }
        _ => return,
    };

    if matches!(ty, "image" | "video") {
        if let Some(max_ref) = s.get("max_reference_images") {
            apply_reference_images_max_from_scheme(&mut io, max_ref);
        }
    }

    if let Some(obj) = s.as_object_mut() {
        if fill_inputs {
            if let Some(inputs) = io.get("inputs").cloned() {
                obj.insert("inputs".into(), inputs);
            }
        }
        if fill_outputs {
            if let Some(outputs) = io.get("outputs").cloned() {
                obj.insert("outputs".into(), outputs);
            }
        }
    }
}

/// 从已加载的插件配置解析方案列表（优先使用 DB 存储，DB 为空时 fallback 到内置默认）
/// 同时自动合并新增的内置系统方案（is_system=true），确保新增种子方案无需手动操作即可出现
fn load_schemes_from_configs(
    configs: &HashMap<String, String>,
    plugin_name: &str,
) -> Vec<serde_json::Value> {
    if let Some(schemes_str) = configs.get("pg_schemes") {
        if let Ok(mut schemes) = serde_json::from_str::<Vec<serde_json::Value>>(schemes_str) {
            if !schemes.is_empty() {
                // 自动合并新增的内置方案，并清理已废弃的系统方案
                let defaults = get_default_schemes_for(plugin_name);
                let default_ids: std::collections::HashSet<String> = defaults
                    .iter()
                    .filter_map(|d| d.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                    .collect();

                // 移除在数据库中但已从代码默认配置中移除的系统方案
                schemes.retain(|s| {
                    let id = s.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if plugin_name == "playground_2026"
                        && matches!(
                            id,
                            "chat_standard" | "chat_creative" | "chat_precise"
                        )
                    {
                        return false;
                    }
                    if s.get("is_system")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                        && !id.is_empty()
                    {
                        return default_ids.contains(id);
                    }
                    true
                });

                let existing_ids: std::collections::HashSet<String> = schemes
                    .iter()
                    .filter_map(|s| s.get("id").and_then(|v| v.as_str()).map(|s| s.to_string()))
                    .collect();
                for d in defaults {
                    if let Some(id) = d.get("id").and_then(|v| v.as_str()) {
                        if d.get("is_system")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false)
                        {
                            if !existing_ids.contains(id) {
                                schemes.push(d);
                            } else {
                                // 替换为最新的系统内置方案以同步参数配置；
                                // 保留管理员已配置的 IO 与 max_reference_images
                                if let Some(pos) = schemes
                                    .iter()
                                    .position(|s| s.get("id").and_then(|v| v.as_str()) == Some(id))
                                {
                                    let saved = schemes[pos].clone();
                                    let saved_max = saved.get("max_reference_images").cloned();
                                    let saved_inputs = saved.get("inputs").cloned();
                                    let saved_outputs = saved.get("outputs").cloned();
                                    let saved_params = saved.get("params").cloned();
                                    let migrate_dashscope_io = plugin_name == "playground_2026"
                                        && id == dashscope_video_seed::DASHSCOPE_VIDEO_SCHEME_ID
                                        && dashscope_video_seed::saved_io_is_legacy_text_only(
                                            &saved,
                                        );
                                    let migrate_wan3_io = plugin_name == "playground_2026"
                                        && id == dashscope_video_seed::WAN3_SCHEME_ID
                                        && dashscope_video_seed::saved_io_needs_wan3_omni_seed(
                                            &saved,
                                        );
                                    let migrate_seedance2_io = plugin_name == "playground_2026"
                                        && id == seedance2_seed::SEEDANCE2_SCHEME_ID
                                        && seedance2_seed::saved_io_is_legacy_multimodal_only(
                                            &saved,
                                        );
                                    let migrate_io = migrate_dashscope_io
                                        || migrate_wan3_io
                                        || migrate_seedance2_io;
                                    let strip_doubao_thinking =
                                        glm_deepseek_chat_seed::is_thinking_on_chat_scheme_id(id);
                                    let mut merged = d;
                                    if plugin_name == "playground_2026" {
                                        // 库内字段（含 IO、image_special_params）为准；params 按 key 合并，种子只补新项
                                        if let (Some(saved_obj), Some(merged_obj)) =
                                            (saved.as_object(), merged.as_object_mut())
                                        {
                                            for (k, v) in saved_obj {
                                                if k == "params" {
                                                    continue;
                                                }
                                                if migrate_io
                                                    && matches!(
                                                        k.as_str(),
                                                        "inputs"
                                                            | "outputs"
                                                            | "max_reference_images"
                                                    )
                                                {
                                                    continue;
                                                }
                                                merged_obj.insert(k.clone(), v.clone());
                                            }
                                        }
                                        if let Some(saved_params) = saved_params.as_ref() {
                                            let seed_params = merged
                                                .get("params")
                                                .cloned()
                                                .unwrap_or_else(|| json!([]));
                                            merged["params"] = merge_saved_scheme_params(
                                                &seed_params,
                                                saved_params,
                                            );
                                            if let Some(merged_params) = merged.get_mut("params") {
                                                quick_bar_seed::overlay_saved_quick_flags(
                                                    saved_params,
                                                    merged_params,
                                                );
                                            }
                                        }
                                        if strip_doubao_thinking {
                                            doubao_seed_evolving_seed::strip_legacy_thinking_param(
                                                &mut merged,
                                            );
                                        }
                                    } else if let Some(obj) = merged.as_object_mut() {
                                        if let Some(v) = saved_max {
                                            obj.insert("max_reference_images".into(), v);
                                        }
                                        if let Some(v) = saved_inputs {
                                            if v.as_array().map(|a| !a.is_empty()).unwrap_or(false)
                                            {
                                                obj.insert("inputs".into(), v);
                                            }
                                        }
                                        if let Some(v) = saved_outputs {
                                            if v.as_array().map(|a| !a.is_empty()).unwrap_or(false)
                                            {
                                                obj.insert("outputs".into(), v);
                                            }
                                        }
                                    }
                                    ensure_scheme_max_reference_images(&mut merged);
                                    ensure_scheme_io(&mut merged, plugin_name);
                                    schemes[pos] = merged;
                                }
                            }
                        }
                    }
                }
                for s in &mut schemes {
                    ensure_scheme_max_reference_images(s);
                    ensure_scheme_io(s, plugin_name);
                    if plugin_name == "playground_2026" {
                        if s.get("id")
                            .and_then(|v| v.as_str())
                            .is_some_and(dashscope_video_seed::is_wan3_family_scheme_id)
                        {
                            dashscope_video_seed::sanitize_wan3_saved_io(s);
                        }
                        if seedance2_seed::is_seedance2_scheme_id(
                            s.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                        ) {
                            seedance2_seed::sanitize_seedance2_saved_io(s);
                        }
                        if s.get("id").and_then(|v| v.as_str())
                            == Some(minimax_h3_seed::MINIMAX_H3_SCHEME_ID)
                        {
                            minimax_h3_seed::sanitize_minimax_h3_saved_io(s);
                        }
                    }
                }
                if plugin_name == "playground_2026" {
                    seedream_5_0_pro_seed::strip_seedream_scheme_size_params(&mut schemes);
                    seedream_5_0_pro_seed::seed_seedream_official_image_special(&mut schemes);
                    seedream_5_0_pro_seed::seed_seedream_output_format_radio(&mut schemes);
                    gpt_image_2_seed::seed_gpt_image_2_scheme(&mut schemes);
                    gemini_nano_banana_21_seed::seed_gemini_nano_banana_21_scheme(&mut schemes);
                    viduq4_preview_seed::seed_viduq4_preview_scheme(&mut schemes);
                    viduq3_seed::seed_viduq3_schemes(&mut schemes);
                    #[cfg(feature = "commercial_plugins")]
                    detailx_video_sr_seed::seed_detailx_video_sr_scheme(&mut schemes);
                    volc_video_enhance_seed::seed_volc_video_enhance_schemes(&mut schemes);
                    kling4_video_seed::seed_kling4_video_scheme(&mut schemes);
                    magi2_video_seed::seed_magi2_video_scheme(&mut schemes);
                    happywan_video_seed::seed_happywan_video_scheme(&mut schemes);
                    duration_slider_seed::normalize_saved_video_duration_params(&mut schemes);
                    for s in &mut schemes {
                        sanitize_pg2026_video_scheme_io(s);
                        seed_pg2026_scheme_default_model_ids(s);
                        #[cfg(feature = "commercial_plugins")]
                        crate::api::plugins::playground_2026::prompt_optimize::seed_scheme_prompt_optimize(s);
                        super::voice_library::seed_scheme_voice_library(s);
                    }
                }
                return schemes;
            }
        }
    }
    // DB 中没有或解析失败，返回内置默认
    get_default_schemes_for(plugin_name)
}

async fn filter_disabled_commercial_schemes(state: &AppState, schemes: &mut Vec<serde_json::Value>) {
    let show_detailx = {
        #[cfg(feature = "commercial_plugins")]
        {
            is_plugin_enabled(
                state,
                crate::api::plugins::commercial_preset_models::PLUGIN_NAME,
            )
            .await
        }
        #[cfg(not(feature = "commercial_plugins"))]
        {
            let _ = state;
            false
        }
    };
    if !show_detailx {
        schemes.retain(|s| s.get("id").and_then(|v| v.as_str()) != Some("detailx_video_sr"));
    }
}

async fn load_schemes_from_db(state: &AppState, plugin_name: &str) -> Vec<serde_json::Value> {
    let configs = load_plugin_configs(state, plugin_name)
        .await
        .unwrap_or_default();
    let mut schemes = load_schemes_from_configs(&configs, plugin_name);
    filter_disabled_commercial_schemes(state, &mut schemes).await;
    schemes
}

/// 每个模型的体验配置（启用状态 + 绑定方案）
#[derive(Deserialize)]
pub(crate) struct PlaygroundModelConfig {
    pub id: i64,
    #[serde(default)]
    pub mid: Option<String>,
    pub enabled: bool,
    pub scheme_id: Option<String>,
    /// 仅 playground_2026：管理员显式取消绑定，阻止按方案 default_model_ids 自动匹配
    #[serde(default)]
    pub scheme_unbound: Option<bool>,
    pub param_overrides: Option<serde_json::Value>,
    pub io_overrides: Option<serde_json::Value>,
    pub sort_order: Option<i64>,
    /// 仅 playground_2026：兼容旧客户端；优先使用 feature_attributes
    #[serde(default)]
    pub feature_keys: Option<Vec<String>>,
    /// 仅 playground_2026：站点模型二级功能属性（与模型管理同步）
    #[serde(default)]
    pub feature_attributes: Option<Vec<String>>,
    /// 仅 playground_2026：图片专用参数（模型级，覆盖方案）
    #[serde(default)]
    pub image_special_params: Option<serde_json::Value>,
    /// 仅 playground_2026：优化指令覆写（null=继承方案）
    #[serde(default)]
    pub prompt_optimize: Option<serde_json::Value>,
    /// 仅 playground_2026：音频音色库覆写（null=继承方案）
    #[serde(default)]
    pub voice_library: Option<serde_json::Value>,
    /// 仅 playground_2026 聊天：输入协议预设 ID
    #[serde(default)]
    pub input_protocol: Option<String>,
    /// 仅 playground_2026 聊天：思考预设 ID
    #[serde(default)]
    pub thinking_profile: Option<String>,
    /// 仅 playground_2026：临时存储（开启后按模型配置的保留分钟数自动物理销毁，默认 30 分钟）
    #[serde(default)]
    pub temp_storage_enabled: Option<bool>,
    /// 仅 playground_2026：临时存储保留时长（分钟，默认 30，范围 1~43200）
    #[serde(default)]
    pub temp_storage_minutes: Option<i64>,
    /// 仅 playground_2026：同步模型广场展示状态
    #[serde(default)]
    pub mp_enabled: Option<bool>,
    /// 仅 playground_2026：同步模型广场等级可见性配置
    #[serde(
        default,
        deserialize_with = "super::marketplace_visibility::deserialize_opt_vec_i64_flexible"
    )]
    pub mp_level_ids: Option<Vec<i64>>,
    /// 仅 playground_2026：同步模型广场等级权限模式（exclude / include）
    #[serde(default)]
    pub mp_level_mode: Option<String>,
    /// 仅 playground_2026：创作中心模型可见用户组 ID 白名单（空=全部开放）
    #[serde(
        default,
        deserialize_with = "super::marketplace_visibility::deserialize_opt_vec_i64_flexible"
    )]
    pub visible_level_ids: Option<Vec<i64>>,
    /// 仅 playground_2026：创作中心模型可见用户 UID 白名单（空=全部开放）
    #[serde(default)]
    pub visible_user_uids: Option<Vec<String>>,
    /// 仅 playground_2026：创作中心独立展示模式（follow_marketplace=跟随模型广场[默认] / show=单独展示 / hide=单独不展示）
    #[serde(default)]
    pub display_mode: Option<String>,
}

pub(crate) const DEFAULT_TEMP_STORAGE_MINUTES: i64 = 30;
const MIN_TEMP_STORAGE_MINUTES: i64 = 1;
const MAX_TEMP_STORAGE_MINUTES: i64 = 43_200; // 30 天

pub(crate) fn sanitize_temp_storage_minutes(raw: Option<i64>) -> i64 {
    raw.filter(|&n| n >= MIN_TEMP_STORAGE_MINUTES)
        .map(|n| n.min(MAX_TEMP_STORAGE_MINUTES))
        .unwrap_or(DEFAULT_TEMP_STORAGE_MINUTES)
}

fn default_true() -> bool {
    true
}

#[derive(serde::Deserialize, serde::Serialize, Clone)]
pub(crate) struct AdvancedNodesConfig {
    pub enabled: bool,
    pub preview_enabled: bool,
    pub volc_enhance_enabled: bool,
    #[serde(default)]
    pub director_enabled: bool,
    #[serde(default)]
    pub presets_enabled: bool,
    pub prompt_enabled: bool,
    pub ai_video_enabled: bool,
    #[serde(default = "default_true")]
    pub ai_super_reality_enabled: bool,
    pub ai_image_enabled: bool,
    #[serde(default = "default_true")]
    pub ai_audio_enabled: bool,
    #[serde(default = "default_true")]
    pub asset_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_node_shortcuts_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_move_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_section_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_auto_layout_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_shortcuts_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_ai_image_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_ai_video_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_ai_super_reality_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_prompt_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_asset_enabled: bool,
    #[serde(default = "default_true")]
    pub opbar_director_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_dag_run_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_template_io_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_rail_nodes_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_rail_assets_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_canvas_settings_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_minimap_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_multi_toolbar_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_guide_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_blank_canvas_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_ai_image_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_ai_video_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_ai_super_reality_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_prompt_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_asset_enabled: bool,
    #[serde(default = "default_true")]
    pub ui_empty_director_enabled: bool,
    pub agent_enabled: bool,
    pub agent_mode_enabled: Option<bool>,
    pub agent_video_mode: Option<String>,
    pub agent_welcome_title: Option<String>,
    pub agent_welcome_desc: Option<String>,
    pub agent_preset_prompts: Option<serde_json::Value>,
    pub agent_system_prompt: Option<String>,
    pub agent_chat_models: Option<Vec<String>>,
    pub unified_limit_enabled: Option<bool>,
    pub unified_limit_value: Option<i64>,
    pub preview_limit: Option<i64>,
    pub prompt_limit: Option<i64>,
    pub ai_video_limit: Option<i64>,
    pub ai_image_limit: Option<i64>,
    pub agent_limit: Option<i64>,
    pub volc_enhance_limit: Option<i64>,
    pub instance_limit: Option<i64>,
}

/// 填充创作中心 2026 工作流节点、底部工具栏与界面配置开关（管理端与公开配置单一事实来源）
fn populate_pg2026_workflow_flags(
    configs: &std::collections::HashMap<String, String>,
    advanced_nodes: &mut serde_json::Value,
) {
    let bool_default_true = |key: &str| configs.get(key).map(|s| s != "false").unwrap_or(true);
    let bool_default_false = |key: &str| configs.get(key).map(|s| s == "true").unwrap_or(false);
    // 画布节点功能
    advanced_nodes["director_enabled"] = json!(bool_default_false("pg_advanced_node_director_enabled"));
    advanced_nodes["ai_super_reality_enabled"] = json!(bool_default_true("pg_advanced_node_ai_super_reality_enabled"));
    advanced_nodes["ai_audio_enabled"] = json!(bool_default_true("pg_advanced_node_ai_audio_enabled"));
    advanced_nodes["asset_enabled"] = json!(bool_default_true("pg_advanced_node_asset_enabled"));
    // 底部工具栏控制
    advanced_nodes["opbar_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_enabled"));
    advanced_nodes["opbar_node_shortcuts_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_node_shortcuts_enabled"));
    advanced_nodes["opbar_move_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_move_enabled"));
    advanced_nodes["opbar_section_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_section_enabled"));
    advanced_nodes["opbar_auto_layout_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_auto_layout_enabled"));
    advanced_nodes["opbar_shortcuts_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_shortcuts_enabled"));
    advanced_nodes["opbar_ai_image_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_ai_image_enabled"));
    advanced_nodes["opbar_ai_video_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_ai_video_enabled"));
    advanced_nodes["opbar_ai_super_reality_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_ai_super_reality_enabled"));
    advanced_nodes["opbar_prompt_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_prompt_enabled"));
    advanced_nodes["opbar_asset_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_asset_enabled"));
    advanced_nodes["opbar_director_enabled"] = json!(bool_default_true("pg_advanced_node_opbar_director_enabled"));
    // 画布界面配置
    advanced_nodes["presets_enabled"] = json!(bool_default_false("pg_advanced_node_presets_enabled"));
    advanced_nodes["ui_dag_run_enabled"] = json!(bool_default_true("pg_advanced_node_ui_dag_run_enabled"));
    advanced_nodes["ui_template_io_enabled"] = json!(bool_default_true("pg_advanced_node_ui_template_io_enabled"));
    advanced_nodes["ui_rail_nodes_enabled"] = json!(bool_default_true("pg_advanced_node_ui_rail_nodes_enabled"));
    advanced_nodes["ui_rail_assets_enabled"] = json!(bool_default_true("pg_advanced_node_ui_rail_assets_enabled"));
    advanced_nodes["ui_canvas_settings_enabled"] = json!(bool_default_true("pg_advanced_node_ui_canvas_settings_enabled"));
    advanced_nodes["ui_minimap_enabled"] = json!(bool_default_true("pg_advanced_node_ui_minimap_enabled"));
    advanced_nodes["ui_multi_toolbar_enabled"] = json!(bool_default_true("pg_advanced_node_ui_multi_toolbar_enabled"));
    advanced_nodes["ui_empty_guide_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_guide_enabled"));
    advanced_nodes["ui_empty_blank_canvas_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_blank_canvas_enabled"));
    advanced_nodes["ui_empty_ai_image_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_ai_image_enabled"));
    advanced_nodes["ui_empty_ai_video_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_ai_video_enabled"));
    advanced_nodes["ui_empty_ai_super_reality_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_ai_super_reality_enabled"));
    advanced_nodes["ui_empty_prompt_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_prompt_enabled"));
    advanced_nodes["ui_empty_asset_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_asset_enabled"));
    advanced_nodes["ui_empty_director_enabled"] = json!(bool_default_true("pg_advanced_node_ui_empty_director_enabled"));
}

#[derive(Deserialize)]
pub(crate) struct PlaygroundConfigRequest {
    pub models: Vec<PlaygroundModelConfig>,
    pub default_model_mids: Option<serde_json::Value>, // {"chat": "mid1", "image": "mid2", "video": "mid3"}
    pub advanced_nodes: Option<AdvancedNodesConfig>,
}

fn pg2026_feature_catalog(types: &[crate::models::ModelType]) -> serde_json::Value {
    #[cfg(feature = "commercial_plugins")]
    {
        let video_attrs = types
            .iter()
            .find(|t| t.name == "视频")
            .map(|t| {
                crate::api::plugins::playground_2026::model_features::parse_attr_list(
                    t.default_features.as_deref(),
                )
            })
            .unwrap_or_default();
        crate::api::plugins::playground_2026::model_features::catalog_json_from_type_defaults(
            &video_attrs,
        )
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = types;
        json!({ "groups": [] })
    }
}

fn pg2026_parse_feature_keys(value: Option<&serde_json::Value>) -> Vec<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::model_features::parse_keys(value)
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = value;
        Vec::new()
    }
}

fn pg2026_sanitize_feature_keys(keys: &[String], type_name: &str) -> Vec<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::model_features::sanitize_keys(keys, type_name)
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = (keys, type_name);
        Vec::new()
    }
}

fn pg2026_parse_attr_list(raw: Option<&str>) -> Vec<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::model_features::parse_attr_list(raw)
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = raw;
        Vec::new()
    }
}

fn pg2026_sanitize_attr_list(attrs: &[String]) -> Vec<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::model_features::sanitize_attr_list(attrs)
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = attrs;
        Vec::new()
    }
}

fn pg2026_keys_from_attrs(attrs: &[String], type_name: &str) -> Vec<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::model_features::keys_from_attributes(attrs, type_name)
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = (attrs, type_name);
        Vec::new()
    }
}

fn pg2026_attrs_from_keys(keys: &[String]) -> Vec<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::model_features::attributes_from_keys(keys)
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = keys;
        Vec::new()
    }
}

fn pg2026_type_has_feature_attrs(type_name: &str) -> bool {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::model_features::kind_from_type_name(type_name)
            .is_some()
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = type_name;
        false
    }
}

fn pg2026_is_chat_type(type_name: &str) -> bool {
    type_name.contains("聊天") || type_name.contains("对话")
}

fn pg2026_sanitize_input_protocol(raw: Option<&str>) -> Option<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::chat_protocol::sanitize_input_protocol(raw)
            .map(|s| s.to_string())
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = raw;
        None
    }
}

fn pg2026_sanitize_thinking_profile(raw: Option<&str>) -> Option<String> {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::chat_protocol::sanitize_thinking_profile(raw)
            .map(|s| s.to_string())
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = raw;
        None
    }
}

fn pg2026_chat_protocol_catalog() -> serde_json::Value {
    #[cfg(feature = "commercial_plugins")]
    {
        crate::api::plugins::playground_2026::chat_protocol::catalog_json()
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        serde_json::json!({})
    }
}

fn pg2026_sanitize_visible_level_ids(raw: &[i64]) -> Vec<i64> {
    let mut out = Vec::new();
    for &id in raw {
        if id > 0 && !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn pg2026_parse_visible_level_ids(val: Option<&serde_json::Value>) -> Vec<i64> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let id = item
            .as_i64()
            .or_else(|| item.as_str().and_then(|s| s.trim().parse::<i64>().ok()));
        if let Some(id) = id {
            if id > 0 && !out.contains(&id) {
                out.push(id);
            }
        }
    }
    out
}

fn pg2026_sanitize_visible_user_uids(raw: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for s in raw {
        let trimmed = s.trim();
        if !trimmed.is_empty() && !out.iter().any(|x| x == trimmed) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn pg2026_parse_visible_user_uids(val: Option<&serde_json::Value>) -> Vec<String> {
    let Some(arr) = val.and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            let trimmed = s.trim();
            if !trimmed.is_empty() && !out.iter().any(|x| x == trimmed) {
                out.push(trimmed.to_string());
            }
        }
    }
    out
}

/// 创作中心 2026 单模型独立展示模式：
/// - `FollowMarketplace`（默认）：同步跟随「模型广场」展示/等级权限规则，100% 向前兼容；
/// - `Show`：独立于模型广场强制展示（即使模型广场不展示或对当前等级隐藏，创作中心仍可向客户展示并提供服务，仍受「启用创作」、模型启用/上架状态与创作中心「可见范围」控制）；
/// - `Hide`：独立于模型广场隐藏不展示（即使模型广场展示，创作中心用户端也不展示，同时保留创作方案与参数配置）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum Pg2026DisplayMode {
    #[default]
    FollowMarketplace,
    Show,
    Hide,
}

impl Pg2026DisplayMode {
    pub(crate) fn from_str_lossy(raw: &str) -> Self {
        match raw.trim() {
            "show" | "force_show" | "always_show" | "independent_show" => Self::Show,
            "hide" | "force_hide" | "always_hide" | "independent_hide" => Self::Hide,
            _ => Self::FollowMarketplace,
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::FollowMarketplace => "follow_marketplace",
            Self::Show => "show",
            Self::Hide => "hide",
        }
    }
}

pub(crate) fn pg2026_parse_display_mode(model_conf: &serde_json::Value) -> Pg2026DisplayMode {
    model_conf
        .get("display_mode")
        .and_then(|v| v.as_str())
        .map(Pg2026DisplayMode::from_str_lossy)
        .unwrap_or_default()
}

/// 创作中心 2026 观察者身份（用于单模型「可见范围」用户组/UID 白名单判定）
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pg2026Viewer {
    pub uid: String,
    pub is_admin: bool,
    pub level_id: Option<i64>,
}

/// 按 `users.id` 加载创作中心 2026 观察者身份（供公开配置、团队可选模型与团队中继门禁共用 SSOT）
pub(crate) async fn load_pg2026_viewer(state: &AppState, user_id: &str) -> Option<Pg2026Viewer> {
    let row: Option<(String, String, Option<i64>)> = sqlx::query_as(&state.db.format_query(
        "SELECT u.uid, u.role, ul.id FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?",
    ))
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    row.map(|(uid, role, level_id)| Pg2026Viewer {
        uid,
        is_admin: role == "admin",
        level_id,
    })
}

/// 创作中心 2026 单模型有效展示判定（SSOT）：
/// - `Hide`：直接不展示；
/// - `Show`：忽略模型广场展示限制，仅受创作中心自身「可见范围」（`pg_scope_visible`）约束；
/// - `FollowMarketplace`：同步跟随模型广场展示规则（MediaKit 预置模型豁免广场隐藏）并叠加创作中心「可见范围」。
pub(crate) fn pg2026_effective_model_visible(
    display_mode: Pg2026DisplayMode,
    mp_exempt: bool,
    mp_visible: bool,
    pg_scope_visible: bool,
) -> bool {
    match display_mode {
        Pg2026DisplayMode::Hide => false,
        Pg2026DisplayMode::Show => pg_scope_visible,
        Pg2026DisplayMode::FollowMarketplace => (mp_exempt || mp_visible) && pg_scope_visible,
    }
}

/// 解析模型配置中的 `display_mode`、`visible_level_ids` 与 `visible_user_uids` 并返回该模型对当前观察者是否可见。
pub(crate) fn pg2026_is_conf_visible_to_viewer(
    model_conf: &serde_json::Value,
    mp_exempt: bool,
    mp_visible: bool,
    viewer: Option<&Pg2026Viewer>,
) -> bool {
    let display_mode = pg2026_parse_display_mode(model_conf);
    match display_mode {
        Pg2026DisplayMode::Hide => return false,
        Pg2026DisplayMode::FollowMarketplace if !mp_exempt && !mp_visible => return false,
        _ => {}
    }
    let vis_levels = pg2026_parse_visible_level_ids(model_conf.get("visible_level_ids"));
    let vis_uids = pg2026_parse_visible_user_uids(model_conf.get("visible_user_uids"));
    let pg_scope_visible = pg2026_is_model_visible_to_viewer(
        &vis_levels,
        &vis_uids,
        viewer.map(|v| v.uid.as_str()),
        viewer.and_then(|v| v.level_id),
        viewer.is_some_and(|v| v.is_admin),
    );
    pg2026_effective_model_visible(display_mode, mp_exempt, mp_visible, pg_scope_visible)
}

/// 创作中心 2026 单模型可见性白名单：
/// - 用户组与指定用户 UID 均为空 -> 全部开放；
/// - 管理员（role == "admin"）不受限制；
/// - 普通用户命中所属用户组或自身 UID 任一即放行，未登录游客不可见。
fn pg2026_is_model_visible_to_viewer(
    visible_level_ids: &[i64],
    visible_user_uids: &[String],
    viewer_uid: Option<&str>,
    viewer_level_id: Option<i64>,
    viewer_is_admin: bool,
) -> bool {
    if visible_level_ids.is_empty() && visible_user_uids.is_empty() {
        return true;
    }
    if viewer_is_admin {
        return true;
    }
    if let Some(lid) = viewer_level_id {
        if visible_level_ids.contains(&lid) {
            return true;
        }
    }
    if let Some(uid) = viewer_uid {
        if visible_user_uids.iter().any(|u| u == uid) {
            return true;
        }
    }
    false
}

/// 加载当前在「火山引擎 AI MediaKit」插件中已激活的预置 mid 集合（插件关闭时返回空集）。
async fn load_volc_active_mids(
    state: &AppState,
    volc_enhance_plugin_active: bool,
) -> std::collections::HashSet<String> {
    #[cfg(feature = "plugin_volcengine_enhance")]
    {
        if !volc_enhance_plugin_active {
            return std::collections::HashSet::new();
        }
        crate::api::plugins::load_active_preset_mids(state)
            .await
            .unwrap_or_default()
            .into_iter()
            .collect()
    }
    #[cfg(not(feature = "plugin_volcengine_enhance"))]
    {
        let _ = (state, volc_enhance_plugin_active);
        std::collections::HashSet::new()
    }
}

/// 若模型属于火山 MediaKit 预置模型（或从其上架的副本），但插件未开启或未在「媒体封装与擦除模型激活管理」中激活，则隐藏。
fn is_volc_preset_inactive(
    m: &crate::models::Model,
    active_volc_mids: &std::collections::HashSet<String>,
) -> bool {
    #[cfg(feature = "plugin_volcengine_enhance")]
    {
        let preset_mid = if crate::api::plugins::is_volc_preset_mid(&m.mid) {
            Some(m.mid.as_str())
        } else {
            m.library_mid
                .as_deref()
                .filter(|lm| crate::api::plugins::is_volc_preset_mid(lm))
        };
        preset_mid.is_some_and(|mid| !active_volc_mids.contains(mid))
    }
    #[cfg(not(feature = "plugin_volcengine_enhance"))]
    {
        let _ = (m, active_volc_mids);
        false
    }
}

/// 管理员：获取体验中心配置（返回全部模型 + 每个模型的启用/方案信息）
pub(crate) async fn get_playground_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(&ctx, &format!("plugin:{name}|models.list")) {
        return Err(AppError::Forbidden("无权查看创作中心后台配置".to_string()));
    }

    let configs = load_plugin_configs(&state, &name).await?;
    let mp_configs = load_plugin_configs(&state, "model_marketplace").await?;
    let mp_display_mode = mp_configs
        .get("mp_display_mode")
        .map(|s| s.as_str())
        .unwrap_or("blacklist");
    let mp_default_enabled = mp_display_mode == "blacklist";

    // 与模型列表管理（运营模型）保持 100% 同源：加载全部已上架模型（含已禁用项），并复用同一 MediaKit 插件显隐过滤
    let volc_filter = crate::api::models::volc_preset_hide_sql(&state, "mid", true).await;
    let models_sql = format!(
        "SELECT * FROM models WHERE is_listed = 1{volc_filter} ORDER BY sort_order DESC, id DESC"
    );
    let mut models: Vec<crate::models::Model> =
        sqlx::query_as(&state.db.format_query(&models_sql))
            .fetch_all(&state.db.pool)
            .await?;
    crate::api::models::attach_plugin_sources(&state.db.pool, &mut models).await;

    let types: Vec<crate::models::ModelType> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_types ORDER BY sort_order DESC, id ASC"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    let volc_enhance_plugin_active = is_plugin_enabled(&state, "volcengine_enhance").await;
    let mut tkeapi_map = if models.is_empty() {
        std::collections::HashMap::new()
    } else {
        crate::api::plugins::tkeapi_model_source::resale::load_model_tkeapi_sources_map(&state.db)
            .await
    };

    let mut schemes = if name == "playground_2026" {
        load_schemes_from_configs(&configs, &name)
    } else {
        Vec::new()
    };
    filter_disabled_commercial_schemes(&state, &mut schemes).await;

    // 为每个模型附加启用和方案配置
    let mut model_list = Vec::new();
    let mut referenced_visible_uids: std::collections::HashSet<String> =
        std::collections::HashSet::new();
    let mut auto_bound_to_persist: Vec<(String, String)> = Vec::new();
    for m in &models {
        let model_conf: serde_json::Value = if name == "playground_2026" {
            lookup_pg2026_model_config(&configs, m.id, &m.mid)
        } else {
            let new_key = format!("pg_model_id_{}", m.id);
            let old_key = format!("pg_model_{}", m.mid);
            configs.get(&new_key).or_else(|| configs.get(&old_key))
        }
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(json!({"enabled": false, "scheme_id": null}));

        let mp_config_key = format!("mp_model_id_{}", m.id);
        let mp_model_conf: serde_json::Value = mp_configs
            .get(&mp_config_key)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_else(|| json!({}));
        let mp_is_enabled =
            super::marketplace_visibility::mp_enabled(&mp_model_conf, mp_default_enabled);
        let mp_level_ids = super::marketplace_visibility::parse_mp_level_ids(&mp_model_conf);
        let mp_level_mode = super::marketplace_visibility::parse_mp_level_mode(&mp_model_conf);

        let type_row = m.type_id.and_then(|tid| types.iter().find(|t| t.id == tid));
        let type_name = type_row.map(|t| t.name.clone()).unwrap_or_default();
        let type_default_features = if name == "playground_2026" {
            json!(pg2026_parse_attr_list(
                type_row.and_then(|t| t.default_features.as_deref())
            ))
        } else {
            serde_json::Value::Null
        };

        let (pg_feature_keys, feature_attributes) = if name == "playground_2026" {
            let plugin_keys = pg2026_parse_feature_keys(model_conf.get("feature_keys"));
            let mut attrs = pg2026_parse_attr_list(m.feature_attributes.as_deref());
            if attrs.is_empty() {
                attrs = pg2026_attrs_from_keys(&plugin_keys);
            }
            let keys = {
                let mapped = pg2026_keys_from_attrs(&attrs, &type_name);
                if mapped.is_empty() {
                    pg2026_sanitize_feature_keys(&plugin_keys, &type_name)
                } else {
                    mapped
                }
            };
            (json!(keys), json!(attrs))
        } else {
            (serde_json::Value::Null, serde_json::Value::Null)
        };

        let resolved = if name == "playground_2026" {
            resolve_pg2026_model_scheme(
                &schemes,
                &model_conf,
                &m.mid,
                m.library_mid.as_deref(),
                &m.model_id,
            )
        } else {
            let saved_scheme = model_conf
                .get("scheme_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim();
            ResolvedModelScheme {
                scheme_id: saved_scheme,
                auto_matched: false,
                unbound: false,
            }
        };
        let resolved_scheme_id = resolved.scheme_id;
        let resolved_scheme_auto_matched = if name == "playground_2026"
            && resolved.auto_matched
            && !resolved_scheme_id.is_empty()
        {
            let persisted = with_persisted_scheme_id(&model_conf, resolved_scheme_id);
            auto_bound_to_persist.push((
                pg2026_model_config_key(m.id, &m.mid),
                persisted.to_string(),
            ));
            false
        } else {
            resolved.auto_matched
        };
        let resolved_scheme_unbound = resolved.unbound;
        let pg_visible_level_ids =
            pg2026_parse_visible_level_ids(model_conf.get("visible_level_ids"));
        let pg_visible_user_uids =
            pg2026_parse_visible_user_uids(model_conf.get("visible_user_uids"));
        let pg_display_mode = pg2026_parse_display_mode(&model_conf);
        #[cfg(feature = "plugin_volcengine_enhance")]
        let pg_mp_exempt = name == "playground_2026"
            && volc_enhance_plugin_active
            && (crate::api::plugins::is_volc_preset_mid(&m.mid)
                || crate::api::plugins::is_volc_preset_mid(&m.model_id)
                || m.library_mid
                    .as_deref()
                    .is_some_and(crate::api::plugins::is_volc_preset_mid));
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        let pg_mp_exempt = false;
        if name == "playground_2026" {
            for u in &pg_visible_user_uids {
                referenced_visible_uids.insert(u.clone());
            }
        }

        let tkeapi_sources = tkeapi_map.remove(&m.id).unwrap_or_default();

        model_list.push(json!({
            "id": m.id,
            "mid": m.mid,
            "name": m.name,
            "model_id": m.model_id,
            "model_id_alias": m.model_id_alias,
            "remark": m.remark,
            "type_id": m.type_id,
            "type_name": type_name,
            "provider_id": m.provider_id,
            "api_provider_id": m.api_provider_id,
            "is_active": m.is_active,
            "library_mid": m.library_mid,
            "plugin_source": m.plugin_source,
            "tkeapi_sources": tkeapi_sources,
            "global_discount": m.global_discount,
            "global_discount_enabled": m.global_discount_enabled,
            "cache_read_global_discount": m.effective_cache_read_global_discount(),
            "cache_read_global_discount_enabled": m.cache_read_global_discount_enabled,
            "mp_enabled": mp_is_enabled,
            "mp_level_ids": mp_level_ids,
            "mp_level_mode": mp_level_mode.as_str(),
            "mp_description": mp_model_conf.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            "mp_description_en": mp_model_conf.get("description_en").and_then(|v| v.as_str()).unwrap_or(""),
            "pg_enabled": model_conf.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false),
            "pg_scheme_id": resolved_scheme_id,
            "pg_scheme_auto_matched": resolved_scheme_auto_matched,
            "pg_scheme_unbound": resolved_scheme_unbound,
            "pg_param_overrides": model_conf.get("param_overrides").cloned().unwrap_or(serde_json::Value::Null),
            "pg_io_overrides": model_conf.get("io_overrides").cloned().unwrap_or(serde_json::Value::Null),
            "pg_sort_order": m.sort_order,
            "pg_feature_keys": pg_feature_keys,
            "feature_attributes": feature_attributes,
            "type_default_features": type_default_features,
            "pg_image_special_params": model_conf.get("image_special_params").cloned().unwrap_or(serde_json::Value::Null),
            "pg_prompt_optimize": model_conf.get("prompt_optimize").cloned().unwrap_or(serde_json::Value::Null),
            "pg_voice_library": model_conf.get("voice_library").cloned().unwrap_or(serde_json::Value::Null),
            "pg_input_protocol": if name == "playground_2026" && pg2026_is_chat_type(&type_name) {
                json!(model_conf.get("input_protocol").and_then(|v| v.as_str()).unwrap_or(""))
            } else {
                serde_json::Value::Null
            },
            "pg_thinking_profile": if name == "playground_2026" && pg2026_is_chat_type(&type_name) {
                json!(model_conf.get("thinking_profile").and_then(|v| v.as_str()).unwrap_or(""))
            } else {
                serde_json::Value::Null
            },
            "pg_temp_storage_enabled": model_conf.get("temp_storage_enabled").and_then(|v| v.as_bool()).unwrap_or(false),
            "pg_temp_storage_minutes": sanitize_temp_storage_minutes(
                model_conf.get("temp_storage_minutes").and_then(|v| v.as_i64())
            ),
            "pg_visible_level_ids": pg_visible_level_ids,
            "pg_visible_user_uids": pg_visible_user_uids,
            "pg_display_mode": pg_display_mode.as_str(),
            "pg_mp_exempt": pg_mp_exempt,
        }));
    }

    if !auto_bound_to_persist.is_empty() {
        persist_pg2026_model_configs(&state, &auto_bound_to_persist).await;
    }

    // 读取每个类型的默认模型
    let default_model_mids: serde_json::Value = configs
        .get("pg_default_model_mids")
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(json!({}));

    let adv_nodes_enabled = configs
        .get("pg_advanced_nodes_enabled")
        .map(|s| s == "true")
        .unwrap_or(false);
    let adv_node_preview = configs
        .get("pg_advanced_node_preview_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_volc = configs
        .get("pg_advanced_node_volc_enhance_enabled")
        .map(|s| s == "true")
        .unwrap_or(false);
    let adv_node_prompt = configs
        .get("pg_advanced_node_prompt_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_ai_video = configs
        .get("pg_advanced_node_ai_video_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_ai_image = configs
        .get("pg_advanced_node_ai_image_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_agent = if name == "playground_2026" {
        false
    } else {
        configs
            .get("pg_advanced_node_agent_enabled")
            .map(|s| s == "true")
            .unwrap_or(false)
    };
    let is_pg2026 = name == "playground_2026";
    let agent_mode_enabled = if is_pg2026 {
        false
    } else {
        configs
            .get("pg_agent_mode_enabled")
            .map(|s| s == "true")
            .unwrap_or(false)
    };
    let agent_video_mode = if is_pg2026 {
        "track".to_string()
    } else {
        configs
            .get("pg_agent_video_mode")
            .cloned()
            .unwrap_or_else(|| "track".to_string())
    };
    let agent_welcome_title = if is_pg2026 {
        None
    } else {
        configs.get("pg_agent_welcome_title").cloned()
    };
    let agent_welcome_desc = if is_pg2026 {
        None
    } else {
        configs.get("pg_agent_welcome_desc").cloned()
    };
    let agent_preset_prompts: Option<serde_json::Value> = if is_pg2026 {
        None
    } else {
        configs
            .get("pg_agent_preset_prompts")
            .and_then(|s| serde_json::from_str(s).ok())
    };
    let agent_system_prompt = if is_pg2026 {
        None
    } else {
        configs.get("pg_agent_system_prompt").cloned()
    };
    let agent_chat_models: Option<Vec<String>> = if is_pg2026 {
        None
    } else {
        configs
            .get("pg_agent_chat_models")
            .and_then(|s| serde_json::from_str(s).ok())
    };

    let mut advanced_nodes = json!({
        "enabled": adv_nodes_enabled,
        "preview_enabled": adv_node_preview,
        "volc_enhance_enabled": adv_node_volc,
        "volc_enhance_plugin_active": volc_enhance_plugin_active,
        "prompt_enabled": adv_node_prompt,
        "ai_video_enabled": adv_node_ai_video,
        "ai_image_enabled": adv_node_ai_image,
        "agent_enabled": adv_node_agent,
    });
    if is_pg2026 {
        populate_pg2026_workflow_flags(&configs, &mut advanced_nodes);
    }
    if !is_pg2026 {
        advanced_nodes["agent_mode_enabled"] = json!(agent_mode_enabled);
        advanced_nodes["agent_video_mode"] = json!(agent_video_mode);
        advanced_nodes["agent_welcome_title"] = json!(agent_welcome_title);
        advanced_nodes["agent_welcome_desc"] = json!(agent_welcome_desc);
        advanced_nodes["agent_preset_prompts"] = json!(agent_preset_prompts);
        advanced_nodes["agent_system_prompt"] = json!(agent_system_prompt);
        advanced_nodes["agent_chat_models"] = json!(agent_chat_models);
    }

    let mut body = json!({
        "models": model_list,
        "schemes": load_schemes_from_db(&state, &name).await,
        "default_model_mids": default_model_mids,
        "advanced_nodes": advanced_nodes,
    });
    if name == "playground_2026" {
        body["mp_admin_open_all"] =
            json!(super::marketplace_visibility::mp_admin_open_all(&mp_configs));
        body["mp_open_all_level_ids"] =
            json!(super::marketplace_visibility::mp_open_all_level_ids(&mp_configs));
        body["mp_priority_mode"] =
            json!(super::marketplace_visibility::mp_priority_mode(&mp_configs).as_str());
        body["mp_disabled_level_ids"] =
            json!(super::marketplace_visibility::mp_disabled_level_ids(&mp_configs));
        body["feature_catalog"] = pg2026_feature_catalog(&types);
        body["chat_protocol"] = pg2026_chat_protocol_catalog();
        body["model_types"] = json!(types
            .iter()
            .map(|t| json!({
                "id": t.id,
                "name": t.name,
                "default_features": pg2026_parse_attr_list(t.default_features.as_deref()),
            }))
            .collect::<Vec<_>>());
        #[cfg(feature = "commercial_plugins")]
        {
            body["theme_style"] =
                crate::api::plugins::playground_2026::theme_style::from_configs(&configs);
        }
        let user_levels: Vec<(i64, String)> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT id, name FROM user_levels ORDER BY id ASC"),
        )
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();
        body["user_levels"] = json!(user_levels
            .into_iter()
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect::<Vec<_>>());

        let mut visible_user_profiles = serde_json::Map::new();
        if !referenced_visible_uids.is_empty() {
            let uids_vec: Vec<String> = referenced_visible_uids.into_iter().collect();
            let rows: Vec<(String, String)> = sqlx::query_as(
                &state
                    .db
                    .format_query("SELECT uid, username FROM users WHERE uid = ANY(?)"),
            )
            .bind(&uids_vec)
            .fetch_all(&state.db.pool)
            .await
            .unwrap_or_default();
            for (uid, username) in rows {
                visible_user_profiles.insert(uid, json!(username));
            }
        }
        body["visible_user_profiles"] = serde_json::Value::Object(visible_user_profiles);
    }
    Ok(Json(body))
}

/// 管理员：保存体验中心配置（按模型逐个保存启用状态和方案绑定）
pub(crate) async fn save_playground_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<PlaygroundConfigRequest>,
) -> AppResult<Json<serde_json::Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        &format!("plugin:{name}|models.list"),
    )
    .await?;

    // 保存每个类型的默认模型
    if let Some(ref mids) = payload.default_model_mids {
        upsert_config(&state, &name, "pg_default_model_mids", &mids.to_string()).await?;
    }

    if let Some(ref adv) = payload.advanced_nodes {
        upsert_config(
            &state,
            &name,
            "pg_advanced_nodes_enabled",
            &adv.enabled.to_string(),
        )
        .await?;
        upsert_config(
            &state,
            &name,
            "pg_advanced_node_preview_enabled",
            &adv.preview_enabled.to_string(),
        )
        .await?;
        upsert_config(
            &state,
            &name,
            "pg_advanced_node_volc_enhance_enabled",
            &adv.volc_enhance_enabled.to_string(),
        )
        .await?;
        if name == "playground_2026" {
            for (val, key) in [
                (adv.director_enabled, "pg_advanced_node_director_enabled"),
                (adv.presets_enabled, "pg_advanced_node_presets_enabled"),
                (
                    adv.ai_super_reality_enabled,
                    "pg_advanced_node_ai_super_reality_enabled",
                ),
                (adv.ai_audio_enabled, "pg_advanced_node_ai_audio_enabled"),
                (adv.asset_enabled, "pg_advanced_node_asset_enabled"),
                (adv.opbar_enabled, "pg_advanced_node_opbar_enabled"),
                (
                    adv.opbar_node_shortcuts_enabled,
                    "pg_advanced_node_opbar_node_shortcuts_enabled",
                ),
                (
                    adv.opbar_move_enabled,
                    "pg_advanced_node_opbar_move_enabled",
                ),
                (
                    adv.opbar_section_enabled,
                    "pg_advanced_node_opbar_section_enabled",
                ),
                (
                    adv.opbar_auto_layout_enabled,
                    "pg_advanced_node_opbar_auto_layout_enabled",
                ),
                (
                    adv.opbar_shortcuts_enabled,
                    "pg_advanced_node_opbar_shortcuts_enabled",
                ),
                (
                    adv.opbar_ai_image_enabled,
                    "pg_advanced_node_opbar_ai_image_enabled",
                ),
                (
                    adv.opbar_ai_video_enabled,
                    "pg_advanced_node_opbar_ai_video_enabled",
                ),
                (
                    adv.opbar_ai_super_reality_enabled,
                    "pg_advanced_node_opbar_ai_super_reality_enabled",
                ),
                (
                    adv.opbar_prompt_enabled,
                    "pg_advanced_node_opbar_prompt_enabled",
                ),
                (
                    adv.opbar_asset_enabled,
                    "pg_advanced_node_opbar_asset_enabled",
                ),
                (
                    adv.opbar_director_enabled,
                    "pg_advanced_node_opbar_director_enabled",
                ),
                (adv.ui_dag_run_enabled, "pg_advanced_node_ui_dag_run_enabled"),
                (
                    adv.ui_template_io_enabled,
                    "pg_advanced_node_ui_template_io_enabled",
                ),
                (
                    adv.ui_rail_nodes_enabled,
                    "pg_advanced_node_ui_rail_nodes_enabled",
                ),
                (
                    adv.ui_rail_assets_enabled,
                    "pg_advanced_node_ui_rail_assets_enabled",
                ),
                (
                    adv.ui_canvas_settings_enabled,
                    "pg_advanced_node_ui_canvas_settings_enabled",
                ),
                (adv.ui_minimap_enabled, "pg_advanced_node_ui_minimap_enabled"),
                (
                    adv.ui_multi_toolbar_enabled,
                    "pg_advanced_node_ui_multi_toolbar_enabled",
                ),
                (
                    adv.ui_empty_guide_enabled,
                    "pg_advanced_node_ui_empty_guide_enabled",
                ),
                (
                    adv.ui_empty_blank_canvas_enabled,
                    "pg_advanced_node_ui_empty_blank_canvas_enabled",
                ),
                (
                    adv.ui_empty_ai_image_enabled,
                    "pg_advanced_node_ui_empty_ai_image_enabled",
                ),
                (
                    adv.ui_empty_ai_video_enabled,
                    "pg_advanced_node_ui_empty_ai_video_enabled",
                ),
                (
                    adv.ui_empty_ai_super_reality_enabled,
                    "pg_advanced_node_ui_empty_ai_super_reality_enabled",
                ),
                (
                    adv.ui_empty_prompt_enabled,
                    "pg_advanced_node_ui_empty_prompt_enabled",
                ),
                (
                    adv.ui_empty_asset_enabled,
                    "pg_advanced_node_ui_empty_asset_enabled",
                ),
                (
                    adv.ui_empty_director_enabled,
                    "pg_advanced_node_ui_empty_director_enabled",
                ),
            ] {
                upsert_config(&state, &name, key, &val.to_string()).await?;
            }
        }
        upsert_config(
            &state,
            &name,
            "pg_advanced_node_prompt_enabled",
            &adv.prompt_enabled.to_string(),
        )
        .await?;
        upsert_config(
            &state,
            &name,
            "pg_advanced_node_ai_video_enabled",
            &adv.ai_video_enabled.to_string(),
        )
        .await?;
        upsert_config(
            &state,
            &name,
            "pg_advanced_node_ai_image_enabled",
            &adv.ai_image_enabled.to_string(),
        )
        .await?;
        let agent_enabled = if name == "playground_2026" {
            false
        } else {
            adv.agent_enabled
        };
        upsert_config(
            &state,
            &name,
            "pg_advanced_node_agent_enabled",
            &agent_enabled.to_string(),
        )
        .await?;
        if name != "playground_2026" {
            if let Some(ref val) = adv.agent_mode_enabled {
                upsert_config(&state, &name, "pg_agent_mode_enabled", &val.to_string()).await?;
            }
            if let Some(ref val) = adv.agent_video_mode {
                upsert_config(&state, &name, "pg_agent_video_mode", val).await?;
            }
            if let Some(ref val) = adv.agent_welcome_title {
                upsert_config(&state, &name, "pg_agent_welcome_title", val).await?;
            }
            if let Some(ref val) = adv.agent_welcome_desc {
                upsert_config(&state, &name, "pg_agent_welcome_desc", val).await?;
            }
            if let Some(ref val) = adv.agent_preset_prompts {
                upsert_config(&state, &name, "pg_agent_preset_prompts", &val.to_string()).await?;
            }
            if let Some(ref val) = adv.agent_system_prompt {
                upsert_config(&state, &name, "pg_agent_system_prompt", val).await?;
            }
            if let Some(ref val) = adv.agent_chat_models {
                upsert_config(
                    &state,
                    &name,
                    "pg_agent_chat_models",
                    &serde_json::to_string(val).unwrap_or_default(),
                )
                .await?;
            }
        }
    }

    let mut mid_by_model_id: HashMap<i64, String> = HashMap::new();
    let mut type_name_by_model_id: HashMap<i64, String> = HashMap::new();
    let mut existing_feature_keys: HashMap<i64, Vec<String>> = HashMap::new();
    let mut existing_image_special: HashMap<i64, serde_json::Value> = HashMap::new();
    let mut existing_prompt_optimize: HashMap<i64, serde_json::Value> = HashMap::new();
    let mut existing_voice_library: HashMap<i64, serde_json::Value> = HashMap::new();
    let mut existing_input_protocol: HashMap<i64, String> = HashMap::new();
    let mut existing_thinking_profile: HashMap<i64, String> = HashMap::new();
    let mut existing_temp_storage: HashMap<i64, bool> = HashMap::new();
    let mut existing_temp_storage_minutes: HashMap<i64, i64> = HashMap::new();
    let mut existing_visible_level_ids: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut existing_visible_user_uids: HashMap<i64, Vec<String>> = HashMap::new();
    let mut existing_display_mode: HashMap<i64, Pg2026DisplayMode> = HashMap::new();
    let mut existing_scheme_unbound: HashMap<i64, bool> = HashMap::new();
    if name == "playground_2026" {
        let model_rows: Vec<(i64, String, Option<i64>)> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT id, COALESCE(mid, ''), type_id FROM models ORDER BY id DESC"),
        )
        .fetch_all(&state.db.pool)
        .await?;
        let types: Vec<crate::models::ModelType> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM model_types ORDER BY id ASC"),
        )
        .fetch_all(&state.db.pool)
        .await?;
        for (id, mid, type_id) in &model_rows {
            mid_by_model_id.insert(*id, mid.clone());
            let type_name = type_id
                .and_then(|tid| types.iter().find(|t| t.id == tid))
                .map(|t| t.name.clone())
                .unwrap_or_default();
            type_name_by_model_id.insert(*id, type_name);
        }
        if let Ok(cfgs) = load_plugin_configs(&state, &name).await {
            for (id, mid, _) in &model_rows {
                let Some(raw) = lookup_pg2026_model_config(&cfgs, *id, mid) else {
                    continue;
                };
                let id = *id;
                let parsed: serde_json::Value =
                    serde_json::from_str(raw).unwrap_or_else(|_| json!({}));
                existing_feature_keys
                    .insert(id, pg2026_parse_feature_keys(parsed.get("feature_keys")));
                if let Some(isp) = parsed.get("image_special_params") {
                    existing_image_special.insert(id, isp.clone());
                }
                if let Some(po) = parsed.get("prompt_optimize") {
                    existing_prompt_optimize.insert(id, po.clone());
                }
                if let Some(vl) = parsed.get("voice_library") {
                    existing_voice_library.insert(id, vl.clone());
                }
                if let Some(p) = parsed.get("input_protocol").and_then(|v| v.as_str()) {
                    if let Some(id_ok) = pg2026_sanitize_input_protocol(Some(p)) {
                        existing_input_protocol.insert(id, id_ok);
                    }
                }
                if let Some(p) = parsed.get("thinking_profile").and_then(|v| v.as_str()) {
                    if let Some(id_ok) = pg2026_sanitize_thinking_profile(Some(p)) {
                        existing_thinking_profile.insert(id, id_ok);
                    }
                }
                if let Some(t) = parsed.get("temp_storage_enabled").and_then(|v| v.as_bool()) {
                    existing_temp_storage.insert(id, t);
                }
                if let Some(mins) = parsed.get("temp_storage_minutes").and_then(|v| v.as_i64()) {
                    existing_temp_storage_minutes
                        .insert(id, sanitize_temp_storage_minutes(Some(mins)));
                }
                let vis_levels = pg2026_parse_visible_level_ids(parsed.get("visible_level_ids"));
                if !vis_levels.is_empty() {
                    existing_visible_level_ids.insert(id, vis_levels);
                }
                let vis_uids = pg2026_parse_visible_user_uids(parsed.get("visible_user_uids"));
                if !vis_uids.is_empty() {
                    existing_visible_user_uids.insert(id, vis_uids);
                }
                let d_mode = pg2026_parse_display_mode(&parsed);
                if d_mode != Pg2026DisplayMode::FollowMarketplace {
                    existing_display_mode.insert(id, d_mode);
                }
                if let Some(unbound) = parsed.get("scheme_unbound").and_then(|v| v.as_bool()) {
                    existing_scheme_unbound.insert(id, unbound);
                }
            }
        }
    }

    for mc in &payload.models {
        let config_key = if name == "playground_2026" {
            let db_mid = mid_by_model_id
                .get(&mc.id)
                .map(String::as_str)
                .unwrap_or("");
            let effective_mid = if !db_mid.trim().is_empty() {
                db_mid
            } else {
                mc.mid.as_deref().unwrap_or("")
            };
            pg2026_model_config_key(mc.id, effective_mid)
        } else {
            format!("pg_model_id_{}", mc.id)
        };
        let temp_enabled = mc
            .temp_storage_enabled
            .unwrap_or_else(|| existing_temp_storage.get(&mc.id).copied().unwrap_or(false));
        let temp_minutes = sanitize_temp_storage_minutes(
            mc.temp_storage_minutes
                .or_else(|| existing_temp_storage_minutes.get(&mc.id).copied()),
        );
        let normalized_scheme_id = mc
            .scheme_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut val = json!({
            "enabled": mc.enabled,
            "scheme_id": normalized_scheme_id,
            "sort_order": mc.sort_order.unwrap_or(0),
            "temp_storage_enabled": temp_enabled,
            "temp_storage_minutes": temp_minutes,
        });
        if name == "playground_2026" {
            if normalized_scheme_id.is_none() {
                let scheme_unbound = mc.scheme_unbound.unwrap_or_else(|| {
                    existing_scheme_unbound.get(&mc.id).copied().unwrap_or(false)
                });
                if scheme_unbound {
                    val["scheme_unbound"] = json!(true);
                }
            }
            let visible_level_ids = mc
                .visible_level_ids
                .as_deref()
                .map(pg2026_sanitize_visible_level_ids)
                .unwrap_or_else(|| {
                    existing_visible_level_ids
                        .get(&mc.id)
                        .cloned()
                        .unwrap_or_default()
                });
            if !visible_level_ids.is_empty() {
                val["visible_level_ids"] = json!(visible_level_ids);
            }
            let visible_user_uids = mc
                .visible_user_uids
                .as_deref()
                .map(pg2026_sanitize_visible_user_uids)
                .unwrap_or_else(|| {
                    existing_visible_user_uids
                        .get(&mc.id)
                        .cloned()
                        .unwrap_or_default()
                });
            if !visible_user_uids.is_empty() {
                val["visible_user_uids"] = json!(visible_user_uids);
            }
            let display_mode = mc
                .display_mode
                .as_deref()
                .map(Pg2026DisplayMode::from_str_lossy)
                .unwrap_or_else(|| {
                    existing_display_mode
                        .get(&mc.id)
                        .copied()
                        .unwrap_or_default()
                });
            if display_mode != Pg2026DisplayMode::FollowMarketplace {
                val["display_mode"] = json!(display_mode.as_str());
            }
        }
        // 仅在有覆写数据时才写入，保持数据精简
        if let Some(ref overrides) = mc.param_overrides {
            val["param_overrides"] = overrides.clone();
        }
        if let Some(ref overrides) = mc.io_overrides {
            let mut o = overrides.clone();
            let scheme_id_str = normalized_scheme_id.unwrap_or("");
            if scheme_id_str == "openai_video"
                || seedance2_seed::is_seedance2_scheme_id(scheme_id_str)
                || dashscope_video_seed::is_wan3_family_scheme_id(scheme_id_str)
                || scheme_id_str == happywan_video_seed::HAPPYWAN_SCHEME_ID
            {
                if let Some(inputs) = o.get_mut("inputs").and_then(|v| v.as_object_mut()) {
                    if let Some(modify) = inputs.get_mut("modify").and_then(|v| v.as_object_mut()) {
                        modify.remove("negative_prompt");
                    }
                }
            }
            val["io_overrides"] = o;
        }
        if name == "playground_2026" {
            if let Some(sort_order) = mc.sort_order {
                sqlx::query(
                    &state.db.format_query(
                        "UPDATE models SET sort_order = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                    ),
                )
                .bind(sort_order)
                .bind(mc.id)
                .execute(&state.db.pool)
                .await?;
                crate::api::plugins::sync_marketplace_page_sort(&state, mc.id, sort_order).await?;
            }
            if mc.mp_enabled.is_some() || mc.mp_level_ids.is_some() || mc.mp_level_mode.is_some() {
                crate::api::plugins::sync_marketplace_model_visibility(
                    &state,
                    mc.id,
                    mc.mp_enabled,
                    mc.mp_level_ids.as_deref(),
                    mc.mp_level_mode.as_deref(),
                )
                .await?;
            }
            let type_name = type_name_by_model_id
                .get(&mc.id)
                .map(|s| s.as_str())
                .unwrap_or("");
            let keys = if let Some(attrs) = mc.feature_attributes.as_deref() {
                if pg2026_type_has_feature_attrs(type_name) {
                    let sanitized = pg2026_sanitize_attr_list(attrs);
                    let attrs_json =
                        serde_json::to_string(&sanitized).unwrap_or_else(|_| "[]".to_string());
                    sqlx::query(
                        &state
                            .db
                            .format_query("UPDATE models SET feature_attributes = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"),
                    )
                    .bind(&attrs_json)
                    .bind(mc.id)
                    .execute(&state.db.pool)
                    .await?;
                    pg2026_keys_from_attrs(&sanitized, type_name)
                } else {
                    pg2026_sanitize_feature_keys(
                        existing_feature_keys
                            .get(&mc.id)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]),
                        type_name,
                    )
                }
            } else {
                match mc.feature_keys.as_deref() {
                    Some(k) => pg2026_sanitize_feature_keys(k, type_name),
                    None => pg2026_sanitize_feature_keys(
                        existing_feature_keys
                            .get(&mc.id)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]),
                        type_name,
                    ),
                }
            };
            val["feature_keys"] = json!(keys);
            match mc.image_special_params.as_ref() {
                Some(v) if v.is_object() => {
                    val["image_special_params"] = v.clone();
                }
                _ => {
                    if let Some(old) = existing_image_special.get(&mc.id) {
                        val["image_special_params"] = old.clone();
                    }
                }
            }
            match mc.prompt_optimize.as_ref() {
                Some(v) if v.is_null() => {}
                Some(v) if v.is_object() => {
                    val["prompt_optimize"] = v.clone();
                }
                _ => {
                    if let Some(old) = existing_prompt_optimize.get(&mc.id) {
                        val["prompt_optimize"] = old.clone();
                    }
                }
            }
            match mc.voice_library.as_ref() {
                Some(v) if v.is_null() => {}
                Some(v) if v.is_object() => {
                    val["voice_library"] = v.clone();
                }
                _ => {
                    if let Some(old) = existing_voice_library.get(&mc.id) {
                        val["voice_library"] = old.clone();
                    }
                }
            }
            if pg2026_is_chat_type(type_name) {
                match pg2026_sanitize_input_protocol(mc.input_protocol.as_deref()) {
                    Some(id) => val["input_protocol"] = json!(id),
                    None => {
                        if let Some(old) = existing_input_protocol.get(&mc.id) {
                            val["input_protocol"] = json!(old);
                        }
                    }
                }
                match pg2026_sanitize_thinking_profile(mc.thinking_profile.as_deref()) {
                    Some(id) => val["thinking_profile"] = json!(id),
                    None => {
                        if let Some(old) = existing_thinking_profile.get(&mc.id) {
                            val["thinking_profile"] = json!(old);
                        }
                    }
                }
            }
        }
        upsert_config(&state, &name, &config_key, &val.to_string()).await?;
    }

    Ok(Json(json!({ "message": "模型创作中心配置已保存" })))
}

/// 管理员：获取体验方案列表（从 DB 加载，含内置 + 自定义）
pub(crate) async fn get_playground_schemes(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    // Bug 3 修复：补冲缺失的管理员权限校验
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(&ctx, &format!("plugin:{name}|models.list")) {
        return Err(AppError::Forbidden("无权查看体验方案配置".to_string()));
    }
    let mut schemes = load_schemes_from_db(&state, &name).await;
    let (row_created, row_updated) = load_pg_schemes_row_timestamps(&state, &name).await;
    ensure_scheme_sort_and_fallback_timestamps(
        &mut schemes,
        row_created.as_deref(),
        row_updated.as_deref(),
    );
    let body = json!({ "schemes": schemes, "defaults": get_default_schemes_for(&name) });
    Ok(Json(body))
}

/// 管理员：保存体验方案列表（全量覆盖）
pub(crate) async fn save_playground_schemes(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<serde_json::Value>,
) -> AppResult<Json<serde_json::Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        &format!("plugin:{name}|models.list"),
    )
    .await?;

    let mut prev_schemes = load_schemes_from_db(&state, &name).await;
    let (row_created, row_updated) = load_pg_schemes_row_timestamps(&state, &name).await;
    ensure_scheme_sort_and_fallback_timestamps(
        &mut prev_schemes,
        row_created.as_deref(),
        row_updated.as_deref(),
    );

    let mut schemes = payload
        .get("schemes")
        .ok_or_else(|| AppError::BadRequest("缺少 schemes 字段".to_string()))?
        .clone();

    let mut changed_duration_schemes: std::collections::HashSet<String> =
        std::collections::HashSet::new();

    if name == "playground_2026" {
        if let Some(arr) = schemes.as_array_mut() {
            arr.retain(|s| s.get("id").and_then(|v| v.as_str()) != Some("seedance1.5pro"));
            duration_slider_seed::normalize_saved_video_duration_params(arr);
            for s in arr.iter_mut() {
                sanitize_pg2026_video_scheme_io(s);
                if let Some(obj) = s.as_object_mut() {
                    let normalized = normalize_scheme_default_model_ids(obj.get("default_model_ids"));
                    obj.insert("default_model_ids".to_string(), json!(normalized));
                }
                #[cfg(feature = "commercial_plugins")]
                crate::api::plugins::playground_2026::prompt_optimize::seed_scheme_prompt_optimize(
                    s,
                );
                super::voice_library::seed_scheme_voice_library(s);
            }
            for s in arr.iter() {
                let Some(id) = s.get("id").and_then(|v| v.as_str()) else {
                    continue;
                };
                let new_dur = s
                    .get("params")
                    .and_then(|v| v.as_array())
                    .and_then(|ps| ps.iter().find(|p| duration_slider_seed::is_duration_param_value(p)));
                let old_dur = prev_schemes
                    .iter()
                    .find(|os| os.get("id").and_then(|v| v.as_str()) == Some(id))
                    .and_then(|os| os.get("params"))
                    .and_then(|v| v.as_array())
                    .and_then(|ps| ps.iter().find(|p| duration_slider_seed::is_duration_param_value(p)));
                if let (Some(nd), Some(od)) = (new_dur, old_dur) {
                    let dur_changed = ["type", "options", "min", "max", "default"]
                        .iter()
                        .any(|k| nd.get(*k) != od.get(*k));
                    if dur_changed {
                        changed_duration_schemes.insert(id.to_string());
                    }
                }
            }
        }
    }

    if let Some(arr) = schemes.as_array_mut() {
        let now_utc = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        apply_scheme_sort_and_timestamps_on_save(arr, &prev_schemes, &now_utc);
    }

    let schemes_str = serde_json::to_string(&schemes)
        .map_err(|_| AppError::BadRequest("方案数据序列化失败".to_string()))?;

    upsert_config(&state, &name, "pg_schemes", &schemes_str).await?;

    if !changed_duration_schemes.is_empty() {
        let model_rows: Vec<(String, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT config_key, config_value FROM plugin_configs \
             WHERE plugin_name = ? AND config_key LIKE 'pg_model_%'",
        ))
        .bind(&name)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();

        for (cfg_key, cfg_val) in model_rows {
            let Ok(mut conf) = serde_json::from_str::<serde_json::Value>(&cfg_val) else {
                continue;
            };
            let scheme_id = conf.get("scheme_id").and_then(|v| v.as_str()).unwrap_or("");
            if !changed_duration_schemes.contains(scheme_id) {
                continue;
            }
            let Some(modify) = conf
                .get_mut("param_overrides")
                .and_then(|v| v.get_mut("modify"))
                .and_then(|v| v.as_object_mut())
            else {
                continue;
            };
            let mut stripped = false;
            for dur_key in ["duration", "duration_seconds", "seconds"] {
                if let Some(patch_obj) = modify.get_mut(dur_key).and_then(|v| v.as_object_mut()) {
                    for f in ["type", "data_type", "options", "min", "max", "step", "default"] {
                        if patch_obj.remove(f).is_some() {
                            stripped = true;
                        }
                    }
                }
            }
            if stripped {
                if let Ok(next_str) = serde_json::to_string(&conf) {
                    let _ = upsert_config(&state, &name, &cfg_key, &next_str).await;
                }
            }
        }
    }

    if name == "playground_2026" {
        // 仅对尚未绑定且未显式取消绑定的上架模型按方案默认模型 ID 做首次自动绑定并按 MID 落库；
        // 已绑定模型（无论此前自动匹配还是手动绑定）均保持原绑定方案不变。
        if let Ok(cfgs) = load_plugin_configs(&state, &name).await {
            let loaded_schemes = load_schemes_from_configs(&cfgs, &name);
            let listed_models: Vec<(i64, String, Option<String>, String)> = sqlx::query_as(
                &state.db.format_query(
                    "SELECT id, COALESCE(mid, ''), library_mid, model_id \
                     FROM models WHERE is_listed = 1",
                ),
            )
            .fetch_all(&state.db.pool)
            .await
            .unwrap_or_default();
            let mut to_persist: Vec<(String, String)> = Vec::new();
            for (id, mid, library_mid, model_id) in listed_models {
                let model_conf: serde_json::Value = lookup_pg2026_model_config(&cfgs, id, &mid)
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or(json!({"enabled": false, "scheme_id": null}));
                let resolved = resolve_pg2026_model_scheme(
                    &loaded_schemes,
                    &model_conf,
                    &mid,
                    library_mid.as_deref(),
                    &model_id,
                );
                if resolved.auto_matched && !resolved.scheme_id.is_empty() {
                    let persisted = with_persisted_scheme_id(&model_conf, resolved.scheme_id);
                    to_persist.push((pg2026_model_config_key(id, &mid), persisted.to_string()));
                }
            }
            if !to_persist.is_empty() {
                persist_pg2026_model_configs(&state, &to_persist).await;
            }
        }
    }

    Ok(Json(json!({ "message": "体验方案已保存", "schemes": schemes })))
}

fn choice_value_in_options(val: &serde_json::Value, opts: &[serde_json::Value]) -> bool {
    if val.is_null() || val.is_boolean() {
        return false;
    }
    let val_str: std::borrow::Cow<'_, str> = match val {
        serde_json::Value::String(s) => std::borrow::Cow::Borrowed(s.as_str()),
        serde_json::Value::Number(n) => std::borrow::Cow::Owned(n.to_string()),
        _ => return false,
    };
    opts.iter().any(|opt| match opt {
        serde_json::Value::String(s) => s.as_str() == val_str.as_ref(),
        serde_json::Value::Number(n) => n.to_string() == val_str.as_ref(),
        _ => opt == val,
    })
}

/// 合并模型级参数覆写后按方案原参数语义纠偏，防止历史误切控件类型残留的 `default: false` / 非法 `type` / 开头空串选项污染用户端
fn sanitize_merged_param_override(
    base: &serde_json::Value,
    patch: Option<&serde_json::Value>,
    merged: &mut serde_json::Value,
) {
    let base_ty = base.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let base_has_opts = base
        .get("options")
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty());
    let is_choice = matches!(base_ty, "select" | "radio") || base_has_opts;
    let Some(obj) = merged.as_object_mut() else {
        return;
    };

    if is_choice {
        let mut stripped_empty = false;
        if let Some(opts) = obj.get_mut("options").and_then(|v| v.as_array_mut()) {
            let before = opts.len();
            opts.retain(|v| !v.as_str().is_some_and(|s| s.trim().is_empty()));
            stripped_empty = opts.len() != before;
        }
        let patch_explicit_required = patch
            .and_then(|p| p.get("required"))
            .and_then(|v| v.as_bool())
            .is_some();
        if stripped_empty && !patch_explicit_required {
            obj.insert("required".into(), json!(false));
        }

        let cur_ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if cur_ty != "select" && cur_ty != "radio" {
            let fallback_ty = if matches!(base_ty, "select" | "radio") {
                base_ty
            } else {
                "select"
            };
            obj.insert("type".into(), json!(fallback_ty));
        }

        if obj.get("data_type").and_then(|v| v.as_str()) == Some("boolean") {
            let fallback_dt = base
                .get("data_type")
                .and_then(|v| v.as_str())
                .filter(|dt| *dt != "boolean")
                .unwrap_or("string");
            obj.insert("data_type".into(), json!(fallback_dt));
        }

        let required = obj.get("required").and_then(|v| v.as_bool()).unwrap_or(true);
        let opts = obj
            .get("options")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        if !opts.is_empty() {
            let cur_def = obj.get("default").cloned().unwrap_or(serde_json::Value::Null);
            if !required
                && (cur_def.is_null() || cur_def.as_str().is_some_and(|s| s.trim().is_empty()))
            {
                obj.insert("default".into(), serde_json::Value::Null);
            } else if !choice_value_in_options(&cur_def, &opts) {
                let base_def = base.get("default").cloned().unwrap_or(serde_json::Value::Null);
                let healed = if !required
                    && (base_def.is_null()
                        || base_def.as_str().is_some_and(|s| s.trim().is_empty()))
                {
                    serde_json::Value::Null
                } else if choice_value_in_options(&base_def, &opts) {
                    base_def
                } else if !required {
                    serde_json::Value::Null
                } else {
                    opts[0].clone()
                };
                obj.insert("default".into(), healed);
            }
        }
        return;
    }

    if base_ty == "switch" {
        obj.insert("type".into(), json!("switch"));
        obj.insert("data_type".into(), json!("boolean"));
        let required = obj.get("required").and_then(|v| v.as_bool()).unwrap_or(true);
        let def_ok = obj
            .get("default")
            .is_some_and(|v| v.is_boolean() || (!required && v.is_null()));
        if !def_ok {
            let fallback = base
                .get("default")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            obj.insert("default".into(), json!(fallback));
        }
    } else if base_ty == "slider" {
        obj.insert("type".into(), json!("slider"));
        let required = obj.get("required").and_then(|v| v.as_bool()).unwrap_or(true);
        let def_ok = obj
            .get("default")
            .is_some_and(|v| v.is_number() || (!required && v.is_null()));
        if !def_ok {
            if let Some(base_def) = base.get("default").filter(|v| v.is_number()) {
                obj.insert("default".into(), base_def.clone());
            }
        }
    }
}

/// 将模型级参数覆写（delta）与预设方案参数合并
/// overrides 格式: { "modify": {"key": {patch}}, "remove": ["key"], "add": [{param}] }
fn merge_param_overrides(
    base_params: serde_json::Value,
    overrides: Option<serde_json::Value>,
) -> serde_json::Value {
    let overrides = match overrides {
        Some(v) if v.is_object() => v,
        _ => return base_params,
    };
    let base_arr = match base_params.as_array() {
        Some(a) => a.clone(),
        None => return base_params,
    };

    // 收集需删除的 key
    let removes: std::collections::HashSet<String> = overrides
        .get("remove")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    // 收集需修改的 key -> patch
    let modifies: std::collections::HashMap<String, &serde_json::Value> = overrides
        .get("modify")
        .and_then(|v| v.as_object())
        .map(|obj| obj.iter().map(|(k, v)| (k.clone(), v)).collect())
        .unwrap_or_default();

    // 过滤 + 合并
    let mut result: Vec<serde_json::Value> = base_arr
        .into_iter()
        .filter(|p| {
            let key = p.get("key").and_then(|v| v.as_str()).unwrap_or("");
            !removes.contains(key)
        })
        .map(|mut p| {
            let base_snapshot = p.clone();
            let is_dur = duration_slider_seed::is_duration_param_value(&p);
            let key = p
                .get("key")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let patch = modifies.get(&key).copied();
            if let Some(patch_val) = patch {
                // 浅合并：patch 中的字段覆盖 base
                if let (Some(base_obj), Some(patch_obj)) = (p.as_object_mut(), patch_val.as_object()) {
                    for (k, v) in patch_obj {
                        if is_dur
                            && k == "options"
                            && v.as_array().is_some_and(|a| a.is_empty())
                        {
                            continue;
                        }
                        base_obj.insert(k.clone(), v.clone());
                    }
                }
            }
            if is_dur {
                duration_slider_seed::normalize_duration_param_value(&mut p);
            } else {
                sanitize_merged_param_override(&base_snapshot, patch, &mut p);
            }
            p
        })
        .filter(|p| p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true))
        .collect();

    // 追加新增参数
    if let Some(adds) = overrides.get("add").and_then(|v| v.as_array()) {
        result.extend(adds.clone());
    }

    json!(result)
}

/// 管理端模型 IO 编辑器用的完整口目录（对齐 frontend schemeIo.ts full*Catalog）
/// 视频未出现在方案里的口默认 enabled=false，避免铺齐后误开。
fn full_io_catalog(scheme_type: &str) -> Option<(serde_json::Value, serde_json::Value)> {
    match scheme_type {
        "image" => {
            let io = default_image_scheme_io();
            Some((
                io.get("inputs").cloned().unwrap_or(json!([])),
                io.get("outputs").cloned().unwrap_or(json!([])),
            ))
        }
        "video" => Some((
            json!([
                {
                    "key": "prompt",
                    "label": "提示词",
                    "enabled": false,
                    "modality": "text",
                    "handle_prefix": "Prompt",
                    "bind_key": "prompt",
                    "accepts": ["prompt"],
                    "required": true,
                    "max": 1
                },
                {
                    "key": "negative_prompt",
                    "label": "反向提示词",
                    "enabled": false,
                    "modality": "text",
                    "handle_prefix": "Negative Prompt",
                    "bind_key": "negative_prompt",
                    "accepts": ["prompt"],
                    "max": 1
                },
                {
                    "key": "start_frame",
                    "label": "首帧",
                    "enabled": false,
                    "modality": "image",
                    "handle_prefix": "Start Frame",
                    "bind_key": "image_url",
                    "accepts": ["asset", "ai_image", "preview"],
                    "accept_asset_kinds": ["image"],
                    "max": 1
                },
                {
                    "key": "end_frame",
                    "label": "尾帧",
                    "enabled": false,
                    "modality": "image",
                    "handle_prefix": "End Frame",
                    "bind_key": "end_image_url",
                    "accepts": ["asset", "ai_image", "preview"],
                    "accept_asset_kinds": ["image"],
                    "max": 1
                },
                {
                    "key": "reference_images",
                    "label": "参考图",
                    "enabled": false,
                    "modality": "image",
                    "handle_prefix": "Reference Images",
                    "bind_key": "image_urls",
                    "accepts": ["asset", "ai_image", "preview"],
                    "accept_asset_kinds": ["image"],
                    "max": 9,
                    "expandable": true,
                    "default_count": 1
                },
                {
                    "key": "reference_videos",
                    "label": "参考视频",
                    "enabled": false,
                    "modality": "video",
                    "handle_prefix": "Reference Videos",
                    "bind_key": "video_urls",
                    "accepts": ["asset", "ai_video", "preview"],
                    "accept_asset_kinds": ["video"],
                    "max": 3,
                    "expandable": true,
                    "default_count": 1
                },
                {
                    "key": "reference_audio",
                    "label": "参考音频",
                    "enabled": false,
                    "modality": "audio",
                    "handle_prefix": "Reference Audio",
                    "bind_key": "audio_urls",
                    "accepts": ["asset"],
                    "accept_asset_kinds": ["audio"],
                    "max": 3,
                    "expandable": true,
                    "default_count": 1
                },
                {
                    "key": "source_video",
                    "label": "源视频",
                    "enabled": false,
                    "modality": "video",
                    "handle_prefix": "Source Video",
                    "bind_key": "video_url",
                    "accepts": ["asset", "ai_video", "preview"],
                    "accept_asset_kinds": ["video"],
                    "max": 1
                }
            ]),
            json!([
                {
                    "key": "video",
                    "label": "视频",
                    "enabled": false,
                    "modality": "video",
                    "handle_prefix": "Video",
                    "result_key": "video_url",
                    "max": 1
                },
                {
                    "key": "last_frame_image",
                    "label": "最后一帧",
                    "enabled": false,
                    "modality": "image",
                    "handle_prefix": "Last Frame",
                    "result_key": "last_frame_image_url",
                    "max": 1
                }
            ]),
        )),
        "audio" => {
            let io = doubao_tts_2_seed::doubao_tts_2_scheme_io();
            Some((
                io.get("inputs").cloned().unwrap_or(json!([])),
                io.get("outputs").cloned().unwrap_or(json!([])),
            ))
        }
        "chat" => {
            let io = doubao_seed_evolving_seed::default_chat_scheme_io();
            Some((
                io.get("inputs").cloned().unwrap_or(json!([])),
                io.get("outputs").cloned().unwrap_or(json!([])),
            ))
        }
        "media_tool" => Some((
            json!([
                {
                    "key": "input_video",
                    "label": "待处理视频",
                    "enabled": false,
                    "modality": "video",
                    "handle_prefix": "Video",
                    "bind_key": "video_urls",
                    "accepts": ["asset", "ai_video", "video", "preview"],
                    "accept_asset_kinds": ["video"],
                    "max": 1,
                    "required": true
                },
                {
                    "key": "prompt",
                    "label": "提示词",
                    "enabled": false,
                    "modality": "text",
                    "handle_prefix": "Prompt",
                    "bind_key": "prompt",
                    "accepts": ["prompt"],
                    "max": 1
                },
                {
                    "key": "reference_images",
                    "label": "输入图片",
                    "enabled": false,
                    "modality": "image",
                    "handle_prefix": "Image",
                    "bind_key": "image_urls",
                    "accepts": ["asset", "ai_image", "preview", "director"],
                    "accept_asset_kinds": ["image"],
                    "max": 1
                },
                {
                    "key": "reference_videos",
                    "label": "输入视频",
                    "enabled": false,
                    "modality": "video",
                    "handle_prefix": "Video",
                    "bind_key": "video_urls",
                    "accepts": ["asset", "ai_video", "preview"],
                    "accept_asset_kinds": ["video"],
                    "max": 1
                },
                {
                    "key": "reference_audio",
                    "label": "输入音频",
                    "enabled": false,
                    "modality": "audio",
                    "handle_prefix": "Audio",
                    "bind_key": "audio_urls",
                    "accepts": ["asset", "preview"],
                    "accept_asset_kinds": ["audio"],
                    "max": 1
                }
            ]),
            json!([
                {
                    "key": "video",
                    "label": "视频",
                    "enabled": false,
                    "modality": "video",
                    "handle_prefix": "Video",
                    "result_key": "video_url",
                    "max": 1
                },
                {
                    "key": "images",
                    "label": "图片",
                    "enabled": false,
                    "modality": "image",
                    "handle_prefix": "Image",
                    "result_key": "image_url",
                    "max": 1
                },
                {
                    "key": "audio",
                    "label": "音频",
                    "enabled": false,
                    "modality": "audio",
                    "handle_prefix": "Audio",
                    "result_key": "audio_url",
                    "max": 1
                }
            ]),
        )),
        _ => None,
    }
}

/// 用完整目录铺齐口；方案已有字段覆盖目录，目录多出口补上（默认关闭）
fn merge_ports_with_catalog(
    catalog: &serde_json::Value,
    current: serde_json::Value,
) -> serde_json::Value {
    let Some(cat_arr) = catalog.as_array() else {
        return current;
    };
    let cur_arr = current.as_array().cloned().unwrap_or_default();
    let mut by_key = std::collections::HashMap::new();
    for p in &cur_arr {
        if let Some(k) = p.get("key").and_then(|v| v.as_str()) {
            by_key.insert(k.to_string(), p.clone());
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut result: Vec<serde_json::Value> = cat_arr
        .iter()
        .map(|base| {
            let key = base.get("key").and_then(|v| v.as_str()).unwrap_or("");
            seen.insert(key.to_string());
            let Some(cur) = by_key.get(key) else {
                return base.clone();
            };
            let mut next = base.clone();
            if let (Some(obj), Some(cur_obj)) = (next.as_object_mut(), cur.as_object()) {
                for (k, v) in cur_obj {
                    if k != "key" && !v.is_null() {
                        obj.insert(k.clone(), v.clone());
                    }
                }
            }
            next
        })
        .collect();
    for p in cur_arr {
        let key = p.get("key").and_then(|v| v.as_str()).unwrap_or("");
        if !key.is_empty() && !seen.contains(key) {
            result.push(p);
        }
    }
    json!(result)
}

fn coerce_io_overrides(raw: Option<serde_json::Value>) -> Option<serde_json::Value> {
    match raw {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) => serde_json::from_str(&s).ok(),
        Some(v) => Some(v),
    }
}

/// 将模型级 IO 覆写与方案 inputs/outputs 合并
/// 先按管理端同一套完整口目录铺齐，再 apply modify —— 否则方案里没有的口（参考视频/首帧等）微调会被丢掉
/// overrides 格式: { "inputs": { "modify": {"portKey": {patch}} }, "outputs": { "modify": {...} } }
fn merge_io_overrides(
    base_inputs: serde_json::Value,
    base_outputs: serde_json::Value,
    overrides: Option<serde_json::Value>,
    scheme_type: &str,
) -> (serde_json::Value, serde_json::Value) {
    fn apply_port_modify(
        base: serde_json::Value,
        modify: Option<&serde_json::Value>,
    ) -> serde_json::Value {
        const ALLOWED: &[&str] = &[
            "enabled",
            "max",
            "min",
            "expandable",
            "default_count",
            "accepts",
            "accept_asset_kinds",
            "label",
            "required",
        ];
        let Some(arr) = base.as_array() else {
            return base;
        };
        let Some(modify_obj) = modify.and_then(|v| v.as_object()) else {
            return json!(arr.clone());
        };
        let result: Vec<serde_json::Value> = arr
            .iter()
            .map(|p| {
                let key = p.get("key").and_then(|v| v.as_str()).unwrap_or("");
                let Some(patch) = modify_obj.get(key).and_then(|v| v.as_object()) else {
                    return p.clone();
                };
                let mut next = p.clone();
                if let Some(obj) = next.as_object_mut() {
                    for (k, v) in patch {
                        if ALLOWED.contains(&k.as_str()) {
                            obj.insert(k.clone(), v.clone());
                        }
                    }
                }
                next
            })
            .collect();
        json!(result)
    }

    let (base_inputs, base_outputs) = if let Some((cat_in, cat_out)) = full_io_catalog(scheme_type)
    {
        (
            merge_ports_with_catalog(&cat_in, base_inputs),
            merge_ports_with_catalog(&cat_out, base_outputs),
        )
    } else {
        (base_inputs, base_outputs)
    };

    let overrides = coerce_io_overrides(overrides);
    let input_modify = overrides
        .as_ref()
        .and_then(|o| o.get("inputs"))
        .and_then(|i| i.get("modify"));
    let output_modify = overrides
        .as_ref()
        .and_then(|o| o.get("outputs"))
        .and_then(|o| o.get("modify"));

    (
        apply_port_modify(base_inputs, input_modify),
        apply_port_modify(base_outputs, output_modify),
    )
}

/// 公开：获取体验中心配置供前端用户使用
/// 返回已启用的模型列表 + 各模型绑定的方案参数
pub(crate) async fn get_playground_public_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    claims: Option<Extension<auth::Claims>>,
    request: axum::extract::Request,
) -> AppResult<(axum::http::HeaderMap, Json<serde_json::Value>)> {
    let headers = request.headers();
    let configs = load_plugin_configs(&state, &name).await?;

    let adv_nodes_enabled = configs
        .get("pg_advanced_nodes_enabled")
        .map(|s| s == "true")
        .unwrap_or(false);
    let adv_node_preview = configs
        .get("pg_advanced_node_preview_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_volc = configs
        .get("pg_advanced_node_volc_enhance_enabled")
        .map(|s| s == "true")
        .unwrap_or(false);
    let adv_node_prompt = configs
        .get("pg_advanced_node_prompt_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_ai_video = configs
        .get("pg_advanced_node_ai_video_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_ai_image = configs
        .get("pg_advanced_node_ai_image_enabled")
        .map(|s| s == "true")
        .unwrap_or(true);
    let adv_node_agent = if name == "playground_2026" {
        false
    } else {
        configs
            .get("pg_advanced_node_agent_enabled")
            .map(|s| s == "true")
            .unwrap_or(false)
    };
    let is_pg2026 = name == "playground_2026";
    let agent_mode_enabled = if is_pg2026 {
        false
    } else {
        configs
            .get("pg_agent_mode_enabled")
            .map(|s| s == "true")
            .unwrap_or(false)
    };
    let agent_video_mode = if is_pg2026 {
        "track".to_string()
    } else {
        configs
            .get("pg_agent_video_mode")
            .cloned()
            .unwrap_or_else(|| "track".to_string())
    };
    let agent_welcome_title = if is_pg2026 {
        None
    } else {
        configs.get("pg_agent_welcome_title").cloned()
    };
    let agent_welcome_desc = if is_pg2026 {
        None
    } else {
        configs.get("pg_agent_welcome_desc").cloned()
    };
    let agent_preset_prompts: Option<serde_json::Value> = if is_pg2026 {
        None
    } else {
        configs
            .get("pg_agent_preset_prompts")
            .and_then(|s| serde_json::from_str(s).ok())
    };
    let agent_chat_models: Option<Vec<String>> = if is_pg2026 {
        None
    } else {
        configs
            .get("pg_agent_chat_models")
            .and_then(|s| serde_json::from_str(s).ok())
    };
    let volc_enhance_plugin_active = is_plugin_enabled(&state, "volcengine_enhance").await;
    let mp_plugin_active = is_plugin_enabled(&state, "model_marketplace").await;
    let mut schemes = load_schemes_from_configs(&configs, &name);
    filter_disabled_commercial_schemes(&state, &mut schemes).await;
    let (caller_user_id, forced_team_id) = if let Some(Extension(ref c)) = claims {
        (Some(c.sub.clone()), c.team_view_team_id)
    } else {
        match super::marketplace::resolve_marketplace_request_auth(&state, &headers).await {
            Some(a) => (Some(a.user_id), a.team_view_team_id),
            None => (None, None),
        }
    };
    let team_perm = if is_pg2026 {
        if let Some(ref uid) = caller_user_id {
            let team_id = match forced_team_id {
                Some(tid) if tid > 0 => tid,
                _ => crate::api::user_teams::log_view(&state, uid)
                    .await
                    .map(|v| v.team_id)
                    .unwrap_or(0),
            };
            if team_id > 0 {
                crate::relay::proxy::team_wallet::resolve_team_model_permission(
                    &state,
                    team_id,
                    uid,
                )
                .await
                .ok()
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    let (
        mp_viewer,
        mp_configs,
        mp_default_enabled,
        mp_admin_open_all,
        mp_open_all_level_ids,
        mp_global_priority_mode,
    ) = if is_pg2026 || mp_plugin_active {
        let viewer = if let Some(ref perm) = team_perm {
            super::marketplace::marketplace_viewer_for_user_id(&state, &perm.owner_user_id).await
        } else if let Some(ref uid) = caller_user_id {
            super::marketplace::marketplace_viewer_for_user_id(&state, uid).await
        } else {
            super::marketplace_visibility::MarketplaceViewer::guest()
        };
        let mp_cfgs = load_plugin_configs(&state, "model_marketplace").await?;
        let default_enabled = mp_cfgs
            .get("mp_display_mode")
            .map(|s| s.as_str())
            .unwrap_or("blacklist")
            == "blacklist";
        let admin_open_all = super::marketplace_visibility::mp_admin_open_all(&mp_cfgs);
        let open_all_level_ids = super::marketplace_visibility::mp_open_all_level_ids(&mp_cfgs);
        let global_priority_mode = super::marketplace_visibility::mp_priority_mode(&mp_cfgs);
        (
            viewer,
            mp_cfgs,
            default_enabled,
            admin_open_all,
            open_all_level_ids,
            global_priority_mode,
        )
    } else {
        (
            super::marketplace_visibility::MarketplaceViewer::guest(),
            HashMap::new(),
            true,
            true,
            None,
            super::marketplace_visibility::MpPriorityMode::OpenAllFirst,
        )
    };

    // 查出全部已启用且已上架的模型（与模型列表管理共用 MediaKit 插件显隐过滤）
    let volc_filter = crate::api::models::volc_preset_hide_sql(&state, "mid", true).await;
    let models_sql = format!(
        "SELECT * FROM models WHERE is_active = 1 AND is_listed = 1{volc_filter} ORDER BY sort_order DESC, id DESC"
    );
    let models: Vec<crate::models::Model> =
        sqlx::query_as(&state.db.format_query(&models_sql))
            .fetch_all(&state.db.pool)
            .await?;

    let types: Vec<crate::models::ModelType> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_types ORDER BY sort_order DESC, id ASC"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    let providers: Vec<crate::models::ModelProvider> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_providers ORDER BY sort_order DESC, id ASC"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    let billing_rules: Vec<crate::models::BillingRule> =
        sqlx::query_as(&state.db.format_query("SELECT * FROM billing_rules WHERE is_active = 1"))
            .fetch_all(&state.db.pool)
            .await?;

    // 读取每个类型的默认模型配置并构建集合
    let default_model_mids: serde_json::Value = configs
        .get("pg_default_model_mids")
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(json!({}));

    let mut default_mids_set = std::collections::HashSet::new();
    if let Some(arr) = default_model_mids.as_array() {
        for v in arr {
            if let Some(s) = v.as_str() {
                default_mids_set.insert(s.to_string());
            }
        }
    } else if let Some(obj) = default_model_mids.as_object() {
        for (_k, v) in obj {
            if let Some(s) = v.as_str() {
                default_mids_set.insert(s.to_string());
            }
        }
    }

    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    #[cfg(feature = "commercial_plugins")]
    let merchant_models = super::marketplace::merchant_models_for_request(&state, request.headers(), crate::api::plugins::merchant_center::brand::peer(&request), false).await?;
    #[cfg(not(feature = "commercial_plugins"))]
    let merchant_models: Option<super::marketplace::MerchantModels> = None;
    let tz: chrono_tz::Tz = site_tz.parse().unwrap_or(chrono_tz::Asia::Shanghai);
    let now_in_tz = chrono::Utc::now().with_timezone(&tz);
    let current_dt = now_in_tz.naive_local();
    let current_weekday = chrono::Datelike::weekday(&now_in_tz);

    let active_volc_mids = load_volc_active_mids(&state, volc_enhance_plugin_active).await;
    // 创作中心单模型可见白名单主体（uid, is_admin, level_id）：团队空间继承创建者可见权限，个人空间按本人判定
    let pg_viewer_uid = team_perm
        .as_ref()
        .map(|p| p.owner_user_id.as_str())
        .or(caller_user_id.as_deref());
    let pg_viewer: Option<Pg2026Viewer> = if is_pg2026 {
        if let Some(uid) = pg_viewer_uid {
            load_pg2026_viewer(&state, uid).await
        } else {
            None
        }
    } else {
        None
    };

    let mut enabled_models = Vec::new();
    let mut auto_bound_to_persist: Vec<(String, String)> = Vec::new();
    for m in &models {
        let merchant_model = merchant_models.as_ref().and_then(|models| models.get(&m.mid));
        if merchant_models.is_some() && merchant_model.is_none() { continue; }
        if merchant_model.is_some_and(|model| model.model_id != m.id) { continue; }
        let model_conf: serde_json::Value = if is_pg2026 {
            lookup_pg2026_model_config(&configs, m.id, &m.mid)
        } else {
            let new_key = format!("pg_model_id_{}", m.id);
            let old_key = format!("pg_model_{}", m.mid);
            configs.get(&new_key).or_else(|| configs.get(&old_key))
        }
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(json!({"enabled": false, "scheme_id": null}));

        let is_enabled = model_conf
            .get("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let is_agent_chat = agent_chat_models
            .as_ref()
            .is_some_and(|list| list.contains(&m.mid));
        if is_volc_preset_inactive(m, &active_volc_mids) {
            continue;
        }
        #[cfg(feature = "plugin_volcengine_enhance")]
        let include_pg2026_image_tool = is_pg2026
            && volc_enhance_plugin_active
            && (crate::api::plugins::is_image_tool_mid(&m.mid)
                || crate::api::plugins::is_image_tool_mid(&m.model_id)
                || m.library_mid
                    .as_deref()
                    .is_some_and(crate::api::plugins::is_image_tool_mid));
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        let include_pg2026_image_tool = false;
        #[cfg(feature = "plugin_volcengine_enhance")]
        let is_pg2026_volc_mediakit = is_pg2026
            && volc_enhance_plugin_active
            && (crate::api::plugins::is_volc_preset_mid(&m.mid)
                || crate::api::plugins::is_volc_preset_mid(&m.model_id)
                || m.library_mid
                    .as_deref()
                    .is_some_and(crate::api::plugins::is_volc_preset_mid));
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        let is_pg2026_volc_mediakit = false;
        if !is_enabled && !is_agent_chat && !include_pg2026_image_tool {
            continue;
        }
        if team_perm
            .as_ref()
            .is_some_and(|p| !p.scope.is_model_allowed(&m.model_id))
        {
            continue;
        }
        let is_mp_visible = || {
            let mp_config_key = format!("mp_model_id_{}", m.id);
            let mp_model_conf: serde_json::Value = mp_configs
                .get(&mp_config_key)
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_else(|| json!({}));
            let mp_is_enabled =
                super::marketplace_visibility::mp_enabled(&mp_model_conf, mp_default_enabled);
            let mp_level_ids = super::marketplace_visibility::parse_mp_level_ids(&mp_model_conf);
            let mp_level_mode = super::marketplace_visibility::parse_mp_level_mode(&mp_model_conf);
            let mp_model_priority =
                super::marketplace_visibility::parse_mp_model_priority_mode(&mp_model_conf)
                    .unwrap_or(mp_global_priority_mode);
            super::marketplace_visibility::mp_visible_to_with_priority(
                mp_is_enabled,
                &mp_level_ids,
                mp_level_mode,
                mp_viewer,
                mp_admin_open_all,
                mp_open_all_level_ids.as_deref(),
                mp_model_priority,
            )
        };
        if is_pg2026 {
            if !include_pg2026_image_tool {
                // 创作中心 2026 独立展示模式（follow_marketplace / show / hide）：
                // - follow_marketplace：沿用模型广场展示规则（火山 MediaKit 预置模型豁免广场隐藏）；
                // - show：忽略模型广场隐藏限制，仍受创作中心自身「可见范围」控制；
                // - hide：在创作中心用户端隐藏。
                let display_mode = pg2026_parse_display_mode(&model_conf);
                let mp_visible = if display_mode == Pg2026DisplayMode::FollowMarketplace
                    && !is_pg2026_volc_mediakit
                {
                    is_mp_visible()
                } else {
                    true
                };
                if !pg2026_is_conf_visible_to_viewer(
                    &model_conf,
                    is_pg2026_volc_mediakit,
                    mp_visible,
                    pg_viewer.as_ref(),
                ) {
                    continue;
                }
            }
        } else if mp_plugin_active && !is_mp_visible() {
            continue;
        }

        let sort_order = merchant_model.map_or(m.sort_order, |model| model.sort_order);

        let scheme_id = if is_pg2026 {
            let resolved = resolve_pg2026_model_scheme(
                &schemes,
                &model_conf,
                &m.mid,
                m.library_mid.as_deref(),
                &m.model_id,
            );
            if resolved.auto_matched && !resolved.scheme_id.is_empty() {
                let persisted = with_persisted_scheme_id(&model_conf, resolved.scheme_id);
                auto_bound_to_persist.push((
                    pg2026_model_config_key(m.id, &m.mid),
                    persisted.to_string(),
                ));
            }
            resolved.scheme_id
        } else {
            model_conf
                .get("scheme_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
        };
        let mut scheme = if scheme_id.is_empty() {
            None
        } else {
            schemes
                .iter()
                .find(|s| s.get("id").and_then(|v| v.as_str()) == Some(scheme_id))
        };

        let type_name = m
            .type_id
            .and_then(|tid| types.iter().find(|t| t.id == tid))
            .map(|t| t.name.clone())
            .unwrap_or_default();

        let provider = m
            .provider_id
            .and_then(|pid| providers.iter().find(|p| p.id == pid));
        let provider_name = provider
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let provider_sort_order = provider.map(|p| p.sort_order);

        // 图像工具没有生图方案。未绑定或方案已删除时，不要套第一条图片方案。
        if scheme.is_none() && !include_pg2026_image_tool && !type_name.is_empty() {
            let lower_type = type_name.to_lowercase();
            let type_key = if is_pg2026
                && (type_name.contains("媒体工具") || lower_type.contains("media tool"))
            {
                "media_tool"
            } else if type_name.contains("视频") || type_name.contains("媒体工具") {
                "video"
            } else if type_name.contains("图片") {
                "image"
            } else if type_name.contains("聊天") && !is_pg2026 {
                "chat"
            } else if is_pg2026 && (type_name.contains("音频") || type_name.contains("语音")) {
                "audio"
            } else {
                ""
            };
            if !type_key.is_empty() {
                scheme = schemes
                    .iter()
                    .find(|s| s.get("type").and_then(|v| v.as_str()) == Some(type_key));
            }
        }

        let scheme_type = if include_pg2026_image_tool {
            "image"
        } else {
            scheme
                .and_then(|s| s.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
        };

        let (pub_global_en, pub_global, pub_base_global, eff_site, _, res_discounts_opt) =
            super::marketplace::resolve_public_model_discounts(
                m.site_discount,
                m.global_discount,
                m.site_discount_enabled,
                m.global_discount_enabled,
                &m.discount_schedule,
                current_dt,
                current_weekday,
            );
        let pub_cache_read_global =
            super::marketplace::resolve_public_cache_read_global_discount(
                eff_site,
                pub_global,
                m.cache_read_site_discount,
                m.cache_read_site_discount_enabled,
                m.cache_read_global_discount,
                m.cache_read_global_discount_enabled,
                m.site_discount_enabled,
                m.global_discount_enabled,
            );

        let billing_info = m
            .billing_rule_id
            .and_then(|bid| billing_rules.iter().find(|b| b.id == bid))
            .map(|b| {
                let mut bj = json!({
                    "billing_type": b.billing_type,
                    "prompt_rate": b.prompt_rate,
                    "completion_rate": b.completion_rate,
                    "cached_rate": b.cached_rate,
                    "claude_cache_creation_rate": b.claude_cache_creation_rate,
                    "claude_cache_read_rate": b.claude_cache_read_rate,
                    "fixed_rate": b.fixed_rate,
                    "duration_rate": b.duration_rate,
                    "pricing_tiers": b.pricing_tiers,
                    "billing_rule": b.billing_rule,
                    "extended_config": super::marketplace::sanitize_public_extended_config(&b.extended_config),
                    "base_global_discount": pub_base_global,
                    "cache_read_global_discount": pub_cache_read_global,
                });
                if let Some(ref res_map) = res_discounts_opt {
                    bj["resolution_discounts"] = json!(res_map);
                }
                bj
            })
            .unwrap_or(json!(null));

        let (mut merged_inputs, merged_outputs) = merge_io_overrides(
            scheme
                .and_then(|s| s.get("inputs"))
                .cloned()
                .unwrap_or(json!([])),
            scheme
                .and_then(|s| s.get("outputs"))
                .cloned()
                .unwrap_or(json!([])),
            model_conf.get("io_overrides").cloned(),
            scheme_type,
        );

        let scheme_id_str = scheme
            .and_then(|s| s.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if scheme_id_str == "openai_video"
            || seedance2_seed::is_seedance2_scheme_id(scheme_id_str)
            || dashscope_video_seed::is_wan3_family_scheme_id(scheme_id_str)
            || scheme_id_str == happywan_video_seed::HAPPYWAN_SCHEME_ID
        {
            if let Some(arr) = merged_inputs.as_array_mut() {
                arr.retain(|p| {
                    let k = p.get("key").and_then(|v| v.as_str());
                    let b = p.get("bind_key").and_then(|v| v.as_str());
                    k != Some("negative_prompt") && b != Some("negative_prompt")
                });
            }
        }

        let max_reference_images = merged_inputs
            .as_array()
            .and_then(|arr| {
                arr.iter().find(|p| {
                    let enabled = p.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
                    if !enabled {
                        return false;
                    }
                    p.get("key").and_then(|v| v.as_str()) == Some("reference_images")
                        || matches!(
                            p.get("bind_key").and_then(|v| v.as_str()),
                            Some("image_urls") | Some("reference_urls")
                        )
                })
            })
            .and_then(|p| p.get("max").and_then(|v| v.as_i64()))
            .filter(|n| *n >= 0)
            .or_else(|| {
                scheme
                    .and_then(|s| s.get("max_reference_images"))
                    .and_then(|v| v.as_i64())
            })
            .unwrap_or(7);
        let mut final_params = merge_param_overrides(
            scheme
                .and_then(|s| s.get("params"))
                .cloned()
                .unwrap_or(json!([])),
            model_conf.get("param_overrides").cloned(),
        );
        if is_pg2026 && scheme_type == "audio" {
            super::voice_library::strip_voice_from_params(&mut final_params);
        }
        if is_pg2026
            && seedream_5_0_pro_seed::is_seedream_5_0_pro_model(
                &format!("{} {}", m.model_id, m.model_id_alias),
                &m.name,
            )
        {
            final_params = seedream_5_0_pro_seed::lock_image_count_to_one(final_params);
            final_params = seedream_5_0_pro_seed::ensure_layer_decomposition_param(final_params);
        }

        let is_default = default_mids_set.contains(&m.mid);
        let mut row = json!({
            "id": m.id,
            "mid": m.mid,
            "name": m.name,
            "model_id": m.model_id,
            "description": m.description,
            "logo": m.logo,
            "type_name": type_name,
            "is_default": is_default,
            "provider_id": m.provider_id,
            "provider_name": provider_name,
            "scheme_id": scheme_id,
            "scheme_name": scheme.and_then(|s| s.get("name")).and_then(|v| v.as_str()).unwrap_or(""),
            "scheme_type": scheme_type,
            "max_reference_images": max_reference_images,
            "endpoint": scheme.and_then(|s| s.get("endpoint")).and_then(|v| v.as_str()).unwrap_or(""),
            "poll_endpoint": scheme.and_then(|s| s.get("poll_endpoint")).and_then(|v| v.as_str()).unwrap_or(""),
            "billing": billing_info,
            "sort_order": sort_order,
            "global_discount": pub_global,
            "base_global_discount": pub_base_global,
            "global_discount_enabled": pub_global_en,
            "cache_read_global_discount": pub_cache_read_global,
            "params": final_params,
            "inputs": merged_inputs,
            "outputs": merged_outputs,
        });
        if let Some(merchant_model) = merchant_model {
            row["price_factor"] = json!(merchant_model.ratio);
            row["global_discount_enabled"] = json!(0);
            if let (Some(billing), Some(fresh)) = (row.get_mut("billing").and_then(serde_json::Value::as_object_mut), merchant_model.billing.as_object()) {
                billing.extend(fresh.clone());
            } else {
                row["billing"] = merchant_model.billing.clone();
            }
            if let Some(billing) = row.get_mut("billing").and_then(serde_json::Value::as_object_mut) {
                billing.remove("resolution_discounts");
            }
        }
        if is_pg2026 {
            row["allow_text_to_video"] = scheme
                .and_then(|s| s.get("allow_text_to_video"))
                .cloned()
                .unwrap_or(json!(true));
            if let Some(order) = provider_sort_order {
                row["provider_sort_order"] = json!(order);
            }
            let attrs = pg2026_parse_attr_list(m.feature_attributes.as_deref());
            let mapped = pg2026_keys_from_attrs(&attrs, &type_name);
            let keys = if mapped.is_empty() {
                pg2026_sanitize_feature_keys(
                    &pg2026_parse_feature_keys(model_conf.get("feature_keys")),
                    &type_name,
                )
            } else {
                mapped
            };
            row["feature_attributes"] = json!(attrs);
            row["feature_keys"] = json!(keys);
            if pg2026_is_chat_type(&type_name) {
                if let Some(p) = model_conf.get("input_protocol").and_then(|v| v.as_str()) {
                    if let Some(id) = pg2026_sanitize_input_protocol(Some(p)) {
                        row["input_protocol"] = json!(id);
                    }
                }
                if let Some(p) = model_conf.get("thinking_profile").and_then(|v| v.as_str()) {
                    if let Some(id) = pg2026_sanitize_thinking_profile(Some(p)) {
                        row["thinking_profile"] = json!(id);
                    }
                }
            }
            if scheme_type == "image" {
                let from_model = model_conf.get("image_special_params").cloned();
                let from_scheme = scheme.and_then(|s| s.get("image_special_params")).cloned();
                let model_on = from_model
                    .as_ref()
                    .and_then(|v| v.get("enabled"))
                    .and_then(|v| v.as_bool())
                    == Some(true);
                let model_off = from_model
                    .as_ref()
                    .and_then(|v| v.get("enabled"))
                    .and_then(|v| v.as_bool())
                    == Some(false);
                if model_on {
                    row["image_special_params"] = from_model.unwrap();
                } else if !model_off {
                    if let Some(isp) = from_scheme {
                        row["image_special_params"] = isp;
                    }
                }
            }
            if scheme_type == "image" || scheme_type == "video" {
                #[cfg(feature = "commercial_plugins")]
                {
                    row["prompt_optimize"] = crate::api::plugins::playground_2026::prompt_optimize::public_body_json(
                        crate::api::plugins::playground_2026::prompt_optimize::resolve_model_body(
                            Some(&model_conf),
                            scheme,
                        ),
                    );
                }
            }
            if scheme_type == "audio" {
                row["voice_library"] = super::voice_library::public_library_json(
                    super::voice_library::resolve_model_library(Some(&model_conf), scheme),
                );
            }
            row["temp_storage_enabled"] = json!(model_conf
                .get("temp_storage_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false));
            row["temp_storage_minutes"] = json!(sanitize_temp_storage_minutes(
                model_conf.get("temp_storage_minutes").and_then(|v| v.as_i64())
            ));
        }
        enabled_models.push(row);
    }

    if is_pg2026 && !auto_bound_to_persist.is_empty() {
        persist_pg2026_model_configs(&state, &auto_bound_to_persist).await;
    }

    // 根据 sort_order 对已启用的模型进行降序排序
    enabled_models.sort_by(|a, b| {
        let sa = a.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
        let sb = b.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
        sb.cmp(&sa)
    });

    let mut advanced_nodes = json!({
        "enabled": adv_nodes_enabled,
        "preview_enabled": adv_node_preview,
        "volc_enhance_enabled": adv_node_volc,
        "volc_enhance_plugin_active": volc_enhance_plugin_active,
        "prompt_enabled": adv_node_prompt,
        "ai_video_enabled": adv_node_ai_video,
        "ai_image_enabled": adv_node_ai_image,
        "agent_enabled": adv_node_agent,
    });
    if is_pg2026 {
        populate_pg2026_workflow_flags(&configs, &mut advanced_nodes);
    }
    let visible_mids: std::collections::HashSet<&str> = enabled_models
        .iter()
        .filter_map(|m| m.get("mid").and_then(|v| v.as_str()))
        .collect();
    if !is_pg2026 {
        let filtered_agent_chat_models = agent_chat_models.map(|list| {
            list.into_iter()
                .filter(|mid| visible_mids.contains(mid.as_str()))
                .collect::<Vec<_>>()
        });
        advanced_nodes["agent_mode_enabled"] = json!(agent_mode_enabled);
        advanced_nodes["agent_video_mode"] = json!(agent_video_mode);
        advanced_nodes["agent_welcome_title"] = json!(agent_welcome_title);
        advanced_nodes["agent_welcome_desc"] = json!(agent_welcome_desc);
        advanced_nodes["agent_preset_prompts"] = json!(agent_preset_prompts);
        advanced_nodes["agent_chat_models"] = json!(filtered_agent_chat_models);
    }

    let default_model_mids = if is_pg2026 || mp_plugin_active || merchant_models.is_some() {
        match default_model_mids {
            serde_json::Value::Array(arr) => serde_json::Value::Array(
                arr.into_iter()
                    .filter(|v| v.as_str().map(|s| visible_mids.contains(s)).unwrap_or(false))
                    .collect(),
            ),
            serde_json::Value::Object(map) => serde_json::Value::Object(
                map.into_iter()
                    .filter(|(_, v)| v.as_str().map(|s| visible_mids.contains(s)).unwrap_or(false))
                    .collect(),
            ),
            other => other,
        }
    } else {
        default_model_mids
    };

    let mut body = json!({
        "models": enabled_models,
        "default_model_mids": default_model_mids,
        "advanced_nodes": advanced_nodes,
    });
    if is_pg2026 {
        body["feature_catalog"] = pg2026_feature_catalog(&types);
        #[cfg(feature = "commercial_plugins")]
        {
            body["error_mappings"] = crate::api::plugins::error_mapping::public_playground_rules();
            let po_enabled = crate::api::plugins::playground_2026::prompt_optimize::config_enabled(
                configs
                    .get(crate::api::plugins::playground_2026::prompt_optimize::ENABLED_KEY)
                    .map(|s| s.as_str()),
            );
            body["prompt_optimize_enabled"] = json!(po_enabled);
            body["prompt_optimize_llm"] = if po_enabled {
                let preferred = configs
                    .get(crate::api::plugins::playground_2026::prompt_optimize::CONFIG_KEY)
                    .map(|s| s.as_str())
                    .unwrap_or("");
                let llm = crate::api::plugins::playground_2026::prompt_optimize::public_llm_json(
                    &state, preferred,
                )
                .await;
                let llm_model_id = llm.get("model_id").and_then(|v| v.as_str()).unwrap_or("");
                if team_perm
                    .as_ref()
                    .is_some_and(|p| !llm_model_id.is_empty() && !p.scope.is_model_allowed(llm_model_id))
                {
                    serde_json::Value::Null
                } else {
                    llm
                }
            } else {
                serde_json::Value::Null
            };
            body["theme_style"] =
                crate::api::plugins::playground_2026::theme_style::from_configs(&configs);
        }
    }
    Ok(super::private_json(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playground_2026_drops_seedance_1_5_pro_scheme() {
        let pg2026 = get_default_schemes_for("playground_2026");
        assert!(pg2026
            .iter()
            .all(|s| s.get("id").and_then(|v| v.as_str()) != Some("seedance1.5pro")));
        let legacy = get_default_schemes_for("playground");
        assert!(legacy
            .iter()
            .any(|s| s.get("id").and_then(|v| v.as_str()) == Some("seedance1.5pro")));
    }

    #[test]
    fn playground_2026_has_doubao_seed_evolving_chat_scheme() {
        let pg2026 = get_default_schemes_for("playground_2026");
        let scheme = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("doubao_seed_evolving"));
        assert!(scheme.is_some());
        let params = scheme.unwrap().get("params").and_then(|v| v.as_array());
        let keys: Vec<&str> = params
            .unwrap()
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert!(!keys.contains(&"thinking"));
        assert!(keys.contains(&"temperature"));
        assert!(keys.contains(&"max_tokens"));
        let io_keys: Vec<&str> = scheme
            .unwrap()
            .get("inputs")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert!(io_keys.contains(&"thinking"));
        let thinking_on = scheme
            .unwrap()
            .get("inputs")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("thinking"))
            .and_then(|p| p.get("enabled"))
            .and_then(|v| v.as_bool());
        assert_eq!(thinking_on, Some(true));
        let temp = scheme
            .unwrap()
            .get("params")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("temperature"))
            .unwrap();
        assert_eq!(temp.get("default").and_then(|v| v.as_f64()), Some(1.0));
        let max_tokens = scheme
            .unwrap()
            .get("params")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("max_tokens"))
            .unwrap();
        let opts = max_tokens
            .get("options")
            .and_then(|v| v.as_array())
            .unwrap();
        assert!(opts.iter().any(|v| v.as_i64() == Some(131072)));
        let legacy = get_default_schemes_for("playground");
        assert!(legacy
            .iter()
            .all(|s| s.get("id").and_then(|v| v.as_str()) != Some("doubao_seed_evolving")));
    }

    #[test]
    fn playground_2026_has_seed_audio_scheme() {
        let pg2026 = get_default_schemes_for("playground_2026");
        let scheme = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("doubao_seed_audio_1_0"))
            .expect("doubao_seed_audio_1_0");
        assert_eq!(scheme.get("type").and_then(|v| v.as_str()), Some("audio"));
        assert_eq!(
            scheme.get("endpoint").and_then(|v| v.as_str()),
            Some("/v1/audio/speech")
        );
        let voice = scheme.get("voice_library").expect("voice_library");
        assert_eq!(voice.get("enabled").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(
            voice.get("catalog").and_then(|v| v.as_str()),
            Some("doubao_tts_2_0")
        );
        let inputs = scheme.get("inputs").and_then(|v| v.as_array()).expect("inputs");
        let image = inputs
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("reference_image"))
            .expect("reference_image");
        assert_eq!(image.get("max").and_then(|v| v.as_i64()), Some(1));
        let audio = inputs
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("reference_audio"))
            .expect("reference_audio");
        assert_eq!(audio.get("max").and_then(|v| v.as_i64()), Some(3));
    }

    #[test]
    fn playground_2026_has_doubao_tts_voice_library() {
        let pg2026 = get_default_schemes_for("playground_2026");
        let scheme = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("doubao_tts_2_0"))
            .expect("doubao_tts_2_0");
        assert_eq!(scheme.get("type").and_then(|v| v.as_str()), Some("audio"));
        let keys: Vec<&str> = scheme
            .get("params")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert!(!keys.contains(&"voice"));
        assert!(keys.contains(&"speed"));
        assert_eq!(
            scheme
                .get("voice_library")
                .and_then(|v| v.get("enabled"))
                .and_then(|v| v.as_bool()),
            Some(true)
        );
        assert_eq!(
            scheme
                .get("voice_library")
                .and_then(|v| v.get("catalog"))
                .and_then(|v| v.as_str()),
            Some("doubao_tts_2_0")
        );
        assert_eq!(
            scheme
                .get("voice_library")
                .and_then(|v| v.get("default"))
                .and_then(|v| v.as_str()),
            Some("zh_female_vv_uranus_bigtts")
        );
    }

    #[test]
    fn playground_2026_drops_generic_chat_schemes() {
        let pg2026 = get_default_schemes_for("playground_2026");
        for id in ["chat_standard", "chat_creative", "chat_precise"] {
            assert!(
                pg2026
                    .iter()
                    .all(|s| s.get("id").and_then(|v| v.as_str()) != Some(id)),
                "{id} should be removed from playground_2026"
            );
        }
        let legacy = get_default_schemes_for("playground");
        for id in ["chat_standard", "chat_creative", "chat_precise"] {
            assert!(
                legacy
                    .iter()
                    .any(|s| s.get("id").and_then(|v| v.as_str()) == Some(id)),
                "{id} should remain on legacy playground"
            );
        }
    }

    #[test]
    fn playground_2026_has_grok_4_6_chat_scheme() {
        let pg2026 = get_default_schemes_for("playground_2026");
        assert!(
            pg2026
                .iter()
                .any(|s| s.get("id").and_then(|v| v.as_str()) == Some("grok_4_6")),
            "grok_4_6 should be injected for playground_2026"
        );
        let legacy = get_default_schemes_for("playground");
        assert!(
            legacy
                .iter()
                .all(|s| s.get("id").and_then(|v| v.as_str()) != Some("grok_4_6")),
            "grok_4_6 must not be injected into legacy playground"
        );
    }

    #[test]
    fn playground_2026_has_glm_and_deepseek_chat_schemes() {
        let pg2026 = get_default_schemes_for("playground_2026");
        let glm = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("glm_5_2"))
            .expect("glm_5_2");
        let glm53 = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("glm_5_3"))
            .expect("glm_5_3");
        let ds = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("deepseek_v4_pro"))
            .expect("deepseek_v4_pro");
        let qwen = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("qwen_3_7_max"))
            .expect("qwen_3_7_max");
        for scheme in [glm, glm53, ds, qwen] {
            let keys: Vec<&str> = scheme
                .get("params")
                .and_then(|v| v.as_array())
                .unwrap()
                .iter()
                .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
                .collect();
            assert!(!keys.contains(&"thinking"));
            let thinking_on = scheme
                .get("inputs")
                .and_then(|v| v.as_array())
                .unwrap()
                .iter()
                .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("thinking"))
                .and_then(|p| p.get("enabled"))
                .and_then(|v| v.as_bool());
            assert_eq!(thinking_on, Some(true));
        }
        let temp = glm
            .get("params")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("temperature"))
            .unwrap();
        assert_eq!(temp.get("max").and_then(|v| v.as_f64()), Some(1.0));
        let legacy = get_default_schemes_for("playground");
        assert!(legacy.iter().all(|s| {
            !matches!(
                s.get("id").and_then(|v| v.as_str()),
                Some("glm_5_2" | "glm_5_3" | "deepseek_v4_pro" | "qwen_3_7_max" | "claude_fable_5" | "gpt_6_astra")
            )
        }));
    }

    #[test]
    fn playground_2026_has_claude_fable_chat_scheme() {
        let pg2026 = get_default_schemes_for("playground_2026");
        let scheme = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("claude_fable_5"))
            .expect("claude_fable_5");
        assert_eq!(scheme.get("type").and_then(|v| v.as_str()), Some("chat"));
        assert_eq!(
            scheme.get("is_system").and_then(|v| v.as_bool()),
            Some(true)
        );
        let keys: Vec<&str> = scheme
            .get("params")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert!(keys.contains(&"temperature"));
        assert!(keys.contains(&"max_tokens"));
        assert!(!keys.contains(&"top_p"));
        assert!(!keys.contains(&"thinking"));
        let thinking_on = scheme
            .get("inputs")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("thinking"))
            .and_then(|p| p.get("enabled"))
            .and_then(|v| v.as_bool());
        assert_eq!(thinking_on, Some(false));
    }

    #[test]
    fn playground_2026_has_gpt_6_astra_chat_scheme() {
        let pg2026 = get_default_schemes_for("playground_2026");
        let scheme = pg2026
            .iter()
            .find(|s| s.get("id").and_then(|v| v.as_str()) == Some("gpt_6_astra"))
            .expect("gpt_6_astra");
        assert_eq!(scheme.get("type").and_then(|v| v.as_str()), Some("chat"));
        let keys: Vec<&str> = scheme
            .get("params")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert!(keys.contains(&"max_completion_tokens"));
        assert!(!keys.contains(&"temperature"));
        assert!(!keys.contains(&"top_p"));
        assert!(!keys.contains(&"max_tokens"));
        let thinking_on = scheme
            .get("inputs")
            .and_then(|v| v.as_array())
            .unwrap()
            .iter()
            .find(|p| p.get("key").and_then(|v| v.as_str()) == Some("thinking"))
            .and_then(|p| p.get("enabled"))
            .and_then(|v| v.as_bool());
        assert_eq!(thinking_on, Some(true));
        let legacy = get_default_schemes_for("playground");
        assert!(legacy
            .iter()
            .all(|s| s.get("id").and_then(|v| v.as_str()) != Some("gpt_6_astra")));
    }

    #[test]
    fn playground_2026_scheme_default_model_ids_auto_match_and_override() {
        let schemes = get_default_schemes_for("playground_2026");

        // 1. 内置方案种子携带官方默认模型 ID，且完全匹配（忽略大小写与首尾空白）
        let empty_conf = json!({"enabled": true, "scheme_id": null});
        let matched = resolve_pg2026_model_scheme(
            &schemes,
            &empty_conf,
            "310001",
            None,
            "  DOUBAO-SEEDANCE-2-0-260128 ",
        );
        assert_eq!(matched.scheme_id, "seedance2.0");
        assert!(matched.auto_matched);
        assert!(!matched.unbound);

        // 2. 子串不触发匹配，必须完全匹配
        let partial = resolve_pg2026_model_scheme(
            &schemes,
            &empty_conf,
            "310099",
            None,
            "doubao-seedance-2-0",
        );
        assert_eq!(partial.scheme_id, "");
        assert!(!partial.auto_matched);

        // 3. 创作模型管理手动绑定优先于方案默认支持模型 ID
        let manual_conf = json!({"enabled": true, "scheme_id": "seedance2.5"});
        let manual = resolve_pg2026_model_scheme(
            &schemes,
            &manual_conf,
            "310001",
            None,
            "doubao-seedance-2-0-260128",
        );
        assert_eq!(manual.scheme_id, "seedance2.5");
        assert!(!manual.auto_matched);
        assert!(!manual.unbound);

        // 4. 管理员显式取消绑定后不再被默认模型 ID 重新匹配
        let unbound_conf = json!({"enabled": true, "scheme_id": null, "scheme_unbound": true});
        let unbound = resolve_pg2026_model_scheme(
            &schemes,
            &unbound_conf,
            "310001",
            None,
            "doubao-seedance-2-0-260128",
        );
        assert_eq!(unbound.scheme_id, "");
        assert!(!unbound.auto_matched);
        assert!(unbound.unbound);

        // 5. 管理员在库里清空 default_model_ids 为 [] 时不被种子重新覆盖
        let mut custom_scheme = json!({
            "id": "seedance2.0",
            "default_model_ids": []
        });
        seed_pg2026_scheme_default_model_ids(&mut custom_scheme);
        assert_eq!(
            custom_scheme
                .get("default_model_ids")
                .and_then(|v| v.as_array())
                .map(Vec::len),
            Some(0)
        );
    }

    #[test]
    fn playground_2026_scheme_sort_order_and_timestamps_diff_on_save() {
        let prev = vec![
            json!({
                "id": "a",
                "name": "Scheme A",
                "sort_order": 0,
                "created_at": "2026-10-01T00:00:00Z",
                "updated_at": "2026-10-02T00:00:00Z"
            }),
            json!({
                "id": "b",
                "name": "Scheme B",
                "sort_order": 10,
                "created_at": "2026-10-01T00:00:00Z",
                "updated_at": "2026-10-05T00:00:00Z"
            }),
        ];
        let mut next = vec![
            json!({
                "id": "a",
                "name": "Scheme A",
                "sort_order": 0,
                "created_at": "2026-10-01T00:00:00Z",
                "updated_at": "2026-10-02T00:00:00Z"
            }),
            json!({
                "id": "b",
                "name": "Scheme B",
                "sort_order": 25,
                "created_at": "2026-10-01T00:00:00Z",
                "updated_at": "2026-10-05T00:00:00Z"
            }),
            json!({
                "id": "c",
                "name": "Scheme C",
                "sort_order": 5
            }),
        ];
        let now = "2026-11-29T04:00:00Z";
        apply_scheme_sort_and_timestamps_on_save(&mut next, &prev, now);

        // 未改动方案保持原有时间
        assert_eq!(next[0]["created_at"], "2026-10-01T00:00:00Z");
        assert_eq!(next[0]["updated_at"], "2026-10-02T00:00:00Z");
        // 仅改排序的方案保留 created_at 并更新 updated_at
        assert_eq!(next[1]["sort_order"], 25);
        assert_eq!(next[1]["created_at"], "2026-10-01T00:00:00Z");
        assert_eq!(next[1]["updated_at"], now);
        // 新建方案写入 created_at 与 updated_at
        assert_eq!(next[2]["sort_order"], 5);
        assert_eq!(next[2]["created_at"], now);
        assert_eq!(next[2]["updated_at"], now);
    }

    #[test]
    fn merge_param_overrides_heals_corrupted_choice_default_and_preserves_radio() {
        let base = json!([
            {
                "key": "resolution",
                "label": "目标分辨率",
                "type": "select",
                "data_type": "string",
                "required": false,
                "options": ["540p", "720p", "1080p", "2k", "4k"],
                "default": null
            },
            {
                "key": "fps",
                "label": "目标帧率",
                "type": "select",
                "data_type": "string",
                "required": false,
                "options": ["24", "30", "60", "120"],
                "default": null
            },
            {
                "key": "scene",
                "label": "场景类型",
                "type": "select",
                "data_type": "string",
                "options": ["aigc", "ugc"],
                "default": "aigc"
            }
        ]);
        let overrides = json!({
            "modify": {
                "resolution": {
                    "type": "radio",
                    "data_type": "boolean",
                    "options": ["", "720p", "1080p", "4k"],
                    "default": false
                },
                "fps": {
                    "type": "switch",
                    "data_type": "boolean",
                    "default": false
                },
                "scene": {
                    "type": "radio",
                    "default": false
                }
            },
            "remove": [],
            "add": []
        });
        let merged = merge_param_overrides(base, Some(overrides));
        let arr = merged.as_array().expect("merged array");

        // resolution: 保留合法的 radio，清洗空串和 false 默认值为 null
        assert_eq!(arr[0]["type"], "radio");
        assert_eq!(arr[0]["data_type"], "string");
        assert_eq!(arr[0]["required"], false);
        assert_eq!(arr[0]["options"], json!(["720p", "1080p", "4k"]));
        assert!(arr[0]["default"].is_null());

        // fps: 非法 switch 回退 select，false 默认值清洗为 null
        assert_eq!(arr[1]["type"], "select");
        assert_eq!(arr[1]["data_type"], "string");
        assert_eq!(arr[1]["required"], false);
        assert!(arr[1]["default"].is_null());

        // scene: 必填离散参数非法 false 回退方案默认 aigc
        assert_eq!(arr[2]["type"], "radio");
        assert_eq!(arr[2]["default"], "aigc");
    }

    #[test]
    fn playground_2026_mid_binding_persists_across_model_id_changes() {
        let schemes = get_default_schemes_for("playground_2026");

        // 1. 规范键优先使用不可变 MID，仅无 MID 时回退到主键 ID
        assert_eq!(pg2026_model_config_key(42, " 300105 "), "pg_model_mid_300105");
        assert_eq!(pg2026_model_config_key(42, "   "), "pg_model_id_42");

        // 2. 读取优先级：pg_model_mid_{mid} > pg_model_id_{id} > 古早 pg_model_{mid}
        let mut cfgs = HashMap::new();
        cfgs.insert("pg_model_300105".to_string(), r#"{"scheme_id":"legacy"}"#.to_string());
        assert_eq!(
            lookup_pg2026_model_config(&cfgs, 42, "300105").map(String::as_str),
            Some(r#"{"scheme_id":"legacy"}"#)
        );
        cfgs.insert("pg_model_id_42".to_string(), r#"{"scheme_id":"pk_bound"}"#.to_string());
        assert_eq!(
            lookup_pg2026_model_config(&cfgs, 42, "300105").map(String::as_str),
            Some(r#"{"scheme_id":"pk_bound"}"#)
        );
        cfgs.insert("pg_model_mid_300105".to_string(), r#"{"scheme_id":"seedance2.0"}"#.to_string());
        assert_eq!(
            lookup_pg2026_model_config(&cfgs, 42, "300105").map(String::as_str),
            Some(r#"{"scheme_id":"seedance2.0"}"#)
        );

        // 3. 首次按默认模型 ID 命中后按 MID 固化；之后无论模型 ID 改为自定义串还是改为另一方案的默认 ID，绑定方案不变不丢
        let initial_conf = json!({"enabled": true, "scheme_id": null});
        let first = resolve_pg2026_model_scheme(
            &schemes,
            &initial_conf,
            "300105",
            None,
            "doubao-seedance-2-0-260128",
        );
        assert_eq!(first.scheme_id, "seedance2.0");
        assert!(first.auto_matched);

        let persisted = with_persisted_scheme_id(&initial_conf, first.scheme_id);
        assert_eq!(persisted["scheme_id"], "seedance2.0");
        assert_eq!(persisted["enabled"], true);

        let after_custom_rename = resolve_pg2026_model_scheme(
            &schemes,
            &persisted,
            "300105",
            None,
            "my-renamed-video-id",
        );
        assert_eq!(after_custom_rename.scheme_id, "seedance2.0");
        assert!(!after_custom_rename.auto_matched);

        let after_other_scheme_rename = resolve_pg2026_model_scheme(
            &schemes,
            &persisted,
            "300105",
            None,
            "doubao-seedance-2-5-260628",
        );
        assert_eq!(after_other_scheme_rename.scheme_id, "seedance2.0");
        assert!(!after_other_scheme_rename.auto_matched);

        // 4. 若已绑定的自定义方案被删除，保持未绑定而不会静默改绑到其他方案
        let deleted_scheme_conf = json!({"enabled": true, "scheme_id": "custom_deleted_scheme"});
        let after_delete = resolve_pg2026_model_scheme(
            &schemes,
            &deleted_scheme_conf,
            "300105",
            None,
            "doubao-seedance-2-0-260128",
        );
        assert_eq!(after_delete.scheme_id, "");
        assert!(!after_delete.auto_matched);
    }

    #[test]
    fn playground_2026_display_mode_decouples_marketplace_and_preserves_scope() {
        let user_lv1 = Pg2026Viewer {
            uid: "10001".to_string(),
            is_admin: false,
            level_id: Some(1),
        };
        let user_lv2 = Pg2026Viewer {
            uid: "10002".to_string(),
            is_admin: false,
            level_id: Some(2),
        };
        let admin = Pg2026Viewer {
            uid: "10000".to_string(),
            is_admin: true,
            level_id: Some(1),
        };

        // 1. 缺省 / 未知值一律解析为跟随模型广场，100% 向前兼容
        assert_eq!(
            pg2026_parse_display_mode(&json!({"enabled": true})),
            Pg2026DisplayMode::FollowMarketplace
        );
        assert_eq!(
            pg2026_parse_display_mode(&json!({"display_mode": "unknown"})),
            Pg2026DisplayMode::FollowMarketplace
        );
        assert_eq!(
            pg2026_parse_display_mode(&json!({"display_mode": "show"})),
            Pg2026DisplayMode::Show
        );
        assert_eq!(
            pg2026_parse_display_mode(&json!({"display_mode": "hide"})),
            Pg2026DisplayMode::Hide
        );

        // 2. 跟随广场模式：受广场显隐控制；MediaKit 预置模型继续豁免广场隐藏
        let follow_conf = json!({"enabled": true});
        assert!(pg2026_is_conf_visible_to_viewer(
            &follow_conf,
            false,
            true,
            Some(&user_lv1)
        ));
        assert!(!pg2026_is_conf_visible_to_viewer(
            &follow_conf,
            false,
            false,
            Some(&user_lv1)
        ));
        assert!(pg2026_is_conf_visible_to_viewer(
            &follow_conf,
            true,
            false,
            Some(&user_lv1)
        ));

        // 3. 单独展示模式：即使模型广场不展示，创作中心依然正常展示；若配置了可见范围，仍严格校验
        let show_all_conf = json!({"enabled": true, "display_mode": "show"});
        assert!(pg2026_is_conf_visible_to_viewer(
            &show_all_conf,
            false,
            false,
            Some(&user_lv1)
        ));
        assert!(pg2026_is_conf_visible_to_viewer(
            &show_all_conf,
            false,
            false,
            None
        ));

        let show_scoped_conf = json!({
            "enabled": true,
            "display_mode": "show",
            "visible_level_ids": [2],
            "visible_user_uids": ["10001"]
        });
        assert!(pg2026_is_conf_visible_to_viewer(
            &show_scoped_conf,
            false,
            false,
            Some(&user_lv1)
        ));
        assert!(pg2026_is_conf_visible_to_viewer(
            &show_scoped_conf,
            false,
            false,
            Some(&user_lv2)
        ));
        assert!(pg2026_is_conf_visible_to_viewer(
            &show_scoped_conf,
            false,
            false,
            Some(&admin)
        ));
        assert!(!pg2026_is_conf_visible_to_viewer(
            &show_scoped_conf,
            false,
            false,
            None
        ));
        let user_lv3 = Pg2026Viewer {
            uid: "10003".to_string(),
            is_admin: false,
            level_id: Some(3),
        };
        assert!(!pg2026_is_conf_visible_to_viewer(
            &show_scoped_conf,
            false,
            false,
            Some(&user_lv3)
        ));

        // 4. 单独不展示模式：即使模型广场展示、命中可见范围、管理员或 MediaKit 预置模型，创作中心一律隐藏
        let hide_conf = json!({
            "enabled": true,
            "display_mode": "hide",
            "visible_level_ids": [1, 2],
            "visible_user_uids": ["10001"]
        });
        assert!(!pg2026_is_conf_visible_to_viewer(
            &hide_conf,
            false,
            true,
            Some(&user_lv1)
        ));
        assert!(!pg2026_is_conf_visible_to_viewer(
            &hide_conf,
            false,
            true,
            Some(&admin)
        ));
        assert!(!pg2026_is_conf_visible_to_viewer(
            &hide_conf,
            true,
            true,
            Some(&user_lv1)
        ));
    }
}
