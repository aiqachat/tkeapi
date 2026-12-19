/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 插件中心「通用壳」：列表/开关、`plugin_configs`、HA/存储/审核、创作中心、模型广场。
//!
//! ## 目录
//! - `mod.rs` — router、seed、`is_plugin_compiled`、registry/config、HA/存储/审核、object_store、api_logs
//! - `playground.rs` — 创作中心 schemes 与配置 API
//! - `marketplace.rs` — 模型广场缓存与 API
//! - `*_seed.rs` — 方案种子，由迁移或 init 调用
//!
//! ## 新插件
//! 业务 API 放 `plugins/{name}/` 自有目录并在 `api/mod.rs` 挂 router；勿把业务逻辑堆进本目录。
//! 仅插件中心 UI 需要的配置键：创作中心→`playground.rs`，广场→`marketplace.rs`，
//! 通用 toggle/upsert→`mod.rs`；router 用 `playground::handler` 等显式路径，handler 用 `pub(crate)`。
//!
//! ## 可移除（feature 三连）
//! `Cargo.toml` feature → `plugins/mod.rs` `#[cfg] pub mod` → `is_plugin_compiled` 补一行。
//! 关 feature 后基础 relay/用户功能不得依赖该插件。
//!
//! ## 契约
//! `plugins/mod.rs` 的 `pub use manager::*` 不可破坏；新增 `pub` API 前先确认是否必须对外。

use axum::{
    extract::{Extension, Path, State},
    routing::{get, post},
    Json, Router,
};
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) mod marketplace_visibility;
pub use marketplace_visibility::*;

pub(crate) fn private_json(body: serde_json::Value) -> (axum::http::HeaderMap, Json<serde_json::Value>) {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("private, no-store"));
    headers.insert(axum::http::header::VARY, axum::http::HeaderValue::from_static("Host, Authorization"));
    (headers, Json(body))
}

// 创作中心种子文件统一归档于 manager::seeds，供开源/商业双版本及历史迁移（helpers）共享
pub mod seeds;
pub(crate) use seeds::*;
pub mod voice_library;

pub(crate) mod high_availability;
pub mod logs;
mod marketplace;
#[cfg(feature = "commercial_plugins")]
pub(crate) use marketplace::merchant_models_for_pool;
mod marketplace_availability;
mod marketplace_price_history;
pub(crate) mod marketplace_seo;
pub mod moderation;
pub(crate) mod playground;
pub mod storage;

pub use logs::*;
pub use marketplace::*;
pub use marketplace_availability::*;
pub use marketplace_price_history::*;
pub use moderation::*;
pub use playground::{lock_pg2026_model_scheme_by_mid, sync_playground_2026_page_sort};
pub use storage::*;

use crate::{
    auth,
    error::{AppError, AppResult},
    models::{plugin::sanitize_admin_menu_default_tab, Plugin},
    AppState,
};
use serde::Deserialize;
use serde_json::{json, Value};
pub(crate) async fn require_admin(state: &AppState, claims: &auth::Claims) -> AppResult<()> {
    let role: String = sqlx::query_scalar(&state.db.format_query("SELECT role FROM users WHERE id = ?"))
        .bind(&claims.sub).fetch_one(&state.db.pool).await?;
    if role != "admin" { return Err(AppError::Forbidden("需要管理员权限".to_string())); }
    Ok(())
}
pub fn user_router() -> Router<Arc<AppState>> {
    Router::new().route(
        "/{name}/playground-public-config",
        get(playground::get_playground_public_config),
    )
}

pub fn admin_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/", get(list_plugins))
        .route("/{name}/toggle", post(toggle_plugin))
        .route("/{name}/config", post(update_plugin_config))
        .route(
            "/{name}/ha-config",
            get(high_availability::get_ha_config).post(high_availability::save_ha_config),
        )
        .route(
            "/{name}/ha-runtime/clear",
            post(high_availability::clear_ha_runtime),
        )
        .route("/{name}/ha-logs", get(high_availability::get_ha_logs))
        .route(
            "/{name}/storage-config",
            get(get_storage_config).post(save_storage_config),
        )
        .route(
            "/{name}/moderation-config",
            get(get_moderation_config).post(save_moderation_config),
        )
        .route(
            "/{name}/playground-config",
            get(playground::get_playground_config).post(playground::save_playground_config),
        )
        .route(
            "/{name}/playground-schemes",
            get(playground::get_playground_schemes).post(playground::save_playground_schemes),
        )
        .route(
            "/{name}/marketplace-models",
            get(marketplace::get_marketplace_models).post(marketplace::save_marketplace_models),
        )
        .route(
            "/{name}/marketplace-models/toggle",
            post(marketplace::toggle_marketplace_model),
        )
        .route(
            "/{name}/marketplace-models/batch-toggle",
            post(marketplace::batch_toggle_marketplace_models),
        )
        .route(
            "/{name}/price-history",
            get(marketplace_price_history::admin_list_price_history),
        )
        .route(
            "/{name}/price-history/record",
            post(marketplace_price_history::admin_trigger_price_history_record),
        )
        .route(
            "/{name}/price-history/clear",
            post(marketplace_price_history::admin_clear_price_history),
        )
        .route(
            "/{name}/price-history/{id}",
            axum::routing::delete(marketplace_price_history::admin_delete_price_history),
        )
        .route(
            "/{name}/availability",
            get(marketplace_availability::admin_list_availability),
        )
        .route(
            "/{name}/availability/refresh",
            post(marketplace_availability::admin_trigger_availability_refresh),
        )
        .route(
            "/{name}/availability/override",
            post(marketplace_availability::admin_set_availability_override),
        )
        .route("/{name}/test-connection", post(test_tos_connection))
        .route("/{name}/list-buckets", post(list_tos_buckets))
        .route("/{name}/api-logs", get(get_plugin_api_logs))
        .route(
            "/{name}/log-retention",
            get(get_plugin_log_retention).put(save_plugin_log_retention),
        )
}

const MODEL_MARKET_HOME: &str = "model_market_home";
const HOMEPAGE_PLUGINS: [&str; 3] = [MODEL_MARKET_HOME, "site_portal", "site_portal_pro"];

/// 开源白名单：playground / docs_api / model_marketplace / model_market_home / site_portal / site_icons / high_availability_channel
/// 其余商业插件由 feature 门控；未知插件仅在商业版放行。
/// 转发规则等列表展示可复用此门控，与插件中心保持一致。
pub fn is_plugin_compiled(name: &str) -> bool {
    match name {
        "playground"
        | "docs_api"
        | "model_marketplace"
        | "high_availability_channel"
        | "site_advanced_api"
        | "tkeapi_model_source" => true,
        "merchant_pay" => cfg!(all(feature = "commercial_plugins", plugin_pay, plugin_payment)),
        MODEL_MARKET_HOME => cfg!(feature = "plugin_model_market_home"),
        "site_icons" => cfg!(feature = "plugin_site_icons"),
        "site_portal" => cfg!(feature = "plugin_site_portal"),
        "api_hosting"
        | "site_portal_pro"
        | "playground_2026"
        | "volcengine_ark_monitor"
        | "asset_manager"
        | "asset_manager_intl"
        | "file_library"
        | "upstream_asset_relay"
        | "mobile_app"
        | "marketing_membership"
        | "support_tickets"
        | "logs_archive"
        | "hub_connector"
        | "mcp_service"
        | "pwa_app"
        | "error_mapping"
        | "commercial_preset_models"
        | "kling_extension_apis" => cfg!(feature = "commercial_plugins"),
        "team_marketing" => cfg!(all(feature = "commercial_plugins", plugin_team_marketing)),
        "volcengine_enhance" => cfg!(feature = "plugin_volcengine_enhance"),
        "tencent_enhance" => cfg!(feature = "plugin_tencent_enhance"),
        "data_sync" => cfg!(feature = "plugin_data_sync"),
        "comfyui_bridge" => cfg!(feature = "plugin_comfyui"),
        "content_security" => cfg!(feature = "plugin_content_security"),
        "third_party_forward_rules" => cfg!(feature = "plugin_third_party_forward_rules"),
        "third_party_storage" => cfg!(feature = "plugin_third_party_storage"),
        "marketing_games" => cfg!(all(feature = "commercial_plugins", plugin_marketing_games)),
        _ => cfg!(feature = "commercial_plugins"),
    }
}

pub(crate) async fn require_plugin_admin_view(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    plugin_name: &str,
) -> AppResult<()> {
    let ctx = crate::admin_permission::load_admin_context(state, &claims.sub).await?;
    let plugin_perm = format!("plugins|plugin:{plugin_name}");
    if !crate::admin_permission::can_view(&ctx, &plugin_perm) {
        return Err(AppError::Forbidden(
            "当前管理员等级无权查看该插件配置".to_string(),
        ));
    }
    Ok(())
}

pub(crate) async fn require_plugin_admin_edit(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    plugin_name: &str,
) -> AppResult<()> {
    crate::admin_permission::require_admin_edit(
        state,
        claims,
        &format!("plugins|plugin:{plugin_name}"),
    )
    .await
}

#[inline]
fn plugin_storage_kind(name: &str) -> Option<bool> {
    match name {
        "upstream_asset_relay"
        | "asset_manager"
        | "asset_manager_intl"
        | "file_library"
        | "playground_2026"
        | "playground" => Some(true),
        "site_portal" | "site_portal_pro" | "docs_api" | "site_icons" => Some(false),
        _ => None,
    }
}

/// 管理员：获取所有插件列表（按子管理员权限过滤）
async fn list_plugins(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;

    let mut plugins: Vec<Plugin> = sqlx::query_as(
        &state.db.format_query(
            "SELECT * FROM plugins ORDER BY is_enabled DESC, admin_menu_sort DESC, id ASC",
        ),
    )
    .fetch_all(&state.db.pool)
    .await?;

    // 动态过滤掉当前未编译（被物理剥离）的插件及当前子管理员无权查看的插件
    let has_global_plugins_view = crate::admin_permission::can_view(&ctx, "plugins");
    plugins.retain(|p| {
        is_plugin_compiled(&p.name)
            && (has_global_plugins_view
                || crate::admin_permission::can_view(&ctx, &format!("plugin:{}", p.name)))
    });

    // 仅查 1 次站点全局存储；仅当全局未配且已启用独立存储插件时走缓存查自有配置，避免回退重复查库
    let sys_store_ready = crate::relay::tos_persist::load_system_object_store(&state)
        .await
        .is_some();
    let mut plugin_items = Vec::with_capacity(plugins.len());
    for p in plugins {
        let mut item = serde_json::to_value(&p).unwrap_or(serde_json::Value::Null);
        if let Some(has_indep) = plugin_storage_kind(&p.name) {
            let configured = if sys_store_ready {
                true
            } else if has_indep && p.is_enabled == 1 {
                load_plugin_configs(&state, &p.name).await.is_ok_and(|cfg| {
                    let raw = cfg.get("default_provider").map(String::as_str).unwrap_or("tos");
                    !crate::services::object_store::is_global_storage_default(raw)
                        && crate::services::object_store::StoreKind::try_parse(raw)
                            .and_then(|k| {
                                crate::services::object_store::ObjectStore::from_plugin_map_for(
                                    &cfg, k,
                                )
                            })
                            .is_some()
                })
            } else {
                false
            };
            if let Some(obj) = item.as_object_mut() {
                obj.insert("storage_configured".to_string(), json!(configured));
            }
        }
        plugin_items.push(item);
    }

    Ok(Json(json!({ "plugins": plugin_items })))
}

pub async fn load_active_plugins(
    state: &Arc<AppState>,
    include_admin_fields: bool,
) -> AppResult<Vec<serde_json::Value>> {
    let mut plugins: Vec<Plugin> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM plugins WHERE is_enabled = 1"),
    )
    .fetch_all(&state.db.pool)
    .await?;

    // 动态过滤掉当前未编译（被物理剥离）的插件
    plugins.retain(|p| is_plugin_compiled(&p.name));

    let mut enhanced_plugins = Vec::with_capacity(plugins.len());
    for plugin in plugins {
        let mut p_json = serde_json::to_value(&plugin).unwrap_or(serde_json::Value::Null);
        if let Some(obj) = p_json.as_object_mut() {
            // 剥离仅管理后台菜单使用的内部字段，避免通过公开 /plugins/active 或用户端 bootstrap 暴露
            obj.remove("show_in_admin_menu");
            obj.remove("admin_menu_sort");
            obj.remove("admin_menu_title");
            obj.remove("admin_menu_default_tab");
        }
        if plugin.name == "asset_manager" || plugin.name == "asset_manager_intl" {
            let configs = load_plugin_configs(state, &plugin.name)
                .await
                .unwrap_or_default();
            let show = configs
                .get("show_in_playground_prompt")
                .is_some_and(|v| v == "true");
            if let Some(obj) = p_json.as_object_mut() {
                obj.insert("show_in_playground_prompt".to_string(), json!(show));
            }
            if plugin.name == "asset_manager" {
                let menu_on = matches!(
                    configs.get("user_asset_menu_enabled").map(String::as_str),
                    Some("true") | Some("1")
                );
                if let Some(obj) = p_json.as_object_mut() {
                    obj.insert("user_asset_menu_enabled".to_string(), json!(menu_on));
                }
            }
        }
        if plugin.name == "model_marketplace" || plugin.name == "docs_api" {
            let configs = load_plugin_configs(state, &plugin.name)
                .await
                .unwrap_or_default();
            if plugin.name == "model_marketplace" {
                let allow_guest = configs
                    .get("mp_allow_guest")
                    .map(String::as_str)
                    .unwrap_or("false")
                    == "true";
                if let Some(obj) = p_json.as_object_mut() {
                    obj.insert("mp_allow_guest".to_string(), json!(allow_guest));
                    // 管理员组白名单仅对已鉴权管理员下发，避免通过公开 /plugins/active 向游客/普通用户暴露后台管理组配置
                    if include_admin_fields {
                        let allowed_admin_levels = configs
                            .get("mp_allowed_admin_levels")
                            .cloned()
                            .unwrap_or_else(|| "all".to_string());
                        obj.insert(
                            "mp_allowed_admin_levels".to_string(),
                            json!(allowed_admin_levels),
                        );
                    }
                }
            } else {
                let allow_guest = configs
                    .get("mp_allow_guest")
                    .map(String::as_str)
                    .unwrap_or("true")
                    == "true";
                if let Some(obj) = p_json.as_object_mut() {
                    obj.insert("mp_allow_guest".to_string(), json!(allow_guest));
                }
            }
        }
        if plugin.name == "playground_2026" {
            let configs = load_plugin_configs(state, &plugin.name)
                .await
                .unwrap_or_default();
            let site_default = configs
                .get("site_default_enabled")
                .is_some_and(|v| v == "true" || v == "1");
            if let Some(obj) = p_json.as_object_mut() {
                obj.insert("site_default_enabled".to_string(), json!(site_default));
            }
        }
        enhanced_plugins.push(p_json);
    }

    Ok(enhanced_plugins)
}

/// 公开接口：无需认证即可获取活跃插件列表（供前端菜单渲染；管理员专属字段仅在携带有效管理员 JWT 时下发）
pub async fn get_active_plugins_public(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let include_admin_fields = marketplace::resolve_marketplace_request_auth(&state, &headers)
        .await
        .is_some_and(|ctx| ctx.viewer.is_admin);
    let enhanced_plugins = load_active_plugins(&state, include_admin_fields).await?;
    Ok(Json(json!({ "active_plugins": enhanced_plugins })))
}

#[derive(Deserialize)]
pub struct ToggleRequest {
    pub is_enabled: i64,
}

async fn toggle_homepage_plugin(
    pool: &sqlx::PgPool,
    ctx: &crate::admin_permission::AdminContext,
    name: &str,
    enabled: i64,
) -> AppResult<Vec<String>> {
    if !matches!(enabled, 0 | 1) {
        return Err(AppError::BadRequest("插件状态必须为 0 或 1".into()));
    }
    let mut tx = pool.begin().await?;
    // 固定顺序锁住所有已注册的首页，包括当前关闭的行，使并发启用能看到前一次提交。
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT name, title, is_enabled FROM plugins WHERE name = ANY($1) ORDER BY name FOR UPDATE",
    )
    .bind(&HOMEPAGE_PLUGINS[..])
    .fetch_all(&mut *tx)
    .await?;
    if !rows.iter().any(|(peer, _, _)| peer == name) {
        return Err(AppError::NotFound("插件不存在".into()));
    }

    let mut update_names = vec![name];
    let mut disabled_titles = Vec::new();
    // 两个旧门户可以并存。只有切换到行情首页或从行情首页切回时才联动停用。
    for (peer, title, status) in &rows {
        let conflicts = peer != name && (name == MODEL_MARKET_HOME || peer == MODEL_MARKET_HOME);
        if enabled != 1 || *status != 1 || !conflicts {
            continue;
        }
        if !crate::admin_permission::can_edit(ctx, &format!("plugin:{peer}")) {
            return Err(AppError::Forbidden(format!("切换首页需要「{title}」插件的编辑权限")));
        }
        update_names.push(peer.as_str());
        disabled_titles.push(title.clone());
    }
    sqlx::query(
        "UPDATE plugins SET is_enabled = CASE WHEN name = $1 THEN $2::bigint ELSE 0 END, \
         updated_at = CURRENT_TIMESTAMP WHERE name = ANY($3)",
    )
    .bind(name)
    .bind(enabled)
    .bind(&update_names)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(disabled_titles)
}

/// 管理员：开关插件
async fn toggle_plugin(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<ToggleRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    crate::admin_permission::require_edit(&ctx, &format!("plugin:{name}"))?;
    if !is_plugin_compiled(&name) {
        return Err(AppError::NotFound("插件不存在或当前版本不支持".to_string()));
    }

    if name == "playground_2026" && payload.is_enabled == 1 {
        let Some(store) = storage::get_object_store(&state, "playground_2026").await else {
            return Err(AppError::BadRequest(
                "无法开启创作中心2026：尚未配置对象存储。请先前往「创作中心2026 → 存储配置」完成配置后再开启。"
                    .to_string(),
            ));
        };
        if let Err(err) = store.test_connection().await {
            tracing::warn!("[PluginToggle] playground_2026 存储连通性检测失败: {}", err);
            return Err(AppError::BadRequest(
                "无法开启创作中心2026：对象存储无法连通。请先前往「创作中心2026 → 存储配置」检查配置并测试连通后再开启。"
                    .to_string(),
            ));
        }
    }

    #[cfg(feature = "commercial_plugins")]
    if name == crate::api::plugins::commercial_preset_models::PLUGIN_NAME && payload.is_enabled == 1 {
        if let Err(err) =
            crate::api::plugins::commercial_preset_models::seed_enabled_assets(&state.db.pool).await
        {
            tracing::warn!("[PluginToggle] commercial_preset_models 初始化预置资产失败: {err}");
            return Err(AppError::Internal(format!(
                "初始化商业版私有预设模型失败: {err}"
            )));
        }
    }

    let disabled_titles = if HOMEPAGE_PLUGINS.contains(&name.as_str()) {
        toggle_homepage_plugin(&state.db.pool, &ctx, &name, payload.is_enabled).await?
    } else {
        sqlx::query(&state.db.format_query(
            "UPDATE plugins SET is_enabled = ?, updated_at = CURRENT_TIMESTAMP WHERE name = ?",
        ))
        .bind(payload.is_enabled)
        .bind(&name)
        .execute(&state.db.pool)
        .await?;
        PLUGIN_ENABLED_CACHE.insert(name.clone(), (Instant::now(), payload.is_enabled == 1));
        Vec::new()
    };

    if name == crate::relay::relay_settings::HA_PLUGIN_NAME {
        crate::relay::relay_settings::put_cached_ha_enabled(payload.is_enabled == 1);
    }

    #[cfg(feature = "commercial_plugins")]
    if name == crate::api::plugins::error_mapping::PLUGIN_NAME {
        crate::api::plugins::error_mapping::reload_runtime(&state.db).await;
    }

    #[cfg(feature = "commercial_plugins")]
    if name == crate::api::plugins::marketing_membership::PLUGIN_NAME {
        crate::api::plugins::marketing_membership::billing::invalidate_enabled_cache();
    }

    #[cfg(feature = "commercial_plugins")]
    if name == "mcp_service" {
        crate::api::plugins::mcp_service::invalidate_runtime_cache();
    }

    if name == "volcengine_enhance" && payload.is_enabled == 1 {
        let _ = crate::api::billing_rules::ensure_volcengine_enhance_system_rules(&state).await;
        let _ = crate::db::migrations::helpers::volc_mediakit_image::refresh_presets_on_enable(
            &state.db.pool,
        )
        .await;
    }

    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(json!({ "message": "ok", "disabled_titles": disabled_titles })))
}

#[derive(Deserialize)]
pub struct ConfigRequest {
    pub allowed_levels: Option<String>, // 可选：仅更新开放等级时传入
    pub level_quotas: Option<HashMap<String, i64>>, // 每个等级的存储配额(MB)
    pub default_quota: Option<i64>,     // 默认存储配额(MB)
    pub level_max_folders: Option<HashMap<String, i64>>, // 每个等级的文件夹数量上限
    pub default_max_folders: Option<i64>, // 默认文件夹数量上限
    pub level_max_files_per_folder: Option<HashMap<String, i64>>, // 每个等级的每文件夹文件上限
    pub default_max_files_per_folder: Option<i64>, // 默认每文件夹文件上限
    pub level_api_enabled: Option<HashMap<String, bool>>, // 每个等级的 API 接口开放状态
    pub default_api_enabled: Option<bool>, // 默认 API 接口开放状态
    pub api_access_mode: Option<String>, // level | user
    pub api_user_mode: Option<String>,  // include | exclude
    pub api_user_ids: Option<Vec<String>>, // 按用户设置时的用户 ID 列表
    pub level_max_projects: Option<HashMap<String, i64>>, // 每个等级的项目数量上限
    pub default_max_projects: Option<i64>, // 默认项目数量上限
    pub level_max_assets: Option<HashMap<String, i64>>, // 每个等级的素材数量上限
    pub default_max_assets: Option<i64>, // 默认素材数量上限
    /// 站点高级API接口：默认每用户可创建账户权限密钥数量上限（缺省 3）
    pub default_max_account_keys: Option<i64>,
    /// 站点高级API接口：按用户等级单独配置的账户权限密钥数量上限
    pub level_max_account_keys: Option<HashMap<String, i64>>,
    /// 创作中心2026：单个工作流节点上限（全局）
    pub workflow_node_limit: Option<i64>,
    /// 创作中心2026：工作流功能总开关（默认关闭）
    pub workflow_enabled: Option<bool>,
    /// 创作中心2026：用户端工作流菜单名称（默认「工作流」）
    pub workflow_menu_title: Option<String>,
    /// 创作中心2026：是否开放火山增强节点
    pub volc_enhance_enabled: Option<bool>,
    /// 创作中心2026：是否开放预览节点（默认开启）
    pub preview_enabled: Option<bool>,
    /// 创作中心2026：是否开放导演台节点
    pub director_enabled: Option<bool>,
    /// 创作中心2026：是否开放预设栏目（默认关闭）
    pub presets_enabled: Option<bool>,
    /// 创作中心2026：是否开放文本节点（默认开启）
    pub prompt_enabled: Option<bool>,
    /// 创作中心2026：是否开放视频生成节点（默认开启）
    pub ai_video_enabled: Option<bool>,
    /// 创作中心2026：是否开放 AI Super超画质节点（默认开启）
    pub ai_super_reality_enabled: Option<bool>,
    /// 创作中心2026：是否开放图片生成节点（默认开启）
    pub ai_image_enabled: Option<bool>,
    /// 创作中心2026：是否开放音频节点入口（兼容历史字段）
    pub ai_audio_enabled: Option<bool>,
    /// 创作中心2026：是否开放素材节点入口（默认开启）
    pub asset_enabled: Option<bool>,
    /// 创作中心2026：是否开放底部中央操作栏（默认开启）
    pub opbar_enabled: Option<bool>,
    /// 创作中心2026：底部工具栏是否展示节点快捷创建入口组（默认开启）
    pub opbar_node_shortcuts_enabled: Option<bool>,
    /// 创作中心2026：是否开放底部工具栏「移动/抓手」按钮（默认开启）
    pub opbar_move_enabled: Option<bool>,
    /// 创作中心2026：是否开放底部工具栏「区块」按钮（默认开启）
    pub opbar_section_enabled: Option<bool>,
    /// 创作中心2026：是否开放底部工具栏「整理布局」按钮（默认开启）
    pub opbar_auto_layout_enabled: Option<bool>,
    /// 创作中心2026：是否开放底部工具栏「快捷键」按钮（默认开启）
    pub opbar_shortcuts_enabled: Option<bool>,
    /// 创作中心2026：底部工具栏—图片生成快捷按钮（默认开启）
    pub opbar_ai_image_enabled: Option<bool>,
    /// 创作中心2026：底部工具栏—视频生成快捷按钮（默认开启）
    pub opbar_ai_video_enabled: Option<bool>,
    /// 创作中心2026：底部工具栏—AI Super超画质快捷按钮（默认开启）
    pub opbar_ai_super_reality_enabled: Option<bool>,
    /// 创作中心2026：底部工具栏—文本生成快捷按钮（默认开启）
    pub opbar_prompt_enabled: Option<bool>,
    /// 创作中心2026：底部工具栏—素材快捷按钮（默认开启）
    pub opbar_asset_enabled: Option<bool>,
    /// 创作中心2026：底部工具栏—导演台快捷按钮（默认开启）
    pub opbar_director_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放工作流 DAG 级联批量运行（默认开启）
    pub ui_dag_run_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放模板 JSON 导入/导出（默认开启）
    pub ui_template_io_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放左侧栏「节点 (+)」入口（默认开启）
    pub ui_rail_nodes_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放左侧栏「资源库」面板（默认开启）
    pub ui_rail_assets_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放左侧栏「画布偏好设置」（默认开启）
    pub ui_canvas_settings_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放画布小地图（默认开启）
    pub ui_minimap_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放多选浮动工具栏（默认开启）
    pub ui_multi_toolbar_enabled: Option<bool>,
    /// 创作中心2026：界面配置—是否开放空画布快捷引导（默认开启）
    pub ui_empty_guide_enabled: Option<bool>,
    /// 创作中心2026：启动画面—空白画布按钮（默认开启）
    pub ui_empty_blank_canvas_enabled: Option<bool>,
    /// 创作中心2026：启动画面—图片生成按钮（默认开启）
    pub ui_empty_ai_image_enabled: Option<bool>,
    /// 创作中心2026：启动画面—视频生成按钮（默认开启）
    pub ui_empty_ai_video_enabled: Option<bool>,
    /// 创作中心2026：启动画面—AI Super超画质按钮（默认开启）
    pub ui_empty_ai_super_reality_enabled: Option<bool>,
    /// 创作中心2026：启动画面—文本生成按钮（默认开启）
    pub ui_empty_prompt_enabled: Option<bool>,
    /// 创作中心2026：启动画面—上传素材按钮（默认开启）
    pub ui_empty_asset_enabled: Option<bool>,
    /// 创作中心2026：启动画面—导演台按钮（默认开启）
    pub ui_empty_director_enabled: Option<bool>,
    /// 创作中心2026：技能功能总开关（默认关闭）
    pub skill_enabled: Option<bool>,
    /// 创作中心2026：音频模块总开关（默认关闭）
    pub audio_enabled: Option<bool>,
    /// 创作中心2026：图片编辑入口总开关（默认关闭）
    pub image_edit_enabled: Option<bool>,
    /// 创作中心2026：视频编辑工作台入口总开关（默认关闭；不关闭生成页 edit-video）
    pub video_edit_workbench_enabled: Option<bool>,
    /// 创作中心2026：对口型入口总开关（默认关闭）
    pub lipsync_enabled: Option<bool>,
    /// 创作中心2026：站点默认创作中心。开启后普通用户登录进入创作中心主页（默认关闭）
    pub site_default_enabled: Option<bool>,
    /// 创作中心2026：用户端左侧功能菜单（顺序即展示顺序）
    pub user_nav_modules: Option<Value>,
    /// 创作中心2026：首页提示词输入框顶部功能开放状态
    pub home_toolkit_chips: Option<Value>,
    /// 创作中心2026：用户端技能菜单名称（默认「技能」）
    pub skill_menu_title: Option<String>,
    /// 创作中心2026：每用户自建技能条数上限
    pub skill_user_limit: Option<i64>,
    /// 创作中心2026：AI 优化提示词所用聊天模型 mid
    pub prompt_optimize_model_mid: Option<String>,
    /// 创作中心2026：AI 优化提示词总开关（默认关闭）
    pub prompt_optimize_enabled: Option<bool>,
    pub show_in_playground_prompt: Option<bool>, // 体验中心提示词输入窗口加载显示
    /// 素材资产管理：用户端「资产素材」菜单。默认关闭，仅开启后用户端才展示该菜单。
    pub user_asset_menu_enabled: Option<bool>,
    pub docs_api_allow_guest: Option<bool>, // 文档 API、模型广场、模型站点门户各自的游客开关
    pub mp_allowed_admin_levels: Option<String>, // 模型广场插件模块：开放的管理员用户等级（all / none / -2,1,2）
    pub mp_level_switch_enabled: Option<bool>, // 广场用户视角：是否开启左侧切换不同用户等级浏览（默认 true）
    pub mp_admin_level_switch_levels: Option<String>, // 广场用户视角：允许切换普通用户等级视角的管理员等级（默认 all / none / -2,1,2）
    pub mp_user_level_switch_levels: Option<String>, // 广场用户视角：允许切换不同用户等级视角的普通用户等级（默认 none / all / 1,2）
    pub show_in_admin_menu: Option<i64>,    // 管理后台左侧二级菜单开关
    pub admin_menu_sort: Option<i64>,       // 二级菜单排序权重（越大越靠前）
    pub admin_menu_title: Option<String>,   // 二级菜单自定义名称
    pub admin_menu_default_tab: Option<String>, // 点击二级菜单后打开的 Tab key
}

/// 判断用户是否允许调用素材 API（纯逻辑，与 HTTP 层解耦）
/// - mode=level：按等级开关，缺省回落到 default_api_enabled（默认 false，需显式开启）
/// - mode=user：include=仅列表内可调用；exclude=列表外可调用
///
/// 注意：调用方须先校验插件 enabled + allowed_levels，本函数只做 API 细分闸
pub fn is_asset_api_enabled(
    configs: &HashMap<String, String>,
    user_id: &str,
    user_group: &str,
    level_id: Option<i64>,
) -> bool {
    let mode = configs
        .get("api_access_mode")
        .map(|s| s.as_str())
        .unwrap_or("level");

    if mode == "user" {
        let ids: Vec<String> = configs
            .get("api_user_ids")
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_default();
        let in_list = ids.iter().any(|id| id == user_id);
        let exclude = configs
            .get("api_user_mode")
            .map(|s| s.as_str())
            .unwrap_or("include")
            == "exclude";
        return if exclude { !in_list } else { in_list };
    }

    let default_enabled = configs
        .get("api_enabled")
        .map(|v| v == "true")
        .unwrap_or(false);
    configs
        .get(&format!("api_enabled_{}", user_group))
        .or_else(|| level_id.and_then(|id| configs.get(&format!("api_enabled_{}", id))))
        .map(|v| v.as_str() == "true")
        .unwrap_or(default_enabled)
}

/// 管理员：配置插件的开放等级
async fn update_plugin_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<ConfigRequest>,
) -> AppResult<Json<serde_json::Value>> {
    require_plugin_admin_edit(&state, &claims, &name).await?;
    if !is_plugin_compiled(&name) {
        return Err(AppError::NotFound("插件不存在或当前版本不支持".to_string()));
    }

    if let Some(ref allowed) = payload.allowed_levels {
        sqlx::query(&state.db.format_query(
            "UPDATE plugins SET allowed_levels = ?, updated_at = CURRENT_TIMESTAMP WHERE name = ?",
        ))
        .bind(allowed)
        .bind(&name)
        .execute(&state.db.pool)
        .await?;

        #[cfg(feature = "commercial_plugins")]
        if name == "mcp_service" {
            crate::api::plugins::mcp_service::invalidate_runtime_cache();
        }
        if name == "site_advanced_api" {
            crate::api::plugins::site_advanced_api::invalidate_gate_cache();
        }
    }

    // 保存每个等级的存储配额
    if let Some(quotas) = &payload.level_quotas {
        for (level_key, quota_mb) in quotas {
            let config_key = format!("quota_{}", level_key);
            upsert_config(&state, &name, &config_key, &quota_mb.to_string()).await?;
        }
    }

    // 保存默认存储配额
    if let Some(dq) = payload.default_quota {
        upsert_config(&state, &name, "default_quota", &dq.to_string()).await?;
    }

    // 保存每个等级的文件夹数量上限
    if let Some(ref level_mf) = payload.level_max_folders {
        for (level_key, val) in level_mf {
            let config_key = format!("max_folders_{}", level_key);
            upsert_config(&state, &name, &config_key, &val.to_string()).await?;
        }
    }

    // 保存默认文件夹数量上限
    if let Some(dmf) = payload.default_max_folders {
        upsert_config(&state, &name, "max_folders", &dmf.to_string()).await?;
    }

    // 保存每个等级的每文件夹文件上限
    if let Some(ref level_mfpf) = payload.level_max_files_per_folder {
        for (level_key, val) in level_mfpf {
            let config_key = format!("max_files_{}", level_key);
            upsert_config(&state, &name, &config_key, &val.to_string()).await?;
        }
    }

    // 保存默认每文件夹文件上限
    if let Some(dmfpf) = payload.default_max_files_per_folder {
        upsert_config(&state, &name, "max_files_per_folder", &dmfpf.to_string()).await?;
    }

    // 保存每个等级的 API 访问开关
    if let Some(ref level_api) = payload.level_api_enabled {
        for (level_key, val) in level_api {
            let config_key = format!("api_enabled_{}", level_key);
            upsert_config(
                &state,
                &name,
                &config_key,
                if *val { "true" } else { "false" },
            )
            .await?;
        }
    }

    // 保存默认 API 访问开关
    if let Some(dae) = payload.default_api_enabled {
        upsert_config(
            &state,
            &name,
            "api_enabled",
            if dae { "true" } else { "false" },
        )
        .await?;
    }

    // 保存 API 访问模式：按等级 / 按用户
    if let Some(ref mode) = payload.api_access_mode {
        let normalized = if mode == "user" { "user" } else { "level" };
        upsert_config(&state, &name, "api_access_mode", normalized).await?;
    }
    if let Some(ref user_mode) = payload.api_user_mode {
        let normalized = if user_mode == "exclude" {
            "exclude"
        } else {
            "include"
        };
        upsert_config(&state, &name, "api_user_mode", normalized).await?;
    }
    if let Some(ref user_ids) = payload.api_user_ids {
        let ids_json = serde_json::to_string(user_ids).unwrap_or_else(|_| "[]".to_string());
        upsert_config(&state, &name, "api_user_ids", &ids_json).await?;
    }

    // 保存每个等级的项目上限
    if let Some(ref level_mp) = payload.level_max_projects {
        for (level_key, val) in level_mp {
            let config_key = format!("max_projects_{}", level_key);
            upsert_config(&state, &name, &config_key, &val.to_string()).await?;
        }
    }

    if let Some(dmp) = payload.default_max_projects {
        upsert_config(&state, &name, "default_max_projects", &dmp.to_string()).await?;
    }

    // 保存每个等级的素材上限
    if let Some(ref level_ma) = payload.level_max_assets {
        for (level_key, val) in level_ma {
            let config_key = format!("max_assets_{}", level_key);
            upsert_config(&state, &name, &config_key, &val.to_string()).await?;
        }
    }

    if let Some(dma) = payload.default_max_assets {
        upsert_config(&state, &name, "default_max_assets", &dma.to_string()).await?;
    }

    // 站点高级API接口：保存默认与按用户等级覆盖的账户权限密钥数量上限
    if let Some(dmk) = payload.default_max_account_keys {
        let clamped = crate::api::plugins::site_advanced_api::clamp_account_key_limit(dmk);
        upsert_config(&state, &name, "default_max_account_keys", &clamped.to_string()).await?;
    }
    if let Some(ref level_mk) = payload.level_max_account_keys {
        sqlx::query(&state.db.format_query(
            "DELETE FROM plugin_configs WHERE plugin_name = ? AND config_key LIKE 'max_account_keys_%'",
        ))
        .bind(&name)
        .execute(&state.db.pool)
        .await?;
        for (level_key, val) in level_mk {
            let trimmed_key = level_key.trim();
            if trimmed_key.is_empty() || *val < 1 {
                continue;
            }
            let clamped = crate::api::plugins::site_advanced_api::clamp_account_key_limit(*val);
            let config_key = format!("max_account_keys_{trimmed_key}");
            upsert_config(&state, &name, &config_key, &clamped.to_string()).await?;
        }
    }

    if let Some(wnl) = payload.workflow_node_limit {
        let v = if wnl < 1 { 1 } else { wnl };
        upsert_config(&state, &name, "workflow_node_limit", &v.to_string()).await?;
    }

    if let Some(enabled) = payload.workflow_enabled {
        upsert_config(
            &state,
            &name,
            "workflow_enabled",
            if enabled { "true" } else { "false" },
        )
        .await?;
    }

    if let Some(ref title) = payload.workflow_menu_title {
        upsert_config(&state, &name, "workflow_menu_title", title.trim()).await?;
    }

    if name == "playground_2026" {
        if let Some(enabled) = payload.volc_enhance_enabled {
            upsert_config(
                &state,
                &name,
                "pg_advanced_node_volc_enhance_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        if let Some(enabled) = payload.director_enabled {
            upsert_config(
                &state,
                &name,
                "pg_advanced_node_director_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        if let Some(enabled) = payload.presets_enabled {
            upsert_config(
                &state,
                &name,
                "pg_advanced_node_presets_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        for (opt, key) in [
            (payload.preview_enabled, "pg_advanced_node_preview_enabled"),
            (payload.prompt_enabled, "pg_advanced_node_prompt_enabled"),
            (
                payload.ai_video_enabled,
                "pg_advanced_node_ai_video_enabled",
            ),
            (
                payload.ai_super_reality_enabled,
                "pg_advanced_node_ai_super_reality_enabled",
            ),
            (
                payload.ai_image_enabled,
                "pg_advanced_node_ai_image_enabled",
            ),
            (
                payload.ai_audio_enabled,
                "pg_advanced_node_ai_audio_enabled",
            ),
            (payload.asset_enabled, "pg_advanced_node_asset_enabled"),
            (payload.opbar_enabled, "pg_advanced_node_opbar_enabled"),
            (
                payload.opbar_node_shortcuts_enabled,
                "pg_advanced_node_opbar_node_shortcuts_enabled",
            ),
            (
                payload.opbar_move_enabled,
                "pg_advanced_node_opbar_move_enabled",
            ),
            (
                payload.opbar_section_enabled,
                "pg_advanced_node_opbar_section_enabled",
            ),
            (
                payload.opbar_auto_layout_enabled,
                "pg_advanced_node_opbar_auto_layout_enabled",
            ),
            (
                payload.opbar_shortcuts_enabled,
                "pg_advanced_node_opbar_shortcuts_enabled",
            ),
            (
                payload.opbar_ai_image_enabled,
                "pg_advanced_node_opbar_ai_image_enabled",
            ),
            (
                payload.opbar_ai_video_enabled,
                "pg_advanced_node_opbar_ai_video_enabled",
            ),
            (
                payload.opbar_ai_super_reality_enabled,
                "pg_advanced_node_opbar_ai_super_reality_enabled",
            ),
            (
                payload.opbar_prompt_enabled,
                "pg_advanced_node_opbar_prompt_enabled",
            ),
            (
                payload.opbar_asset_enabled,
                "pg_advanced_node_opbar_asset_enabled",
            ),
            (
                payload.opbar_director_enabled,
                "pg_advanced_node_opbar_director_enabled",
            ),
            (
                payload.ui_dag_run_enabled,
                "pg_advanced_node_ui_dag_run_enabled",
            ),
            (
                payload.ui_template_io_enabled,
                "pg_advanced_node_ui_template_io_enabled",
            ),
            (
                payload.ui_rail_nodes_enabled,
                "pg_advanced_node_ui_rail_nodes_enabled",
            ),
            (
                payload.ui_rail_assets_enabled,
                "pg_advanced_node_ui_rail_assets_enabled",
            ),
            (
                payload.ui_canvas_settings_enabled,
                "pg_advanced_node_ui_canvas_settings_enabled",
            ),
            (
                payload.ui_minimap_enabled,
                "pg_advanced_node_ui_minimap_enabled",
            ),
            (
                payload.ui_multi_toolbar_enabled,
                "pg_advanced_node_ui_multi_toolbar_enabled",
            ),
            (
                payload.ui_empty_guide_enabled,
                "pg_advanced_node_ui_empty_guide_enabled",
            ),
            (
                payload.ui_empty_blank_canvas_enabled,
                "pg_advanced_node_ui_empty_blank_canvas_enabled",
            ),
            (
                payload.ui_empty_ai_image_enabled,
                "pg_advanced_node_ui_empty_ai_image_enabled",
            ),
            (
                payload.ui_empty_ai_video_enabled,
                "pg_advanced_node_ui_empty_ai_video_enabled",
            ),
            (
                payload.ui_empty_ai_super_reality_enabled,
                "pg_advanced_node_ui_empty_ai_super_reality_enabled",
            ),
            (
                payload.ui_empty_prompt_enabled,
                "pg_advanced_node_ui_empty_prompt_enabled",
            ),
            (
                payload.ui_empty_asset_enabled,
                "pg_advanced_node_ui_empty_asset_enabled",
            ),
            (
                payload.ui_empty_director_enabled,
                "pg_advanced_node_ui_empty_director_enabled",
            ),
        ] {
            if let Some(enabled) = opt {
                upsert_config(&state, &name, key, if enabled { "true" } else { "false" }).await?;
            }
        }
        if let Some(enabled) = payload.skill_enabled {
            upsert_config(
                &state,
                &name,
                "skill_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        if let Some(enabled) = payload.image_edit_enabled {
            upsert_config(
                &state,
                &name,
                "image_edit_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        if let Some(enabled) = payload.video_edit_workbench_enabled {
            upsert_config(
                &state,
                &name,
                "video_edit_workbench_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        if let Some(enabled) = payload.lipsync_enabled {
            upsert_config(
                &state,
                &name,
                "lipsync_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        if let Some(enabled) = payload.site_default_enabled {
            upsert_config(
                &state,
                &name,
                "site_default_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        if let Some(ref title) = payload.skill_menu_title {
            upsert_config(&state, &name, "skill_menu_title", title.trim()).await?;
        }
        if let Some(limit) = payload.skill_user_limit {
            let v = limit.clamp(1, 500);
            upsert_config(&state, &name, "skill_user_limit", &v.to_string()).await?;
        }
        if let Some(ref mid) = payload.prompt_optimize_model_mid {
            let mid = mid.trim();
            if !mid.is_empty() {
                upsert_config(&state, &name, "prompt_optimize_model_mid", mid).await?;
            }
        }
        if let Some(enabled) = payload.prompt_optimize_enabled {
            upsert_config(
                &state,
                &name,
                "prompt_optimize_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
        #[cfg(feature = "commercial_plugins")]
        {
            let existing = load_plugin_configs(&state, &name).await.unwrap_or_default();
            let mut nav_items = crate::api::plugins::playground_2026::user_nav::from_save_payload(
                &existing,
                payload.user_nav_modules.as_ref(),
                payload.audio_enabled,
                payload.workflow_enabled,
                payload.workflow_menu_title.as_deref(),
                payload.image_edit_enabled,
            );
            // MCP 服务插件未启动时禁止将「MCP」菜单新开启；已开启状态保留以便插件重启后无感恢复
            if !crate::api::plugins::mcp_service::is_mcp_enabled(&state).await {
                let prev_nav = crate::api::plugins::playground_2026::user_nav::from_configs(&existing);
                if !crate::api::plugins::playground_2026::user_nav::mcp_enabled(&prev_nav) {
                    crate::api::plugins::playground_2026::user_nav::set_module_enabled(
                        &mut nav_items,
                        "mcp",
                        false,
                    );
                }
            }
            upsert_config(
                &state,
                &name,
                "user_nav_modules",
                &crate::api::plugins::playground_2026::user_nav::to_json_string(&nav_items),
            )
            .await?;
            upsert_config(
                &state,
                &name,
                "image_edit_enabled",
                if crate::api::plugins::playground_2026::user_nav::image_edit_enabled(&nav_items) {
                    "true"
                } else {
                    "false"
                },
            )
            .await?;
            upsert_config(
                &state,
                &name,
                "audio_enabled",
                if crate::api::plugins::playground_2026::user_nav::audio_enabled(&nav_items) {
                    "true"
                } else {
                    "false"
                },
            )
            .await?;
            upsert_config(
                &state,
                &name,
                "workflow_enabled",
                if crate::api::plugins::playground_2026::user_nav::workflow_enabled(&nav_items) {
                    "true"
                } else {
                    "false"
                },
            )
            .await?;
            upsert_config(
                &state,
                &name,
                "workflow_menu_title",
                &crate::api::plugins::playground_2026::user_nav::workflow_menu_title(&nav_items),
            )
            .await?;
            if let Some(ref chips_val) = payload.home_toolkit_chips {
                let normalized =
                    crate::api::plugins::playground_2026::user_nav::home_toolkit_chips_from_value(
                        Some(chips_val),
                    );
                upsert_config(
                    &state,
                    &name,
                    "home_toolkit_chips",
                    &crate::api::plugins::playground_2026::user_nav::home_toolkit_chips_to_json(
                        &normalized,
                    ),
                )
                .await?;
            }
        }
        #[cfg(not(feature = "commercial_plugins"))]
        if let Some(enabled) = payload.audio_enabled {
            upsert_config(
                &state,
                &name,
                "audio_enabled",
                if enabled { "true" } else { "false" },
            )
            .await?;
        }
    }

    if let Some(show) = payload.show_in_playground_prompt {
        upsert_config(
            &state,
            &name,
            "show_in_playground_prompt",
            if show { "true" } else { "false" },
        )
        .await?;
    }

    if let Some(enabled) = payload.user_asset_menu_enabled {
        upsert_config(
            &state,
            &name,
            "user_asset_menu_enabled",
            if enabled { "true" } else { "false" },
        )
        .await?;
    }

    // 按插件名称保存游客访问开关
    if let Some(allow_guest) = payload.docs_api_allow_guest {
        upsert_config(
            &state,
            &name,
            "mp_allow_guest",
            if allow_guest { "true" } else { "false" },
        )
        .await?;
    }

    if let Some(ref admin_levels) = payload.mp_allowed_admin_levels {
        upsert_config(
            &state,
            &name,
            "mp_allowed_admin_levels",
            admin_levels.trim(),
        )
        .await?;
    }

    if let Some(enabled) = payload.mp_level_switch_enabled {
        upsert_config(
            &state,
            &name,
            "mp_level_switch_enabled",
            if enabled { "true" } else { "false" },
        )
        .await?;
    }

    if let Some(ref switch_levels) = payload.mp_admin_level_switch_levels {
        upsert_config(
            &state,
            &name,
            "mp_admin_level_switch_levels",
            switch_levels.trim(),
        )
        .await?;
    }

    if let Some(ref user_switch_levels) = payload.mp_user_level_switch_levels {
        upsert_config(
            &state,
            &name,
            "mp_user_level_switch_levels",
            user_switch_levels.trim(),
        )
        .await?;
    }

    if payload.show_in_admin_menu.is_some()
        || payload.admin_menu_sort.is_some()
        || payload.admin_menu_title.is_some()
        || payload.admin_menu_default_tab.is_some()
    {
        let menu_flag = payload
            .show_in_admin_menu
            .map(|v| if v == 0 { 0i64 } else { 1i64 });
        let menu_title = payload.admin_menu_title.as_deref().map(str::trim);
        let default_tab = payload
            .admin_menu_default_tab
            .as_deref()
            .map(sanitize_admin_menu_default_tab);
        sqlx::query(&state.db.format_query(
            "UPDATE plugins SET show_in_admin_menu = COALESCE(?::bigint, show_in_admin_menu), \
             admin_menu_sort = COALESCE(?::bigint, admin_menu_sort), \
             admin_menu_title = COALESCE(?::text, admin_menu_title), \
             admin_menu_default_tab = COALESCE(?::text, admin_menu_default_tab), \
             updated_at = CURRENT_TIMESTAMP WHERE name = ?",
        ))
        .bind(menu_flag)
        .bind(payload.admin_menu_sort)
        .bind(menu_title)
        .bind(default_tab)
        .bind(&name)
        .execute(&state.db.pool)
        .await?;
    }

    if name == "model_marketplace" {
        crate::api::plugins::notify_marketplace_data_changed(&state).await;
    }

    Ok(Json(json!({ "message": "ok" })))
}

// ========== 存储配置与内存缓存 ===
use dashmap::DashMap;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

static PLUGIN_CONFIGS_CACHE: LazyLock<DashMap<String, (Instant, HashMap<String, String>)>> =
    LazyLock::new(DashMap::new);
static PLUGIN_ENABLED_CACHE: LazyLock<DashMap<String, (Instant, bool)>> =
    LazyLock::new(DashMap::new);

const PLUGIN_CONFIG_TTL: Duration = Duration::from_secs(300);
const PLUGIN_ENABLED_TTL: Duration = Duration::from_secs(30);

/// 主动失效插件配置内存缓存（写穿/更新时调用）
pub fn invalidate_plugin_configs_cache(plugin_name: &str) {
    PLUGIN_CONFIGS_CACHE.remove(plugin_name);
}

/// 辅助：加载插件的所有 config（优先复用内存缓存，减少高并发下数据库读压力）
pub(crate) async fn load_plugin_configs(
    state: &AppState,
    plugin_name: &str,
) -> Result<HashMap<String, String>, sqlx::Error> {
    if let Some(entry) = PLUGIN_CONFIGS_CACHE.get(plugin_name) {
        let (cached_at, ref map) = *entry;
        if cached_at.elapsed() < PLUGIN_CONFIG_TTL {
            return Ok(map.clone());
        }
    }

    let rows: Vec<(String, String)> =
        sqlx::query_as(&state.db.format_query(
            "SELECT config_key, config_value FROM plugin_configs WHERE plugin_name = ?",
        ))
        .bind(plugin_name)
        .fetch_all(&state.db.pool)
        .await?;

    let map: HashMap<String, String> = rows
        .into_iter()
        .map(|(k, v)| {
            let plain = if crate::auth::upstream_crypto::is_encrypted_secret(&v) {
                crate::auth::upstream_crypto::decrypt_secret(&v)
            } else {
                v
            };
            (k, plain)
        })
        .collect();
    PLUGIN_CONFIGS_CACHE.insert(plugin_name.to_string(), (Instant::now(), map.clone()));
    Ok(map)
}

/// 公开版本：供其他模块调用
pub async fn load_plugin_configs_pub(
    state: &AppState,
    plugin_name: &str,
) -> Result<HashMap<String, String>, sqlx::Error> {
    load_plugin_configs(state, plugin_name).await
}

/// 转换素材缓存自动清理保留天数（plugin_configs）；缺省 7；0=关闭。
pub const CONVERT_CACHE_RETENTION_KEY: &str = "convert_cache_retention_days";
const DEFAULT_CONVERT_CACHE_RETENTION_DAYS: i32 = 7;

/// 读取插件级转换素材保留天数；未配置时默认 7。
pub async fn load_convert_cache_retention_days(state: &AppState, plugin_name: &str) -> i32 {
    if let Ok(configs) = load_plugin_configs(state, plugin_name).await {
        if let Some(v) = configs.get(CONVERT_CACHE_RETENTION_KEY) {
            if let Ok(n) = v.trim().parse::<i32>() {
                return n.clamp(0, 365);
            }
        }
    }
    DEFAULT_CONVERT_CACHE_RETENTION_DAYS
}

pub async fn save_convert_cache_retention_days(
    state: &AppState,
    plugin_name: &str,
    days: i32,
) -> Result<(), sqlx::Error> {
    upsert_config(
        state,
        plugin_name,
        CONVERT_CACHE_RETENTION_KEY,
        &days.clamp(0, 365).to_string(),
    )
    .await
}

/// 辅助：保存 config（upsert）—— 改用数据库原生 ON CONFLICT DO UPDATE 确保原子性（修复 Issue 5）
pub async fn upsert_config(
    state: &AppState,
    plugin_name: &str,
    key: &str,
    value: &str,
) -> Result<(), sqlx::Error> {
    invalidate_plugin_configs_cache(plugin_name);
    // PostgreSQL 使用 ON CONFLICT (plugin_name, config_key) DO UPDATE
    // SQLite 兑换成 INSERT OR REPLACE -- format_query 会处理占位符转换
    let sql = state.db.format_query(
        "INSERT INTO plugin_configs (plugin_name, config_key, config_value, updated_at) \
         VALUES (?, ?, ?, CURRENT_TIMESTAMP) \
         ON CONFLICT (plugin_name, config_key) DO UPDATE \
         SET config_value = EXCLUDED.config_value, updated_at = CURRENT_TIMESTAMP",
    );
    let stored_value: std::borrow::Cow<'_, str> =
        if crate::auth::upstream_crypto::is_sensitive_plugin_config_key(key)
            && !value.trim().is_empty()
        {
            std::borrow::Cow::Owned(crate::auth::upstream_crypto::encrypt_secret_if_ready(
                value.trim(),
            ))
        } else {
            std::borrow::Cow::Borrowed(value)
        };
    sqlx::query(&sql)
        .bind(plugin_name)
        .bind(key)
        .bind(stored_value.as_ref())
        .execute(&state.db.pool)
        .await?;
    invalidate_plugin_configs_cache(plugin_name);
    Ok(())
}


pub async fn is_plugin_enabled(state: &crate::AppState, name: &str) -> bool {
    if !is_plugin_compiled(name) {
        return false;
    }
    if let Some(e) = PLUGIN_ENABLED_CACHE.get(name) {
        if e.0.elapsed() < PLUGIN_ENABLED_TTL {
            return e.1;
        }
    }
    let Ok(row) = sqlx::query_scalar::<_, i64>(
        &state
            .db
            .format_query("SELECT is_enabled FROM plugins WHERE name = ?"),
    )
    .bind(name)
    .fetch_optional(&state.db.pool)
    .await
    else {
        return false;
    };
    let enabled = row.unwrap_or(0) == 1;
    // 首页互斥开关以数据库事务为准，避免其他进程或切换前的在途读取回填旧状态。
    if !HOMEPAGE_PLUGINS.contains(&name) {
        PLUGIN_ENABLED_CACHE.insert(name.to_string(), (Instant::now(), enabled));
    }
    enabled
}

/// 插件对外公共路由闸门：未启用时直接返回空体 404（等同未定义路由），跳过内层鉴权与业务处理。
pub async fn plugin_route_gate(
    State((state, plugin)): State<(Arc<AppState>, &'static str)>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if !is_plugin_enabled(&state, plugin).await {
        return axum::response::IntoResponse::into_response(axum::http::StatusCode::NOT_FOUND);
    }
    next.run(req).await
}


#[cfg(test)]
mod tests {
    use super::is_plugin_compiled;

    #[test]
    fn opensource_fixed_plugins_always_compiled() {
        for name in [
            "playground",
            "docs_api",
            "model_marketplace",
            "high_availability_channel",
            "site_advanced_api",
            "tkeapi_model_source",
        ] {
            assert!(
                is_plugin_compiled(name),
                "expected open-source plugin `{name}` to be compiled"
            );
        }
    }

    #[test]
    fn optional_open_source_plugins_follow_features() {
        assert_eq!(is_plugin_compiled("site_portal"), cfg!(feature = "plugin_site_portal"));
        assert_eq!(is_plugin_compiled("site_icons"), cfg!(feature = "plugin_site_icons"));
    }

    #[cfg(not(feature = "commercial_plugins"))]
    #[test]
    fn opensource_rejects_commercial_plugins() {
        for name in [
            "api_hosting",
            "site_portal_pro",
            "playground_2026",
            "volcengine_ark_monitor",
            "asset_manager",
            "asset_manager_intl",
            "file_library",
            "upstream_asset_relay",
            "mobile_app",
            "marketing_membership",
            "support_tickets",
            "logs_archive",
            "hub_connector",
            "mcp_service",
            "kling_extension_apis",
            "team_marketing",
            "volcengine_enhance",
            "tencent_enhance",
            "data_sync",
            "comfyui_bridge",
            "content_security",
            "third_party_forward_rules",
            "third_party_storage",
            "marketing_games",
            "pwa_app",
            "error_mapping",
            "commercial_preset_models",
            "unknown_future_plugin",
        ] {
            assert!(
                !is_plugin_compiled(name),
                "expected commercial plugin `{name}` to be disabled in open-source build"
            );
        }
    }
}
