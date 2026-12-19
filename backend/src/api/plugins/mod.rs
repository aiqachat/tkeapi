/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Backend plugins — mirrors `frontend/src/pages/Plugins/`.
//! Each plugin lives in its own folder (code + i18n/docs resources).
//!
//! Layout (aligned with frontend):
//! - `manager/`              → PluginConfig / PluginsList / ModelMarketplace（扩展规范见 manager/mod.rs 模块注释）
//! - `model_market_home/`    → 模型站点门户
//! - `docs_api/`             → DocsApi (+ `default_docs/` markdown)
//! - `playground/`           → Playground
//! - `playground_2026/`      → Playground_2026
//! - `assets/`               → AssetManager / UserAssets
//! - `file_library/`         → FileLibrary（通用多模态素材库 + OpenRouter/OpenAI 兼容 Files API）
//! - `site_portal/`          → SitePortal
//! - `site_portal_pro/`      → SitePortalPro (+ `docs`)
//! - `team_marketing/`       → TeamMarketing
//! - `upstream_asset_relay/` → UpstreamAssetRelay
//! - `kling_extension_apis/` → KlingExtensionApis
//! - `hub_connector/`        → HubConnector
//! - `volc_ark_monitor/`     → VolcengineArkMonitor
//! - `comfyui_bridge/`       → ComfyUiBridge
//! - `content_security/`     → ContentSecurity
//! - `volc_enhance/`         → 火山引擎 AI MediaKit 增强
//! - `tencent_enhance/`      → 腾讯云增强
//! - `site_icons/`           → SiteIcons
//! - `error_mapping/`        → ErrorMapping（异常映射：商业版系统增强插件，服务于 Relay、用户日志与创作中心 2026）
//! - `commercial_preset_models/` → CommercialPresetModels（商业版私有预设模型：蔚领时代 DetailX 等私有预置服务商、模型、转发与计费规则）
//! - `mcp_service/`          → MCP 服务（对外 `POST /mcp`）
//! - `mobile_app/`           → 移动端APP管理
//! - `marketing_membership/` → 营销卡券会员
//! - `support_tickets/`     → 工单
//! - `data_sync/`                 → DataSync
//! - `third_party_forward_rules/` → ThirdPartyForwardRules（第三方魔改转发规则管理）
//! - `third_party_storage/`       → ThirdPartyStorage（第三方对象存储扩展，腾讯云 VOD 等）
//! - `tkeapi_model_source/`       → TkeapiModelSource（模块拆分：types / client / remote_token / pricing_guard / managed / billing_sync / publish / sources / resale 门面 / tests）
//! - `finance/` / `pay/`（含 `pay/payment/` 渠道客户端）/ `redemptions/` → 可选插件（目录存在即编译）

// Plugin manager (marketplace / config / TOS / 列表开关)
pub(crate) mod manager;
pub use manager::*;

#[cfg(any(feature = "plugin_volcengine_enhance", feature = "plugin_tencent_enhance"))]
pub(crate) fn media_cleanup_eligible(alias: &str) -> String {
    #[cfg(not(feature = "commercial_plugins"))]
    { let _ = alias; "TRUE".into() }
    #[cfg(feature = "commercial_plugins")]
    { format!("({alias}.mc_preserve_evidence = 0 AND (({alias}.relay_log_id IS NULL AND {alias}.source_type = 'manual_test') OR (\
        (SELECT COUNT(*) FROM (SELECT id FROM logs WHERE id = {alias}.relay_log_id UNION ALL SELECT id FROM logs_archive WHERE id = {alias}.relay_log_id) sources) = 1 \
        AND NOT EXISTS (SELECT 1 FROM mc_token_quota_reservations r WHERE r.log_id = {alias}.relay_log_id) \
        AND NOT EXISTS (SELECT 1 FROM mc_profit_events profit_source WHERE profit_source.source_log_id = {alias}.relay_log_id) \
        AND NOT EXISTS (SELECT 1 FROM mc_ark_settlements a WHERE a.source_log_id = {alias}.relay_log_id) \
        AND EXISTS (SELECT 1 FROM (SELECT user_id, merchant_id, mc_quota_reservation_version, mc_image_ref_conflict, billing_features FROM logs WHERE id = {alias}.relay_log_id \
            UNION ALL SELECT user_id, merchant_id, mc_quota_reservation_version, mc_image_ref_conflict, billing_features FROM logs_archive WHERE id = {alias}.relay_log_id) l \
            JOIN users u ON u.id = l.user_id WHERE l.merchant_id = 0 AND u.merchant_id = 0 AND l.mc_quota_reservation_version = 0 \
              AND l.mc_image_ref_conflict = 0 AND NOT COALESCE(mc_has_merchant_snapshot_evidence(l.billing_features), FALSE) \
              AND NOT EXISTS (SELECT 1 FROM mc_cascade_s1_observations o WHERE o.log_id = {alias}.relay_log_id AND o.user_id = l.user_id)))))") }
}

#[cfg(feature = "plugin_tencent_enhance")]
pub(crate) fn media_cos_key_sql(alias: &str) -> String {
    format!("split_part(CASE WHEN strpos({alias}.output_url, '.myqcloud.com/') > 0 THEN substring({alias}.output_url FROM strpos({alias}.output_url, '.myqcloud.com/') + length('.myqcloud.com/')) \
        WHEN strpos({alias}.output_url, '/v/') > 0 THEN substring({alias}.output_url FROM strpos({alias}.output_url, '/v/') + 1) \
        WHEN strpos({alias}.output_url, '/enhance/') > 0 THEN substring({alias}.output_url FROM strpos({alias}.output_url, '/enhance/') + 1) ELSE NULL END, chr(63), 1)")
}

#[cfg(feature = "plugin_volcengine_enhance")]
pub mod volc_enhance;
#[cfg(feature = "plugin_volcengine_enhance")]
pub use volc_enhance::{
    apply_volc_enhance_path, build_volcengine_media_enhance_body, crop_volc_cascade_video,
    extract_volc_last_frame, infer_volc_media_enhance, is_image_tool_mid,
    is_volc_enhance_version, is_volc_preset_mid, link_volcengine_enhance_log,
    load_active_preset_mids, lock_volc_cascade_s2_channel, poll_volc_cascade_stage2,
    prepare_volc_s2_for_submit, resolve_volc_image_model, resolve_volc_video_model,
    submit_volc_cascade_stage2, transcode_volc_mov, volc_cascade_s1_tag,
    volc_inactive_filter_sql, volc_s2_poll_target,
};
#[cfg(all(feature = "plugin_volcengine_enhance", test))]
pub use volc_enhance::volc_s2_from_tag;

#[cfg(feature = "plugin_tencent_enhance")]
pub mod tencent_enhance;
#[cfg(feature = "plugin_tencent_enhance")]
pub use tencent_enhance::{
    cleanup_tencent_enhance_logs, crop_tencent_cascade_video, extract_tencent_last_frame,
    poll_tencent_cascade_stage2, submit_tencent_cascade_stage2, tencent_cascade_s1_tag,
    transcode_tencent_mov,
};

// Always-on plugins
pub mod docs_api;
#[cfg(feature = "commercial_plugins")]
pub mod error_mapping;
#[cfg(feature = "commercial_plugins")]
pub mod commercial_preset_models;
#[cfg(feature = "commercial_plugins")]
pub mod pwa_app;
pub mod site_advanced_api;
pub mod tkeapi_model_source;

/// 插件域能力判定：当前模型是否为插件提供的图像封装工具（画质增强/背景移除等）
#[inline]
pub fn is_plugin_image_tool(model: &crate::models::Model) -> bool {
    #[cfg(feature = "plugin_volcengine_enhance")]
    {
        is_image_tool_mid(&model.mid)
            || is_image_tool_mid(&model.model_id)
            || model.library_mid.as_deref().is_some_and(is_image_tool_mid)
    }
    #[cfg(not(feature = "plugin_volcengine_enhance"))]
    {
        let _ = model;
        false
    }
}
pub mod playground;

// Feature-gated plugins
#[cfg(feature = "plugin_model_market_home")]
pub(crate) mod model_market_home;
#[cfg(feature = "commercial_plugins")]
pub mod api_hosting;
#[cfg(feature = "commercial_plugins")]
pub mod assets;
#[cfg(feature = "commercial_plugins")]
pub mod file_library;
#[cfg(feature = "commercial_plugins")]
pub mod logs_archive;
#[cfg(feature = "commercial_plugins")]
pub mod hub_connector;
#[cfg(feature = "commercial_plugins")]
pub mod marketing_membership;
#[cfg(feature = "commercial_plugins")]
pub mod merchant_center;
#[cfg(feature = "commercial_plugins")]
pub mod mcp_service;
#[cfg(feature = "commercial_plugins")]
pub mod mobile_app;
#[cfg(feature = "commercial_plugins")]
pub mod playground_2026;
#[cfg(feature = "commercial_plugins")]
pub mod site_portal_pro;
#[cfg(feature = "commercial_plugins")]
pub use site_portal_pro::docs as site_portal_pro_docs;
#[cfg(feature = "commercial_plugins")]
pub use site_portal_pro::articles as site_portal_pro_articles;
#[cfg(feature = "commercial_plugins")]
pub mod support_tickets;
#[cfg(all(feature = "commercial_plugins", plugin_team_marketing))]
pub mod team_marketing;
#[cfg(feature = "commercial_plugins")]
pub mod kling_extension_apis;
#[cfg(feature = "commercial_plugins")]
pub mod upstream_asset_relay;
#[cfg(feature = "commercial_plugins")]
pub mod volc_ark_monitor;

#[cfg(feature = "plugin_content_security")]
pub mod content_security;

#[cfg(feature = "plugin_comfyui")]
pub mod comfyui_bridge;
#[cfg(feature = "plugin_data_sync")]
pub mod data_sync;
#[cfg(feature = "plugin_third_party_forward_rules")]
pub mod third_party_forward_rules;
#[cfg(feature = "plugin_third_party_storage")]
pub mod third_party_storage;
#[cfg(feature = "plugin_site_icons")]
pub mod site_icons;
#[cfg(feature = "plugin_site_portal")]
pub mod site_portal;

// Optional plugins (presence detected by build.rs → rustc-cfg)
#[cfg(plugin_finance)]
pub mod finance;
#[cfg(all(feature = "commercial_plugins", plugin_marketing_games))]
pub mod marketing_games;
#[cfg(all(plugin_pay, plugin_payment))]
pub mod pay;
/// ArtsAPI支付平台及商户侧钱包渠道。
#[cfg(all(feature = "commercial_plugins", plugin_pay, plugin_payment))]
pub mod merchant_pay;
#[cfg(plugin_redemptions)]
pub mod redemptions;

#[cfg(all(test, feature = "commercial_plugins", feature = "plugin_tencent_enhance", feature = "plugin_volcengine_enhance"))]
mod media_retention_tests {
    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_MEDIA_RETENTION_TEST_URL"]
    async fn cleanup_keeps_merchant_unknown_and_shared_outputs() {
        let url = std::env::var("MERCHANT_MEDIA_RETENTION_TEST_URL").unwrap();
        assert!(url.split('/').next_back().unwrap_or("").split('?').next().unwrap_or("").starts_with("merchant_goal_retention_"));
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(1).connect(&url).await.unwrap();
        sqlx::raw_sql("CREATE TABLE users (id TEXT PRIMARY KEY, merchant_id BIGINT NOT NULL); CREATE TABLE logs (id BIGINT PRIMARY KEY, user_id TEXT, merchant_id BIGINT NOT NULL DEFAULT 0, mc_quota_reservation_version BIGINT NOT NULL DEFAULT 0, mc_image_ref_conflict BIGINT NOT NULL DEFAULT 0, billing_features TEXT); CREATE TABLE logs_archive (LIKE logs INCLUDING ALL); CREATE TABLE mc_token_quota_reservations (log_id BIGINT); CREATE TABLE mc_profit_events (source_log_id BIGINT); CREATE TABLE mc_ark_settlements (source_log_id BIGINT); CREATE TABLE mc_cascade_s1_observations (log_id BIGINT NOT NULL, user_id TEXT NOT NULL); CREATE FUNCTION mc_has_merchant_snapshot_evidence(value TEXT) RETURNS BOOLEAN LANGUAGE SQL IMMUTABLE AS $$ SELECT value LIKE '%locked_merchant%' $$; CREATE TABLE plugin_tencent_enhance_logs (id BIGINT PRIMARY KEY, relay_log_id BIGINT, mc_preserve_evidence BIGINT NOT NULL DEFAULT 0, output_url TEXT, source_type TEXT NOT NULL DEFAULT 'manual_test'); INSERT INTO users VALUES ('direct',0),('merchant',7); INSERT INTO logs (id,user_id,merchant_id) VALUES (1,'direct',0),(2,'merchant',7),(3,'direct',0),(4,'direct',0),(5,'merchant',0),(6,'direct',0),(7,'direct',0); INSERT INTO logs_archive SELECT * FROM logs WHERE id = 3; INSERT INTO logs_archive VALUES (8,'direct',0,0,0,NULL); UPDATE logs SET billing_features = '{\"locked_merchant\":{}}' WHERE id = 4; INSERT INTO mc_token_quota_reservations VALUES (6); INSERT INTO mc_profit_events VALUES (7); INSERT INTO plugin_tencent_enhance_logs (id,relay_log_id,mc_preserve_evidence,output_url) VALUES (1,NULL,0,'manual'),(2,1,0,'direct'),(3,2,0,'merchant'),(4,3,0,'duplicate'),(5,4,0,'snapshot'),(6,5,0,'current-owner'),(7,6,0,'reservation'),(8,7,0,'event'),(9,8,0,'archived-direct'),(10,999,0,'missing'),(11,1,1,'marked'),(12,1,0,'merchant'); INSERT INTO plugin_tencent_enhance_logs VALUES (13,NULL,0,'unknown','crop')").execute(&pool).await.unwrap();
        let eligible = super::media_cleanup_eligible("e");
        let protected = super::media_cleanup_eligible("p");
        let candidate_key = super::media_cos_key_sql("e");
        let protected_key = super::media_cos_key_sql("p");
        let ids: Vec<i64> = sqlx::query_scalar(&format!("SELECT e.id FROM plugin_tencent_enhance_logs e WHERE {eligible} ORDER BY e.id")).fetch_all(&pool).await.unwrap();
        assert_eq!(ids, [1, 2, 9, 12]);
        sqlx::query("UPDATE plugin_tencent_enhance_logs SET output_url = CASE id WHEN 3 THEN 'https://bucket.myqcloud.com/v/shared?signature=merchant' ELSE 'https://cdn.example/v/shared?signature=direct' END WHERE id IN (3, 12)").execute(&pool).await.unwrap();
        let urls: Vec<String> = sqlx::query_scalar(&format!("SELECT e.output_url FROM plugin_tencent_enhance_logs e WHERE {eligible} AND NOT EXISTS (SELECT 1 FROM plugin_tencent_enhance_logs p WHERE {protected_key} = {candidate_key} AND NOT {protected}) ORDER BY e.id")).fetch_all(&pool).await.unwrap();
        assert_eq!(urls, ["manual", "direct", "archived-direct"]);
        sqlx::query("ALTER TABLE plugin_tencent_enhance_logs ADD COLUMN status TEXT NOT NULL DEFAULT 'succeeded'").execute(&pool).await.unwrap();
        sqlx::query("UPDATE plugin_tencent_enhance_logs SET output_url = 'new-output' WHERE id = 9").execute(&pool).await.unwrap();
        let updated = sqlx::query(&format!("UPDATE plugin_tencent_enhance_logs e SET status = 'expired', output_url = NULL FROM UNNEST($1::bigint[], $2::text[]) AS selected(id, output_url) WHERE e.id = selected.id AND e.output_url = selected.output_url AND e.status = 'succeeded' AND {eligible} AND NOT EXISTS (SELECT 1 FROM plugin_tencent_enhance_logs p WHERE {protected_key} = {candidate_key} AND NOT {protected})"))
            .bind(&[2_i64, 9, 12][..]).bind(&["direct", "archived-direct", "https://cdn.example/v/shared?signature=direct"][..]).execute(&pool).await.unwrap();
        assert_eq!(updated.rows_affected(), 1);
        let status: Vec<(i64, String)> = sqlx::query_as("SELECT id, status FROM plugin_tencent_enhance_logs WHERE id IN (2, 9, 12) ORDER BY id").fetch_all(&pool).await.unwrap();
        assert_eq!(status, [(2, "expired".into()), (9, "succeeded".into()), (12, "succeeded".into())]);
        sqlx::query(&format!("DELETE FROM plugin_tencent_enhance_logs e WHERE {eligible}")).execute(&pool).await.unwrap();
        let retained: Vec<i64> = sqlx::query_scalar("SELECT id FROM plugin_tencent_enhance_logs ORDER BY id").fetch_all(&pool).await.unwrap();
        assert_eq!(retained, [3,4,5,6,7,8,10,11,13]);
        sqlx::raw_sql("ALTER TABLE users ADD COLUMN role TEXT NOT NULL DEFAULT 'user'; INSERT INTO users (id,merchant_id,role) VALUES ('admin',0,'admin'); CREATE TABLE plugin_volcengine_enhance_logs (LIKE plugin_tencent_enhance_logs INCLUDING ALL); INSERT INTO plugin_volcengine_enhance_logs (id,relay_log_id,mc_preserve_evidence,output_url) VALUES (1,1,0,'direct'), (2,2,1,'merchant'); INSERT INTO plugin_tencent_enhance_logs (id,relay_log_id,mc_preserve_evidence,output_url) VALUES (20,1,0,NULL), (21,2,1,NULL), (22,1,0,'undeleted-output')").execute(&pool).await.unwrap();
        let state = std::sync::Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let claims = crate::auth::Claims { sub: "admin".into(), username: "admin".into(), role: "admin".into(), exp: usize::MAX, iat: 0, imp_by: None, team_view_team_id: None, team_view_by: None, admin_entry_hash: None };
        let app = axum::Router::new().merge(super::tencent_enhance::router()).merge(super::volc_enhance::router()).layer(axum::Extension(claims)).with_state(state);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for path in ["/tencent-enhance-logs", "/enhance-tool-logs"] {
            let response = client.delete(format!("{base}{path}")).send().await.unwrap();
            let status = response.status(); let body = response.text().await.unwrap(); assert_eq!(status, reqwest::StatusCode::OK, "{body}");
        }
        let tencent: Vec<i64> = sqlx::query_scalar("SELECT id FROM plugin_tencent_enhance_logs WHERE id IN (20,21,22) ORDER BY id").fetch_all(&pool).await.unwrap();
        assert_eq!(tencent, [21,22]);
        let volc: Vec<i64> = sqlx::query_scalar("SELECT id FROM plugin_volcengine_enhance_logs ORDER BY id").fetch_all(&pool).await.unwrap();
        assert_eq!(volc, [2]);
        server.abort();
    }
}
