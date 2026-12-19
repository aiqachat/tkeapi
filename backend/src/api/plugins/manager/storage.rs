/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 插件存储管理：TOS / S3 / 本地存储配置、连通性测试与对象存储实例构建。

use crate::{
    auth,
    error::{AppError, AppResult},
    services::object_store::{is_global_storage_default, ObjectStore, StoreKind},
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

use super::{load_plugin_configs, upsert_config};

/// 管理员：获取存储配置（secret_key 脱敏）
pub(crate) async fn get_storage_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_view(&state, &claims, &name).await?;

    let configs = load_plugin_configs(&state, &name).await?;
    let sys_settings = crate::relay::tos_persist::load_storage_settings(&state).await;
    let global_profile = sys_settings
        .as_ref()
        .and_then(|s| s.default_profile())
        .filter(|p| p.is_complete())
        .cloned();
    let global_config = global_profile
        .as_ref()
        .and_then(ObjectStore::from_profile)
        .map(|s| s.scoped_to_plugin(&name));
    let stored_provider = configs
        .get("default_provider")
        .cloned()
        .unwrap_or_else(|| "tos".to_string());
    let own_store = if is_global_storage_default(&stored_provider) {
        None
    } else {
        StoreKind::try_parse(&stored_provider)
            .and_then(|kind| ObjectStore::from_plugin_map_for(&configs, kind))
    };

    let mut level_quotas = serde_json::Map::new();
    let mut level_max_folders = serde_json::Map::new();
    let mut level_max_files = serde_json::Map::new();
    let mut level_api_enabled = serde_json::Map::new();
    let mut level_max_projects = serde_json::Map::new();
    let mut level_max_assets = serde_json::Map::new();
    let mut level_max_account_keys = serde_json::Map::new();
    for (k, v) in &configs {
        if let Some(level_key) = k.strip_prefix("quota_") {
            let mb: i64 = v.parse().unwrap_or(100);
            level_quotas.insert(level_key.to_string(), serde_json::Value::Number(mb.into()));
        } else if let Some(level_key) = k.strip_prefix("max_folders_") {
            let val: i64 = v.parse().unwrap_or(20);
            level_max_folders.insert(level_key.to_string(), serde_json::Value::Number(val.into()));
        } else if let Some(level_key) = k.strip_prefix("max_files_") {
            let val: i64 = v.parse().unwrap_or(100);
            level_max_files.insert(level_key.to_string(), serde_json::Value::Number(val.into()));
        } else if let Some(level_key) = k.strip_prefix("api_enabled_") {
            let enabled = v == "true" || v == "1";
            level_api_enabled.insert(level_key.to_string(), serde_json::Value::Bool(enabled));
        } else if let Some(level_key) = k.strip_prefix("max_projects_") {
            let val: i64 = v.parse().unwrap_or(50);
            level_max_projects.insert(level_key.to_string(), serde_json::Value::Number(val.into()));
        } else if let Some(level_key) = k.strip_prefix("max_assets_") {
            let val: i64 = v.parse().unwrap_or(200);
            level_max_assets.insert(level_key.to_string(), serde_json::Value::Number(val.into()));
        } else if let Some(level_key) = k.strip_prefix("max_account_keys_") {
            if let Ok(parsed) = v.trim().parse::<i64>() {
                if parsed >= 1 {
                    let clamped =
                        crate::api::plugins::site_advanced_api::clamp_account_key_limit(parsed);
                    level_max_account_keys.insert(
                        level_key.to_string(),
                        serde_json::Value::Number(clamped.into()),
                    );
                }
            }
        }
    }
    let default_max_account_keys: i64 = configs
        .get("default_max_account_keys")
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|v| *v >= 1)
        .map(crate::api::plugins::site_advanced_api::clamp_account_key_limit)
        .unwrap_or(crate::api::plugins::site_advanced_api::DEFAULT_MAX_ACCOUNT_KEYS_PER_USER);

    // 提取单文件大小限制（KB）
    let max_avatar_size_kb: i64 = configs
        .get("max_avatar_size_kb")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let max_image_size_kb: i64 = configs
        .get("max_image_size_kb")
        .and_then(|v| v.parse().ok())
        .unwrap_or(10240);
    let max_video_size_kb: i64 = configs
        .get("max_video_size_kb")
        .and_then(|v| v.parse().ok())
        .unwrap_or(102400);
    let max_audio_size_kb: i64 = configs
        .get("max_audio_size_kb")
        .and_then(|v| v.parse().ok())
        .unwrap_or(20480);
    let max_document_size_kb: i64 = configs
        .get("max_document_size_kb")
        .and_then(|v| v.parse().ok())
        .unwrap_or(20480);

    // 提取允许的文件类型
    let allowed_types: Vec<String> = configs
        .get("allowed_types")
        .map(|v| {
            v.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_else(|| {
            vec![
                "avatar".to_string(),
                "image".to_string(),
                "video".to_string(),
                "audio".to_string(),
                "document".to_string(),
            ]
        });

    let allowed_levels = configs
        .get("allowed_levels")
        .cloned()
        .unwrap_or_else(|| "all".to_string());

    let mut body = json!({
        "default_provider": stored_provider,
        "is_using_global": is_global_storage_default(&stored_provider),
        "is_configured": own_store.is_some() || global_config.is_some(),
        "own_configured": own_store.is_some(),
        "global_configured": global_config.is_some(),
        "global_profile_id": global_profile.as_ref().map(|p| p.id.as_str()).unwrap_or_default(),
        "global_profile_name": global_profile.as_ref().map(|p| p.display_name()).unwrap_or_default(),
        "global_provider": global_config.as_ref().map(|c| c.provider()).unwrap_or("tos"),
        "global_bucket": global_config.as_ref().map(|c| c.bucket()).unwrap_or_default(),
        "global_endpoint": global_config.as_ref().map(|c| c.endpoint()).unwrap_or_default(),
        "global_region": global_config.as_ref().map(|c| c.region()).unwrap_or_default(),
        "global_path_prefix": global_config.as_ref().map(|c| c.path_prefix()).unwrap_or_default(),
        "level_quotas": level_quotas,
        "level_max_folders": level_max_folders,
        "level_max_files": level_max_files,
        "level_api_enabled": level_api_enabled,
        "level_max_projects": level_max_projects,
        "level_max_assets": level_max_assets,
        "default_max_account_keys": default_max_account_keys,
        "level_max_account_keys": level_max_account_keys,
        "max_avatar_size_kb": max_avatar_size_kb,
        "max_image_size_kb": max_image_size_kb,
        "max_video_size_kb": max_video_size_kb,
        "max_audio_size_kb": max_audio_size_kb,
        "max_document_size_kb": max_document_size_kb,
        "allowed_types": allowed_types,
        "allowed_levels": allowed_levels,
        "docs_api_allow_guest": configs.get("mp_allow_guest").map(String::as_str).unwrap_or(if name == "docs_api" { "true" } else { "false" }) == "true",
        "mp_allowed_admin_levels": configs.get("mp_allowed_admin_levels").cloned().unwrap_or_else(|| "all".to_string()),
        "mp_level_switch_enabled": super::marketplace_visibility::mp_level_switch_enabled(&configs),
        "mp_admin_level_switch_levels": configs.get("mp_admin_level_switch_levels").cloned().unwrap_or_else(|| "all".to_string()),
        "mp_user_level_switch_levels": configs.get("mp_user_level_switch_levels").cloned().unwrap_or_else(|| "none".to_string()),
        "show_in_playground_prompt": configs.get("show_in_playground_prompt").map(String::as_str).unwrap_or("false") == "true",
    });
    if let Some(obj) = body.as_object_mut() {
        for &kind in StoreKind::all() {
            let spec = kind.spec();
            for key in spec.non_secret_fields() {
                obj.insert(
                    key.to_string(),
                    json!(configs.get(key).map(String::as_str).unwrap_or("")),
                );
            }
            let masked = configs
                .get(spec.key_secret_field)
                .map(|sk| crate::models::channel::mask_secret(sk))
                .unwrap_or_default();
            obj.insert(spec.key_secret_field.to_string(), json!(masked));
            obj.insert(spec.key_secret_masked_field.to_string(), json!(masked));
        }
    }
    if let Some(ref g) = global_config {
        let global_obj = json!({
            "id": global_profile.as_ref().map(|p| p.id.as_str()).unwrap_or_default(),
            "name": global_profile.as_ref().map(|p| p.display_name()).unwrap_or_default(),
            "provider": g.provider(),
            "region": g.region(),
            "endpoint": g.endpoint(),
            "bucket": g.bucket(),
            "path_prefix": g.path_prefix(),
        });
        body.as_object_mut()
            .unwrap()
            .insert("global_storage".to_string(), global_obj);
    }
    #[cfg(feature = "commercial_plugins")]
    if name == "playground_2026" {
        let image_edit =
            crate::api::plugins::playground_2026::image_edit_enabled_from_configs(&configs);
        let video_edit =
            crate::api::plugins::playground_2026::video_edit_workbench_enabled_from_configs(&configs);
        let lipsync = crate::api::plugins::playground_2026::lipsync_enabled_from_configs(&configs);
        let skill_enabled = crate::api::plugins::playground_2026::skill_enabled_from_configs(&configs);
        let nav = crate::api::plugins::playground_2026::user_nav::from_configs(&configs);
        let mcp_service_enabled = crate::api::plugins::mcp_service::is_mcp_enabled(&state).await;
        let home_toolkit_chips =
            crate::api::plugins::playground_2026::user_nav::home_toolkit_chips_from_configs(
                &configs,
            );
        if let Some(obj) = body.as_object_mut() {
            obj.insert("image_edit_enabled".to_string(), json!(image_edit));
            obj.insert("video_edit_workbench_enabled".to_string(), json!(video_edit));
            obj.insert("lipsync_enabled".to_string(), json!(lipsync));
            obj.insert("skill_enabled".to_string(), json!(skill_enabled));
            obj.insert("mcp_service_enabled".to_string(), json!(mcp_service_enabled));
            obj.insert(
                "user_nav_modules".to_string(),
                serde_json::to_value(&nav).unwrap_or(json!([])),
            );
            obj.insert(
                "home_toolkit_chips".to_string(),
                serde_json::to_value(&home_toolkit_chips).unwrap_or(json!([])),
            );
        }
    }
    Ok(Json(body))
}

fn json_field_str<'a>(fields: &'a HashMap<String, serde_json::Value>, key: &str) -> Option<&'a str> {
    fields.get(key).and_then(serde_json::Value::as_str)
}

#[derive(Deserialize)]
pub struct StorageConfigRequest {
    #[serde(default)]
    pub default_provider: String,
    /// 各厂商扁平配置字段（由 `StoreKind::all()` 表驱动校验与落库，新增存储桶无需改结构体）
    #[serde(default, flatten)]
    pub fields: HashMap<String, serde_json::Value>,
}

/// 管理员：保存存储配置
pub(crate) async fn save_storage_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<StorageConfigRequest>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_edit(&state, &claims, &name).await?;

    let raw_provider = payload.default_provider.trim();
    if !raw_provider.is_empty()
        && !is_global_storage_default(raw_provider)
        && !raw_provider.eq_ignore_ascii_case("none")
        && StoreKind::try_parse(raw_provider).is_none()
    {
        return Err(AppError::BadRequest(format!(
            "不支持的对象存储服务商: {raw_provider}"
        )));
    }
    let provider = normalize_plugin_default_provider(raw_provider);
    if is_global_storage_default(provider)
        && crate::relay::tos_persist::load_system_object_store(&state)
            .await
            .is_none()
    {
        return Err(AppError::BadRequest(
            "站点存储尚未配置完整，请先在「站点设置 → 存储设置」中配置".to_string(),
        ));
    }

    let existing = load_plugin_configs(&state, &name).await.unwrap_or_default();
    let existing_default = existing
        .get("default_provider")
        .map(String::as_str)
        .unwrap_or("tos");
    for &kind in StoreKind::all() {
        let spec = kind.spec();
        let ep = json_field_str(&payload.fields, spec.endpoint_field).unwrap_or_default();
        crate::services::object_store::validate_storage_endpoint_host(ep)
            .map_err(AppError::BadRequest)?;
        if kind.is_plugin_provider() {
            let newly_selected =
                provider == kind.as_str() && !existing_default.eq_ignore_ascii_case(kind.as_str());
            let mut modified = false;
            for key in spec.non_secret_fields() {
                let incoming = json_field_str(&payload.fields, key).unwrap_or("").trim();
                let saved_val = existing.get(key).map(String::as_str).unwrap_or("").trim();
                if incoming != saved_val && !incoming.is_empty() {
                    modified = true;
                    break;
                }
            }
            if !modified {
                if let Some(sk) = json_field_str(&payload.fields, spec.key_secret_field)
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && !s.contains("****"))
                {
                    let saved_sk = existing
                        .get(spec.key_secret_field)
                        .map(String::as_str)
                        .unwrap_or("")
                        .trim();
                    if sk != saved_sk {
                        modified = true;
                    }
                }
            }
            if newly_selected || modified {
                crate::services::object_store::ensure_storage_kind_available(&state, kind)
                    .await
                    .map_err(AppError::BadRequest)?;
            }
        }
    }

    upsert_config(&state, &name, "default_provider", provider).await?;
    for &kind in StoreKind::all() {
        let spec = kind.spec();
        for key in spec.non_secret_fields() {
            if let Some(val) = json_field_str(&payload.fields, key) {
                upsert_config(&state, &name, key, val).await?;
            }
        }
        if let Some(sk) = json_field_str(&payload.fields, spec.key_secret_field)
            .filter(|s| !s.is_empty() && !s.contains("****"))
        {
            upsert_config(&state, &name, spec.key_secret_field, sk).await?;
        }
    }

    Ok(Json(json!({ "message": "存储配置已保存" })))
}

#[derive(Deserialize)]
pub struct TestConnectionRequest {
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default, flatten)]
    pub fields: HashMap<String, serde_json::Value>,
}

/// 管理员：测试存储连接
pub(crate) async fn test_tos_connection(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<TestConnectionRequest>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_edit(&state, &claims, &name).await?;

    if payload
        .provider
        .as_deref()
        .is_some_and(is_global_storage_default)
    {
        let store = crate::relay::tos_persist::load_system_object_store(&state)
            .await
            .ok_or_else(|| {
                AppError::BadRequest(
                    "站点存储尚未配置完整，请先在「站点设置 → 存储设置」中配置".to_string(),
                )
            })?;
        return match store.test_connection().await {
            Ok(msg) => Ok(Json(json!({ "success": true, "message": msg }))),
            Err(msg) => Ok(Json(json!({ "success": false, "message": msg }))),
        };
    }

    let raw_provider = payload.provider.as_deref().unwrap_or("tos").trim();
    let Some(kind) = StoreKind::try_parse(raw_provider) else {
        return Ok(Json(json!({
            "success": false,
            "message": format!("不支持的对象存储服务商: {raw_provider}"),
        })));
    };
    if let Err(msg) =
        crate::services::object_store::ensure_storage_kind_available(&state, kind).await
    {
        return Ok(Json(json!({ "success": false, "message": msg })));
    }
    let spec = kind.spec();
    let mut configs = HashMap::with_capacity(8);
    for key in spec.non_secret_fields() {
        configs.insert(
            key.to_string(),
            json_field_str(&payload.fields, key).unwrap_or("").to_string(),
        );
    }
    let submitted_sk = json_field_str(&payload.fields, spec.key_secret_field).unwrap_or("");
    if submitted_sk.is_empty() || submitted_sk.contains("****") {
        if let Ok(saved) = load_plugin_configs(&state, &name).await {
            if let Some(sk) = saved.get(spec.key_secret_field).filter(|s| !s.is_empty()) {
                configs.insert(spec.key_secret_field.to_string(), sk.clone());
            }
        }
    } else {
        configs.insert(spec.key_secret_field.to_string(), submitted_sk.to_string());
    }

    let Some(store) = ObjectStore::from_plugin_map_for(&configs, kind) else {
        return Ok(Json(json!({
            "success": false,
            "message": "请先填写该存储的完整凭证（密钥、Endpoint、Bucket / 应用 ID）",
        })));
    };
    if let Err(msg) = crate::services::object_store::validate_storage_endpoint_host(store.endpoint())
    {
        return Ok(Json(json!({ "success": false, "message": msg })));
    }

    match store.test_connection().await {
        Ok(msg) => Ok(Json(json!({ "success": true, "message": msg }))),
        Err(msg) => Ok(Json(json!({ "success": false, "message": msg }))),
    }
}

pub type ListTosBucketsRequest = crate::services::object_store::ListBucketsQuery;

/// 插件独立存储：按 `StoreKind` 注册表列举云厂商存储桶 / 点播应用。
pub(crate) async fn list_tos_buckets(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<ListTosBucketsRequest>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_edit(&state, &claims, &name).await?;

    let kind = match crate::services::object_store::resolve_list_buckets_kind(&payload) {
        Ok(k) => k,
        Err(e) => return Ok(Json(json!({ "success": false, "message": e }))),
    };
    if let Err(e) = crate::services::object_store::ensure_storage_kind_available(&state, kind).await
    {
        return Ok(Json(json!({ "success": false, "message": e })));
    }

    let saved = load_plugin_configs(&state, &name).await.ok();
    match crate::services::object_store::list_buckets_auto(&payload, |kind| {
        let spec = kind.spec();
        let m = saved.as_ref()?;
        Some((
            m.get(spec.key_id_field).map(String::as_str).unwrap_or(""),
            m.get(spec.key_secret_field).map(String::as_str).unwrap_or(""),
        ))
    })
    .await
    {
        Ok(buckets) => Ok(Json(json!({ "success": true, "buckets": buckets }))),
        Err(e) => Ok(Json(json!({ "success": false, "message": e }))),
    }
}

/// 公开辅助：加载插件的 Volcengine 配置（供 assets 模块调用）
pub async fn get_volc_config(
    state: &AppState,
    plugin_name: &str,
) -> Option<crate::services::volcengine::VolcConfig> {
    if let Ok(configs) = load_plugin_configs(state, plugin_name).await {
        if let Some(cfg) = crate::services::volcengine::VolcConfig::from_map(&configs) {
            return Some(cfg);
        }
    }
    // 若为 upstream_asset_relay 插件且自身未独立配置火山审核凭证，优雅回退到 asset_manager 的配置
    if plugin_name == "upstream_asset_relay" {
        if let Ok(configs) = load_plugin_configs(state, "asset_manager").await {
            if let Some(cfg) = crate::services::volcengine::VolcConfig::from_map(&configs) {
                return Some(cfg);
            }
        }
    }
    None
}

fn normalize_plugin_default_provider(s: &str) -> &'static str {
    if is_global_storage_default(s) {
        "global"
    } else if s.eq_ignore_ascii_case("none") {
        "none"
    } else {
        StoreKind::try_parse(s).unwrap_or(StoreKind::Tos).as_str()
    }
}

fn push_unique_store(out: &mut Vec<ObjectStore>, seen: &mut HashSet<String>, store: ObjectStore) {
    let sig = format!(
        "{}:{}:{}:{}",
        store.provider(),
        store.public_endpoint_host(),
        store.bucket(),
        store.path_prefix()
    );
    if seen.insert(sig) {
        out.push(store);
    }
}

/// 插件落到站点存储（跟随站点或自有凭证不全回落）时一律使用 `plugins/{插件名}/`。
pub async fn site_store_for_plugin(state: &AppState, plugin_name: &str) -> Option<ObjectStore> {
    crate::relay::tos_persist::load_system_object_store(state)
        .await
        .map(|s| s.scoped_to_plugin(plugin_name))
}

/// 插件自有凭证与站点所有已绑定存储一并纳入（同桶同节点同前缀去重）。上传走 `get_object_store`；列举/删除走这里，避免切换默认或同厂商多桶后漏删旧桶。
/// 站点存储同时给出 `plugins/{插件名}/` 与旧版前缀根目录，存量文件仍能被列举和清理。
pub async fn collect_object_stores(state: &AppState, plugin_name: &str) -> Vec<ObjectStore> {
    let configs = load_plugin_configs(state, plugin_name).await.ok();
    let sys = crate::relay::tos_persist::load_storage_settings(state).await;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for &kind in StoreKind::all() {
        if let Some(store) = configs
            .as_ref()
            .and_then(|c| ObjectStore::from_plugin_map_for(c, kind))
        {
            push_unique_store(&mut out, &mut seen, store);
        }
    }
    if let Some(ref s) = sys {
        for (_, store) in ObjectStore::all_from_settings(s) {
            push_unique_store(
                &mut out,
                &mut seen,
                store.clone().scoped_to_plugin(plugin_name),
            );
            push_unique_store(&mut out, &mut seen, store);
        }
    }
    out
}

pub async fn collect_object_stores_for(
    state: &AppState,
    plugin_name: &str,
    kind: StoreKind,
) -> Vec<ObjectStore> {
    collect_object_stores(state, plugin_name)
        .await
        .into_iter()
        .filter(|s| StoreKind::parse(s.provider()) == kind)
        .collect()
}

pub async fn object_store_for_url(
    state: &AppState,
    plugin_name: &str,
    provider: &str,
    file_url: &str,
) -> Option<ObjectStore> {
    let kind = StoreKind::parse(provider);
    let stores = collect_object_stores_for(state, plugin_name, kind).await;
    stores
        .iter()
        .find(|s| s.extract_object_key(file_url).is_some())
        .cloned()
        .or_else(|| stores.into_iter().next())
}

pub async fn get_object_store(state: &AppState, plugin_name: &str) -> Option<ObjectStore> {
    let configs = load_plugin_configs(state, plugin_name).await.ok();
    let default_raw = configs
        .as_ref()
        .and_then(|c| c.get("default_provider"))
        .map(|s| s.as_str())
        .unwrap_or("tos");
    if is_global_storage_default(default_raw) {
        return site_store_for_plugin(state, plugin_name).await;
    }
    if let Some(resolved) = StoreKind::try_parse(default_raw) {
        if let Some(store) = configs
            .as_ref()
            .and_then(|c| ObjectStore::from_plugin_map_for(c, resolved))
        {
            return Some(store);
        }
    }
    site_store_for_plugin(state, plugin_name).await
}

pub async fn delete_stored_object(
    state: &AppState,
    plugin_name: &str,
    provider: &str,
    object_key: &str,
) {
    let key = object_key.trim().trim_start_matches('/');
    if key.is_empty() {
        return;
    }
    for store in collect_object_stores_for(state, plugin_name, StoreKind::parse(provider)).await {
        let _ = store.delete_file(key).await;
    }
}
