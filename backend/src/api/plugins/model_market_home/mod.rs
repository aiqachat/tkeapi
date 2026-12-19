/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

mod history;
mod overview;
mod portal;

const PLUGIN: &str = "model_market_home";

pub(crate) fn admin_router() -> axum::Router<std::sync::Arc<crate::AppState>> {
    axum::Router::new()
        .route("/portal-config", axum::routing::get(portal::get).put(portal::save))
        .route("/images", axum::routing::post(portal::upload).layer(axum::extract::DefaultBodyLimit::max(5 * 1024 * 1024)))
}

pub(crate) fn public_router() -> axum::Router<std::sync::Arc<crate::AppState>> {
    axum::Router::new().route("/overview", axum::routing::get(overview::get))
}
