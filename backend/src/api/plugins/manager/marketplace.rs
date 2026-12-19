/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型广场：内存缓存、`notify_marketplace_data_changed`、管理/公开 API。见 `mod.rs` 模块注释。

use crate::{
    auth,
    error::{AppError, AppResult},
    models::Plugin,
    AppState,
};
use axum::{
    extract::{Extension, Path, Query, State},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::RwLock;

use super::{
    load_plugin_configs,
    marketplace_visibility::{
        deserialize_i64_flexible, deserialize_opt_i64_flexible, deserialize_opt_vec_i64_flexible,
        deserialize_vec_i64_flexible, encode_mp_admin_group_level_id, is_mp_viewer_open_all,
        mp_admin_open_all, mp_disabled_level_ids, mp_enabled, mp_module_access_allowed,
        mp_open_all_level_ids, mp_priority_mode, mp_visible_to_with_priority, parse_level_id_list,
        parse_mp_level_ids, parse_mp_level_mode, parse_mp_model_priority_mode, MarketplaceViewer,
        MpLevelMode, MpLevelSwitchPolicy, MpPriorityMode, MP_SUPER_ADMIN_LEVEL_ID,
    },
    upsert_config,
};
/// 模型广场公开数据的内存缓存（TTL 60秒）
pub struct MarketplaceCache {
    data: Option<serde_json::Value>,
    updated_at: Instant,
}

impl MarketplaceCache {
    pub fn new() -> Self {
        Self {
            data: None,
            updated_at: Instant::now(),
        }
    }
    pub fn is_valid(&self) -> bool {
        self.data.is_some() && self.updated_at.elapsed().as_secs() < 60
    }
    pub fn invalidate(&mut self) {
        self.data = None;
    }
    pub fn peek_internal(&self) -> Option<serde_json::Value> {
        let d = self.data.as_ref()?;
        (d.get("_mp_internal").and_then(Value::as_bool) == Some(true)).then(|| d.clone())
    }
}

static MARKETPLACE_CACHE: std::sync::OnceLock<RwLock<MarketplaceCache>> =
    std::sync::OnceLock::new();

pub fn get_marketplace_cache() -> &'static RwLock<MarketplaceCache> {
    MARKETPLACE_CACHE.get_or_init(|| RwLock::new(MarketplaceCache::new()))
}

pub async fn notify_marketplace_data_changed(state: &Arc<AppState>) {
    get_marketplace_cache().write().await.invalidate();
    crate::api::plugins::site_advanced_api::invalidate_open_models_catalog_cache();
    crate::relay::router::invalidate_channel_cache();
    // 后台执行：保存接口不等全量比对，请求中途取消也不会卡死 PRICE_CHECK_RUNNING。
    let state = Arc::clone(state);
    tokio::spawn(async move {
        super::marketplace_price_history::record_marketplace_price_changes_on_data_changed(&state)
            .await;
    });
}

/// 站点模型管理改了页面排序后，把广场配置里的 sort_order 写成同一个数。
/// 没有广场配置行时不新建，避免白名单把未配置模型当成已配置。
pub async fn sync_marketplace_page_sort(
    state: &AppState,
    model_id: i64,
    sort_order: i64,
) -> Result<(), sqlx::Error> {
    let config_key = format!("mp_model_id_{model_id}");
    let existing: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT config_value FROM plugin_configs WHERE plugin_name = 'model_marketplace' AND config_key = ?",
    ))
    .bind(&config_key)
    .fetch_optional(&state.db.pool)
    .await?;
    let Some(raw) = existing else {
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
    upsert_config(state, "model_marketplace", &config_key, &val.to_string()).await?;
    get_marketplace_cache().write().await.invalidate();
    Ok(())
}

/// 创作中心2026保存模型配置时，同步单模型的广场展示开关与等级可见性到 `model_marketplace`。
/// 若该模型尚无广场配置行且传入值等于当前展示模式的默认值，则不新建空行。
pub async fn sync_marketplace_model_visibility(
    state: &AppState,
    model_id: i64,
    enabled: Option<bool>,
    level_ids: Option<&[i64]>,
    level_mode: Option<&str>,
) -> Result<(), sqlx::Error> {
    if enabled.is_none() && level_ids.is_none() && level_mode.is_none() {
        return Ok(());
    }
    let config_key = format!("mp_model_id_{model_id}");
    let existing: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT config_value FROM plugin_configs WHERE plugin_name = 'model_marketplace' AND config_key = ?",
    ))
    .bind(&config_key)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some(raw) = existing {
        let mut val: serde_json::Value = serde_json::from_str(&raw).unwrap_or_else(|_| json!({}));
        let cur_enabled = val.get("enabled").and_then(|v| v.as_bool());
        let cur_level_ids = parse_mp_level_ids(&val);
        let cur_level_mode = parse_mp_level_mode(&val);
        let next_enabled = enabled.or(cur_enabled).unwrap_or(true);
        let next_level_ids = level_ids.unwrap_or(&cur_level_ids);
        let next_level_mode = level_mode
            .map(|m| MpLevelMode::from_str_lossy(Some(m)))
            .unwrap_or(cur_level_mode);
        if cur_enabled == Some(next_enabled)
            && cur_level_ids.as_slice() == next_level_ids
            && cur_level_mode == next_level_mode
        {
            return Ok(());
        }
        if let Some(obj) = val.as_object_mut() {
            obj.insert("enabled".to_string(), json!(next_enabled));
            obj.insert("level_ids".to_string(), json!(next_level_ids));
            obj.insert("level_mode".to_string(), json!(next_level_mode.as_str()));
        }
        upsert_config(state, "model_marketplace", &config_key, &val.to_string()).await?;
        get_marketplace_cache().write().await.invalidate();
        return Ok(());
    }

    let mode: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT config_value FROM plugin_configs WHERE plugin_name = 'model_marketplace' AND config_key = 'mp_display_mode'",
    ))
    .fetch_optional(&state.db.pool)
    .await?;
    let default_enabled = mode.as_deref().unwrap_or("blacklist") == "blacklist";
    let next_enabled = enabled.unwrap_or(default_enabled);
    let next_level_ids = level_ids.unwrap_or(&[]);
    let next_level_mode = MpLevelMode::from_str_lossy(level_mode);
    if next_enabled == default_enabled
        && next_level_ids.is_empty()
        && next_level_mode == MpLevelMode::Exclude
    {
        return Ok(());
    }

    let page_sort = listed_model_page_sort(state, model_id).await?;
    let val = json!({
        "enabled": next_enabled,
        "sort_order": page_sort,
        "description": "",
        "description_en": "",
        "level_ids": next_level_ids,
        "level_mode": next_level_mode.as_str(),
    });
    upsert_config(state, "model_marketplace", &config_key, &val.to_string()).await?;
    get_marketplace_cache().write().await.invalidate();
    Ok(())
}

async fn listed_model_page_sort(state: &AppState, id: i64) -> Result<i64, sqlx::Error> {
    let sort: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT sort_order FROM models WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    Ok(sort.unwrap_or(0))
}

fn get_default_trending_config() -> serde_json::Value {
    json!({
        "enabled": false,
        "hero_slides": [
            {
                "id": "hero-1",
                "category": "图生视频",
                "title": "可灵 Kling Video v3 图生视频 [Pro]",
                "description": "Kling 3.0 Pro：顶级图生视频模型，具备电影级视觉效果、流畅的动作生成以及原生音频支持。",
                "try_model_id": "",
                "docs_url": ""
            },
            {
                "id": "hero-2",
                "category": "SOTA 级视频",
                "title": "Seedance 2.0 旗舰视频生成大模型",
                "description": "字节跳动推出的全新 SOTA 级视频模型，支持多参考图、视频与音频同步控制生成。",
                "try_model_id": "",
                "docs_url": ""
            },
            {
                "id": "hero-3",
                "category": "高清图像生成",
                "title": "FLUX 1.1 Pro 高清图像创作引擎",
                "description": "Black Forest Labs 打造的顶级文生图模型，高清晰度细节呈现与极佳的提示词遵循度。",
                "try_model_id": "",
                "docs_url": ""
            }
        ],
        "quick_tags": [],
        "sections": [
            {
                "id": "sec-seedance",
                "title": "Seedance 2.0 专题",
                "description": "字节跳动推出的全新 SOTA 级视频生成模型，即刻体验惊艳的视听合一生成能力。",
                "type": "models",
                "items": []
            },
            {
                "id": "sec-grok",
                "title": "Grok Imagine 专题",
                "description": "由 xAI 强力驱动的高品质视频、图像与自然语音生成模型系列。",
                "type": "models",
                "items": []
            }
        ]
    })
}

// ========== 模型广场管理 (Model Marketplace) ==========

/// 管理员：获取模型广场配置（返回全部模型 + 每个模型的广场展示配置）
pub(crate) async fn get_marketplace_models(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(
        &ctx,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    ) {
        return Err(AppError::Forbidden("无权查看模型广场管理配置".to_string()));
    }

    let configs = load_plugin_configs(&state, &name).await?;

    // 与模型列表管理（运营模型）保持 100% 同源：加载全部已上架模型并复用 MediaKit 插件显隐过滤
    let volc_filter = crate::api::models::volc_preset_hide_sql(&state, "mid", true).await;
    let models_sql = format!(
        "SELECT * FROM models WHERE is_listed = 1{volc_filter} ORDER BY sort_order DESC, id DESC"
    );
    let mut models: Vec<crate::models::Model> =
        sqlx::query_as(&state.db.format_query(&models_sql))
            .fetch_all(&state.db.pool)
            .await?;
    crate::api::models::attach_plugin_sources(&state.db.pool, &mut models).await;

    let providers: Vec<crate::models::ModelProvider> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_providers ORDER BY sort_order DESC, id ASC"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    let types: Vec<crate::models::ModelType> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM model_types ORDER BY sort_order DESC, id ASC"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    let mut tkeapi_map = if models.is_empty() {
        std::collections::HashMap::new()
    } else {
        crate::api::plugins::tkeapi_model_source::resale::load_model_tkeapi_sources_map(&state.db)
            .await
    };

    // 读取展示模式: whitelist（默认隐藏，手动开启）或 blacklist（默认展示，手动排除）
    let display_mode = configs
        .get("mp_display_mode")
        .map(|s| s.as_str())
        .unwrap_or("blacklist");
    let is_blacklist = display_mode == "blacklist";
    let show_ha_channel_pricing = mp_show_ha_channel_pricing(&configs);
    let disabled_level_ids = mp_disabled_level_ids(&configs);
    let allow_guest = configs
        .get("mp_allow_guest")
        .map(String::as_str)
        .unwrap_or("false")
        == "true";
    let admin_open_all = mp_admin_open_all(&configs);
    let open_all_level_ids = mp_open_all_level_ids(&configs);
    let priority_mode = mp_priority_mode(&configs);

    let mut model_list = Vec::new();
    for m in &models {
        let config_key = format!("mp_model_id_{}", m.id);
        let model_conf: serde_json::Value = configs
            .get(&config_key)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(json!({"sort_order": 0, "description": ""}));

        // 在黑名单模式下，没有配置的模型默认展示 (enabled=true)
        let default_enabled = is_blacklist;
        let mp_enabled = model_conf
            .get("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(default_enabled);

        let provider_name = m
            .provider_id
            .and_then(|pid| providers.iter().find(|p| p.id == pid))
            .map(|p| p.name.clone())
            .unwrap_or_default();

        let type_name = m
            .type_id
            .and_then(|tid| types.iter().find(|t| t.id == tid))
            .map(|t| t.name.clone())
            .unwrap_or_default();

        // 页面排序与站点模型管理共用 models.sort_order，不读插件配置里的旧副本。
        let page_sort = m.sort_order;
        let tkeapi_sources = tkeapi_map.remove(&m.id).unwrap_or_default();

        model_list.push(json!({
            "id": m.id,
            "mid": m.mid,
            "name": m.name,
            "model_id": m.model_id,
            "model_id_alias": m.model_id_alias,
            "remark": m.remark,
            "provider_id": m.provider_id,
            "api_provider_id": m.api_provider_id,
            "provider_name": provider_name,
            "provider_name_en": m.provider_id
                .and_then(|pid| providers.iter().find(|p| p.id == pid))
                .map(|p| p.name_en.clone())
                .unwrap_or_default(),
            "type_id": m.type_id,
            "type_name": type_name,
            "type_name_en": m.type_id
                .and_then(|tid| types.iter().find(|t| t.id == tid))
                .map(|t| t.name_en.clone())
                .unwrap_or_default(),
            "is_active": m.is_active,
            "plugin_source": m.plugin_source,
            "tkeapi_sources": tkeapi_sources,
            "mp_enabled": mp_enabled,
            "sort_order": page_sort,
            "mp_sort_order": page_sort,
            "mp_description": model_conf.get("description").and_then(|v| v.as_str()).unwrap_or(""),
            "mp_description_en": model_conf.get("description_en").and_then(|v| v.as_str()).unwrap_or(""),
            "mp_level_ids": parse_mp_level_ids(&model_conf),
            "mp_level_mode": parse_mp_level_mode(&model_conf).as_str(),
            "mp_priority_mode": parse_mp_model_priority_mode(&model_conf).map(|p| p.as_str()),
            "feature_attributes": m.feature_attributes,
        }));
    }

    let trending_config: serde_json::Value = configs
        .get("mp_trending_config")
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(get_default_trending_config);
    let price_history_config =
        super::marketplace_price_history::load_price_history_config_from_map(&configs);
    let availability_config =
        super::marketplace_availability::load_availability_config_from_map(&configs);

    Ok(Json(json!({
        "models": model_list,
        "display_mode": display_mode,
        "show_ha_channel_pricing": show_ha_channel_pricing,
        "allow_guest": allow_guest,
        "admin_open_all": admin_open_all,
        "open_all_level_ids": open_all_level_ids,
        "priority_mode": priority_mode.as_str(),
        "disabled_level_ids": disabled_level_ids,
        "trending_config": trending_config,
        "price_history_config": price_history_config,
        "availability_config": availability_config,
    })))
}

#[derive(Deserialize)]
pub(crate) struct MarketplaceModelConfig {
    #[serde(deserialize_with = "deserialize_i64_flexible")]
    pub id: i64,
    pub enabled: bool,
    #[serde(default, deserialize_with = "deserialize_opt_i64_flexible")]
    pub sort_order: Option<i64>,
    pub description: Option<String>,
    pub description_en: Option<String>,
    /// 广场展示开：根据 level_mode 决定是不可查看等级（exclude）还是可查看等级（include）；关：可查看的用户等级。空则走对应默认。
    #[serde(default, deserialize_with = "deserialize_vec_i64_flexible")]
    pub level_ids: Vec<i64>,
    #[serde(default)]
    pub level_mode: Option<String>,
    #[serde(default)]
    pub priority_mode: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct MarketplaceConfigRequest {
    #[serde(default)]
    pub models: Vec<MarketplaceModelConfig>,
    pub display_mode: Option<String>, // "whitelist" or "blacklist"
    pub show_ha_channel_pricing: Option<bool>,
    pub allow_guest: Option<bool>,
    pub admin_open_all: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_opt_vec_i64_flexible")]
    pub open_all_level_ids: Option<Vec<i64>>,
    pub priority_mode: Option<String>, // "open_all_first" or "model_first"
    #[serde(default, deserialize_with = "deserialize_opt_vec_i64_flexible")]
    pub disabled_level_ids: Option<Vec<i64>>,
    pub trending_config: Option<serde_json::Value>,
    pub price_history_config: Option<serde_json::Value>,
    pub availability_config: Option<serde_json::Value>,
}

/// 管理员：保存模型广场配置
pub(crate) async fn save_marketplace_models(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<MarketplaceConfigRequest>,
) -> AppResult<Json<serde_json::Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    // 保存展示模式（若仅切换新增模型默认展示策略且未传 models 列表，先固化现有未落库模型的当前展示状态，确保只影响后续新增模型）
    if let Some(ref mode) = payload.display_mode {
        if payload.models.is_empty() {
            let cur_configs = load_plugin_configs(&state, &name).await?;
            let old_default_enabled = cur_configs
                .get("mp_display_mode")
                .map(|s| s.as_str())
                .unwrap_or("blacklist")
                == "blacklist";
            let existing_models: Vec<(i64, i64)> = sqlx::query_as(
                &state
                    .db
                    .format_query("SELECT id, sort_order FROM models WHERE is_listed = 1"),
            )
            .fetch_all(&state.db.pool)
            .await?;
            for (mid, page_sort) in existing_models {
                let config_key = format!("mp_model_id_{}", mid);
                let mut model_conf: serde_json::Value = cur_configs
                    .get(&config_key)
                    .and_then(|s| serde_json::from_str(s).ok())
                    .unwrap_or_else(|| {
                        json!({
                            "sort_order": page_sort,
                            "description": "",
                            "description_en": "",
                            "level_ids": []
                        })
                    });
                if model_conf.get("enabled").and_then(|v| v.as_bool()).is_none() {
                    if let Some(obj) = model_conf.as_object_mut() {
                        obj.insert("enabled".to_string(), json!(old_default_enabled));
                    }
                    upsert_config(&state, &name, &config_key, &model_conf.to_string()).await?;
                }
            }
        }
        upsert_config(&state, &name, "mp_display_mode", mode).await?;
    }

    if let Some(show_ha_channel_pricing) = payload.show_ha_channel_pricing {
        upsert_config(
            &state,
            &name,
            "mp_show_ha_channel_pricing",
            if show_ha_channel_pricing { "true" } else { "false" },
        )
        .await?;
    }

    if let Some(allow_guest) = payload.allow_guest {
        upsert_config(
            &state,
            &name,
            "mp_allow_guest",
            if allow_guest { "true" } else { "false" },
        )
        .await?;
    }

    if let Some(admin_open_all) = payload.admin_open_all {
        upsert_config(
            &state,
            &name,
            "mp_admin_open_all",
            if admin_open_all { "true" } else { "false" },
        )
        .await?;
    }

    if let Some(ref open_all_level_ids) = payload.open_all_level_ids {
        upsert_config(
            &state,
            &name,
            "mp_open_all_level_ids",
            &json!(open_all_level_ids).to_string(),
        )
        .await?;
    }

    if let Some(ref raw_priority) = payload.priority_mode {
        let pmode = MpPriorityMode::from_str_lossy(Some(raw_priority));
        upsert_config(&state, &name, "mp_priority_mode", pmode.as_str()).await?;
    }

    if let Some(ref disabled_level_ids) = payload.disabled_level_ids {
        upsert_config(
            &state,
            &name,
            "mp_disabled_level_ids",
            &json!(disabled_level_ids).to_string(),
        )
        .await?;
    }

    if let Some(ref config) = payload.trending_config {
        upsert_config(&state, &name, "mp_trending_config", &config.to_string()).await?;
    }

    if let Some(ref ph_config) = payload.price_history_config {
        let normalized =
            super::marketplace_price_history::normalize_price_history_config(ph_config);
        upsert_config(
            &state,
            &name,
            "mp_price_history_config",
            &normalized.to_string(),
        )
        .await?;
    }

    if let Some(ref avail_config) = payload.availability_config {
        let existing_raw: Option<String> = sqlx::query_scalar(&state.db.format_query(
            "SELECT config_value FROM plugin_configs WHERE plugin_name = ? AND config_key = ?",
        ))
        .bind(&name)
        .bind(super::marketplace_availability::AVAILABILITY_CONFIG_KEY)
        .fetch_optional(&state.db.pool)
        .await?;
        let was_enabled = existing_raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.get("enabled").and_then(Value::as_bool))
            .unwrap_or(false);
        let normalized =
            super::marketplace_availability::normalize_availability_config_preserving_overrides(
                avail_config,
                existing_raw.as_deref(),
            );
        let now_enabled = normalized
            .get("enabled")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        upsert_config(
            &state,
            &name,
            super::marketplace_availability::AVAILABILITY_CONFIG_KEY,
            &normalized.to_string(),
        )
        .await?;
        super::marketplace_availability::invalidate_availability_cache_async().await;
        if now_enabled && !was_enabled {
            super::marketplace_availability::reset_backfill_flag();
            let state_bg = Arc::clone(&state);
            tokio::spawn(async move {
                if let Err(e) =
                    super::marketplace_availability::sync_availability_now(&state_bg, true).await
                {
                    tracing::warn!("[ModelAvailabilitySync] 开启后首次 24h 回填失败: {:?}", e);
                }
            });
        }
    }

    for mc in &payload.models {
        let page_sort = match mc.sort_order {
            Some(sort_order) => {
                sqlx::query(
                    &state
                        .db
                        .format_query("UPDATE models SET sort_order = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"),
                )
                .bind(sort_order)
                .bind(mc.id)
                .execute(&state.db.pool)
                .await?;
                super::playground::sync_playground_2026_page_sort(&state, mc.id, sort_order)
                    .await?;
                sort_order
            }
            None => sqlx::query_scalar::<_, i64>(
                &state
                    .db
                    .format_query("SELECT sort_order FROM models WHERE id = ?"),
            )
            .bind(mc.id)
            .fetch_optional(&state.db.pool)
            .await?
            .unwrap_or(0),
        };
        let config_key = format!("mp_model_id_{}", mc.id);
        let level_mode = MpLevelMode::from_str_lossy(mc.level_mode.as_deref());
        let mut val = json!({
            "enabled": mc.enabled,
            "sort_order": page_sort,
            "description": mc.description.as_deref().unwrap_or(""),
            "description_en": mc.description_en.as_deref().unwrap_or(""),
            "level_ids": mc.level_ids,
            "level_mode": level_mode.as_str(),
        });
        if let Some(pmode) = MpPriorityMode::from_opt_str(mc.priority_mode.as_deref()) {
            if let Some(obj) = val.as_object_mut() {
                obj.insert("priority_mode".to_string(), json!(pmode.as_str()));
            }
        }
        upsert_config(&state, &name, &config_key, &val.to_string()).await?;
    }

    // 清除缓存，下次请求将重新构建
    get_marketplace_cache().write().await.invalidate();

    Ok(Json(json!({ "message": "模型广场配置已保存" })))
}

#[derive(Deserialize)]
pub(crate) struct MarketplaceToggleRequest {
    #[serde(deserialize_with = "deserialize_i64_flexible")]
    pub id: i64,
    pub enabled: bool,
    pub description: Option<String>,
    pub description_en: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_vec_i64_flexible")]
    pub level_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub level_mode: Option<String>,
    #[serde(default)]
    pub priority_mode: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct MarketplaceBatchToggleRequest {
    #[serde(default, deserialize_with = "deserialize_vec_i64_flexible")]
    pub ids: Vec<i64>,
    pub enabled: bool,
    pub display_mode: Option<String>,
    pub show_ha_channel_pricing: Option<bool>,
    #[serde(default, deserialize_with = "deserialize_opt_vec_i64_flexible")]
    pub level_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub level_mode: Option<String>,
    #[serde(default)]
    pub priority_mode: Option<String>,
}

/// 管理员：单模型广场展示开关/等级权限即时切换
pub(crate) async fn toggle_marketplace_model(
    State(state): State<Arc<AppState>>,
    Path(_name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<MarketplaceToggleRequest>,
) -> AppResult<Json<serde_json::Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    let config_key = format!("mp_model_id_{}", payload.id);
    let existing_val: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT config_value FROM plugin_configs WHERE plugin_name = 'model_marketplace' AND config_key = ?",
    ))
    .bind(&config_key)
    .fetch_optional(&state.db.pool)
    .await?;

    let mut model_conf: serde_json::Value = existing_val
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(json!({
            "sort_order": 0,
            "description": "",
            "description_en": "",
            "level_ids": []
        }));

    let has_level_ids_update = payload.level_ids.is_some()
        || payload.level_mode.is_some()
        || payload.priority_mode.is_some();
    let cur_mode = parse_mp_level_mode(&model_conf);
    if let Some(obj) = model_conf.as_object_mut() {
        obj.insert("enabled".to_string(), json!(payload.enabled));
        // 传入 level_ids 时更新已选等级；仅切换展示开关时清空已选等级（与原业务规则一致）
        let next_level_ids = payload.level_ids.unwrap_or_default();
        obj.insert("level_ids".to_string(), json!(next_level_ids));
        let next_mode = payload
            .level_mode
            .as_deref()
            .map(|m| MpLevelMode::from_str_lossy(Some(m)))
            .unwrap_or(cur_mode);
        obj.insert("level_mode".to_string(), json!(next_mode.as_str()));
        if let Some(ref raw_pmode) = payload.priority_mode {
            if let Some(pmode) = MpPriorityMode::from_opt_str(Some(raw_pmode)) {
                obj.insert("priority_mode".to_string(), json!(pmode.as_str()));
            } else {
                obj.remove("priority_mode");
            }
        }
        let page_sort = listed_model_page_sort(&state, payload.id).await?;
        obj.insert("sort_order".to_string(), json!(page_sort));
        if let Some(description) = payload.description {
            obj.insert("description".to_string(), json!(description));
        }
        if let Some(description_en) = payload.description_en {
            obj.insert("description_en".to_string(), json!(description_en));
        }
    }

    upsert_config(&state, "model_marketplace", &config_key, &model_conf.to_string()).await?;
    get_marketplace_cache().write().await.invalidate();

    Ok(Json(json!({
        "message": if has_level_ids_update {
            "等级展示权限已更新"
        } else if payload.enabled {
            "已开启广场展示"
        } else {
            "已关闭广场展示"
        }
    })))
}

/// 管理员：批量模型广场展示开关/等级权限即时切换
pub(crate) async fn batch_toggle_marketplace_models(
    State(state): State<Arc<AppState>>,
    Path(_name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<MarketplaceBatchToggleRequest>,
) -> AppResult<Json<serde_json::Value>> {
    crate::admin_permission::require_admin_edit(
        &state,
        &claims,
        "plugin:model_marketplace|plugin:playground_2026|models.list",
    )
    .await?;

    if let Some(ref mode) = payload.display_mode {
        upsert_config(&state, "model_marketplace", "mp_display_mode", mode).await?;
    }

    if let Some(show_ha_channel_pricing) = payload.show_ha_channel_pricing {
        upsert_config(
            &state,
            "model_marketplace",
            "mp_show_ha_channel_pricing",
            if show_ha_channel_pricing { "true" } else { "false" },
        )
        .await?;
    }

    let has_level_update = payload.level_ids.is_some()
        || payload.level_mode.is_some()
        || payload.priority_mode.is_some();
    let next_level_ids = payload.level_ids.as_deref().unwrap_or(&[]);

    for id in &payload.ids {
        let config_key = format!("mp_model_id_{}", id);
        let existing_val: Option<String> = sqlx::query_scalar(&state.db.format_query(
            "SELECT config_value FROM plugin_configs WHERE plugin_name = 'model_marketplace' AND config_key = ?",
        ))
        .bind(&config_key)
        .fetch_optional(&state.db.pool)
        .await?;

        let mut model_conf: serde_json::Value = existing_val
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(json!({
                "sort_order": 0,
                "description": "",
                "description_en": "",
                "level_ids": []
            }));

        let cur_mode = parse_mp_level_mode(&model_conf);
        let next_mode = payload
            .level_mode
            .as_deref()
            .map(|m| MpLevelMode::from_str_lossy(Some(m)))
            .unwrap_or(cur_mode);

        if let Some(obj) = model_conf.as_object_mut() {
            obj.insert("enabled".to_string(), json!(payload.enabled));
            obj.insert("level_ids".to_string(), json!(next_level_ids));
            obj.insert("level_mode".to_string(), json!(next_mode.as_str()));
            if let Some(ref raw_pmode) = payload.priority_mode {
                if let Some(pmode) = MpPriorityMode::from_opt_str(Some(raw_pmode)) {
                    obj.insert("priority_mode".to_string(), json!(pmode.as_str()));
                } else {
                    obj.remove("priority_mode");
                }
            }
            let page_sort = listed_model_page_sort(&state, *id).await?;
            obj.insert("sort_order".to_string(), json!(page_sort));
        }

        upsert_config(
            &state,
            "model_marketplace",
            &config_key,
            &model_conf.to_string(),
        )
        .await?;
    }

    get_marketplace_cache().write().await.invalidate();

    Ok(Json(json!({
        "message": if has_level_update {
            "已批量更新模型广场展示配置"
        } else if payload.enabled {
            "已批量开启广场展示"
        } else {
            "已批量关闭广场展示"
        }
    })))
}

async fn marketplace_viewer_for_user(state: &AppState, user_id: &str) -> AppResult<MarketplaceViewer> {
    let row: Option<(String, Option<i64>, Option<i64>)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT u.role, u.admin_group_id, ul.id FROM users u LEFT JOIN user_levels ul ON u.user_group = ul.group_key WHERE u.id = ?",
        ),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;
    match row {
        Some((role, admin_group_id, level_id)) => {
            let is_admin = role == "admin";
            let resolved_level_id = if is_admin {
                Some(match admin_group_id {
                    Some(gid) if gid > 0 => encode_mp_admin_group_level_id(gid),
                    _ => MP_SUPER_ADMIN_LEVEL_ID,
                })
            } else {
                level_id
            };
            Ok(MarketplaceViewer {
                is_admin,
                level_id: resolved_level_id,
            })
        }
        None => Err(AppError::Forbidden("模型广场用户不可用".into())),
    }
}

pub async fn marketplace_viewer_for_user_id(state: &AppState, user_id: &str) -> MarketplaceViewer {
    marketplace_viewer_for_user(state, user_id).await.unwrap_or_else(|_| MarketplaceViewer::guest())
}

pub(crate) fn parse_user_model_discounts_map(
    raw: Option<&str>,
) -> std::collections::HashMap<String, crate::models::UserModelDiscountEntry> {
    crate::models::parse_user_model_discounts(raw)
        .into_iter()
        .collect()
}

/// 解析某个模型对当前用户的单独折扣，过滤过期项并在启用全站限价时强制遵循底价保底，避免对外泄露低于底价的配置值。
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_user_model_discount_for_model(
    map: &std::collections::HashMap<String, crate::models::UserModelDiscountEntry>,
    mid: &str,
    model_id: &str,
    is_seedance2: bool,
    site_discount_enabled: i64,
    site_discount: f64,
    resolution_floors: Option<&std::collections::HashMap<String, f64>>,
    current_dt: chrono::NaiveDateTime,
) -> Option<crate::models::ResolvedUserModelDiscount> {
    let entry = (!mid.is_empty())
        .then(|| map.get(mid))
        .flatten()
        .or_else(|| (!model_id.is_empty()).then(|| map.get(model_id)).flatten())?;
    entry.resolve_summary_with_floors(
        is_seedance2,
        site_discount_enabled,
        site_discount,
        resolution_floors,
        current_dt,
    )
}

/// 解析某个聊天模型对当前用户的缓存读取专属折扣，过滤过期项并在启用限价时强制遵循缓存读取底价保底。
/// 单次查找返回 `(生效读缓折扣[含回退常规], 显式单独读缓折扣, 显式配置时的清理后到期时间)`。
pub(crate) fn resolve_user_model_cache_read_discount_for_model(
    map: &std::collections::HashMap<String, crate::models::UserModelDiscountEntry>,
    mid: &str,
    model_id: &str,
    site_discount_enabled: i64,
    cache_read_site_discount: f64,
    current_dt: chrono::NaiveDateTime,
) -> (Option<f64>, Option<f64>, Option<String>) {
    let Some(entry) = (!mid.is_empty())
        .then(|| map.get(mid))
        .flatten()
        .or_else(|| (!model_id.is_empty()).then(|| map.get(model_id)).flatten())
    else {
        return (None, None, None);
    };
    let explicit = entry
        .resolve_cache_read_summary(
            site_discount_enabled,
            cache_read_site_discount,
            current_dt,
            true,
        )
        .map(|(eff, _, _, _)| eff);
    let eff = explicit.or_else(|| {
        entry
            .resolve_cache_read_summary(
                site_discount_enabled,
                cache_read_site_discount,
                current_dt,
                false,
            )
            .map(|(eff, _, _, _)| eff)
    });
    let end_at = explicit
        .is_some()
        .then(|| {
            entry
                .end_at
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
        })
        .flatten();
    (eff, explicit, end_at)
}

pub(crate) struct MarketplaceRequestAuth {
    pub user_id: String,
    pub viewer: MarketplaceViewer,
    pub user_group: String,
    pub user_model_discounts:
        std::collections::HashMap<String, crate::models::UserModelDiscountEntry>,
    /// 团队创建者「查看成员空间」只读会话锁定的 team_id
    pub team_view_team_id: Option<i64>,
}

pub(crate) fn is_marketplace_token_fresh(
    iat: usize,
    password_changed_at: Option<&crate::time_system::DbTs>,
) -> bool {
    let Some(changed_at) = password_changed_at else {
        return true;
    };
    let Some(changed_utc) = changed_at.to_utc() else {
        return true;
    };
    (iat as i64) >= changed_utc.timestamp()
}

pub(crate) async fn resolve_marketplace_request_auth(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Option<MarketplaceRequestAuth> {
    let auth_header = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())?;
    let token = auth_header.strip_prefix("Bearer ")?;
    let claims = crate::auth::validate_token(token, &state.config.jwt_secret).ok()?;
    let row: Option<(
        i64,
        Option<crate::time_system::DbTs>,
        String,
        Option<i64>,
        String,
        Option<i64>,
        Option<String>,
    )> = sqlx::query_as(
        &state.db.format_query(
            "SELECT u.is_active, u.password_changed_at, u.role, u.admin_group_id, u.user_group, ul.id, u.model_discounts \
             FROM users u \
             LEFT JOIN user_levels ul ON u.user_group = ul.group_key \
             WHERE u.id = ?",
        ),
    )
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    let (is_active, password_changed_at, role, admin_group_id, user_group, user_level_id, raw_model_discounts) =
        row?;

    if claims.team_view_scope().is_some() {
        if !crate::middleware::is_valid_team_member_view(state, &claims).await {
            return None;
        }
    } else if claims.imp_by.is_some() {
        if !crate::middleware::is_valid_admin_impersonation(state, &claims).await {
            return None;
        }
    } else {
        if is_active == 0 || !is_marketplace_token_fresh(claims.iat, password_changed_at.as_ref()) {
            return None;
        }
    }

    let is_admin = role == "admin";
    let resolved_level_id = if is_admin {
        Some(match admin_group_id {
            Some(gid) if gid > 0 => encode_mp_admin_group_level_id(gid),
            _ => MP_SUPER_ADMIN_LEVEL_ID,
        })
    } else {
        user_level_id
    };
    Some(MarketplaceRequestAuth {
        user_id: claims.sub,
        viewer: MarketplaceViewer {
            is_admin,
            level_id: resolved_level_id,
        },
        user_group,
        user_model_discounts: parse_user_model_discounts_map(raw_model_discounts.as_deref()),
        team_view_team_id: claims.team_view_team_id,
    })
}

fn group_marketplace_models(models: &[Value]) -> Vec<Value> {
    let mut grouped_map: std::collections::HashMap<String, Vec<Value>> =
        std::collections::HashMap::new();
    let mut grouped_order: Vec<String> = Vec::new();
    for m in models {
        let original_id = m
            .get("original_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let model_id = m
            .get("model_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let base_key = if !original_id.is_empty() {
            original_id
        } else {
            model_id.clone()
        };
        let type_id = m.get("type_id").and_then(|v| v.as_i64()).unwrap_or(0);
        let group_key = format!("{}::{}", base_key, type_id);

        if !grouped_map.contains_key(&group_key) {
            grouped_order.push(group_key.clone());
        }
        grouped_map.entry(group_key).or_default().push(m.clone());
    }
    let mut groups: Vec<Value> = grouped_order
        .into_iter()
        .filter_map(|group_key| {
            let mut variants = grouped_map.remove(&group_key)?;
            // 组内变体：计费有效者优先（整组都失效卡片才展示计费失效），其次按 sort_order 降序、id 降序，首位作为代表主变体
            variants.sort_by(|a, b| {
                let invalid = |v: &Value| v.get("billing_invalid").and_then(|x| x.as_bool()).unwrap_or(false);
                let sa = a.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
                let sb = b.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
                let ida = a.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                let idb = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
                invalid(a)
                    .cmp(&invalid(b))
                    .then_with(|| sb.cmp(&sa))
                    .then_with(|| idb.cmp(&ida))
            });

            let primary = &variants[0];
            let mut group = primary.clone();
            if group
                .get("logo")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            {
                if let Some(found_logo) = variants.iter().find_map(|v| {
                    v.get("logo")
                        .and_then(|x| x.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                }) {
                    group["logo"] = json!(found_logo);
                }
            }
            let max_sort_order = variants
                .iter()
                .map(|v| v.get("sort_order").and_then(|x| x.as_i64()).unwrap_or(0))
                .max()
                .unwrap_or(0);
            group["sort_order"] = json!(max_sort_order);
            group["variant_count"] = json!(variants.len() as i64);
            group["variants"] = json!(variants);
            let original_id = primary
                .get("original_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let model_id = primary
                .get("model_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let base_key = if !original_id.is_empty() {
                original_id
            } else {
                model_id
            };
            group["model_id"] = json!(base_key);
            Some(group)
        })
        .collect();

    // 所有分组模型卡片按照 sort_order 降序，其次按 id 降序排列
    groups.sort_by(|a, b| {
        let sa = a.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
        let sb = b.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
        let ida = a.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        let idb = b.get("id").and_then(|v| v.as_i64()).unwrap_or(0);
        sb.cmp(&sa).then_with(|| idb.cmp(&ida))
    });

    groups
}

pub(crate) struct MerchantModelView {
    pub ratio: f64,
    pub sort_order: i64,
    pub model_id: i64,
    #[cfg(feature = "commercial_plugins")]
    pub display_name: String,
    #[cfg(feature = "commercial_plugins")]
    pub api_model_id: String,
    pub billing: Value,
}

pub(crate) type MerchantModels = std::collections::HashMap<String, MerchantModelView>;

#[cfg(feature = "commercial_plugins")]
pub(super) async fn merchant_models_for_request(state: &AppState, headers: &axum::http::HeaderMap, peer: std::net::SocketAddr, domain_only: bool) -> AppResult<Option<MerchantModels>> {
    let claims = (!domain_only).then(|| headers.get(axum::http::header::AUTHORIZATION)).flatten().and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(|v| auth::validate_token(v, &state.config.jwt_secret).ok());
    let mut tx = state.db.pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let user_merchant: Option<i64> = match claims {
        Some(claims) => sqlx::query_scalar("SELECT merchant_id FROM users WHERE id = $1 AND is_active = 1 AND merchant_id > 0")
            .bind(claims.sub).fetch_optional(&mut *tx).await?,
        None => None,
    };
    let merchant_id = match user_merchant {
        Some(id) => Some(id),
        None => sqlx::query_scalar("SELECT merchant_id FROM mc_domains WHERE domain = $1 AND status = 1")
            .bind(crate::api::plugins::merchant_center::signup::registration_host(headers, peer)).fetch_optional(&mut *tx).await?,
    };
    let Some(merchant_id) = merchant_id else { tx.commit().await?; return Ok(None) };
    let models = merchant_models_for_connection(&mut tx, merchant_id, None).await?;
    tx.commit().await?;
    Ok(Some(models))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn merchant_models_for_pool(pool: &sqlx::PgPool, merchant_id: i64, user_id: Option<&str>) -> AppResult<MerchantModels> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY").execute(&mut *tx).await?;
    let models = merchant_models_for_connection(&mut tx, merchant_id, user_id).await?;
    tx.commit().await?;
    Ok(models)
}

#[cfg(feature = "commercial_plugins")]
async fn merchant_models_for_connection(conn: &mut sqlx::PgConnection, merchant_id: i64, user_id: Option<&str>) -> AppResult<MerchantModels> {
    #[derive(sqlx::FromRow)]
    struct Listed {
        #[sqlx(flatten)]
        model: crate::models::Model,
        mc_ratio: f64,
        mc_cost: Option<f64>,
        mc_sort: i64,
        mc_billing_type: String,
        mc_billing_rule: String,
        mc_billing_config: String,
        mc_billing_tiers: String,
        mc_prompt_rate: f64,
        mc_completion_rate: f64,
        mc_cached_rate: f64,
        mc_cache_creation_rate: f64,
        mc_cache_read_rate: f64,
        mc_fixed_rate: f64,
        mc_duration_rate: f64,
        mc_billing: Value,
    }
    let rows: Vec<Listed> = sqlx::query_as(
        "SELECT model.*, mm.ratio AS mc_ratio, merchant.cost_discount AS mc_cost, \
         mm.sort_order AS mc_sort, \
         br.billing_type AS mc_billing_type, br.billing_rule AS mc_billing_rule, br.extended_config AS mc_billing_config, br.pricing_tiers AS mc_billing_tiers, br.prompt_rate AS mc_prompt_rate, br.completion_rate AS mc_completion_rate, \
         br.cached_rate AS mc_cached_rate, br.claude_cache_creation_rate AS mc_cache_creation_rate, br.claude_cache_read_rate AS mc_cache_read_rate, br.fixed_rate AS mc_fixed_rate, br.duration_rate AS mc_duration_rate, \
         json_build_object('name', br.name, 'billing_type', br.billing_type, 'prompt_rate', br.prompt_rate, 'completion_rate', br.completion_rate, \
           'cached_rate', br.cached_rate, 'claude_cache_creation_rate', br.claude_cache_creation_rate, 'claude_cache_read_rate', br.claude_cache_read_rate, \
           'fixed_rate', br.fixed_rate, 'duration_rate', br.duration_rate, 'pricing_tiers', br.pricing_tiers, 'billing_rule', br.billing_rule, 'extended_config', br.extended_config) AS mc_billing \
         FROM mc_merchants merchant JOIN mc_merchant_models mm ON mm.merchant_id = merchant.id AND mm.is_listed = 1 \
         JOIN mc_pool_models pool ON pool.model_mid = mm.model_mid AND pool.is_enabled = 1 \
         JOIN (SELECT mid FROM models GROUP BY mid HAVING COUNT(*) = 1) unique_models ON unique_models.mid = mm.model_mid \
         JOIN models model ON model.mid = unique_models.mid AND model.is_active = 1 AND model.is_listed = 1 \
         JOIN billing_rules br ON br.id = model.billing_rule_id AND br.is_active = 1 \
         WHERE merchant.id = $1 AND merchant.status = 1 \
         AND ($2::text IS NULL OR EXISTS (SELECT 1 FROM users u WHERE u.id = $2 AND u.merchant_id = merchant.id))",
    ).bind(merchant_id).bind(user_id).fetch_all(&mut *conn).await?;
    let mut models = MerchantModels::new();
    let timezone = crate::api::plugins::merchant_center::pricing::read_pricing_timezone(conn).await?;
    let local = chrono::Utc::now().with_timezone(&timezone.parse::<chrono_tz::Tz>().unwrap_or(chrono_tz::Asia::Shanghai));
    for row in rows {
        if !crate::api::plugins::merchant_center::pricing::merchant_rule_supported(&row.mc_billing_type, &row.mc_billing_rule) { continue; }
        if !crate::api::plugins::merchant_center::pricing::merchant_rule_config_valid(&row.mc_billing_type, &row.mc_billing_rule, &row.mc_billing_config) { continue; }
        if !crate::api::plugins::merchant_center::pricing::merchant_rule_tiers_valid(&row.mc_billing_type, &row.mc_billing_rule, &row.mc_billing_tiers) { continue; }
        if !crate::api::plugins::merchant_center::pricing::merchant_core_rates_valid(&row.mc_billing_type, &row.mc_billing_rule, |name| match name {
            "prompt_rate" => Some(row.mc_prompt_rate), "completion_rate" => Some(row.mc_completion_rate), "cached_rate" => Some(row.mc_cached_rate),
            "claude_cache_creation_rate" => Some(row.mc_cache_creation_rate), "claude_cache_read_rate" => Some(row.mc_cache_read_rate),
            "fixed_rate" => Some(row.mc_fixed_rate), "duration_rate" => Some(row.mc_duration_rate), _ => None,
        }) { continue; }
        let model = row.model;
        if let Ok(snapshot) = crate::api::plugins::merchant_center::pricing::MerchantPricingSnapshot::new(
            merchant_id, row.mc_ratio, crate::api::plugins::merchant_center::pricing::merchant_cost_discount(row.mc_cost, &model, local)?,
        ) {
            let name = model.name.trim_matches(' ');
            let display_name = if name.is_empty() { model.model_id.clone() } else { name.to_string() };
            models.insert(model.mid, MerchantModelView { ratio: snapshot.ratio, sort_order: row.mc_sort, model_id: model.id, display_name, api_model_id: model.model_id, billing: row.mc_billing });
        }
    }
    Ok(models)
}

/// 解析当前观察者对应的等级折扣策略：(是否享受上游渠道倍率, 等级ID文本, 等级分组Key)
#[derive(Default)]
struct ViewerChannelPolicy {
    allow_channel: bool,
    allow_global: bool,
    allow_user_model: bool,
    site_floor_only: bool,
    level_discount: Option<f64>,
    lid_str: Option<String>,
    group_key: Option<String>,
}

/// 判定模型是否为带缓存读取计费项的聊天模型（供用户专属读缓折扣与站点折扣限价共用）
fn is_chat_cache_read_model(m: &Value) -> bool {
    let type_name_s = m.get("type_name").and_then(Value::as_str).unwrap_or("");
    (type_name_s.is_empty() || type_name_s.contains("聊天"))
        && m.get("billing").and_then(Value::as_object).is_some_and(|b| {
            crate::relay::pricing::billing_rule_has_cache_read_fields(
                b.get("billing_type").and_then(Value::as_str).unwrap_or(""),
                b.get("billing_rule").and_then(Value::as_str).unwrap_or(""),
                b.get("cached_rate").and_then(Value::as_f64).unwrap_or(0.0),
                b.get("claude_cache_read_rate")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
                b.get("pricing_tiers").and_then(Value::as_str).unwrap_or(""),
                b.get("extended_config")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            )
        })
}

/// 解析当前观察者对应的等级折扣策略（用于上游渠道倍率脱敏、非渠道折扣封顶过滤、站点限价专属价与个人专属折扣可见性校验）
fn resolve_viewer_channel_policy(
    cached: &Value,
    viewer: MarketplaceViewer,
    admin_bypass: bool,
) -> ViewerChannelPolicy {
    if admin_bypass {
        return ViewerChannelPolicy {
            allow_channel: true,
            allow_global: true,
            allow_user_model: true,
            ..Default::default()
        };
    }
    let Some(levels) = cached.get("user_levels").and_then(Value::as_array) else {
        return ViewerChannelPolicy::default();
    };
    let Some(level) = viewer
        .level_id
        .filter(|&lid| lid > 0)
        .and_then(|lid| {
            levels
                .iter()
                .find(|l| l.get("id").and_then(Value::as_i64) == Some(lid))
        })
        .or_else(|| {
            levels.iter().find(|l| {
                l.get("is_default").and_then(Value::as_i64) == Some(1)
                    || l.get("group_key").and_then(Value::as_str) == Some("default")
            })
        })
    else {
        return ViewerChannelPolicy::default();
    };
    let lid_str = level
        .get("id")
        .and_then(Value::as_i64)
        .map(|id| id.to_string());
    let group_key = level
        .get("group_key")
        .and_then(Value::as_str)
        .map(str::to_string);
    let dt = level
        .get("discount_type")
        .and_then(Value::as_i64)
        .unwrap_or(crate::relay::proxy::DISC_V2_FLAG);
    let mask = crate::relay::proxy::normalize_discount_mask(dt);
    let allow_channel = (mask & crate::relay::proxy::DISC_CHANNEL) != 0;
    let allow_global = (mask & crate::relay::proxy::DISC_GLOBAL) != 0;
    let allow_user_model = (mask & crate::relay::proxy::DISC_USER_MODEL) != 0;
    // 仅已登录普通用户（含团队空间继承的普通用户等级）且单选「模型站点折扣限价」时生效；游客与管理员绝不开启
    let site_floor_only = !viewer.is_admin
        && viewer.level_id.is_some_and(|lid| lid > 0)
        && mask == crate::relay::proxy::DISC_SITE_FLOOR;
    let level_discount = if (mask & crate::relay::proxy::DISC_LEVEL) != 0 {
        level
            .get("discount")
            .and_then(Value::as_f64)
            .filter(|&d| d.is_finite() && d > 0.0)
            .or(Some(1.0))
    } else {
        None
    };
    ViewerChannelPolicy {
        allow_channel,
        allow_global,
        allow_user_model,
        site_floor_only,
        level_discount,
        lid_str,
        group_key,
    }
}

/// 判定子渠道是否对当前观察者等级开放（零堆内存分配）
fn subchannel_matches_viewer(
    sub: &Value,
    lid_str: Option<&str>,
    group_key: Option<&str>,
) -> bool {
    let matches_tag = |arr: &Vec<Value>| {
        arr.iter()
            .filter_map(Value::as_str)
            .any(|s| group_key == Some(s) || lid_str == Some(s))
    };
    if sub
        .get("ex_ug")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty() && matches_tag(a))
    {
        return false;
    }
    sub.get("ug")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
        .map_or(true, matches_tag)
}

/// 计算公开接口（模型广场 / Playground）对外展示的模型有效折扣与分辨率折扣（内部限价仅作保底与加价兜底，不直接下发）
pub(crate) fn resolve_public_model_discounts(
    base_site: f64,
    base_global: f64,
    site_en: i64,
    global_en: i64,
    schedule_raw: &str,
    current_dt: chrono::NaiveDateTime,
    current_weekday: chrono::Weekday,
) -> (
    i64,
    f64,
    f64,
    f64,
    bool,
    Option<std::collections::HashMap<String, f64>>,
) {
    let schedule_on = crate::models::discount_schedule_enabled(schedule_raw);
    let (eff_site, eff_global) = if schedule_on {
        crate::models::effective_model_discounts_at_datetime(
            base_site,
            base_global,
            site_en,
            global_en,
            schedule_raw,
            current_dt,
            current_weekday,
            None,
        )
    } else {
        (base_site, base_global)
    };
    let clamp = |g: f64, s: f64| if site_en == 1 { g.max(s) } else { g };
    let (pub_global_en, pub_global, pub_base_global) = if global_en == 1 {
        (1, clamp(eff_global, eff_site), clamp(base_global, base_site))
    } else if site_en == 1 && eff_site > 1.0 + 1e-6 {
        (1, eff_site, eff_site)
    } else {
        (0, 1.0, 1.0)
    };
    let res_floors_opt = crate::models::active_limited_resolution_site_floors(
        site_en,
        base_site,
        global_en,
        schedule_raw,
        current_dt,
    );
    let res_map_opt =
        crate::models::active_limited_resolution_discounts(global_en, schedule_raw, current_dt)
            .map(|mut map| {
                if site_en == 1 {
                    for (k, val) in map.iter_mut() {
                        let tier_floor = res_floors_opt
                            .as_ref()
                            .and_then(|fm| fm.get(k).copied())
                            .unwrap_or(eff_site);
                        *val = val.max(tier_floor);
                    }
                }
                map
            });
    (
        pub_global_en,
        pub_global,
        pub_base_global,
        eff_site,
        schedule_on,
        res_map_opt,
    )
}

/// 聊天模型缓存读取对外公开全站折扣（不泄露内部 API 限价，受生效缓存读取限价托底）：
/// 未单独开启缓存读取限价/全站开关时，分别跟随常规生效限价 `eff_site` / 生效全站折扣 `pub_global`（含时段/限时折扣）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_public_cache_read_global_discount(
    eff_site: f64,
    pub_global: f64,
    cache_read_site: f64,
    cache_read_site_en: i64,
    cache_read_global: f64,
    cache_read_global_en: i64,
    site_en: i64,
    global_en: i64,
) -> f64 {
    let eff_cr_site = if cache_read_site_en == 1 {
        crate::models::normalize_positive_discount(cache_read_site)
    } else {
        eff_site
    };
    let eff_cr_global = if cache_read_global_en == 1 {
        crate::models::normalize_positive_discount(cache_read_global)
    } else {
        pub_global
    };
    if global_en == 1 {
        if site_en == 1 {
            eff_cr_global.max(eff_cr_site)
        } else {
            eff_cr_global
        }
    } else if site_en == 1 && eff_cr_site > 1.0 + 1e-6 {
        eff_cr_site
    } else {
        1.0
    }
}

pub(crate) fn sanitize_public_discount_schedule(
    raw: &str,
    global_en: i64,
    site_en: i64,
    base_global: f64,
    base_site: f64,
    current_dt: chrono::NaiveDateTime,
) -> String {
    if global_en != 1
        || raw.trim().is_empty()
        || crate::models::discount_slots_expired_at(raw, current_dt)
    {
        return String::new();
    }
    let Some(val) = serde_json::from_str::<Value>(raw).ok() else {
        return String::new();
    };
    if val.get("enabled").and_then(Value::as_bool) != Some(true) {
        return String::new();
    }
    let Some(slots) = val
        .get("slots")
        .and_then(Value::as_array)
        .filter(|s| !s.is_empty())
    else {
        return String::new();
    };
    let clean_slots: Vec<Value> = slots
        .iter()
        .map(|s| {
            let slot_g = s
                .get("global_discount")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x >= 0.0)
                .unwrap_or(base_global);
            let slot_s = s
                .get("site_discount")
                .and_then(Value::as_f64)
                .filter(|x| x.is_finite() && *x >= 0.0)
                .unwrap_or(base_site);
            let eff_g = if site_en == 1 {
                slot_g.max(slot_s)
            } else {
                slot_g
            };
            json!({
                "all_day": s.get("all_day").and_then(Value::as_bool).unwrap_or(false),
                "start": s.get("start").and_then(Value::as_str).unwrap_or(""),
                "end": s.get("end").and_then(Value::as_str).unwrap_or(""),
                "days": s.get("days").cloned().unwrap_or_else(|| json!([])),
                "global_discount": eff_g,
            })
        })
        .collect();
    let mut out = json!({
        "enabled": true,
        "slots": clean_slots,
    });
    if let Some(end_at) = val
        .get("end_at")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        out["end_at"] = json!(end_at);
    }
    out.to_string()
}

/// 剥离计费规则 `extended_config` 中的后台内部字段（备注 `rule_remark`、税务标识 `tax_mode`/`tax_rate`、后台表单时区偏好 `time_input_tz`、后台提示 `supported_models`）
pub(crate) fn sanitize_public_extended_config(raw: &str) -> String {
    const ADMIN_ONLY_KEYS: [&str; 5] = [
        "rule_remark",
        "tax_mode",
        "tax_rate",
        "time_input_tz",
        "supported_models",
    ];
    let trimmed = raw.trim();
    if trimmed.is_empty() || !ADMIN_ONLY_KEYS.iter().any(|k| trimmed.contains(k)) {
        return raw.to_string();
    }
    let Ok(mut val) = serde_json::from_str::<Value>(raw) else {
        return raw.to_string();
    };
    if let Some(obj) = val.as_object_mut() {
        let mut removed = false;
        for key in ADMIN_ONLY_KEYS {
            if obj.remove(key).is_some() {
                removed = true;
            }
        }
        if removed {
            return val.to_string();
        }
    }
    raw.to_string()
}

/// 按当前观察者可见的模型、服务商、分类过滤 `trending_config`，防止向无权限等级泄露被隐藏模型的引用、空专题标题或关闭态后台配置
fn sanitize_trending_config_for_viewer(
    trending: &Value,
    models: &[Value],
    providers: &[Value],
    types: &[Value],
) -> Value {
    let Some(obj) = trending.as_object() else {
        return json!({ "enabled": false });
    };
    if obj.get("enabled").and_then(Value::as_bool) != Some(true) {
        return json!({ "enabled": false });
    }
    let mut out = obj.clone();

    let mut visible_model_refs: std::collections::HashSet<String> =
        std::collections::HashSet::with_capacity(models.len() * 5);
    for m in models {
        if let Some(id) = m.get("id").and_then(Value::as_i64) {
            visible_model_refs.insert(id.to_string());
        }
        for field in ["mid", "model_id", "original_id", "name"] {
            if let Some(s) = m.get(field).and_then(Value::as_str).map(str::trim) {
                if !s.is_empty() {
                    visible_model_refs.insert(s.to_ascii_lowercase());
                }
            }
        }
    }
    let model_matches = |raw_ref: &str| -> bool {
        let trimmed = raw_ref.trim();
        if trimmed.is_empty() {
            return false;
        }
        let target = trimmed.strip_prefix("orig:").unwrap_or(trimmed);
        visible_model_refs.contains(&target.to_ascii_lowercase())
    };

    let type_matches = |cat: &str| -> bool {
        let cat = cat.trim();
        !cat.is_empty()
            && types.iter().any(|t| {
                t.get("name")
                    .and_then(Value::as_str)
                    .is_some_and(|n| n == cat)
                    || t.get("name_en")
                        .and_then(Value::as_str)
                        .is_some_and(|n| !n.is_empty() && n.eq_ignore_ascii_case(cat))
            })
    };

    let provider_matches = |pref: &str| -> bool {
        let pref = pref.trim();
        !pref.is_empty()
            && providers.iter().any(|p| {
                p.get("id")
                    .and_then(Value::as_i64)
                    .is_some_and(|id| id.to_string() == pref)
                    || p.get("name")
                        .and_then(Value::as_str)
                        .is_some_and(|n| n == pref)
                    || p.get("name_en")
                        .and_then(Value::as_str)
                        .is_some_and(|n| !n.is_empty() && n.eq_ignore_ascii_case(pref))
            })
    };

    if let Some(slides) = obj.get("hero_slides").and_then(Value::as_array) {
        let filtered_slides: Vec<Value> = slides
            .iter()
            .filter(|slide| {
                let try_id = slide
                    .get("try_model_id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim();
                try_id.is_empty() || model_matches(try_id)
            })
            .cloned()
            .collect();
        out.insert("hero_slides".to_string(), json!(filtered_slides));
    }

    if let Some(sections) = obj.get("sections").and_then(Value::as_array) {
        let sanitized_sections: Vec<Value> = sections
            .iter()
            .filter_map(|sec| {
                let Some(sec_obj) = sec.as_object() else {
                    return Some(sec.clone());
                };
                let mut next_sec = sec_obj.clone();
                let sec_type = sec_obj
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("models");
                if let Some(items) = sec_obj.get("items").and_then(Value::as_array) {
                    let had_items = !items.is_empty();
                    let filtered_items: Vec<Value> = items
                        .iter()
                        .filter(|item| {
                            let Some(s) = item.as_str() else {
                                return false;
                            };
                            match sec_type {
                                "providers" => provider_matches(s),
                                "groups" => {
                                    let cat = s.strip_prefix("group:").unwrap_or(s);
                                    type_matches(cat)
                                }
                                _ => {
                                    if let Some(cat) = s.strip_prefix("group:") {
                                        type_matches(cat)
                                    } else {
                                        model_matches(s)
                                    }
                                }
                            }
                        })
                        .cloned()
                        .collect();
                    // 原本显式绑定了条目但对当前观察者全部不可见时，直接剔除整节，避免泄露受限专题标题与描述
                    if had_items && filtered_items.is_empty() {
                        return None;
                    }
                    next_sec.insert("items".to_string(), json!(filtered_items));
                }
                Some(Value::Object(next_sec))
            })
            .collect();
        out.insert("sections".to_string(), json!(sanitized_sections));
    }

    Value::Object(out)
}

pub(crate) fn finalize_marketplace_cache(cached: &Value, viewer: MarketplaceViewer, site_tz: &str, merchant_models: Option<&MerchantModels>) -> Value {
    finalize_marketplace_cache_with_discounts(cached, viewer, site_tz, merchant_models, None, None)
}

fn finalize_marketplace_cache_with_discounts(
    cached: &Value,
    viewer: MarketplaceViewer,
    site_tz: &str,
    merchant_models: Option<&MerchantModels>,
    user_model_discounts: Option<
        &std::collections::HashMap<String, crate::models::UserModelDiscountEntry>,
    >,
    team_scope: Option<&crate::relay::proxy::team_wallet::TeamModelScope>,
) -> Value {
    use chrono::Datelike;
    let tz: chrono_tz::Tz = site_tz.parse().unwrap_or(chrono_tz::Asia::Shanghai);
    let local_now = chrono::Utc::now().with_timezone(&tz);
    let current_dt = local_now.naive_local();
    let current_weekday = local_now.weekday();

    let empty_obj = json!({});
    let empty_vec: Vec<Value> = Vec::new();
    let raw_trending_config = cached.get("trending_config").unwrap_or(&empty_obj);
    let providers = cached
        .get("providers")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let types = cached
        .get("types")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let raw_models = cached
        .get("models")
        .and_then(|v| v.as_array())
        .unwrap_or(&empty_vec);
    let admin_open_all = cached
        .get("admin_open_all")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let show_ha_channel_pricing = cached
        .get("show_ha_channel_pricing")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let open_all_level_ids: Option<Vec<i64>> = cached
        .get("open_all_level_ids")
        .filter(|v| !v.is_null() && v.is_array())
        .map(|v| parse_level_id_list(Some(v)));
    let global_priority_mode =
        MpPriorityMode::from_str_lossy(cached.get("priority_mode").and_then(Value::as_str));
    let eff_viewer = MarketplaceViewer {
        is_admin: viewer.is_admin,
        level_id: viewer.level_id.or(if viewer.is_admin {
            Some(MP_SUPER_ADMIN_LEVEL_ID)
        } else {
            None
        }),
    };
    let admin_bypass = viewer.is_admin
        && is_mp_viewer_open_all(eff_viewer, admin_open_all, open_all_level_ids.as_deref());
    let viewer_policy = resolve_viewer_channel_policy(cached, viewer, admin_bypass);

    let mut models: Vec<Value> = Vec::with_capacity(raw_models.len());
    for raw_m in raw_models {
        if let Some(scope) = team_scope {
            let model_id = raw_m
                .get("model_id")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !scope.is_model_allowed(model_id) {
                continue;
            }
        }
        let enabled = raw_m
            .get("_mp_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let level_ids = parse_level_id_list(raw_m.get("_mp_level_ids"));
        let level_mode = parse_mp_level_mode(raw_m);
        let eff_priority = parse_mp_model_priority_mode(raw_m).unwrap_or(global_priority_mode);
        if !mp_visible_to_with_priority(
            enabled,
            &level_ids,
            level_mode,
            viewer,
            admin_open_all,
            open_all_level_ids.as_deref(),
            eff_priority,
        ) {
            continue;
        }
        let mut m = raw_m.clone();
        if let Some(merchant_models) = merchant_models {
            let Some(merchant_model) = m.get("mid").and_then(Value::as_str).and_then(|mid| merchant_models.get(mid)) else { continue };
            if m.get("id").and_then(Value::as_i64) != Some(merchant_model.model_id) { continue; }
            m["price_factor"] = json!(merchant_model.ratio);
            m["sort_order"] = json!(merchant_model.sort_order);
            m["billing"] = merchant_model.billing.clone();
            m["billing_invalid"] = json!(false);
            m["global_discount_enabled"] = json!(0);
            m["discount_schedule"] = json!("");
        }
        let base_site = m
            .get("_mp_site_discount")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        let site_en = m
            .get("_mp_site_discount_enabled")
            .and_then(Value::as_i64)
            .unwrap_or(1);
        let base_global = m
            .get("global_discount")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        let global_en = m
            .get("global_discount_enabled")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let base_cache_site = m
            .get("_mp_cache_read_site_discount")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        let cache_site_en = m
            .get("_mp_cache_read_site_discount_enabled")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let base_cache_global = m
            .get("cache_read_global_discount")
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        let cache_global_en = m
            .get("_mp_cache_read_global_discount_enabled")
            .and_then(Value::as_i64)
            .unwrap_or(0);
        let schedule_raw = m
            .get("discount_schedule")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let (pub_global_en, pub_global, pub_base_global, eff_site, schedule_on, res_map_opt) =
            resolve_public_model_discounts(
                base_site,
                base_global,
                site_en,
                global_en,
                &schedule_raw,
                current_dt,
                current_weekday,
            );
        let pub_cache_read_global = resolve_public_cache_read_global_discount(
            eff_site,
            pub_global,
            base_cache_site,
            cache_site_en,
            base_cache_global,
            cache_global_en,
            site_en,
            global_en,
        );
        let is_seedance2 = m
            .get("billing")
            .and_then(|b| b.get("billing_rule"))
            .and_then(Value::as_str)
            == Some("seedance2.0");
        m["global_discount_enabled"] = json!(pub_global_en);
        m["global_discount"] = json!(pub_global);
        m["cache_read_global_discount"] = json!(pub_cache_read_global);
        if global_en == 1 && schedule_on {
            m["base_global_discount"] = json!(pub_base_global);
            if is_seedance2 {
                if let Some(res_map) = res_map_opt {
                    m["resolution_discounts"] = json!(res_map);
                }
            }
            if let Some(end_at) = crate::models::active_limited_discount_end_at(
                global_en,
                &schedule_raw,
                current_dt,
                is_seedance2,
            )
            .filter(|s| !s.is_empty())
            {
                m["limited_discount_active"] = json!(true);
                m["limited_discount_end_at"] = json!(end_at);
            }
        }

        // 脱敏时段规划（仅保留对外展示的全站折扣时段，剔除内部限价与过期时段）
        m["discount_schedule"] = json!(sanitize_public_discount_schedule(
            &schedule_raw,
            global_en,
            site_en,
            base_global,
            base_site,
            current_dt,
        ));

        // 按观察者等级权限、模型限价与非渠道折扣封顶脱敏上游渠道倍率，同时保持非空以维持可用性判断：
        // 真实计费（resolve_discount）对勾选的折扣项择优取最低值，高于全站/等级折扣的高倍率渠道不会被按溢价结算，归并到默认定价（rate=1.0）。
        // 当管理员在「模型广场 → 模型列表 → 高级展示配置」中关闭多渠道/HA 展示时，源头隐藏 has_ha 与各档倍率（有渠道则归并为单条非 HA 1x 占位以保活可用性判定）。
        if !show_ha_channel_pricing {
            m["has_ha"] = json!(false);
            if let Some(raw_subs) = m.get("ha_subchannels").and_then(Value::as_array) {
                m["ha_subchannels"] = if raw_subs.is_empty() {
                    json!([])
                } else {
                    json!([{ "rate": 1.0, "is_ha": false }])
                };
            }
        } else if let Some(raw_subs) = m.get("ha_subchannels").and_then(Value::as_array) {
            let mut non_channel_cap: Option<f64> = None;
            if viewer_policy.allow_global && pub_global_en == 1 && pub_global.is_finite() {
                non_channel_cap = Some(pub_global);
            }
            if let Some(lv_disc) = viewer_policy.level_discount {
                let eff_lv = if site_en == 1 {
                    lv_disc.max(eff_site)
                } else {
                    lv_disc
                };
                non_channel_cap = Some(match non_channel_cap {
                    Some(cur) => cur.min(eff_lv),
                    None => eff_lv,
                });
            }

            let clean_subs: Vec<Value> = raw_subs
                .iter()
                .map(|sub| {
                    let is_ha = sub.get("is_ha").and_then(Value::as_bool).unwrap_or(false);
                    let raw_rate = sub.get("rate").and_then(Value::as_f64).unwrap_or(1.0);
                    let mut eff_rate = if viewer_policy.allow_channel
                        && (admin_bypass
                            || subchannel_matches_viewer(
                                sub,
                                viewer_policy.lid_str.as_deref(),
                                viewer_policy.group_key.as_deref(),
                            )) {
                        if site_en == 1 {
                            raw_rate.max(eff_site)
                        } else {
                            raw_rate
                        }
                    } else {
                        1.0
                    };
                    if let Some(cap) = non_channel_cap {
                        if eff_rate >= cap - 1e-6 {
                            eff_rate = 1.0;
                        }
                    }
                    json!({
                        "rate": eff_rate,
                        "is_ha": is_ha,
                    })
                })
                .collect();
            m["ha_subchannels"] = json!(merge_ha_subchannels_by_rate(clean_subs));
        }

        if merchant_models.is_some() {
            m["global_discount_enabled"] = json!(0);
            m["discount_schedule"] = json!("");
            if let Some(obj) = m.as_object_mut() {
                obj.remove("base_global_discount");
                obj.remove("resolution_discounts");
            }
        }
            // 若登录用户所处等级单选「模型站点折扣限价」（DISC_SITE_FLOOR）且模型开启了 API 折扣限价：
        // 下发该模型当前生效的站点折扣限价（含聊天缓存读取独立限价、Seedance 2 分辨率活动限价），供模型广场单独展示专属价格；
        // 游客与其余等级绝不下发。
        if merchant_models.is_none() && viewer_policy.site_floor_only && site_en == 1 && eff_site.is_finite() && eff_site >= 0.0
        {
            let res_floors = if is_seedance2 {
                crate::models::active_limited_resolution_site_floors(
                    site_en,
                    base_site,
                    global_en,
                    &schedule_raw,
                    current_dt,
                )
            } else {
                None
            };
            let cr_site_opt = if cache_site_en == 1 && is_chat_cache_read_model(&m) {
                let eff_cr_site = crate::models::normalize_positive_discount(base_cache_site);
                (eff_cr_site.is_finite() && eff_cr_site >= 0.0).then_some(eff_cr_site)
            } else {
                None
            };
            let has_non_one_res = res_floors
                .as_ref()
                .is_some_and(|map| map.values().any(|&v| (v - 1.0).abs() > 1e-6));
            let has_non_one_cr = cr_site_opt.is_some_and(|v| (v - 1.0).abs() > 1e-6);
            if (eff_site - 1.0).abs() > 1e-6 || has_non_one_res || has_non_one_cr {
                m["site_floor_discount"] = json!(eff_site);
                if let Some(cr_site) = cr_site_opt {
                    if (cr_site - eff_site).abs() > 1e-6 {
                        m["site_floor_cache_read_discount"] = json!(cr_site);
                    }
                }
                if let Some(res_map) = res_floors {
                    m["site_floor_resolution_discounts"] = json!(res_map);
                }
            }
        }

        // 若登录用户所处等级允许用户模型折扣且存在生效配置，同步下发供模型广场展示（已按底价保底，不下发触底标志以防反推底价）
        if let Some(disc_map) = user_model_discounts.filter(|_| merchant_models.is_none() && viewer_policy.allow_user_model) {
            if !disc_map.is_empty() {
                let (resolved_opt, cr_umd_opt, cr_end_at_opt) = {
                    let mid_s = m.get("mid").and_then(Value::as_str).unwrap_or("");
                    let model_id_s = m.get("model_id").and_then(Value::as_str).unwrap_or("");
                    let user_res_floors = if is_seedance2 {
                        crate::models::active_limited_resolution_site_floors(
                            site_en,
                            base_site,
                            global_en,
                            &schedule_raw,
                            current_dt,
                        )
                    } else {
                        None
                    };
                    let resolved = resolve_user_model_discount_for_model(
                        disc_map,
                        mid_s,
                        model_id_s,
                        is_seedance2,
                        site_en,
                        eff_site,
                        user_res_floors.as_ref(),
                        current_dt,
                    );
                    let is_chat_cache_read = is_chat_cache_read_model(&m);
                    let (_, cr_umd, cr_end_at) = if is_chat_cache_read {
                        let eff_cr_site = if cache_site_en == 1 {
                            crate::models::normalize_positive_discount(base_cache_site)
                        } else {
                            eff_site
                        };
                        resolve_user_model_cache_read_discount_for_model(
                            disc_map,
                            mid_s,
                            model_id_s,
                            site_en,
                            eff_cr_site,
                            current_dt,
                        )
                    } else {
                        (None, None, None)
                    };
                    let cr_end_at = if resolved.as_ref().and_then(|r| r.end_at.as_ref()).is_none() {
                        cr_end_at
                    } else {
                        None
                    };
                    (resolved, cr_umd, cr_end_at)
                };
                if let Some(resolved) = resolved_opt {
                    m["user_model_discount"] = json!(resolved.discount);
                    if let Some(res_map) = resolved.resolution_discounts {
                        m["user_model_resolution_discounts"] = json!(res_map);
                    }
                    if let Some(end_at) = resolved.end_at {
                        m["user_model_discount_end_at"] = json!(end_at);
                    }
                }
                if let Some(cr_umd) = cr_umd_opt {
                    m["user_model_cache_read_discount"] = json!(cr_umd);
                    if let Some(end_at) = cr_end_at_opt {
                        m["user_model_discount_end_at"] = json!(end_at);
                    }
                }
            }
        }

        if let Some(obj) = m.as_object_mut() {
            obj.remove("_mp_site_discount");
            obj.remove("_mp_site_discount_enabled");
            obj.remove("_mp_cache_read_site_discount");
            obj.remove("_mp_cache_read_site_discount_enabled");
            obj.remove("_mp_cache_read_global_discount_enabled");
            obj.remove("_mp_enabled");
            obj.remove("_mp_level_ids");
            obj.remove("_mp_level_mode");
            obj.remove("_mp_priority_mode");
        }
        models.push(m);
    }

    if merchant_models.is_some() {
        models.sort_by(|a, b| b.get("sort_order").and_then(Value::as_i64).cmp(&a.get("sort_order").and_then(Value::as_i64)));
    }

    let grouped_models = group_marketplace_models(&models);
    let active_provider_ids: std::collections::HashSet<i64> = models
        .iter()
        .filter_map(|m| m.get("provider_id").and_then(|v| v.as_i64()))
        .collect();
    let active_type_ids: std::collections::HashSet<i64> = models
        .iter()
        .filter_map(|m| m.get("type_id").and_then(|v| v.as_i64()))
        .collect();
    let provider_list: Vec<Value> = providers
        .iter()
        .filter(|p| {
            p.get("id")
                .and_then(|v| v.as_i64())
                .map(|id| active_provider_ids.contains(&id))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    let type_list: Vec<Value> = types
        .iter()
        .filter(|t| {
            t.get("id")
                .and_then(|v| v.as_i64())
                .map(|id| active_type_ids.contains(&id))
                .unwrap_or(false)
        })
        .cloned()
        .collect();
    let trending_config = sanitize_trending_config_for_viewer(
        raw_trending_config,
        &models,
        &provider_list,
        &type_list,
    );
    let raw_price_history_config = cached
        .get("price_history_config")
        .cloned()
        .unwrap_or_else(super::marketplace_price_history::get_default_price_history_config);
    let price_history_config =
        super::marketplace_price_history::sanitize_public_price_history_config(
            &raw_price_history_config,
        );
    let raw_availability_config = cached
        .get("availability_config")
        .cloned()
        .unwrap_or_else(super::marketplace_availability::get_default_availability_config);
    let availability_config =
        super::marketplace_availability::sanitize_public_availability_config(
            &raw_availability_config,
        );

    json!({
        "enabled": true,
        "models": models,
        "grouped_models": grouped_models,
        "providers": provider_list,
        "types": type_list,
        "total": models.len() as i64,
        "group_total": grouped_models.len() as i64,
        "trending_config": trending_config,
        "price_history_config": price_history_config,
        "availability_config": availability_config,
        "icon_versions": cached.get("icon_versions").cloned().unwrap_or_else(|| json!({})),
    })
}

#[derive(Deserialize, Default)]
pub struct PublicMarketplaceQuery {
    /// 广场用户视角切换预览的目标普通用户等级 ID（仅具备权限的管理员或指定普通用户等级生效；> 0 为 user_levels.id）
    #[serde(default)]
    pub preview_level_id: Option<String>,
}

impl PublicMarketplaceQuery {
    pub(crate) fn preview_level_id_i64(&self) -> Option<i64> {
        self.preview_level_id
            .as_deref()
            .map(str::trim)
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|&id| id > 0)
    }
}

/// 为具备「广场用户视角」权限的管理员或指定普通用户等级构造左侧菜单切换元数据并校验预览目标等级 ID；
/// 总开关关闭、未登录游客或未获授权身份一律返回 `None`（既不下发选项列表，也忽略任何 `preview_level_id`）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_admin_level_switch_payload(
    internal: &Value,
    viewer: MarketplaceViewer,
    viewer_group_key: Option<&str>,
    requested_preview_level_id: Option<i64>,
    switch_policy: MpLevelSwitchPolicy<'_>,
    allow_guest: bool,
    allowed_user_levels: &str,
    allowed_admin_levels: &str,
) -> Option<(Option<i64>, Value)> {
    if !switch_policy.allows(viewer, viewer_group_key) {
        return None;
    }
    let raw_levels = internal
        .get("user_levels")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut active_level_id: Option<i64> = None;
    let mut levels = Vec::with_capacity(raw_levels.len());
    for lv in raw_levels {
        let Some(id) = lv.get("id").and_then(Value::as_i64).filter(|&v| v > 0) else {
            continue;
        };
        let group_key = lv
            .get("group_key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let name = lv
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(group_key);
        let discount = lv
            .get("discount")
            .and_then(Value::as_f64)
            .filter(|d| d.is_finite() && *d >= 0.0)
            .unwrap_or(1.0);
        let is_default = lv.get("is_default").and_then(Value::as_i64) == Some(1);
        if requested_preview_level_id == Some(id) {
            active_level_id = Some(id);
        }
        let mut item = json!({
            "id": id,
            "name": name,
            "group_key": group_key,
            "discount": discount,
            "is_default": is_default,
        });
        // 仅管理员下发模块入口访问状态，避免向普通用户暴露其他等级的后台模块 ACL 配置
        if viewer.is_admin {
            let module_access_allowed = mp_module_access_allowed(
                MarketplaceViewer {
                    is_admin: false,
                    level_id: Some(id),
                },
                Some(group_key),
                allow_guest,
                allowed_user_levels,
                allowed_admin_levels,
            );
            item["module_access_allowed"] = json!(module_access_allowed);
        }
        levels.push(item);
    }
    Some((
        active_level_id,
        json!({
            "enabled": true,
            "active_level_id": active_level_id,
            "is_admin_viewer": viewer.is_admin,
            "self_level_id": (!viewer.is_admin).then_some(viewer.level_id).flatten(),
            "levels": levels,
        }),
    ))
}

/// 公开接口：获取模型广场展示数据（若配置了允许游客访问则无需登录，否则需登录并校验用户等级权限）
pub async fn get_marketplace_public(
    State(state): State<Arc<AppState>>,
    Query(query): Query<PublicMarketplaceQuery>,
    request: axum::extract::Request,
) -> AppResult<(axum::http::HeaderMap, Json<serde_json::Value>)> {
    let auth_ctx = resolve_marketplace_request_auth(&state, request.headers()).await;
    let catalog = marketplace_public_catalog(state, request, auth_ctx, false, query.preview_level_id_i64()).await?;
    Ok(super::private_json(catalog.map(|c| c.data).unwrap_or_else(|| json!({
        "enabled": false,
        "models": [],
        "providers": [],
        "types": [],
    }))))
}

pub(crate) struct MarketplacePublicCatalog {
    pub(crate) data: Value,
    #[cfg(feature = "plugin_model_market_home")]
    pub(crate) merchant_pricing: bool,
}

pub(crate) async fn marketplace_public_catalog(
    state: Arc<AppState>,
    _request: axum::extract::Request,
    auth_ctx: Option<MarketplaceRequestAuth>,
    require_team_scope: bool,
    preview_level: Option<i64>,
) -> AppResult<Option<MarketplacePublicCatalog>> {
    // 1. 检查插件是否启用
    let plugin: Option<Plugin> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM plugins WHERE name = ? AND is_enabled = 1"),
    )
    .bind("model_marketplace")
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(plugin) = plugin else {
        return Ok(None);
    };

    // 加载配置，分别获取「模块访问权限」（基本配置）与「模型展示查看权限」（不受限制等级 + 优先级 + 单模型设置）
    let configs = load_plugin_configs(&state, "model_marketplace").await?;
    let allow_guest = configs
        .get("mp_allow_guest")
        .map(String::as_str)
        .unwrap_or("false")
        == "true";
    let allowed_admin_levels = configs
        .get("mp_allowed_admin_levels")
        .map(String::as_str)
        .unwrap_or("all");
    let switch_policy = MpLevelSwitchPolicy::from_configs(&configs);

    // 2. 使用入口已解析的观察者身份与等级，前置校验「模型广场插件模块访问权限」
    let is_guest = auth_ctx.is_none();
    let viewer = auth_ctx
        .as_ref()
        .map(|a| a.viewer)
        .unwrap_or_else(MarketplaceViewer::guest);
    let viewer_group_key = auth_ctx.as_ref().map(|a| a.user_group.as_str());
    if !mp_module_access_allowed(
        viewer,
        viewer_group_key,
        allow_guest,
        &plugin.allowed_levels,
        allowed_admin_levels,
    ) {
        return if is_guest {
            Err(AppError::Unauthorized)
        } else {
            Err(AppError::Forbidden(
                "您当前的用户等级无权访问模型广场".to_string(),
            ))
        };
    }

    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    #[cfg(feature = "commercial_plugins")]
    let merchant_models = merchant_models_for_request(&state, _request.headers(), crate::api::plugins::merchant_center::brand::peer(&_request), true).await?;
    #[cfg(not(feature = "commercial_plugins"))]
    let merchant_models: Option<MerchantModels> = None;

    let internal = get_or_build_marketplace_internal_cache(&state, &configs).await?;
    let admin_switch = resolve_admin_level_switch_payload(
        &internal,
        viewer,
        viewer_group_key,
        preview_level,
        switch_policy,
        allow_guest,
        &plugin.allowed_levels,
        allowed_admin_levels,
    );
    let preview_level_id = admin_switch.as_ref().and_then(|(id, _)| *id);

    // 管理员或获授权普通用户切入目标普通用户等级预览时，完全以目标等级身份计算可见性与价格（不混入个人折扣或团队空间范围）
    let mut effective_viewer = viewer;
    let mut user_model_discounts = auth_ctx
        .as_ref()
        .map(|a| &a.user_model_discounts)
        .filter(|m| !m.is_empty());
    let mut team_scope: Option<crate::relay::proxy::team_wallet::TeamModelScope> = None;

    if let Some(target_level_id) = preview_level_id {
        effective_viewer = MarketplaceViewer {
            is_admin: false,
            level_id: Some(target_level_id),
        };
        user_model_discounts = None;
    } else if let Some(ref auth) = auth_ctx {
        let permission = async {
            let team_id = match auth.team_view_team_id {
                Some(id) if id > 0 => id,
                _ => crate::api::user_teams::log_view(&state, &auth.user_id).await?.team_id,
            };
            if team_id <= 0 { return Ok(None); }
            crate::relay::proxy::team_wallet::resolve_team_model_permission(
                &state, team_id, &auth.user_id,
            ).await.map(Some)
        }.await;
        match permission {
            Ok(Some(perm)) => {
                effective_viewer = if require_team_scope {
                    marketplace_viewer_for_user(&state, &perm.owner_user_id).await?
                } else {
                    marketplace_viewer_for_user_id(&state, &perm.owner_user_id).await
                };
                team_scope = Some(perm.scope);
            }
            Err(error) if require_team_scope => return Err(error),
            _ => {}
        }
    }

    let mut out = finalize_marketplace_cache_with_discounts(
        &internal,
        effective_viewer,
        site_tz.as_ref(),
        merchant_models.as_ref(),
        user_model_discounts,
        team_scope.as_ref(),
    );
    if let Some((_, switch_payload)) = admin_switch {
        out["admin_level_switch"] = switch_payload;
    }
    Ok(Some(MarketplacePublicCatalog {
        data: out,
        #[cfg(feature = "plugin_model_market_home")]
        merchant_pricing: merchant_models.is_some(),
    }))
}

/// 读取或构建模型广场 60s 内存候选缓存（供公开 JSON 接口与服务端 SEO/GEO 渲染同源共享）
pub(crate) async fn get_or_build_marketplace_internal_cache(
    state: &AppState,
    configs: &std::collections::HashMap<String, String>,
) -> AppResult<Value> {
    {
        let cache = get_marketplace_cache().read().await;
        if cache.is_valid() {
            if let Some(ref data) = cache.data {
                if data.get("_mp_internal").and_then(Value::as_bool) == Some(true) {
                    return Ok(data.clone());
                }
            }
        }
    }

    let disabled_level_ids = mp_disabled_level_ids(configs);
    let admin_open_all = mp_admin_open_all(configs);
    let open_all_level_ids = mp_open_all_level_ids(configs);
    let priority_mode = mp_priority_mode(configs);

    let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
    let models_sql = format!(
        "SELECT * FROM models WHERE is_active = 1 AND is_listed = 1{volc_filter} ORDER BY sort_order DESC, id DESC"
    );
    let models: Vec<crate::models::Model> =
        sqlx::query_as(&state.db.format_query(&models_sql))
            .fetch_all(&state.db.pool)
            .await?;

    let providers: Vec<crate::models::ModelProvider> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM model_providers WHERE is_active = 1 ORDER BY sort_order DESC, id ASC",
    ))
    .fetch_all(&state.db.pool)
    .await?;

    let types: Vec<crate::models::ModelType> = sqlx::query_as(&state.db.format_query(
        "SELECT * FROM model_types WHERE is_active = 1 ORDER BY sort_order DESC, id ASC",
    ))
    .fetch_all(&state.db.pool)
    .await?;

    let billing_rules: Vec<crate::models::BillingRule> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM billing_rules WHERE is_active = 1"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    let user_level_rows: Vec<(i64, String, String, i64, i64, f64)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT id, COALESCE(NULLIF(btrim(name), ''), group_key), group_key, discount_type, is_default, COALESCE(discount, 1.0)::float8 \
             FROM user_levels \
             ORDER BY sort_order DESC, discount DESC, id ASC",
        ),
    )
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    let user_levels_json: Vec<Value> = user_level_rows
        .into_iter()
        .map(|(id, name, group_key, discount_type, is_default, discount)| {
            json!({
                "id": id,
                "name": name,
                "group_key": group_key,
                "discount_type": discount_type,
                "is_default": is_default,
                "discount": discount,
            })
        })
        .collect();

    let ha_channels: Vec<(String, String, String, String)> = sqlx::query_as(
        &state.db.format_query("SELECT models, config, user_groups, exclude_user_groups FROM channels WHERE provider_type = 'high_availability_group' AND status = 1")
    ).fetch_all(&state.db.pool).await?;

    let channel_configs: Vec<crate::models::ChannelConfig> =
        sqlx::query_as(&state.db.format_query("SELECT * FROM channel_configs"))
            .fetch_all(&state.db.pool)
            .await?;

    let mut config_map = std::collections::HashMap::new();
    for cfg in channel_configs {
        config_map.insert(cfg.id, cfg);
    }

    let mut ha_model_subs: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();
    let mut ha_model_ids = std::collections::HashSet::new();

    for (models_str, config_str, ug_str, ex_ug_str) in ha_channels {
        if let Ok(m_ids) = serde_json::from_str::<Vec<String>>(&models_str) {
            let ug: Vec<String> = serde_json::from_str(&ug_str).unwrap_or_default();
            let ex_ug: Vec<String> = serde_json::from_str(&ex_ug_str).unwrap_or_default();
            let mut subs = Vec::new();
            if let Ok(config_val) = serde_json::from_str::<serde_json::Value>(&config_str) {
                if let Some(sub_channel_ids) =
                    config_val.get("sub_channels").and_then(|v| v.as_array())
                {
                    for sid_val in sub_channel_ids {
                        if let Some(sid) = sid_val.as_i64() {
                            if let Some(cfg) = config_map.get(&sid) {
                                if cfg.status != 1 {
                                    continue;
                                }
                                subs.push(json!({
                                    "rate": cfg.rate,
                                    "is_ha": true,
                                    "ug": ug,
                                    "ex_ug": ex_ug,
                                }));
                            }
                        }
                    }
                }
            }
            for m_id in m_ids {
                ha_model_ids.insert(m_id.clone());
                if !subs.is_empty() {
                    let entry = ha_model_subs.entry(m_id).or_default();
                    // Avoid duplicates if multiple HA groups have the same model
                    for sub in &subs {
                        if !entry.contains(sub) {
                            entry.push(sub.clone());
                        }
                    }
                }
            }
        }
    }

    // 补充：获取普通渠道（非HA）及其倍率，用于在前台也展示其上游渠道倍率（严格仅获取倍率，不泄露上游渠道名称和类型）
    let normal_channels: Vec<(String, f64, Option<i64>, String, String)> = sqlx::query_as(
        &state.db.format_query("SELECT models, rate, preset_id, user_groups, exclude_user_groups FROM channels WHERE provider_type != 'high_availability_group' AND status = 1")
    ).fetch_all(&state.db.pool).await?;

    for (models_str, rate, preset_id, ug_str, ex_ug_str) in normal_channels {
        if let Ok(m_ids) = serde_json::from_str::<Vec<String>>(&models_str) {
            let mut effective_rate = rate;
            // 如果存在分组 preset_id，则优先展示渠道分组倍率
            if let Some(pid) = preset_id {
                if let Some(cfg) = config_map.get(&pid) {
                    if cfg.status != 1 {
                        continue;
                    }
                    effective_rate = cfg.rate;
                }
            }

            let ug: Vec<String> = serde_json::from_str(&ug_str).unwrap_or_default();
            let ex_ug: Vec<String> = serde_json::from_str(&ex_ug_str).unwrap_or_default();
            let sub = json!({
                "rate": effective_rate,
                "is_ha": false,
                "ug": ug,
                "ex_ug": ex_ug,
            });

            for m_id in m_ids {
                let entry = ha_model_subs.entry(m_id).or_default();
                if !entry.contains(&sub) {
                    entry.push(sub.clone());
                }
            }
        }
    }

    // 读取展示模式
    let display_mode = configs
        .get("mp_display_mode")
        .map(|s| s.as_str())
        .unwrap_or("blacklist");
    let is_blacklist = display_mode == "blacklist";

    let mut marketplace_models: Vec<serde_json::Value> = Vec::new();
    for m in &models {
        let config_key = format!("mp_model_id_{}", m.id);
        let model_conf: serde_json::Value = configs
            .get(&config_key)
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or(json!({"sort_order": 0, "description": ""}));

        // 黑名单模式：没有配置的模型默认展示；白名单模式：没有配置的模型默认隐藏
        // 注意：内部缓存保留全部 is_active = 1 AND is_listed = 1 的模型，由 finalize_marketplace_cache 根据观察者是否属于「不受限制查看等级」及单模型展示配置实时过滤
        let default_enabled = is_blacklist;
        let is_enabled = mp_enabled(&model_conf, default_enabled);
        let level_ids = parse_mp_level_ids(&model_conf);
        let level_mode = parse_mp_level_mode(&model_conf);

        let sort_order = m.sort_order;
        let description = model_conf
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let description_en = model_conf
            .get("description_en")
            .and_then(|v| v.as_str())
            .unwrap_or("");

        let provider_name = m
            .provider_id
            .and_then(|pid| providers.iter().find(|p| p.id == pid))
            .map(|p| p.name.clone())
            .unwrap_or_default();

        let type_name = m
            .type_id
            .and_then(|tid| types.iter().find(|t| t.id == tid))
            .map(|t| t.name.clone())
            .unwrap_or_default();

        let billing_info = m
            .billing_rule_id
            .and_then(|bid| billing_rules.iter().find(|b| b.id == bid))
            .map(|b| {
                json!({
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
                    "extended_config": sanitize_public_extended_config(&b.extended_config),
                })
            })
            .unwrap_or(json!(null));

        let provider_logo = m
            .provider_id
            .and_then(|pid| providers.iter().find(|p| p.id == pid))
            .and_then(|p| p.logo.clone());

        let type_logo = m
            .type_id
            .and_then(|tid| types.iter().find(|t| t.id == tid))
            .and_then(|t| t.logo.clone());

        marketplace_models.push(json!({
            "id": m.id,
            "mid": m.mid,
            "name": m.name,
            "model_id": m.model_id,
            "provider_id": m.provider_id,
            "provider_name": provider_name,
            "provider_name_en": m.provider_id
                .and_then(|pid| providers.iter().find(|p| p.id == pid))
                .map(|p| p.name_en.clone())
                .unwrap_or_default(),
            "provider_logo": provider_logo,
            "type_id": m.type_id,
            "type_name": type_name,
            "type_name_en": m.type_id
                .and_then(|tid| types.iter().find(|t| t.id == tid))
                .map(|t| t.name_en.clone())
                .unwrap_or_default(),
            "type_logo": type_logo,
            "logo": m.logo,
            "original_id": m.original_id,
            "sort_order": sort_order,
            "description": description,
            "description_en": description_en,
            "model_description": m.description,
            "_mp_site_discount": m.site_discount,
            "_mp_site_discount_enabled": m.site_discount_enabled,
            "_mp_cache_read_site_discount": m.cache_read_site_discount,
            "_mp_cache_read_site_discount_enabled": m.cache_read_site_discount_enabled,
            "global_discount": m.global_discount,
            "global_discount_enabled": m.global_discount_enabled,
            "cache_read_global_discount": m.cache_read_global_discount,
            "_mp_cache_read_global_discount_enabled": m.cache_read_global_discount_enabled,
            "discount_schedule": m.discount_schedule,
            "billing": billing_info,
            // 未挂计费模板或模板已停用/删除：中继入口会拒绝调用，广场如实展示计费失效
            "billing_invalid": billing_info.is_null(),
            "has_ha": ha_model_ids.contains(&m.mid),
            "ha_subchannels": ha_model_subs.get(&m.mid).cloned().unwrap_or_default(),
            "created_at": m.created_at,
            "feature_attributes": m.feature_attributes,
            "_mp_enabled": is_enabled,
            "_mp_level_ids": level_ids,
            "_mp_level_mode": level_mode.as_str(),
            "_mp_priority_mode": parse_mp_model_priority_mode(&model_conf).map(|p| p.as_str()),
        }));
    }

    marketplace_models.sort_by(|a, b| {
        let sa = a.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
        let sb = b.get("sort_order").and_then(|v| v.as_i64()).unwrap_or(0);
        sb.cmp(&sa)
    });

    let all_providers_json: Vec<Value> = providers
        .iter()
        .map(|p| json!({"id": p.id, "name": p.name, "name_en": p.name_en, "logo": p.logo}))
        .collect();
    let all_types_json: Vec<Value> = types
        .iter()
        .map(|t| json!({"id": t.id, "name": t.name, "name_en": t.name_en, "logo": t.logo}))
        .collect();
    let trending_config: Value = configs
        .get("mp_trending_config")
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(get_default_trending_config);
    let price_history_config: Value =
        super::marketplace_price_history::load_price_history_config_from_map(configs);
    let availability_config: Value =
        super::marketplace_availability::load_availability_config_from_map(configs);

    let icon_rows: Vec<(String, crate::time_system::DbTs)> = sqlx::query_as(
        "SELECT name, updated_at FROM site_icons WHERE is_active = 1",
    )
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    let mut icon_versions = serde_json::Map::new();
    for (name, updated_at) in icon_rows {
        icon_versions.insert(name, json!(updated_at.as_str()));
    }

    let internal = json!({
        "_mp_internal": true,
        "admin_open_all": admin_open_all,
        "show_ha_channel_pricing": mp_show_ha_channel_pricing(configs),
        "open_all_level_ids": open_all_level_ids,
        "priority_mode": priority_mode.as_str(),
        "disabled_level_ids": disabled_level_ids,
        "user_levels": user_levels_json,
        "models": marketplace_models,
        "providers": all_providers_json,
        "types": all_types_json,
        "trending_config": trending_config,
        "price_history_config": price_history_config,
        "availability_config": availability_config,
        "icon_versions": icon_versions,
    });

    {
        let mut cache = get_marketplace_cache().write().await;
        cache.data = Some(internal.clone());
        cache.updated_at = Instant::now();
    }

    Ok(internal)
}

/// 模型广场详情页是否展示高可用 / 多渠道倍率明细及默认定价/HA 徽标（未配置时默认开启，兼容存量站点）
fn mp_show_ha_channel_pricing(configs: &std::collections::HashMap<String, String>) -> bool {
    configs
        .get("mp_show_ha_channel_pricing")
        .map(String::as_str)
        .unwrap_or("true")
        != "false"
}

/// 广场计价只展示倍率：高可用组绑定多个上游时，按倍率升序排列，相同倍率合并为一条（合并时只要任一为 HA 即保留 `is_ha: true`）。
fn merge_ha_subchannels_by_rate(mut subs: Vec<Value>) -> Vec<Value> {
    subs.sort_by(|a, b| {
        let ra = a.get("rate").and_then(Value::as_f64).unwrap_or(1.0);
        let rb = b.get("rate").and_then(Value::as_f64).unwrap_or(1.0);
        ra.partial_cmp(&rb).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut index_by_key: std::collections::HashMap<i64, usize> =
        std::collections::HashMap::with_capacity(subs.len());
    let mut out: Vec<Value> = Vec::with_capacity(subs.len());
    for sub in subs {
        let rate = sub.get("rate").and_then(Value::as_f64).unwrap_or(1.0);
        let is_ha = sub.get("is_ha").and_then(Value::as_bool).unwrap_or(false);
        let key = (rate * 1_000_000.0).round() as i64;
        if let Some(&idx) = index_by_key.get(&key) {
            if is_ha {
                out[idx]["is_ha"] = json!(true);
            }
        } else {
            index_by_key.insert(key, out.len());
            out.push(sub);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_scheduled_floor_requires_global_discount() {
        let monday = chrono::NaiveDate::from_ymd_opt(2026, 11, 23).unwrap()
            .and_hms_opt(12, 0, 0).unwrap();
        let schedule = r#"{"enabled":true,"slots":[{"all_day":true,"days":[1],"global_discount":0.6,"site_discount":1.8}]}"#;
        for (global_enabled, expected) in [(0, 1.4), (1, 1.8)] {
            let (_, live, base, floor, has_schedule, _) = resolve_public_model_discounts(
                1.4, 0.8, 1, global_enabled, schedule, monday, chrono::Weekday::Mon,
            );
            assert!(has_schedule);
            assert_eq!(live, expected);
            assert_eq!(floor, expected);
            assert_eq!(base, 1.4);
        }
    }

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RESERVATION_TEST_URL"]
    async fn merchant_marketplace_ownership_and_models_share_snapshot() {
        let url = std::env::var("MERCHANT_RESERVATION_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_reserve_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(5).connect(&url).await.unwrap();
        crate::db::migrations::run_pg(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id, uid, username, email, password_hash) VALUES ('market-owner-a', '917001', 'market_owner_a', 'ownera@market.test', 'unused'), ('market-owner-b', '917002', 'market_owner_b', 'ownerb@market.test', 'unused'), ('market-user', '917003', 'market_user', 'user@market.test', 'unused')").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO user_levels (name, group_key, marketing_enabled, commission_ratio) VALUES ('Affiliate test', 'market-affiliate', 1, 0.1)").execute(&pool).await.unwrap();
        sqlx::query("UPDATE users SET user_group = 'market-affiliate' WHERE id IN ('market-user', 'market-owner-a')").execute(&pool).await.unwrap();
        let a: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status) VALUES ('market-owner-a', 'MARKETA', 'A', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        let b: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id, code, name, status) VALUES ('market-owner-b', 'MARKETB', 'B', 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'market-user'").bind(a).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_domains (merchant_id, domain, verify_token, status) VALUES ($1, 'market-b.test', 'test', 1)").bind(b).execute(&pool).await.unwrap();
        let rule: i64 = sqlx::query_scalar("INSERT INTO billing_rules (name, billing_type, billing_rule, prompt_rate, completion_rate) VALUES ('market-rule', 'tokens', 'standard', 1, 1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("INSERT INTO models (mid, name, model_id, billing_rule_id, is_active, is_listed) VALUES ('market-a', 'A', 'a', $1, 1, 1), ('market-b', 'B', 'b', $1, 1, 1)").bind(rule).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_pool_models (model_mid, is_enabled, min_ratio, max_ratio) VALUES ('market-a', 1, 1, 2), ('market-b', 1, 1, 2)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO mc_merchant_models (merchant_id, model_mid, ratio, is_listed) VALUES ($1, 'market-a', 1, 1), ($2, 'market-b', 1, 1)").bind(a).bind(b).execute(&pool).await.unwrap();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: "market-test".into(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::new(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let token = crate::auth::create_token("market-user", "market_user", "user", &state.config.jwt_secret).unwrap();
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(axum::http::header::HOST, "market-b.test".parse().unwrap());
        headers.insert(axum::http::header::AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
        let peer = "203.0.113.5:1234".parse().unwrap();
        let initial = merchant_models_for_request(&state, &headers, peer, false).await.unwrap().unwrap();
        assert!(initial.contains_key("market-a") && !initial.contains_key("market-b"));
        let domain_models = merchant_models_for_request(&state, &headers, peer, true).await.unwrap().unwrap();
        assert!(domain_models.contains_key("market-b") && !domain_models.contains_key("market-a"));
        headers.insert(axum::http::header::HOST, "platform.test".parse().unwrap());
        assert!(merchant_models_for_request(&state, &headers, peer, true).await.unwrap().is_none());
        headers.remove(axum::http::header::AUTHORIZATION);
        headers.insert(axum::http::header::HOST, "market-b.test".parse().unwrap());
        assert!(merchant_models_for_request(&state, &headers, peer, true).await.unwrap().unwrap().contains_key("market-b"));
        headers.insert(axum::http::header::AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
        {
            use chrono::Datelike;
            let old_tz: chrono_tz::Tz = "Pacific/Kiritimati".parse().unwrap();
            let new_tz: chrono_tz::Tz = "Etc/GMT+12".parse().unwrap();
            let now = chrono::Utc::now();
            let old_day = now.with_timezone(&old_tz).weekday().number_from_monday();
            let new_day = now.with_timezone(&new_tz).weekday().number_from_monday();
            assert_ne!(old_day, new_day);
            crate::relay::relay_settings::put_cached_site_timezone(old_tz.name());
            sqlx::query("INSERT INTO settings (key, value) VALUES ('site_settings', $1) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value")
                .bind(serde_json::json!({"default_timezone":new_tz.name()}).to_string()).execute(&pool).await.unwrap();
            let schedule = serde_json::json!({"enabled":true,"slots":[{"all_day":true,"days":[new_day],"site_discount":1.8}]}).to_string();
            sqlx::query("UPDATE models SET site_discount_enabled = 1, site_discount = 1, global_discount_enabled = 1, discount_schedule = $1 WHERE mid = 'market-a'").bind(schedule).execute(&pool).await.unwrap();
            let request_models = merchant_models_for_request(&state, &headers, peer, false).await.unwrap().unwrap();
            let pool_models = merchant_models_for_pool(&pool, a, Some("market-user")).await.unwrap();
            assert_eq!(request_models.get("market-a").unwrap().ratio, 1.0);
            assert_eq!(pool_models.get("market-a").unwrap().ratio, 1.0);
            sqlx::query("UPDATE models SET site_discount_enabled = 0, global_discount_enabled = 0, discount_schedule = '' WHERE mid = 'market-a'").execute(&pool).await.unwrap();
            sqlx::query("UPDATE settings SET value = $1 WHERE key = 'site_settings'").bind(r#"{"default_timezone":"UTC"}"#).execute(&pool).await.unwrap();
            crate::relay::relay_settings::put_cached_site_timezone("UTC");
        }
        {
            let model_id: i64 = sqlx::query_scalar("SELECT id FROM models WHERE mid = 'market-a'").fetch_one(&pool).await.unwrap();
            sqlx::query("UPDATE plugins SET is_enabled = 1, allowed_levels = 'all' WHERE name = 'playground_2026'").execute(&pool).await.unwrap();
            sqlx::query("INSERT INTO plugin_configs (plugin_name, config_key, config_value) VALUES ('playground_2026', $1, $2) ON CONFLICT (plugin_name, config_key) DO UPDATE SET config_value = EXCLUDED.config_value")
                .bind(format!("pg_model_id_{model_id}")).bind(r#"{"enabled":true}"#).execute(&pool).await.unwrap();
            let app = crate::api::build_router(state.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("http://{}/api/v1/plugins/playground_2026/playground-public-config", listener.local_addr().unwrap());
            let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
            let client = reqwest::Client::builder().no_proxy().build().unwrap();
            let body: Value = client.get(&base).bearer_auth(&token).send().await.unwrap().json().await.unwrap();
            let initial = body["models"].as_array().unwrap().iter().find(|model| model["mid"] == "market-a").unwrap();
            assert_eq!(initial["billing"]["prompt_rate"], 1.0);
            sqlx::raw_sql("ALTER TABLE billing_rules RENAME TO billing_rules_source; CREATE FUNCTION pause_playground_billing_test() RETURNS boolean LANGUAGE plpgsql VOLATILE AS $$ BEGIN IF current_query() = 'SELECT * FROM billing_rules' THEN PERFORM pg_advisory_xact_lock(827346195); END IF; RETURN true; END $$; CREATE VIEW billing_rules AS SELECT * FROM billing_rules_source WHERE pause_playground_billing_test()").execute(&pool).await.unwrap();
            let mut blocker = pool.begin().await.unwrap();
            sqlx::query("SELECT pg_advisory_xact_lock(827346195)").execute(&mut *blocker).await.unwrap();
            let request_client = client.clone(); let request_base = base.clone(); let request_token = token.clone();
            let worker = tokio::spawn(async move { request_client.get(&request_base).bearer_auth(&request_token).send().await.unwrap().json::<Value>().await.unwrap() });
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                loop {
                    let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query = 'SELECT * FROM billing_rules')").fetch_one(&pool).await.unwrap();
                    if waiting { break; }
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            }).await.unwrap();
            sqlx::query("UPDATE billing_rules_source SET prompt_rate = 7 WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
            blocker.commit().await.unwrap();
            let body = worker.await.unwrap();
            let model = body["models"].as_array().unwrap().iter().find(|model| model["mid"] == "market-a").unwrap();
            assert_eq!(model["billing"]["prompt_rate"], 7.0);
            assert_eq!(model["price_factor"], 1.0);
            sqlx::raw_sql("DROP VIEW billing_rules; ALTER TABLE billing_rules_source RENAME TO billing_rules; DROP FUNCTION pause_playground_billing_test()").execute(&pool).await.unwrap();
            sqlx::query("UPDATE billing_rules SET prompt_rate = 1 WHERE id = $1").bind(rule).execute(&pool).await.unwrap();
            server.abort();
        }
        sqlx::raw_sql("ALTER TABLE mc_merchants RENAME TO mc_merchants_source; CREATE FUNCTION pause_merchant_read_test() RETURNS boolean LANGUAGE plpgsql VOLATILE AS $$ BEGIN PERFORM pg_advisory_xact_lock(827346193); RETURN true; END $$; CREATE VIEW mc_merchants AS SELECT * FROM mc_merchants_source WHERE pause_merchant_read_test()").execute(&pool).await.unwrap();
        let mut blocker = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(827346193)").execute(&mut *blocker).await.unwrap();
        let worker_state = state.clone();
        let worker = tokio::spawn(async move { merchant_models_for_request(&worker_state, &headers, peer, false).await });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT model.*%')").fetch_one(&pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'market-user'").bind(b).execute(&pool).await.unwrap();
        blocker.commit().await.unwrap();
        let before = worker.await.unwrap().unwrap().unwrap();
        assert!(before.contains_key("market-a") && !before.contains_key("market-b"));
        let mut headers = axum::http::HeaderMap::new();
        headers.insert(axum::http::header::HOST, "platform.test".parse().unwrap());
        headers.insert(axum::http::header::AUTHORIZATION, format!("Bearer {token}").parse().unwrap());
        let after = merchant_models_for_request(&state, &headers, peer, false).await.unwrap().unwrap();
        assert!(after.contains_key("market-b") && !after.contains_key("market-a"));
        Box::pin(wallet_rechecks_ownership(&pool, &state, &token, a)).await;
    }

    #[cfg(feature = "commercial_plugins")]
    async fn wallet_rechecks_ownership(pool: &sqlx::PgPool, state: &std::sync::Arc<crate::AppState>, token: &str, merchant: i64) {
        sqlx::raw_sql("ALTER TABLE models RENAME TO models_source; CREATE FUNCTION pause_wallet_models_test() RETURNS boolean LANGUAGE plpgsql VOLATILE AS $$ BEGIN IF current_query() LIKE 'SELECT model.*%' OR current_query() LIKE 'SELECT COALESCE(mid,%' THEN PERFORM pg_advisory_xact_lock(827346194); END IF; RETURN true; END $$; CREATE VIEW models AS SELECT * FROM models_source WHERE pause_wallet_models_test()").execute(pool).await.unwrap();
        let app = crate::api::build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/api/v1/user/wallet", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut blocker = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(827346194)").execute(&mut *blocker).await.unwrap();
        let request_client = client.clone();
        let request_base = base.clone();
        let request_token = token.to_owned();
        let worker = tokio::spawn(async move { request_client.get(&request_base).bearer_auth(request_token).send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT model.*%')").fetch_one(pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'market-user'").bind(merchant).execute(pool).await.unwrap();
        blocker.commit().await.unwrap();
        assert_eq!(worker.await.unwrap(), reqwest::StatusCode::CONFLICT);
        let response = client.get(&base).bearer_auth(token).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body: serde_json::Value = response.json().await.unwrap();
        assert_eq!(body["marketing_enabled"], false);
        assert_eq!(body["commission_ratio"], 0.0);
        let models = body["merchant_models"].as_array().unwrap();
        assert_eq!(models.len(), 1);
        assert_eq!(models[0]["mid"], "market-a");
        let mut blocker = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(827346194)").execute(&mut *blocker).await.unwrap();
        let request_client = client.clone(); let request_base = base.clone(); let request_token = token.to_owned();
        let worker = tokio::spawn(async move { request_client.get(&request_base).bearer_auth(request_token).send().await.unwrap().json::<Value>().await.unwrap() });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT model.*%')").fetch_one(pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        sqlx::query("UPDATE models_source SET name = 'A changed', model_id = 'a-changed' WHERE mid = 'market-a'").execute(pool).await.unwrap();
        blocker.commit().await.unwrap();
        let old = worker.await.unwrap();
        assert_eq!(old["merchant_models"][0]["name"], "A");
        assert_eq!(old["merchant_models"][0]["model_id"], "a");
        let new: Value = client.get(&base).bearer_auth(token).send().await.unwrap().json().await.unwrap();
        assert_eq!(new["merchant_models"][0]["name"], "A changed");
        assert_eq!(new["merchant_models"][0]["model_id"], "a-changed");
        let direct = crate::auth::create_token("market-owner-a", "market_owner_a", "user", &state.config.jwt_secret).unwrap();
        let body: serde_json::Value = client.get(&base).bearer_auth(direct).send().await.unwrap().json().await.unwrap();
        assert_eq!(body["marketing_enabled"], true);
        assert_eq!(body["commission_ratio"], 0.1);
        sqlx::query("UPDATE users SET merchant_id = 0, model_discounts = '{\"market-a\":0.5}' WHERE id = 'market-user'").execute(pool).await.unwrap();
        let mut blocker = pool.begin().await.unwrap();
        sqlx::query("SELECT pg_advisory_xact_lock(827346194)").execute(&mut *blocker).await.unwrap();
        let request_client = client.clone();
        let request_base = base.clone();
        let request_token = token.to_owned();
        let worker = tokio::spawn(async move { request_client.get(&request_base).bearer_auth(request_token).send().await.unwrap().status() });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT COALESCE(mid,%')").fetch_one(pool).await.unwrap();
                if waiting { break; }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'market-user'").bind(merchant).execute(pool).await.unwrap();
        blocker.commit().await.unwrap();
        assert_eq!(worker.await.unwrap(), reqwest::StatusCode::CONFLICT);
        let response = client.get(&base).bearer_auth(token).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        let body: serde_json::Value = response.json().await.unwrap();
        assert!(body.get("discounted_models").is_none_or(|value| value.as_array().is_some_and(Vec::is_empty)));
        assert_eq!(body["merchant_models"][0]["mid"], "market-a");
        server.abort();
    }

    #[test]
    fn merchant_marketplace_filters_and_prices_without_mutating_shared_cache() {
        let cached = json!({"models": [
            {"id": 1, "mid": "a", "model_id": "a", "type_id": 1, "sort_order": 1, "_mp_enabled": true, "_mp_site_discount": 1.4, "global_discount_enabled": 1, "global_discount": 0.5, "discount_schedule": ""},
            {"id": 2, "mid": "b", "model_id": "b", "type_id": 1, "sort_order": 2, "_mp_enabled": true, "global_discount_enabled": 1, "global_discount": 0.5, "discount_schedule": ""}
        ]});
        let a = MerchantModels::from([("a".to_string(), MerchantModelView { ratio: 1.7, sort_order: 9, model_id: 1, #[cfg(feature = "commercial_plugins")] display_name: "a".into(), #[cfg(feature = "commercial_plugins")] api_model_id: "a".into(), billing: json!({"prompt_rate": 4}) })]);
        let b = MerchantModels::from([("b".to_string(), MerchantModelView { ratio: 2.2, sort_order: 3, model_id: 2, #[cfg(feature = "commercial_plugins")] display_name: "b".into(), #[cfg(feature = "commercial_plugins")] api_model_id: "b".into(), billing: json!({"prompt_rate": 5}) })]);
        let a_view = finalize_marketplace_cache(&cached, MarketplaceViewer::guest(), "UTC", Some(&a));
        let b_view = finalize_marketplace_cache(&cached, MarketplaceViewer::guest(), "UTC", Some(&b));
        let platform = finalize_marketplace_cache(&cached, MarketplaceViewer::guest(), "UTC", None);
        assert_eq!(a_view["models"].as_array().unwrap().len(), 1);
        assert_eq!(a_view["models"][0]["mid"], "a");
        assert_eq!(a_view["models"][0]["price_factor"], 1.7);
        assert_eq!(a_view["models"][0]["billing"]["prompt_rate"], 4);
        assert_eq!(a_view["models"][0]["global_discount_enabled"], 0);
        assert_eq!(a_view["models"][0]["discount_schedule"], "");
        assert!(a_view["models"][0].get("resolution_discounts").is_none());
        assert_eq!(b_view["models"][0]["mid"], "b");
        assert_eq!(b_view["models"][0]["price_factor"], 2.2);
        assert_eq!(platform["models"].as_array().unwrap().len(), 2);
        assert_eq!(platform["models"][0]["global_discount_enabled"], 1);
        assert!(cached["models"][0].get("price_factor").is_none());
        let changed = MerchantModels::from([("a".to_string(), MerchantModelView { ratio: 1.7, sort_order: 9, model_id: 99, #[cfg(feature = "commercial_plugins")] display_name: "a".into(), #[cfg(feature = "commercial_plugins")] api_model_id: "a".into(), billing: json!({}) })]);
        assert!(finalize_marketplace_cache(&cached, MarketplaceViewer::guest(), "UTC", Some(&changed))["models"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_merge_ha_subchannels_by_rate_sorts_and_dedups() {
        let subs = vec![
            serde_json::json!({"rate": 1.3, "is_ha": true}),
            serde_json::json!({"rate": 0.2, "is_ha": true}),
            serde_json::json!({"rate": 0.5, "is_ha": true}),
            serde_json::json!({"rate": 0.5, "is_ha": false}),
        ];
        let merged = merge_ha_subchannels_by_rate(subs);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0]["rate"], 0.2);
        assert_eq!(merged[1]["rate"], 0.5);
        assert_eq!(merged[2]["rate"], 1.3);
    }

    #[test]
    fn group_prefers_billing_valid_variant_as_primary() {
        let models = vec![
            serde_json::json!({"id": 1, "model_id": "m", "original_id": "", "type_id": 1, "sort_order": 9, "billing_invalid": true}),
            serde_json::json!({"id": 2, "model_id": "m", "original_id": "", "type_id": 1, "sort_order": 1, "billing_invalid": false}),
            serde_json::json!({"id": 3, "model_id": "x", "original_id": "", "type_id": 1, "sort_order": 0, "billing_invalid": true}),
        ];
        let groups = group_marketplace_models(&models);
        let m = groups.iter().find(|g| g["model_id"] == "m").unwrap();
        // 有可用变体时代表变体取计费有效者，卡片不显示计费失效
        assert_eq!(m["id"], 2);
        assert_eq!(m["billing_invalid"], false);
        // 整组都失效才标记失效
        let x = groups.iter().find(|g| g["model_id"] == "x").unwrap();
        assert_eq!(x["billing_invalid"], true);
    }

    #[test]
    fn finalize_strips_site_discount_and_masks_subchannels_for_guest() {
        let cached = serde_json::json!({
            "_mp_internal": true,
            "disabled_level_ids": [],
            "user_levels": [
                {
                    "id": 1,
                    "group_key": "default",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_GLOBAL,
                    "is_default": 1
                },
                {
                    "id": 2,
                    "group_key": "vip",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_USER_MODEL | crate::relay::proxy::DISC_GLOBAL | crate::relay::proxy::DISC_CHANNEL,
                    "is_default": 0
                },
                {
                    "id": 3,
                    "group_key": "site_floor",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_SITE_FLOOR,
                    "is_default": 0
                }
            ],
            "models": [
                {
                    "id": 10,
                    "mid": "m1",
                    "model_id": "deepseek-v4",
                    "original_id": "",
                    "provider_id": 1,
                    "type_id": 1,
                    "sort_order": 1,
                    "_mp_site_discount": 0.4,
                    "_mp_site_discount_enabled": 1,
                    "global_discount": 1.0,
                    "global_discount_enabled": 0,
                    "discount_schedule": "",
                    "billing_invalid": false,
                    "ha_subchannels": [
                        {"rate": 0.3, "is_ha": true, "ug": [], "ex_ug": []},
                        {"rate": 0.2, "is_ha": false, "ug": ["vip"], "ex_ug": []}
                    ],
                    "_mp_enabled": true,
                    "_mp_level_ids": [],
                    "_mp_level_mode": "exclude"
                }
            ],
            "providers": [{"id": 1, "name": "P"}],
            "types": [{"id": 1, "name": "T"}],
            "trending_config": {},
            "icon_versions": {}
        });

        // 1. 游客（默认等级未勾选上游渠道倍率，全站折扣未开启）：不泄露 0.4 底价，渠道倍率脱敏为 1.0
        let guest_out = finalize_marketplace_cache(&cached, MarketplaceViewer::guest(), "Asia/Shanghai", None);
        let gm = &guest_out["models"][0];
        assert!(gm.get("site_discount").is_none());
        assert!(gm.get("site_discount_enabled").is_none());
        assert!(gm.get("base_site_discount").is_none());
        assert!(gm.get("site_floor_discount").is_none());
        assert_eq!(gm["global_discount_enabled"], 0);
        assert_eq!(gm["global_discount"], 1.0);
        let gsub = gm["ha_subchannels"].as_array().unwrap();
        assert_eq!(gsub.len(), 1);
        assert_eq!(gsub[0]["rate"], 1.0);

        // 2. VIP 用户（勾选了上游渠道倍率）：可见渠道倍率受模型底价 0.4 保底约束，不会露出低于底价的 0.2/0.3
        let vip_viewer = MarketplaceViewer {
            is_admin: false,
            level_id: Some(2),
        };
        let vip_out = finalize_marketplace_cache(&cached, vip_viewer, "Asia/Shanghai", None);
        let vm = &vip_out["models"][0];
        assert!(vm.get("site_discount").is_none());
        let vsub = vm["ha_subchannels"].as_array().unwrap();
        assert_eq!(vsub.len(), 1);
        assert_eq!(vsub[0]["rate"], 0.4);

        // 3. 为用户设置了低于底价(0.2 < 0.4)的模型单独折扣时：
        //    - VIP 等级勾选了用户模型折扣：返回受 0.4 保底约束的个人折扣且保留站点折扣语义；
        //    - 「模型站点折扣限价」或未勾选用户模型折扣的等级：不下发失效的个人折扣。
        let user_discs = parse_user_model_discounts_map(Some(r#"{"m1": 0.2}"#));
        let user_out = finalize_marketplace_cache_with_discounts(
            &cached,
            vip_viewer,
            "Asia/Shanghai",
            None,
            Some(&user_discs),
            None,
        );
        let um = &user_out["models"][0];
        assert_eq!(um["user_model_discount"], 0.4);
        assert!(um.get("user_model_discount_limited").is_none());
        assert!(um.get("site_discount").is_none());
        assert!(um.get("site_floor_discount").is_none());

        for blocked_lv in [1_i64, 3_i64] {
            let blocked_out = finalize_marketplace_cache_with_discounts(
                &cached,
                MarketplaceViewer {
                    is_admin: false,
                    level_id: Some(blocked_lv),
                },
                "Asia/Shanghai",
                None,
                Some(&user_discs),
                None,
            );
            assert!(
                blocked_out["models"][0].get("user_model_discount").is_none(),
                "level_id={blocked_lv} 不应暴露失效的个人模型折扣"
            );
            if blocked_lv == 3 {
                // 单选「模型站点折扣限价」的已登录用户应下发该模型生效限价供模型广场展示专属价格
                assert_eq!(blocked_out["models"][0]["site_floor_discount"], 0.4);
            } else {
                assert!(blocked_out["models"][0].get("site_floor_discount").is_none());
            }
        }
    }

    #[test]
    fn finalize_emits_site_floor_exclusive_discount_only_for_logged_in_site_floor_level() {
        let cached = serde_json::json!({
            "_mp_internal": true,
            "disabled_level_ids": [],
            "user_levels": [
                {
                    "id": 1,
                    "group_key": "default",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_SITE_FLOOR,
                    "is_default": 1
                }
            ],
            "models": [
                {
                    "id": 1,
                    "mid": "m-chat",
                    "model_id": "chat-floor",
                    "original_id": "",
                    "provider_id": 1,
                    "type_id": 1,
                    "type_name": "聊天模型",
                    "sort_order": 3,
                    "_mp_site_discount": 0.6,
                    "_mp_site_discount_enabled": 1,
                    "_mp_cache_read_site_discount": 0.3,
                    "_mp_cache_read_site_discount_enabled": 1,
                    "global_discount": 0.8,
                    "global_discount_enabled": 1,
                    "discount_schedule": "",
                    "billing": { "billing_type": "tokens", "billing_rule": "gpt_chat", "cached_rate": 0.5 },
                    "billing_invalid": false,
                    "ha_subchannels": [],
                    "_mp_enabled": true,
                    "_mp_level_ids": [],
                    "_mp_level_mode": "exclude"
                },
                {
                    "id": 2,
                    "mid": "m-no-floor",
                    "model_id": "no-floor",
                    "original_id": "",
                    "provider_id": 1,
                    "type_id": 1,
                    "sort_order": 2,
                    "_mp_site_discount": 0.5,
                    "_mp_site_discount_enabled": 0,
                    "global_discount": 0.8,
                    "global_discount_enabled": 1,
                    "discount_schedule": "",
                    "billing_invalid": false,
                    "ha_subchannels": [],
                    "_mp_enabled": true,
                    "_mp_level_ids": [],
                    "_mp_level_mode": "exclude"
                },
                {
                    "id": 3,
                    "mid": "m-full-price",
                    "model_id": "full-price",
                    "original_id": "",
                    "provider_id": 1,
                    "type_id": 1,
                    "sort_order": 1,
                    "_mp_site_discount": 1.0,
                    "_mp_site_discount_enabled": 1,
                    "global_discount": 1.0,
                    "global_discount_enabled": 0,
                    "discount_schedule": "",
                    "billing_invalid": false,
                    "ha_subchannels": [],
                    "_mp_enabled": true,
                    "_mp_level_ids": [],
                    "_mp_level_mode": "exclude"
                }
            ],
            "providers": [{"id": 1, "name": "P"}],
            "types": [{"id": 1, "name": "T"}],
            "trending_config": {},
            "icon_versions": {}
        });

        // 即使默认等级是 DISC_SITE_FLOOR，未登录游客也绝不泄露站点限价
        let guest_out = finalize_marketplace_cache(&cached, MarketplaceViewer::guest(), "Asia/Shanghai", None);
        for m in guest_out["models"].as_array().unwrap() {
            assert!(m.get("site_floor_discount").is_none());
            assert!(m.get("site_floor_cache_read_discount").is_none());
        }

        // 已登录 DISC_SITE_FLOOR 用户：开限价且非 1x 返回限价及独立读缓限价；未开限价或 1x 原价不下发
        let user_out = finalize_marketplace_cache(
            &cached,
            MarketplaceViewer {
                is_admin: false,
                level_id: Some(1),
            },
            "Asia/Shanghai",
            None,
        );
        let models = user_out["models"].as_array().unwrap();
        assert_eq!(models[0]["site_floor_discount"], 0.6);
        assert_eq!(models[0]["site_floor_cache_read_discount"], 0.3);
        assert!(models[1].get("site_floor_discount").is_none());
        assert!(models[2].get("site_floor_discount").is_none());
    }

    #[test]
    fn finalize_isolates_trending_config_and_subadmin_channel_rates_by_level() {
        let cached = serde_json::json!({
            "_mp_internal": true,
            "admin_open_all": true,
            "open_all_level_ids": [MP_SUPER_ADMIN_LEVEL_ID],
            "priority_mode": "open_all_first",
            "disabled_level_ids": [encode_mp_admin_group_level_id(1), 3],
            "user_levels": [
                {
                    "id": 1,
                    "group_key": "default",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_GLOBAL,
                    "is_default": 1
                },
                {
                    "id": 2,
                    "group_key": "vip",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_GLOBAL | crate::relay::proxy::DISC_CHANNEL,
                    "is_default": 0
                }
            ],
            "models": [
                {
                    "id": 10,
                    "mid": "m-public",
                    "name": "公开模型",
                    "model_id": "public-v1",
                    "original_id": "public-v1",
                    "provider_id": 1,
                    "type_id": 1,
                    "sort_order": 1,
                    "_mp_site_discount": 0.5,
                    "_mp_site_discount_enabled": 1,
                    "global_discount": 1.0,
                    "global_discount_enabled": 0,
                    "discount_schedule": "",
                    "billing_invalid": false,
                    "ha_subchannels": [
                        {"rate": 0.6, "is_ha": false, "ug": ["vip"], "ex_ug": []}
                    ],
                    "_mp_enabled": true,
                    "_mp_level_ids": [1, 2, MP_SUPER_ADMIN_LEVEL_ID, encode_mp_admin_group_level_id(1)],
                    "_mp_level_mode": "include"
                },
                {
                    "id": 20,
                    "mid": "m-vip-secret",
                    "name": "VIP专属内测模型",
                    "model_id": "vip-secret-v2",
                    "original_id": "vip-secret-v2",
                    "provider_id": 2,
                    "type_id": 2,
                    "sort_order": 2,
                    "_mp_site_discount": 1.0,
                    "_mp_site_discount_enabled": 1,
                    "global_discount": 1.0,
                    "global_discount_enabled": 0,
                    "discount_schedule": "",
                    "billing_invalid": false,
                    "ha_subchannels": [
                        {"rate": 1.0, "is_ha": false, "ug": [], "ex_ug": []}
                    ],
                    "_mp_enabled": true,
                    "_mp_level_ids": [2, MP_SUPER_ADMIN_LEVEL_ID],
                    "_mp_level_mode": "include"
                }
            ],
            "providers": [
                {"id": 1, "name": "公开厂商"},
                {"id": 2, "name": "VIP厂商"}
            ],
            "types": [
                {"id": 1, "name": "文本生成"},
                {"id": 2, "name": "专属内测"}
            ],
            "trending_config": {
                "enabled": true,
                "hero_slides": [
                    {"id": "h1", "title": "通用推荐", "try_model_id": ""},
                    {"id": "h2", "title": "VIP专属内测模型", "try_model_id": "m-vip-secret"}
                ],
                "sections": [
                    {
                        "id": "s-models",
                        "type": "models",
                        "items": ["m-public", "m-vip-secret", "orig:vip-secret-v2", "group:专属内测", "group:文本生成"]
                    },
                    {
                        "id": "s-providers",
                        "type": "providers",
                        "items": ["1", "2", "VIP厂商"]
                    },
                    {
                        "id": "s-groups",
                        "type": "groups",
                        "items": ["group:文本生成", "group:专属内测"]
                    },
                    {
                        "id": "s-vip-only",
                        "title": "VIP 专属内测专题",
                        "description": "仅 VIP 可见的内部专题",
                        "type": "models",
                        "items": ["m-vip-secret"]
                    }
                ]
            },
            "icon_versions": {}
        });

        // 1. 普通等级用户 (level_id = 1) 与全局禁用的子管理员 (level_id = -1001，但单模型 m-public 显式包含) 均不可见 VIP 模型、VIP 厂商、VIP 分类及热门推荐中的隐藏引用，且不可见 VIP 专属渠道倍率
        let user_lv1 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(1),
        };
        let restricted_sub_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };
        for viewer in [user_lv1, restricted_sub_admin] {
            let out = finalize_marketplace_cache(&cached, viewer, "Asia/Shanghai", None);
            let models = out["models"].as_array().unwrap();
            assert_eq!(models.len(), 1);
            assert_eq!(models[0]["mid"], "m-public");
            assert_eq!(models[0]["ha_subchannels"][0]["rate"], 1.0);
            assert_eq!(out["providers"].as_array().unwrap().len(), 1);
            assert_eq!(out["types"].as_array().unwrap().len(), 1);

            let slides = out["trending_config"]["hero_slides"].as_array().unwrap();
            assert_eq!(slides.len(), 1);
            assert_eq!(slides[0]["id"], "h1");

            let sections = out["trending_config"]["sections"].as_array().unwrap();
            assert_eq!(sections.len(), 3);
            assert_eq!(
                sections[0]["items"],
                serde_json::json!(["m-public", "group:文本生成"])
            );
            assert_eq!(sections[1]["items"], serde_json::json!(["1"]));
            assert_eq!(sections[2]["items"], serde_json::json!(["group:文本生成"]));
            assert!(sections.iter().all(|s| s["id"] != "s-vip-only"));
        }

        // 2. VIP 用户与超级管理员可见全部模型与推荐项
        let vip_viewer = MarketplaceViewer {
            is_admin: false,
            level_id: Some(2),
        };
        let super_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        for viewer in [vip_viewer, super_admin] {
            let out = finalize_marketplace_cache(&cached, viewer, "Asia/Shanghai", None);
            assert_eq!(out["models"].as_array().unwrap().len(), 2);
            assert_eq!(
                out["trending_config"]["hero_slides"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
        }

        // 3. 全局禁用且未被单模型白名单放行的普通用户等级 (level_id = 3) 可见模型为 0
        let disabled_user_lv3 = MarketplaceViewer {
            is_admin: false,
            level_id: Some(3),
        };
        let out_lv3 = finalize_marketplace_cache(&cached, disabled_user_lv3, "Asia/Shanghai", None);
        assert!(out_lv3["models"].as_array().unwrap().is_empty());

        // 4. 团队成员模型白名单约束：即使创建者为 VIP（可见 2 个模型），受限成员仅看到交集模型及对应厂商/分类/推荐位
        let team_scope = crate::relay::proxy::team_wallet::TeamModelScope::from_config(
            1,
            r#"["vip-secret-v2"]"#,
            0,
            r#"[]"#,
        );
        let team_out = finalize_marketplace_cache_with_discounts(
            &cached,
            vip_viewer,
            "Asia/Shanghai",
            None,
            None,
            Some(&team_scope),
        );
        let team_models = team_out["models"].as_array().unwrap();
        assert_eq!(team_models.len(), 1);
        assert_eq!(team_models[0]["model_id"], "vip-secret-v2");
        assert_eq!(team_out["providers"].as_array().unwrap().len(), 1);
        assert_eq!(team_out["types"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn marketplace_token_freshness_rejects_pre_password_change_jwt() {
        let changed_ts = crate::time_system::DbTs::from_utc(
            chrono::DateTime::from_timestamp(1_700_000_100, 0).unwrap(),
        );
        assert!(!super::is_marketplace_token_fresh(1_700_000_099, Some(&changed_ts)));
        assert!(super::is_marketplace_token_fresh(1_700_000_100, Some(&changed_ts)));
        assert!(super::is_marketplace_token_fresh(1_700_000_100, None));
    }

    #[test]
    fn sanitize_public_extended_config_strips_admin_only_keys() {
        let raw = r#"{"resolution_rates":{"720p":1.2},"rule_remark":"internal cost note","tax_mode":"included","tax_rate":6,"time_input_tz":"admin_display","supported_models":["hidden-vip-model"]}"#;
        let sanitized: Value =
            serde_json::from_str(&super::sanitize_public_extended_config(raw)).unwrap();
        assert_eq!(sanitized["resolution_rates"]["720p"], 1.2);
        assert!(sanitized.get("rule_remark").is_none());
        assert!(sanitized.get("tax_mode").is_none());
        assert!(sanitized.get("tax_rate").is_none());
        assert!(sanitized.get("time_input_tz").is_none());
        assert!(sanitized.get("supported_models").is_none());
    }

    #[test]
    fn sanitize_trending_config_returns_minimal_when_disabled() {
        let disabled = serde_json::json!({
            "enabled": false,
            "hero_slides": [{"id": "h1", "title": "后台草稿"}],
            "quick_tags": ["内部标签"],
            "sections": [{"id": "s1", "title": "草稿专题", "items": ["m1"]}],
        });
        let out = super::sanitize_trending_config_for_viewer(&disabled, &[], &[], &[]);
        assert_eq!(out, serde_json::json!({ "enabled": false }));
    }

    #[test]
    fn finalize_caps_overpriced_subchannels_by_non_channel_discount_and_preserves_is_ha() {
        // 合并相同倍率时，无论顺序先后均保留 is_ha = true
        let merged = merge_ha_subchannels_by_rate(vec![
            serde_json::json!({"rate": 0.5, "is_ha": false}),
            serde_json::json!({"rate": 0.5, "is_ha": true}),
        ]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0]["is_ha"], true);

        let cached = serde_json::json!({
            "_mp_internal": true,
            "disabled_level_ids": [],
            "user_levels": [
                {
                    "id": 1,
                    "group_key": "vip_global_and_ch",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_GLOBAL | crate::relay::proxy::DISC_CHANNEL,
                    "discount": 1.0,
                    "is_default": 0
                },
                {
                    "id": 2,
                    "group_key": "channel_only",
                    "discount_type": crate::relay::proxy::DISC_V2_FLAG | crate::relay::proxy::DISC_CHANNEL,
                    "discount": 1.0,
                    "is_default": 0
                }
            ],
            "models": [
                {
                    "id": 100,
                    "mid": "m-ha",
                    "model_id": "artsdance-2-5-260628",
                    "original_id": "",
                    "provider_id": 1,
                    "type_id": 1,
                    "sort_order": 1,
                    "_mp_site_discount": 0.5,
                    "_mp_site_discount_enabled": 1,
                    "global_discount": 0.94,
                    "global_discount_enabled": 1,
                    "discount_schedule": "",
                    "billing_invalid": false,
                    "ha_subchannels": [
                        {"rate": 0.93, "is_ha": true, "ug": [], "ex_ug": []},
                        {"rate": 1.0, "is_ha": true, "ug": [], "ex_ug": []},
                        {"rate": 2.5, "is_ha": true, "ug": [], "ex_ug": []},
                        {"rate": 3.0, "is_ha": true, "ug": [], "ex_ug": []}
                    ],
                    "_mp_enabled": true,
                    "_mp_level_ids": [],
                    "_mp_level_mode": "exclude"
                }
            ],
            "providers": [{"id": 1, "name": "P"}],
            "types": [{"id": 1, "name": "T"}],
            "trending_config": {},
            "icon_versions": {}
        });

        // 1. 同时勾选全站折扣(0.94) + 渠道倍率：仅 0.93 < 0.94 单独保留，2.5 / 3.0 归并到默认定价(1.0)
        let vip_out = finalize_marketplace_cache(
            &cached,
            MarketplaceViewer { is_admin: false, level_id: Some(1) },
            "Asia/Shanghai",
            None,
        );
        let vip_subs = vip_out["models"][0]["ha_subchannels"].as_array().unwrap();
        let vip_rates: Vec<f64> = vip_subs.iter().map(|s| s["rate"].as_f64().unwrap()).collect();
        assert_eq!(vip_rates, vec![0.93, 1.0]);
        assert_eq!(vip_subs[1]["is_ha"], true);

        // 2. 仅勾选渠道倍率（无全站/等级折扣封顶）：2.5 / 3.0 确实可能生效，全部如实保留
        let ch_only_out = finalize_marketplace_cache(
            &cached,
            MarketplaceViewer { is_admin: false, level_id: Some(2) },
            "Asia/Shanghai",
            None,
        );
        let ch_rates: Vec<f64> = ch_only_out["models"][0]["ha_subchannels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["rate"].as_f64().unwrap())
            .collect();
        assert_eq!(ch_rates, vec![0.93, 1.0, 2.5, 3.0]);

        // 3. 关闭多渠道/HA 展示开关：源头隐藏 has_ha 与全部上游倍率档位，但保留单条非 HA 1x 占位以保活可用性判定（无渠道模型保持空数组）
        let mut hidden_cached = cached.clone();
        hidden_cached["show_ha_channel_pricing"] = serde_json::json!(false);
        hidden_cached["models"][0]["has_ha"] = serde_json::json!(true);
        hidden_cached["models"].as_array_mut().unwrap().push(serde_json::json!({
            "id": 101,
            "mid": "m-empty",
            "model_id": "no-channel-model",
            "original_id": "",
            "provider_id": 1,
            "type_id": 1,
            "sort_order": 0,
            "_mp_site_discount": 1.0,
            "_mp_site_discount_enabled": 0,
            "global_discount": 1.0,
            "global_discount_enabled": 0,
            "discount_schedule": "",
            "billing_invalid": false,
            "has_ha": false,
            "ha_subchannels": [],
            "_mp_enabled": true,
            "_mp_level_ids": [],
            "_mp_level_mode": "exclude"
        }));
        let hidden_out = finalize_marketplace_cache(
            &hidden_cached,
            MarketplaceViewer { is_admin: false, level_id: Some(2) },
            "Asia/Shanghai",
            None,
        );
        let hidden_models = hidden_out["models"].as_array().unwrap();
        assert_eq!(hidden_models[0]["has_ha"], false);
        assert_eq!(
            hidden_models[0]["ha_subchannels"],
            serde_json::json!([{"rate": 1.0, "is_ha": false}])
        );
        assert_eq!(hidden_models[1]["has_ha"], false);
        assert_eq!(hidden_models[1]["ha_subchannels"], serde_json::json!([]));
    }

    #[test]
    fn test_resolve_admin_level_switch_payload_security_and_matching() {
        let internal = serde_json::json!({
            "user_levels": [
                {
                    "id": 1,
                    "name": "普通用户",
                    "group_key": "default",
                    "discount": 1.0,
                    "is_default": 1
                },
                {
                    "id": 2,
                    "name": "VIP会员",
                    "group_key": "vip",
                    "discount": 0.85,
                    "is_default": 0
                }
            ]
        });

        let super_admin = MarketplaceViewer {
            is_admin: true,
            level_id: Some(MP_SUPER_ADMIN_LEVEL_ID),
        };
        let admin_g1 = MarketplaceViewer {
            is_admin: true,
            level_id: Some(encode_mp_admin_group_level_id(1)),
        };
        let normal_user = MarketplaceViewer {
            is_admin: false,
            level_id: Some(1),
        };
        let vip_user = MarketplaceViewer {
            is_admin: false,
            level_id: Some(2),
        };
        let guest = MarketplaceViewer::guest();
        let default_policy = MpLevelSwitchPolicy {
            enabled: true,
            admin_levels: "all",
            user_levels: "none",
        };

        // 1. 默认配置（管理员开启、普通用户关闭）：非管理员与游客绝不下发切换列表，且忽略预览参数
        assert!(resolve_admin_level_switch_payload(
            &internal,
            normal_user,
            Some("default"),
            Some(2),
            default_policy,
            true,
            "all",
            "all"
        )
        .is_none());
        assert!(resolve_admin_level_switch_payload(
            &internal,
            guest,
            None,
            Some(2),
            default_policy,
            true,
            "all",
            "all"
        )
        .is_none());

        // 2. 默认 "all"：所有管理员组均可使用，并正确校验目标等级 ID 与模块访问权限标记
        let (active, payload) = resolve_admin_level_switch_payload(
            &internal,
            admin_g1,
            None,
            Some(2),
            default_policy,
            false,
            "1",
            "all",
        )
        .unwrap();
        assert_eq!(active, Some(2));
        assert_eq!(payload["enabled"], true);
        assert_eq!(payload["active_level_id"], 2);
        assert_eq!(payload["is_admin_viewer"], true);
        assert!(payload["self_level_id"].is_null());
        let levels = payload["levels"].as_array().unwrap();
        assert_eq!(levels.len(), 2);
        assert_eq!(levels[0]["id"], 1);
        assert_eq!(levels[0]["module_access_allowed"], true);
        assert_eq!(levels[1]["id"], 2);
        assert_eq!(levels[1]["module_access_allowed"], false);

        // 3. 请求不存在的等级 ID 时自动回落为 None，不污染视角
        let (active_missing, payload_missing) = resolve_admin_level_switch_payload(
            &internal,
            super_admin,
            None,
            Some(999),
            default_policy,
            false,
            "all",
            "all",
        )
        .unwrap();
        assert_eq!(active_missing, None);
        assert!(payload_missing["active_level_id"].is_null());

        // 4. 仅允许指定管理员组时，未授权管理员组返回 None；总开关关闭时一律返回 None
        assert!(resolve_admin_level_switch_payload(
            &internal,
            admin_g1,
            None,
            Some(1),
            MpLevelSwitchPolicy {
                enabled: true,
                admin_levels: "-2",
                user_levels: "none",
            },
            false,
            "all",
            "all"
        )
        .is_none());
        assert!(resolve_admin_level_switch_payload(
            &internal,
            super_admin,
            None,
            Some(1),
            MpLevelSwitchPolicy {
                enabled: true,
                admin_levels: "none",
                user_levels: "all",
            },
            false,
            "all",
            "all"
        )
        .is_none());
        assert!(resolve_admin_level_switch_payload(
            &internal,
            super_admin,
            None,
            Some(1),
            MpLevelSwitchPolicy {
                enabled: false,
                admin_levels: "all",
                user_levels: "all",
            },
            false,
            "all",
            "all"
        )
        .is_none());

        // 5. 开启指定普通用户等级（如 VIP id=2）：VIP 用户可切换视角且不泄露 module_access_allowed；其他普通用户与游客仍拒绝
        let user_enabled_policy = MpLevelSwitchPolicy {
            enabled: true,
            admin_levels: "all",
            user_levels: "2",
        };
        let (vip_active, vip_payload) = resolve_admin_level_switch_payload(
            &internal,
            vip_user,
            Some("vip"),
            Some(1),
            user_enabled_policy,
            false,
            "1",
            "all",
        )
        .unwrap();
        assert_eq!(vip_active, Some(1));
        assert_eq!(vip_payload["is_admin_viewer"], false);
        assert_eq!(vip_payload["self_level_id"], 2);
        let vip_levels = vip_payload["levels"].as_array().unwrap();
        assert_eq!(vip_levels.len(), 2);
        assert!(vip_levels[0].get("module_access_allowed").is_none());
        assert!(vip_levels[1].get("module_access_allowed").is_none());

        assert!(resolve_admin_level_switch_payload(
            &internal,
            normal_user,
            Some("default"),
            Some(2),
            user_enabled_policy,
            true,
            "all",
            "all"
        )
        .is_none());
        assert!(resolve_admin_level_switch_payload(
            &internal,
            guest,
            None,
            Some(1),
            MpLevelSwitchPolicy {
                enabled: true,
                admin_levels: "all",
                user_levels: "all",
            },
            true,
            "all",
            "all"
        )
        .is_none());
    }
}

