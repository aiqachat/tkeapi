/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 控制台壳数据一次拉取：资料 + 公告 + 活跃插件（不含看板聚合）

use crate::auth;
use crate::error::AppResult;
use crate::models::{Announcement, User};
use crate::AppState;
use axum::{
    extract::{Extension, State},
    Json,
};
use std::sync::Arc;

#[derive(Debug, serde::Serialize)]
pub struct ConsoleBootstrap {
    pub user: User,
    pub announcements: Vec<Announcement>,
    pub active_plugins: Vec<serde_json::Value>,
}

async fn get_bootstrap_inner(
    state: &Arc<AppState>,
    claims: &auth::Claims,
    include_admin_plugins: bool,
) -> AppResult<Json<ConsoleBootstrap>> {
    let (user_res, announcements_res, plugins_res) = tokio::join!(
        crate::api::user::load_profile_user(state, claims),
        crate::api::announcements::load_public_announcements(state, "console", Some(&claims.sub)),
        crate::api::plugins::load_active_plugins(state, include_admin_plugins),
    );

    let announcements = match announcements_res {
        Ok(list) => list,
        Err(e) => {
            tracing::warn!("console bootstrap announcements failed: {:?}", e);
            Vec::new()
        }
    };
    let active_plugins = match plugins_res {
        Ok(list) => list,
        Err(e) => {
            tracing::warn!("console bootstrap plugins failed: {:?}", e);
            Vec::new()
        }
    };

    Ok(Json(ConsoleBootstrap {
        user: user_res?,
        announcements,
        active_plugins,
    }))
}

/// GET /api/v1/console/bootstrap（用户端，仅公开与用户级插件字段）
pub async fn get_bootstrap(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<ConsoleBootstrap>> {
    get_bootstrap_inner(&state, &claims, false).await
}

/// GET /api/<admin_api_segment>/v1/console/bootstrap（管理端，含管理端插件字段）
pub async fn admin_get_bootstrap(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<ConsoleBootstrap>> {
    get_bootstrap_inner(&state, &claims, true).await
}
