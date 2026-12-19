/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 插件内容安全审核配置：火山引擎绿网/安全文本与图片风控规则持久化。

use crate::{
    auth,
    error::AppResult,
    AppState,
};
use axum::{
    extract::{Extension, Path, State},
    Json,
};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

use super::{load_plugin_configs, upsert_config};

#[derive(Deserialize)]
pub struct ModerationConfigRequest {
    #[serde(default)]
    pub volc_access_key: String,
    pub volc_secret_key: Option<String>,
    pub volc_app_id: Option<String>,
    pub volc_project_name: Option<String>,
    pub volc_group_id: Option<String>,
    pub volc_region: Option<String>,
    pub review_enabled: Option<bool>,
    #[serde(default)]
    pub retention_days: Option<i32>,
}

/// 管理员：获取审核配置
pub(crate) async fn get_moderation_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_view(&state, &claims, &name).await?;

    let configs = load_plugin_configs(&state, &name).await?;
    let retention_days = super::load_convert_cache_retention_days(&state, &name).await;

    let sk = configs.get("volc_secret_key").cloned().unwrap_or_default();
    let masked_sk = crate::models::channel::mask_secret(&sk);

    let review_enabled = configs
        .get("review_enabled")
        .map(|v| v == "true")
        .unwrap_or(false);

    let volc_region = configs
        .get("volc_region")
        .cloned()
        .unwrap_or_else(|| "cn-beijing".to_string());

    // 根据 region 生成审核请求基址（国内版 volcengineapi.com，国际版 byteplusapi.com）
    let is_international = volc_region.starts_with("ap-");
    let ark_api_host = if is_international {
        "open.byteplusapi.com"
    } else {
        "open.volcengineapi.com"
    };
    let review_api_url = format!(
        "https://{}/?Action=CreateAsset&Version=2024-01-01",
        ark_api_host
    );

    Ok(Json(json!({
        "volc_access_key": configs.get("volc_access_key").cloned().unwrap_or_default(),
        "volc_secret_key": masked_sk,
        "volc_secret_key_masked": masked_sk,
        "volc_app_id": configs.get("volc_app_id").cloned().unwrap_or_default(),
        "volc_project_name": configs.get("volc_project_name").cloned().unwrap_or_else(|| "default".to_string()),
        "volc_group_id": configs.get("volc_group_id").cloned().unwrap_or_default(),
        "volc_region": volc_region,
        "review_api_url": review_api_url,
        "is_configured": !configs.get("volc_access_key").cloned().unwrap_or_default().is_empty(),
        "review_enabled": review_enabled,
        "retention_days": retention_days,
    })))
}

/// 管理员：保存审核配置
pub(crate) async fn save_moderation_config(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Extension(claims): Extension<auth::Claims>,
    Json(payload): Json<ModerationConfigRequest>,
) -> AppResult<Json<serde_json::Value>> {
    super::require_plugin_admin_edit(&state, &claims, &name).await?;

    upsert_config(&state, &name, "volc_access_key", &payload.volc_access_key).await?;
    if let Some(ref app_id) = payload.volc_app_id {
        if !app_id.is_empty() {
            upsert_config(&state, &name, "volc_app_id", app_id).await?;
        }
    }

    // secret_key 只在有值时更新
    if let Some(ref sk) = payload.volc_secret_key {
        if !sk.is_empty() && !sk.contains("****") {
            upsert_config(&state, &name, "volc_secret_key", sk).await?;
        }
    }

    // project_name
    if let Some(ref pn) = payload.volc_project_name {
        let pn_val = if pn.trim().is_empty() {
            "default"
        } else {
            pn.trim()
        };
        upsert_config(&state, &name, "volc_project_name", pn_val).await?;
    }

    // group_id
    if let Some(ref gid) = payload.volc_group_id {
        upsert_config(&state, &name, "volc_group_id", gid.trim()).await?;
    }

    // review_enabled 审核开关
    if let Some(re) = payload.review_enabled {
        upsert_config(
            &state,
            &name,
            "review_enabled",
            if re { "true" } else { "false" },
        )
        .await?;
    }

    // region
    if let Some(ref region) = payload.volc_region {
        let region_val = if region.trim().is_empty() {
            "cn-beijing"
        } else {
            region.trim()
        };
        upsert_config(&state, &name, "volc_region", region_val).await?;
    }

    if let Some(days) = payload.retention_days {
        super::save_convert_cache_retention_days(&state, &name, days).await?;
    }

    Ok(Json(json!({ "message": "素材配置已保存" })))
}
