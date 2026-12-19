/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 系统内置插件：TKEAPI模型源运营（`tkeapi_model_source`）。
//!
//! 模块分层：
//! - `types.rs`        ：核心常量、数据库行模型、响应视图与请求 DTO（SSOT）
//! - `client.rs`       ：上游 HTTP 客户端、SSRF/云元数据与自回环防护、响应解析
//! - `remote_token.rs` ：同账号调用密钥校验、插件专用密钥自动签发/额度同步与编辑
//! - `pricing_guard.rs`：汇率解析、成本/毛利/有效底价与单价膨胀检测、同步后防亏对账
//! - `managed.rs`      ：受管 `channel_configs`/`channels` 同步、只读门禁与安全解绑清理
//! - `billing_sync.rs` ：上游计费规则同步/清理、直通转发规则保障与带源编号 MID 分配
//! - `publish.rs`      ：选品上架、软上下架（启停开关）、彻底移除、快捷调折扣与定时巡检
//! - `sources.rs`      ：上游源 CRUD、2 位源编号分配、同步主流程与全部管理端 Handler
//! - `resale.rs`       ：供外部核心模块调用的稳定兼容门面
//! - `tests.rs`        ：插件核心单元测试归集

use std::sync::Arc;

use axum::{
    routing::{get, post, put},
    Router,
};

use crate::AppState;

mod billing_sync;
mod client;
mod managed;
mod mirror;
mod pricing_guard;
mod publish;
mod remote_token;
pub mod resale;
mod sources;
mod types;

#[cfg(test)]
mod tests;

pub use mirror::recover_stale_mirror_jobs_on_startup;
pub use publish::run_auto_patrol_tick;
pub use types::PLUGIN_NAME;

pub fn admin_router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/sources", get(sources::list_sources).post(sources::create_source))
        .route("/sources/sync-all", post(sources::sync_all_sources))
        .route(
            "/sources/{id}",
            put(sources::update_source).delete(sources::delete_source),
        )
        .route(
            "/sources/{id}/delete-preview",
            get(sources::get_source_delete_preview),
        )
        .route(
            "/sources/{id}/llm-token",
            get(sources::get_source_llm_token).put(sources::update_source_llm_token),
        )
        .route(
            "/sources/{id}/llm-token/reset-usage",
            post(sources::reset_source_llm_token_usage),
        )
        .route(
            "/sources/{id}/llm-token/reset-key",
            post(sources::reset_source_llm_token_key),
        )
        .route("/sources/{id}/sync", post(sources::sync_source))
        .route("/sources/{id}/models", get(sources::get_source_models))
        .route(
            "/sources/{id}/refresh-model",
            post(sources::refresh_single_source_model),
        )
        .route(
            "/sources/{id}/price-history",
            get(sources::get_source_price_history),
        )
        .route("/sources/{id}/publish", post(sources::publish_models))
        .route(
            "/sources/{id}/copy-to-local",
            post(sources::copy_model_to_local),
        )
        .route("/sources/{id}/unpublish", post(sources::unpublish_models))
        .route(
            "/sources/{id}/bindings-status",
            post(sources::set_bindings_status),
        )
        .route(
            "/sources/{id}/bindings-auto-raise",
            post(sources::set_bindings_auto_raise),
        )
        .route(
            "/sources/{id}/bindings-user-groups",
            post(sources::set_bindings_user_groups),
        )
        .route(
            "/sources/{id}/update-pricing",
            post(sources::update_bindings_pricing),
        )
        .route(
            "/sources/{id}/mirror/preview",
            get(sources::get_source_mirror_preview),
        )
        .route(
            "/sources/{id}/mirror/status",
            get(sources::get_source_mirror_status),
        )
        .route(
            "/sources/{id}/mirror/enable",
            post(sources::enable_source_mirror),
        )
        .route(
            "/sources/{id}/mirror/disable",
            post(sources::disable_source_mirror),
        )
        .route(
            "/sources/{id}/mirror/config",
            put(sources::update_source_mirror_config),
        )
        .route(
            "/sources/{id}/mirror/sync",
            post(sources::trigger_source_mirror_sync),
        )
        .route(
            "/sources/{id}/mirror/excluded-models",
            post(sources::set_source_mirror_excluded_models),
        )
        .route("/local-options", get(sources::get_local_options))
        .route("/generate-llm-key", post(sources::generate_llm_key))
        .route("/test-connection", post(sources::test_connection))
}
