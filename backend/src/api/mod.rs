/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::middleware::{
    admin_middleware, admin_write_middleware, api_key_middleware, auth_middleware,
};
use crate::AppState;
use axum::{
    middleware as axum_middleware,
    routing::{delete, get, post, put},
    Router,
};
#[cfg(not(feature = "commercial_plugins"))]
use axum::http::StatusCode;
use std::sync::Arc;

pub mod admin_groups;
pub mod admin_stats_sync;
pub mod announcements;
pub mod auth;
pub mod billing_rules;
pub mod channel_categories;
pub mod channel_configs;
pub mod channels;
pub mod console;
pub mod dashboard;
pub mod date_helper;
pub mod forward_rules;
pub(crate) mod forward_rules_presets;
pub mod invoices;
pub mod legal;
pub mod logs;
pub mod metrics;
pub mod model_classifications;
pub mod models;
/// All backend plugins (Playground / Docs / Site / Commercial / …)
pub mod plugins;
pub mod settings;
pub mod task_logs;
pub mod token_marketing;
pub mod tokens;
pub mod user;
pub mod user_analytics;
pub mod user_model_usage;
pub mod user_kyc;
pub mod user_levels;
pub mod user_teams;
pub mod users;

pub fn build_router(state: Arc<AppState>) -> Router {
    // 1. Management APIs (Admin/User UI)
    let mut admin_routes: Router<Arc<AppState>> = Router::new()
        .route("/users", get(users::list_users).post(users::create_user))
        .route(
            "/users/batch-status",
            post(users::batch_update_user_status),
        )
        .route("/users/batch-delete", post(users::batch_delete_users))
        .route(
            "/users/consumption/stats_batch",
            post(users::get_consumption_stats_batch),
        )
        .route("/users/analytics", get(user_analytics::get_user_analytics))
        .route(
            "/users/analytics/model-customers",
            get(user_analytics::get_model_customers),
        )
        .route(
            "/users/analytics/arrears-users",
            get(user_analytics::get_daily_arrears_users),
        )
        .route(
            "/users/analytics/model-usage",
            get(user_model_usage::get_admin_model_usage),
        )
        .route(
            "/users/analytics/model-usage/search",
            get(user_model_usage::search_admin_users),
        )
        .route(
            "/users/contact-bind",
            get(users::get_contact_bind)
                .put(users::put_contact_bind)
                .delete(users::delete_contact_bind),
        )
        .route("/users/ipbot/health", get(users::get_ipbot_health))
        .route("/users/ipbot/batch", post(users::get_ipbot_health_batch))
        .route(
            "/users/{id}",
            get(users::get_user)
                .put(users::update_user)
                .delete(users::delete_user),
        )
        .route("/users/{id}/recharge", post(users::recharge_user))
        .route("/users/{id}/avatar", post(users::upload_user_avatar))
        .route(
            "/users/{id}/commission-preview",
            get(users::preview_commission_adjust),
        )
        .route(
            "/users/{id}/commission-ledger",
            get(users::list_user_commission_ledger),
        )
        .route("/users/{id}/impersonate", post(users::impersonate_user))
        .route("/users/{id}/reset-totp", post(users::reset_user_totp))
        .route("/users/{id}/level-logs", get(users::get_user_level_logs))
        .route("/users/{id}/type-logs", get(users::get_user_type_logs))
        .route("/users/{id}/status-logs", get(users::get_user_status_logs))
        .route(
            "/users/{id}/invoices",
            get(invoices::admin_get_user_invoices),
        )
        .route("/users/{id}/invoice-profile", get(invoices::admin_get_invoice_user_profile))
        .route(
            "/users/{id}/kyc",
            get(user_kyc::admin_get_user_kyc)
                .post(user_kyc::admin_create_user_kyc)
                .put(user_kyc::admin_upsert_user_kyc),
        )
        .route("/users/kyc/file", get(user_kyc::admin_preview_kyc_file))
        .route(
            "/users/{id}/kyc/{kyc_id}",
            put(user_kyc::admin_update_user_kyc_item).delete(user_kyc::admin_delete_user_kyc_item),
        )
        .route(
            "/users/{id}/kyc/{kyc_id}/default",
            post(user_kyc::admin_set_default_user_kyc),
        )
        .route(
            "/channels",
            get(channels::list_channels).post(channels::create_channel),
        )
        .route(
            "/channels/{id}",
            put(channels::update_channel).delete(channels::delete_channel),
        )
        .route("/channels/{id}/test", post(channels::test_channel))
        .route(
            "/channels/{id}/simulate-billing",
            post(channels::simulate_channel_billing),
        )
        .route(
            "/channels/{id}/meltdown",
            get(channels::get_meltdown_status),
        )
        .route(
            "/channels/{id}/meltdown/reset",
            post(channels::reset_meltdown),
        )
        .route(
            "/channels/{id}/meltdown/sub",
            post(channels::set_sub_meltdown),
        )
        .route("/channels/{id}/quota/reset", post(channels::reset_quota))
        .route(
            "/channel-categories",
            get(channel_categories::list_categories).post(channel_categories::create_category),
        )
        .route(
            "/channel-categories/{id}",
            put(channel_categories::update_category).delete(channel_categories::delete_category),
        )
        .route(
            "/channel-configs",
            get(channel_configs::list_channel_configs).post(channel_configs::create_channel_config),
        )
        .route(
            "/channel-configs/batch-import",
            post(channel_configs::batch_import_channel_configs),
        )
        .route(
            "/channel-configs/export-secrets",
            post(channel_configs::export_channel_config_secrets),
        )
        .route(
            "/channel-configs/providers",
            get(channel_configs::list_providers).post(channel_configs::create_provider),
        )
        .route(
            "/channel-configs/providers/{id}",
            put(channel_configs::update_provider).delete(channel_configs::delete_provider),
        )
        .route(
            "/channel-configs/upstream-groups",
            post(channel_configs::fetch_upstream_groups),
        )
        .route(
            "/channel-configs/volc-balance",
            post(channel_configs::query_volc_balance),
        )
        .route(
            "/channel-configs/{id}",
            put(channel_configs::update_channel_config)
                .delete(channel_configs::delete_channel_config),
        )
        .route(
            "/channel-configs/{id}/copy",
            post(channel_configs::copy_channel_config),
        )
        .route(
            "/channel-configs/{id}/quota/reset",
            post(channel_configs::reset_quota),
        )
        .route(
            "/channel-configs/{id}/sync-logs",
            get(channel_configs::list_sync_logs),
        )
        .route(
            "/channel-configs/{id}/sync-rate",
            post(channel_configs::trigger_sync_rate),
        )
        .route(
            "/models",
            get(models::list_models).post(models::create_model),
        )
        .route(
            "/models/library/{id}/publish",
            post(models::publish_library_model),
        )
        .route(
            "/models/library/{id}/copy",
            post(models::copy_library_model),
        )
        .route(
            "/models/library/{id}",
            put(models::update_library_model).delete(models::delete_library_model),
        )
        .route("/models/{id}/unlist", post(models::unlist_model))
        .route("/models/{id}/relist", post(models::relist_model))
        .route("/models/{id}/copy", post(models::copy_model))
        .route(
            "/models/{id}",
            put(models::update_model).delete(models::delete_model),
        )
        .route(
            "/model-providers",
            get(model_classifications::list_providers).post(model_classifications::create_provider),
        )
        .route(
            "/model-providers/{id}",
            put(model_classifications::update_provider)
                .delete(model_classifications::delete_provider),
        )
        .route(
            "/model-api-providers",
            get(model_classifications::list_api_providers)
                .post(model_classifications::create_api_provider),
        )
        .route(
            "/model-api-providers/{id}",
            put(model_classifications::update_api_provider)
                .delete(model_classifications::delete_api_provider),
        )
        .route(
            "/model-types",
            get(model_classifications::list_types).post(model_classifications::create_type),
        )
        .route(
            "/model-types/{id}",
            put(model_classifications::update_type).delete(model_classifications::delete_type),
        )
        .route(
            "/classifications/stats",
            get(model_classifications::get_classifications_stats),
        );

    #[cfg(plugin_redemptions)]
    {
        admin_routes = admin_routes
            .route(
                "/redemptions",
                get(plugins::redemptions::list_redemptions)
                    .post(plugins::redemptions::generate_redemptions),
            )
            .route(
                "/redemptions/groups",
                get(plugins::redemptions::list_redemption_groups)
                    .delete(plugins::redemptions::delete_redemption_group),
            )
            .route(
                "/redemptions/groups/remark",
                put(plugins::redemptions::update_redemption_group_remark),
            )
            .route(
                "/redemptions/{id}",
                delete(plugins::redemptions::delete_redemption),
            )
            .route(
                "/redemptions/{id}/status",
                put(plugins::redemptions::update_redemption_status),
            )
            .route(
                "/redemptions/{id}/refund-balance",
                post(plugins::redemptions::refund_redemption_balance),
            )
            .route(
                "/redemptions/{id}/revoke-space",
                post(plugins::redemptions::revoke_playground_space),
            )
            .route(
                "/redemptions/{id}/revoke-voucher",
                post(plugins::redemptions::revoke_model_voucher),
            );
    }

    admin_routes = admin_routes
        .route("/tokens/all", get(tokens::list_all_tokens))
        .route("/settings", post(settings::update_settings))
        .route("/settings/full", get(settings::get_settings))
        .route(
            "/settings/reveal-secret",
            post(settings::reveal_setting_secret),
        )
        .route(
            "/settings/payment-antom/sync",
            post(plugins::pay::sync_antom_methods),
        )
        .route(
            "/settings/payment-antom/catalog",
            get(plugins::pay::get_antom_catalog).post(plugins::pay::save_antom_selection),
        )
        .route(
            "/settings/payment-channels/{channel_id}/clear-faults",
            post(settings::clear_payment_channel_faults),
        )
        .route(
            "/settings/payment-channels/{channel_id}/dismiss-fault-alert",
            post(settings::dismiss_payment_channel_fault_alert),
        )
        .route("/settings/currency/fx", get(settings::get_currency_fx))
        .route(
            "/settings/currency/fx/refresh",
            post(settings::refresh_currency_fx),
        )
        .route(
            "/settings/usage-stats/sync",
            post(admin_stats_sync::trigger_stats_sync),
        )
        .route("/settings/database/verify", post(settings::verify_database))
        .route("/settings/database/info", get(settings::database_info))
        .route(
            "/settings/database/initialize",
            post(settings::initialize_database),
        )
        .route("/settings/database/backup", post(settings::backup_database))
        .route(
            "/settings/storage/test",
            post(settings::test_storage_connection),
        )
        .route(
            "/settings/storage/buckets",
            post(settings::list_storage_buckets),
        )
        .route("/settings/upload", post(settings::upload_settings_image))
        .route(
            "/settings/cron/trigger-maintenance",
            post(settings::trigger_maintenance),
        )
        .route("/settings/email/test", post(settings::test_email))
        .route("/settings/sms/test", post(settings::test_sms))
        .route(
            "/settings/notification/test",
            post(settings::test_low_balance_notification),
        )
        .route(
            "/user_levels",
            get(user_levels::list_user_levels).post(user_levels::create_user_level),
        )
        .route(
            "/user_levels/{id}",
            put(user_levels::update_user_level).delete(user_levels::delete_user_level),
        )
        .route(
            "/finance/invoices",
            get(invoices::admin_list_invoice_requests),
        )
        .route(
            "/finance/invoices/{id}",
            put(invoices::admin_update_invoice_request),
        );

    #[cfg(plugin_finance)]
    {
        admin_routes = admin_routes
            .route("/finance/orders", get(plugins::finance::list_orders))
            .route(
                "/finance/orders/batch-details",
                post(plugins::finance::admin_batch_order_channel_details),
            )
            .route(
                "/finance/orders/{out_trade_no}/query-remote",
                post(plugins::finance::admin_query_order_remote),
            )
            .route(
                "/finance/orders/{out_trade_no}/confirm-credit",
                post(plugins::finance::admin_confirm_order_credit),
            )
            .route(
                "/finance/orders/{out_trade_no}/mark-settled",
                post(plugins::finance::admin_mark_order_settled),
            )
            .route("/finance/recharges", get(plugins::finance::list_recharges))
            .route(
                "/finance/commissions",
                get(plugins::finance::list_commissions),
            )
            .route(
                "/finance/recharges/stats_batch",
                post(plugins::finance::get_wallet_stats_batch),
            )
            .route(
                "/finance/recharge_types",
                get(plugins::finance::list_recharge_types),
            )
            .route(
                "/finance/daily-stats",
                get(plugins::finance::get_daily_stats),
            );
        #[cfg(feature = "commercial_plugins")]
        {
            admin_routes = admin_routes.route(
                "/finance/purchase-orders",
                get(plugins::marketing_membership::list_purchase_orders),
            );
        }
        #[cfg(all(not(feature = "commercial_plugins"), plugin_redemptions))]
        {
            admin_routes = admin_routes.route(
                "/finance/purchase-orders",
                get(plugins::redemptions::list_purchase_orders_os),
            );
        }
    }

    #[cfg(all(feature = "commercial_plugins", plugin_pay, plugin_payment))]
    let admin_routes = admin_routes.merge(plugins::merchant_pay::admin_router());
    let mut admin_routes = admin_routes
        .merge(user_teams::admin_router())
        .route(
            "/admin_groups",
            get(admin_groups::list_admin_groups).post(admin_groups::create_admin_group),
        )
        .route(
            "/admin_groups/{id}",
            put(admin_groups::update_admin_group).delete(admin_groups::delete_admin_group),
        )
        .route(
            "/forward-rules",
            get(forward_rules::list_rules).post(forward_rules::create_rule),
        )
        .route(
            "/forward-rules/{id}",
            put(forward_rules::update_rule).delete(forward_rules::delete_rule),
        )
        .route(
            "/forward-rules/{id}/restore-default",
            post(forward_rules::restore_default_rule),
        )
        .route(
            "/billing-rules",
            get(billing_rules::list_rules).post(billing_rules::create_rule),
        )
        .route(
            "/billing-rules/{id}",
            put(billing_rules::update_rule).delete(billing_rules::delete_rule),
        )
        .route(
            "/billing-rules/{id}/restore-default",
            post(billing_rules::restore_default_rule),
        )
        .route(
            "/announcements",
            get(announcements::list_admin_announcements).post(announcements::create_announcement),
        )
        .route(
            "/announcements/{id}",
            put(announcements::update_announcement).delete(announcements::delete_announcement),
        )
        .route(
            "/token-marketing",
            get(token_marketing::list_admin_items).post(token_marketing::create_item),
        )
        .route(
            "/token-marketing/settings",
            put(token_marketing::update_settings),
        )
        .route(
            "/token-marketing/upload",
            post(token_marketing::upload_media)
                .layer(axum::extract::DefaultBodyLimit::max(100 * 1024 * 1024)),
        )
        .route(
            "/token-marketing/{id}",
            put(token_marketing::update_item).delete(token_marketing::delete_item),
        )
        .route("/system/about", get(settings::system_about))
        // 看板、引导、令牌与日志/任务管理端专属路由（经三道强制门禁物理隔离）
        .route("/dashboard", get(dashboard::admin_get_stats))
        .route(
            "/dashboard/models_30d",
            get(dashboard::admin_get_model_stats_30d),
        )
        .route("/metrics/live", get(metrics::admin_get_live_metrics))
        .route("/console/bootstrap", get(console::admin_get_bootstrap))
        .route(
            "/tokens",
            get(tokens::list_tokens).post(tokens::admin_create_token),
        )
        .route(
            "/tokens/{id}",
            put(tokens::admin_update_token).delete(tokens::admin_delete_token),
        )
        .route("/tokens/{id}/plain", post(tokens::admin_get_token_plain))
        .route("/tokens/secret-code", post(tokens::send_token_secret_code))
        .route("/tokens/{id}/reveal", post(tokens::reveal_token))
        .route("/tokens/{id}/reset-usage", post(tokens::admin_reset_token_usage))
        .route("/logs", get(logs::admin_list_logs))
        .route("/logs/export", get(logs::admin_export_logs))
        .route("/logs/{id}/detail", get(logs::admin_get_log_detail))
        .route("/task_logs", get(task_logs::admin_list_task_logs))
        .route("/task_logs/export", get(task_logs::admin_export_task_logs))
        .route(
            "/task_logs/{log_id}/sync",
            post(task_logs::admin_sync_task_log),
        )
        .route(
            "/task_logs/{log_id}/cancel",
            post(task_logs::admin_cancel_task_log),
        )
        .route(
            "/task_logs/{log_id}/terminate",
            post(task_logs::admin_terminate_task_log),
        )
        .nest("/plugins", plugins::admin_router())
        .nest("/plugins/docs-api", plugins::docs_api::router())
        .nest(
            "/plugins/site-advanced-api",
            plugins::site_advanced_api::admin_router(),
        )
        .nest(
            "/plugins/tkeapi_model_source",
            plugins::tkeapi_model_source::admin_router(),
        );

    #[cfg(feature = "commercial_plugins")]
    {
        admin_routes = admin_routes
            .nest("/plugins/pwa_app", plugins::pwa_app::admin_router())
            .nest("/merchant-center", plugins::merchant_center::admin_router().route_layer(axum_middleware::from_fn_with_state(state.clone(), plugins::merchant_center::recheck_admin_read)))
            .nest("/plugins/api_hosting", plugins::api_hosting::admin_router())
            .nest("/assets", plugins::assets::admin_router())
            .nest(
                "/playground-2026",
                plugins::playground_2026::admin_router(),
            )
            .nest("/plugins/mobile_app", plugins::mobile_app::admin_router())
            .nest(
                "/plugins/marketing_membership",
                plugins::marketing_membership::admin_router(),
            )
            .nest(
                "/plugins/support_tickets",
                plugins::support_tickets::admin_router(),
            )
            .nest(
                "/plugins/site-portal-pro",
                plugins::site_portal_pro::admin_router(),
            )
            .nest(
                "/plugins/volcengine_ark_monitor",
                plugins::volc_ark_monitor::admin_router(),
            )
            .nest(
                "/plugins/upstream_asset_relay",
                plugins::upstream_asset_relay::router(),
            )
            .nest(
                "/plugins/logs_archive",
                plugins::logs_archive::router(),
            )
            .nest(
                "/plugins/hub_connector",
                plugins::hub_connector::admin_router(),
            )
            .nest(
                "/plugins/kling_extension_apis",
                plugins::kling_extension_apis::admin_router(),
            )
            .nest(
                "/plugins/file_library",
                plugins::file_library::admin_router(),
            )
            .nest("/plugins/mcp", plugins::mcp_service::admin_router());
    }
    #[cfg(all(feature = "commercial_plugins", plugin_team_marketing))]
    {
        admin_routes = admin_routes.nest("/team-marketing", plugins::team_marketing::admin_router());
    }
    #[cfg(all(not(feature = "commercial_plugins"), plugin_redemptions))]
    {
        admin_routes = admin_routes.nest(
            "/plugins/marketing_membership",
            plugins::redemptions::opensource_membership_compat_admin_router(),
        );
    }
    #[cfg(all(feature = "commercial_plugins", plugin_marketing_games))]
    {
        admin_routes = admin_routes.nest(
            "/plugins/marketing_games",
            plugins::marketing_games::admin_router(),
        );
    }
    #[cfg(feature = "plugin_site_icons")]
    {
        admin_routes = admin_routes.nest("/plugins/site-icons", plugins::site_icons::admin_router());
    }
    #[cfg(feature = "plugin_site_portal")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/site-portal",
            plugins::site_portal::admin_router(),
        );
    }
    #[cfg(feature = "plugin_comfyui")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/comfyui_bridge",
            plugins::comfyui_bridge::router(),
        );
    }
    #[cfg(feature = "plugin_content_security")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/content_security",
            plugins::content_security::router(),
        );
    }
    #[cfg(feature = "plugin_volcengine_enhance")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/volcengine_enhance",
            plugins::volc_enhance::router(),
        );
    }
    #[cfg(feature = "plugin_tencent_enhance")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/tencent_enhance",
            plugins::tencent_enhance::router(),
        );
    }
    #[cfg(feature = "plugin_data_sync")]
    {
        admin_routes = admin_routes.nest("/plugins/data_sync", plugins::data_sync::router());
    }
    #[cfg(feature = "plugin_third_party_forward_rules")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/third_party_forward_rules",
            plugins::third_party_forward_rules::router(),
        );
    }
    #[cfg(feature = "plugin_third_party_storage")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/third_party_storage",
            plugins::third_party_storage::router(),
        );
    }
    #[cfg(feature = "commercial_plugins")]
    {
        admin_routes = admin_routes.nest(
            "/plugins/error_mapping",
            plugins::error_mapping::admin_router(),
        );
        admin_routes = admin_routes.nest(
            "/plugins/commercial_preset_models",
            plugins::commercial_preset_models::admin_router(),
        );
    }

    #[cfg(feature = "plugin_model_market_home")]
    let admin_routes = admin_routes.nest("/plugins/model_market_home", plugins::model_market_home::admin_router());
    let admin_v1_router = admin_routes
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            admin_write_middleware,
        ))
        .route_layer(axum_middleware::from_fn(admin_middleware))
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            auth_middleware,
        ))
        .with_state(state.clone());

    let mut management_routes: Router<Arc<AppState>> = Router::new()
        .route("/dashboard", get(dashboard::get_stats))
        .route("/dashboard/models_30d", get(dashboard::get_model_stats_30d))
        .route("/metrics/live", get(metrics::get_live_metrics))
        .route("/console/bootstrap", get(console::get_bootstrap))
        .route(
            "/tokens",
            get(tokens::list_tokens).post(tokens::create_token),
        )
        .route(
            "/tokens/{id}",
            put(tokens::update_token).delete(tokens::delete_token),
        )
        .route("/tokens/{id}/plain", post(tokens::get_token_plain))
        .route("/tokens/secret-code", post(tokens::send_token_secret_code))
        .route("/tokens/{id}/reveal", post(tokens::reveal_token))
        .route("/tokens/{id}/reset-usage", post(tokens::reset_token_usage))
        // 纯用户端日志接口（白名单入参/出参，无管理端分支）
        .route("/logs", get(logs::user_list_logs))
        .route("/logs/{id}/detail", get(logs::user_get_log_detail));

    #[cfg(feature = "commercial_plugins")]
    {
        management_routes = management_routes.merge(plugins::error_mapping::user_router());
    }

    #[cfg(plugin_redemptions)]
    {
        management_routes = management_routes
            .route(
                "/redemptions/redeem",
                post(plugins::redemptions::redeem_code),
            )
            .route(
                "/user/model-vouchers",
                get(plugins::redemptions::list_my_vouchers),
            );
    }

    management_routes = management_routes
        .route(
            "/user/profile",
            get(user::get_profile).put(user::update_profile),
        )
        .route(
            "/user/notification/bot/test",
            post(user::test_user_bot_notification),
        )
        .route(
            "/user/avatar",
            post(user::upload_avatar).delete(user::remove_avatar),
        )
        .route("/user/wallet", get(user::get_wallet_stats))
        .route("/user/recharge_records", get(user::list_recharge_records))
        .route("/user/invoices", get(invoices::get_user_invoices))
        .route(
            "/user/invoice_requests",
            get(invoices::list_user_invoice_requests).post(invoices::create_user_invoice_request),
        )
        .route(
            "/user/invoice_requests/{id}/cancel",
            post(invoices::cancel_user_invoice_request),
        )
        .route("/user/affiliate/transfer", post(user::transfer_commission))
        .route(
            "/user/affiliate/overview",
            get(user::get_affiliate_overview),
        )
        .route(
            "/user/bind/send-current-code",
            post(user::send_current_bind_code),
        )
        .route(
            "/user/bind/verify-current",
            post(user::verify_current_bind_code),
        )
        .route("/user/bind/mobile", post(user::bind_mobile))
        .route("/user/bind/email", post(user::bind_email))
        .route("/user/bind/oauth-state", get(user::bind_oauth_state))
        .route("/user/bind/wechat", get(user::bind_wechat))
        .route("/user/bind/google", get(user::bind_google))
        .route("/user/unbind/{bind_type}", post(user::unbind_third_party))
        .route("/user/totp/setup", post(user::totp_setup))
        .route("/user/totp/enable", post(user::totp_enable))
        .route("/user/totp/status", post(user::totp_toggle_status))
        .route("/user/totp/disable", post(user::totp_disable))
        .route(
            "/user/totp/backup-codes/regenerate",
            post(user::totp_regenerate_backup_codes),
        )
        .route(
            "/user/kyc",
            get(user_kyc::get_my_kyc).put(user_kyc::submit_my_kyc),
        )
        .route("/user/kyc/list", get(user_kyc::get_my_kyc_list))
        .route(
            "/user/kyc/{kyc_id}/default",
            post(user_kyc::user_set_default_kyc),
        )
        .route("/user/kyc/upload", post(user_kyc::upload_kyc_document))
        .route("/user/kyc/file", get(user_kyc::preview_kyc_file))
        // 纯用户端任务列表接口（白名单入参/出参，无管理端分支）
        .route("/task_logs", get(task_logs::user_list_task_logs))
        .route(
            "/task_logs/{log_id}/sync",
            post(task_logs::user_sync_task_log),
        )
        .route(
            "/task_logs/{log_id}/cancel",
            post(task_logs::user_cancel_task_log),
        )
        .merge(user_teams::router());

    #[cfg(all(plugin_pay, plugin_payment))]
    {
        #[cfg(feature = "commercial_plugins")]
        {
            management_routes = management_routes
                .nest("/merchant-pay", plugins::merchant_pay::user_router())
                .route("/finance/pay/artsapi/channels", get(plugins::merchant_pay::merchant::wallet_channels))
                .route("/finance/pay/artsapi/{no}", get(plugins::merchant_pay::merchant::user_order).post(plugins::merchant_pay::merchant::resume_order));
        }
        management_routes = management_routes
            .route("/finance/pay/create", post(plugins::pay::create_order))
            .route(
                "/finance/pay/antom/methods",
                get(plugins::pay::list_antom_methods),
            )
            .route(
                "/finance/pay/status/{out_trade_no}",
                get(plugins::pay::check_status),
            );
    }

    management_routes = management_routes
        .nest("/plugins", plugins::user_router())
        .nest("/playground", plugins::playground::router())
        .nest(
            "/plugins/site-advanced-api",
            plugins::site_advanced_api::user_router(),
        );

    #[cfg(feature = "commercial_plugins")]
    {
        management_routes = management_routes
            .nest("/merchant-center", plugins::merchant_center::user_router())
            .nest("/plugins/api_hosting", plugins::api_hosting::user_router())
            .nest("/assets", plugins::assets::user_router())
            .nest("/playground-2026", plugins::playground_2026::router())
            .nest("/plugins/mobile_app", plugins::mobile_app::user_router())
            .nest(
                "/plugins/marketing_membership",
                plugins::marketing_membership::user_router(),
            )
            .nest(
                "/plugins/support_tickets",
                plugins::support_tickets::user_router(),
            )
            .nest(
                "/plugins/volcengine_ark_monitor",
                plugins::volc_ark_monitor::user_router(),
            )
            .nest(
                "/plugins/kling_extension_apis",
                plugins::kling_extension_apis::user_router(),
            )
            .nest(
                "/plugins/file_library",
                plugins::file_library::user_router(),
            )
            .nest("/plugins/mcp", plugins::mcp_service::user_router());
    }
    #[cfg(all(feature = "commercial_plugins", plugin_team_marketing))]
    {
        management_routes =
            management_routes.nest("/team-marketing", plugins::team_marketing::user_router());
    }
    #[cfg(all(not(feature = "commercial_plugins"), plugin_redemptions))]
    {
        management_routes = management_routes.nest(
            "/plugins/marketing_membership",
            plugins::redemptions::opensource_membership_compat_user_router(),
        );
    }
    #[cfg(all(feature = "commercial_plugins", plugin_marketing_games))]
    {
        management_routes = management_routes.nest(
            "/plugins/marketing_games",
            plugins::marketing_games::user_router(),
        );
    }
    #[cfg(feature = "plugin_site_icons")]
    {
        management_routes =
            management_routes.nest("/plugins/site-icons", plugins::site_icons::user_router());
    }

    let management_routes = management_routes.route_layer(axum_middleware::from_fn_with_state(
        state.clone(),
        auth_middleware,
    ));

    let mut payment_public_routes: Router<Arc<AppState>> = Router::new();
    #[cfg(all(plugin_pay, plugin_payment))]
    {
        #[cfg(feature = "commercial_plugins")]
        {
            payment_public_routes = payment_public_routes
                .nest("/finance/pay/notify", plugins::merchant_pay::callbacks());
        }
        payment_public_routes = payment_public_routes
            .route(
                "/finance/pay/notify/wechat",
                post(plugins::pay::wechat_notify),
            )
            .route(
                "/finance/pay/notify/alipay",
                post(plugins::pay::alipay_notify),
            )
            .route(
                "/finance/pay/notify/stripe",
                post(plugins::pay::stripe_notify),
            )
            .route(
                "/finance/pay/notify/infini",
                post(plugins::pay::infini_notify),
            )
            .route(
                "/finance/pay/notify/anyway",
                post(plugins::pay::anyway_notify),
            )
            .route(
                "/finance/pay/notify/hyperbc",
                post(plugins::pay::hyperbc_notify),
            )
            .route(
                "/finance/pay/notify/allinpay",
                post(plugins::pay::allinpay_notify),
            )
            .route(
                "/finance/pay/notify/lakala",
                post(plugins::pay::lakala_notify),
            )
            .route(
                "/finance/pay/notify/antom",
                post(plugins::pay::antom_notify),
            );
    }

    let payment_public_routes = payment_public_routes.with_state(state.clone());

    // 2. Auth APIs & Public Configs (Public)
    let auth_routes: Router<Arc<AppState>> = Router::new()
        .route("/login", post(auth::login))
        .route("/login/totp", post(auth::login_totp))
        .route("/init-status", get(auth::admin_init_status))
        .route("/exchange-login-code", post(auth::exchange_login_code))
        .route("/register", post(auth::register))
        .route("/invite-config", get(auth::get_invite_reg_config))
        .route("/send-code", post(auth::send_code))
        .route("/send-sms-code", post(auth::send_sms_code))
        .route("/register-email", post(auth::register_email))
        .route("/register-mobile", post(auth::register_mobile))
        .route("/reset-password", post(auth::reset_password))
        .route("/oauth/state", get(auth::oauth_state))
        .route("/oauth/wechat", get(auth::oauth_wechat))
        .route("/oauth/wechat/callback", get(auth::oauth_wechat_callback))
        .route("/oauth/google", get(auth::oauth_google))
        .route("/oauth/google/callback", get(auth::oauth_google_callback))
        .with_state(state.clone());

    let admin_auth_routes: Router<Arc<AppState>> = Router::new()
        .route("/login", post(auth::admin_login))
        .route("/login/totp", post(auth::admin_login_totp))
        .route("/init", post(auth::init_admin))
        .with_state(state.clone());

    // 基础设施与三方回调：卡池模式下仍必须保持畅通（含公开设置、支付/厂商回调、同步与风控、OAuth 绑定回调）
    let mut public_v1_always_routes: Router<Arc<AppState>> = Router::new()
        .route("/settings", get(settings::get_public_settings))
        // OAuth 绑定回调（浏览器重定向，无 JWT，通过 state 参数识别用户）
        .route(
            "/user/bind/wechat/callback",
            get(user::bind_wechat_callback),
        )
        .route(
            "/user/bind/google/callback",
            get(user::bind_google_callback),
        )
        // 厂商任务回调（无 JWT；上游推送后结案并回传客户端原 callback_url）
        .route(
            "/relay/vendor-callback/{id}",
            post(crate::relay::vendor_callback::vendor_callback),
        )
        .merge(payment_public_routes);
    #[cfg(feature = "plugin_data_sync")]
    {
        public_v1_always_routes =
            public_v1_always_routes.nest("/plugins/data_sync", plugins::data_sync::public_router());
    }
    #[cfg(feature = "commercial_plugins")]
    {
        public_v1_always_routes =
            public_v1_always_routes.merge(plugins::hub_connector::public_router());
    }
    #[cfg(feature = "plugin_content_security")]
    {
        public_v1_always_routes = public_v1_always_routes.nest(
            "/plugins/content_security",
            plugins::content_security::public_router(),
        );
    }

    // 用户端公开内容 API：卡池模式下匿名访问统一返回 404，仅放行已验活管理员及后台代入会话
    let mut public_v1_user_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/announcements/public",
            get(announcements::get_public_announcements).layer(axum_middleware::from_fn_with_state(
                state.clone(),
                crate::middleware::optional_auth_middleware,
            )),
        )
        .route(
            "/token-marketing/public",
            get(token_marketing::list_public_items),
        )
        .route("/plugins/active", get(plugins::get_active_plugins_public))
        .merge(user_teams::public_router())
        .route(
            "/plugins/docs-api/public/tree",
            get(plugins::docs_api::list_docs_public),
        )
        .route(
            "/plugins/docs-api/public/docs/{id}",
            get(plugins::docs_api::get_doc_detail_public),
        )
        // 公版音色目录（静态零拷贝 + 24h 强缓存；创作中心、管理端与 API 文档站共享）
        .route(
            "/voice-catalogs",
            get(plugins::manager::voice_library::get_voice_catalogs_public),
        );
    {
        public_v1_user_routes = public_v1_user_routes
            .route("/marketplace/public", get(plugins::get_marketplace_public))
            .route(
                "/marketplace/public/price-history",
                get(plugins::get_marketplace_price_history_public),
            )
            .route(
                "/marketplace/public/availability",
                get(plugins::get_marketplace_availability_public),
            )
            .route(
                "/marketplace/public/availability/detail",
                get(plugins::get_marketplace_availability_detail_public),
            );
    }
    #[cfg(feature = "plugin_model_market_home")]
    {
        public_v1_user_routes = public_v1_user_routes.nest(
            "/model-market-home",
            plugins::model_market_home::public_router(),
        );
    }
    #[cfg(feature = "commercial_plugins")]
    {
        public_v1_user_routes = public_v1_user_routes.nest("/merchant-center", plugins::merchant_center::public_router());
        let portal_public_api = Router::new()
            .route(
                "/plugins/site-portal-pro/public/tree",
                get(plugins::site_portal_pro_docs::list_docs_public),
            )
            .route(
                "/plugins/site-portal-pro/public/docs/categories",
                get(plugins::site_portal_pro_docs::list_categories_public),
            )
            .route(
                "/plugins/site-portal-pro/public/docs/{id}",
                get(plugins::site_portal_pro_docs::get_doc_detail_public),
            )
            .route(
                "/plugins/site-portal-pro/public/articles",
                get(plugins::site_portal_pro_articles::list_articles_public),
            )
            .route(
                "/plugins/site-portal-pro/public/articles/categories",
                get(plugins::site_portal_pro_articles::list_categories_public),
            )
            .route(
                "/plugins/site-portal-pro/public/articles/{id}",
                get(plugins::site_portal_pro_articles::get_article_detail_public),
            )
            .layer(axum_middleware::from_fn_with_state(state.clone(), plugins::merchant_center::brand::guard_platform_api));
        public_v1_user_routes = public_v1_user_routes.merge(portal_public_api);
    }
    #[cfg(feature = "commercial_plugins")]
    #[cfg(plugin_team_marketing)]
    {
        public_v1_user_routes = public_v1_user_routes
            .route(
                "/team-marketing/theme-promos/public/{slug}",
                get(plugins::team_marketing::theme_promo::get_theme_promo_public),
            )
            .route(
                "/team-marketing/link-clicks",
                post(plugins::team_marketing::link_click::record_link_click),
            );
    }
    #[cfg(feature = "commercial_plugins")]
    {
        public_v1_user_routes =
            public_v1_user_routes.nest("/plugins/mobile_app", plugins::mobile_app::public_router());
    }
    #[cfg(all(feature = "commercial_plugins", plugin_marketing_games))]
    {
        public_v1_user_routes = public_v1_user_routes.nest(
            "/plugins/marketing_games",
            plugins::marketing_games::public_router(),
        );
    }
    #[cfg(feature = "commercial_plugins")]
    {
        public_v1_user_routes =
            public_v1_user_routes.nest("/plugins/pwa_app", plugins::pwa_app::public_router());
    }
    public_v1_user_routes = public_v1_user_routes.route_layer(axum_middleware::from_fn_with_state(
        state.clone(),
        crate::middleware::guard_card_pool_public_api,
    ));
    let public_v1_routes = public_v1_always_routes
        .merge(public_v1_user_routes)
        .with_state(state.clone());

    // 3. Relay APIs (OpenAI Compatible + 可灵原生)
    //    统一挂载在 /v1 前缀下，路由定义为相对路径
    let relay_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/chat/completions",
            post(crate::relay::chat::chat_completions),
        )
        .route("/messages", post(crate::relay::chat::chat_completions))
        .route("/responses", post(crate::relay::chat::responses_create))
        .route(
            "/images/generations",
            post(crate::relay::image::image_generations),
        )
        .route(
            "/images/edits",
            post(crate::relay::image::image_generations),
        )
        .route(
            "/video/generations",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/video/generations/{task_id}",
            get(crate::relay::task::task_status).delete(crate::relay::task::task_cancel),
        )
        // OpenAI Videos 兼容入口（与 /video/generations 同逻辑；对外文档仍以后者为准）
        .route("/videos", post(crate::relay::video::video_generations))
        .route(
            "/videos/{task_id}",
            get(crate::relay::task::task_status).delete(crate::relay::task::task_cancel),
        )
        .route(
            "/videos/generations",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/videos/generations/{task_id}",
            get(crate::relay::task::task_status).delete(crate::relay::task::task_cancel),
        )
        .route(
            "/3d/generations",
            post(crate::relay::threed::threed_generations),
        )
        .route(
            "/3d/generations/{task_id}",
            get(crate::relay::task::task_status).delete(crate::relay::task::task_cancel),
        )
        .route(
            "/tasks/{task_id}",
            get(crate::relay::task::task_status).delete(crate::relay::task::task_cancel),
        )
        // ArkLin DetailX 视频超清修复官方原生路径
        .route("/generate", post(crate::relay::video::video_generations))
        .route(
            "/task/{task_id}",
            get(crate::relay::task::task_status).delete(crate::relay::task::task_cancel),
        )
        // 可灵 AI 原生图片路径
        .route(
            "/images/omni-image",
            post(crate::relay::image::image_generations),
        )
        .route(
            "/images/multi-image2image",
            post(crate::relay::image::image_generations),
        )
        .route(
            "/images/omni-image/{task_id}",
            get(crate::relay::task::task_status),
        )
        .route(
            "/images/multi-image2image/{task_id}",
            get(crate::relay::task::task_status),
        )
        .route(
            "/images/generations/{task_id}",
            get(crate::relay::task::task_status),
        )
        // 腾讯云 TokenHub 混元生图官方原生路径
        .route(
            "/wand/hunyuan-image/v3-generation",
            post(crate::relay::image::image_generations),
        )
        .route(
            "/wand/hunyuan-image/v35-generation",
            post(crate::relay::image::image_generations),
        )
        // 当前令牌实时配额、自身配置与自身调用日志查询（严禁暴露主账户钱包资产）
        .route("/balance", get(crate::relay::balance::token_balance))
        .route("/logs", get(crate::relay::balance::token_logs))
        .route("/task_logs", get(crate::relay::balance::token_task_logs))
        // 语音合成
        .route("/audio/speech", post(crate::relay::audio::audio_speech))
        // 文本/多模态向量化 (OpenAI 兼容)
        .route("/embeddings", post(crate::relay::generic::generic_relay))
        // 模型列表
        .route("/models", get(crate::relay::model_list::list_models))
        // 火山视频转素材ID：渠道专属素材开放端点 (/v1/plugin/{rid}/assets?Action=...)
        .route(
            "/plugin/{rid}/assets",
            post(crate::relay::native::upstream_asset_proxy),
        )
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    // 4. 阿里百炼 DashScope Native Relay (绝对路径，直接 merge)
    let dashscope_native_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/api/v1/services/aigc/video-generation/video-synthesis",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/api/v1/services/aigc/multimodal-generation/generation",
            post(crate::relay::native::dashscope_multimodal_generation),
        )
        .route(
            "/api/v1/tasks/{task_id}",
            get(crate::relay::task::task_status),
        )
        // 阿里百炼 DashScope 文本向量（OpenAI 兼容模式）
        .route(
            "/compatible-mode/v1/embeddings",
            post(crate::relay::generic::generic_relay),
        )
        // 阿里百炼 DashScope 排序（兼容模式，qwen3-rerank）
        .route(
            "/compatible-api/v1/reranks",
            post(crate::relay::generic::generic_relay),
        )
        // 阿里百炼 DashScope 排序（原生模式，gte-rerank-v2）
        .route(
            "/api/v1/services/rerank/text-rerank/text-rerank",
            post(crate::relay::generic::generic_relay),
        )
        // 阿里百炼 DashScope 语音合成与音频生成（Qwen-Audio-3.1-TTS）
        .route(
            "/api/v1/services/audio/tts/SpeechSynthesizer",
            post(crate::relay::audio::audio_speech),
        )
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    // 5. Google Gemini Native Relay (supports ?key=, x-goog-api-key, and Bearer auth)
    //    同步挂载 OpenAI / Anthropic / Gemini 单模型 GET 查询端点（避免与 POST model_action 路径冲突）
    let google_native_routes: Router<Arc<AppState>> = Router::new()
        .route("/v1beta/models", get(crate::relay::model_list::list_models))
        .route(
            "/v1/models/{model_action}",
            get(crate::relay::model_list::get_model)
                .post(crate::relay::native::gemini_native_relay),
        )
        .route(
            "/v1beta/models/{model_action}",
            get(crate::relay::model_list::get_model)
                .post(crate::relay::native::gemini_native_relay),
        )
        .route(
            "/v1/interactions",
            post(crate::relay::native::gemini_interactions_relay),
        )
        .route(
            "/v1beta/interactions",
            post(crate::relay::native::gemini_interactions_relay),
        )
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    // 6.5 MiniMax Native Relay（含 Anthropic 兼容 Messages 与模型列表/详情查询）
    let minimax_native_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/anthropic/v1/messages",
            post(crate::relay::chat::chat_completions),
        )
        .route(
            "/anthropic/v1/models",
            get(crate::relay::model_list::list_models),
        )
        .route(
            "/anthropic/v1/models/{model_id}",
            get(crate::relay::model_list::get_model),
        )
        .route(
            "/v2/video_generation",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/v2/query/video_generation/{task_id}",
            get(crate::relay::task::task_status),
        )
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    // 6. Volcengine Native Relay (火山方舟原生路径)
    let volcengine_native_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/api/v3/chat/completions",
            post(crate::relay::chat::chat_completions),
        )
        .route(
            "/api/v3/responses",
            post(crate::relay::chat::responses_create),
        )
        .route(
            "/api/compatible/v1/messages",
            post(crate::relay::chat::chat_completions),
        )
        .route(
            "/api/compatible/v1/models",
            get(crate::relay::model_list::list_models),
        )
        .route(
            "/api/compatible/v1/models/{model_id}",
            get(crate::relay::model_list::get_model),
        )
        // 火山方舟原生音频生成 1.5（Seed Audio 1.5 同步生成，区别于视频 /tasks 异步任务）
        .route(
            "/api/v3/contents/generations",
            post(crate::relay::audio::audio_speech),
        )
        .route(
            "/api/v3/contents/generations/tasks",
            post(crate::relay::native::volcengine_content_tasks)
                .get(crate::relay::native::volcengine_task_list),
        )
        .route(
            "/api/v3/contents/generations/tasks/{task_id}",
            get(crate::relay::task::task_status)
                .delete(crate::relay::native::volcengine_task_cancel),
        )
        .route(
            "/api/v3/images/generations",
            post(crate::relay::image::image_generations),
        )
        // 火山方舟原生语音合成与音频生成路由（SSE / HTTP Chunked / 音频生成 create）
        .route(
            "/api/v3/tts/unidirectional/sse",
            post(crate::relay::audio::audio_speech),
        )
        .route(
            "/api/v3/tts/unidirectional",
            post(crate::relay::audio::audio_speech),
        )
        .route(
            "/api/v3/tts/create",
            post(crate::relay::audio::audio_speech),
        )
        // 火山豆包语音合成 3.0 单向流式原生路由（JSONL）
        .route(
            "/api/v3/text-to-speech/{voice_id}/streaming",
            post(crate::relay::audio::audio_speech),
        )
        // 火山方舟原生多模态向量化路由
        .route(
            "/api/v3/embeddings/multimodal",
            post(crate::relay::generic::generic_relay),
        )
        // 模型列表与单模型详情
        .route("/api/v3/models", get(crate::relay::model_list::list_models))
        .route(
            "/api/v3/models/{model_id}",
            get(crate::relay::model_list::get_model),
        )
        .route("/api", post(crate::relay::native::ark_asset_proxy))
        .route("/api/", post(crate::relay::native::ark_asset_proxy))
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    // 6.6 Kling Native Relay（可灵 3.0 / Omni 官方原生路径，动态模型 ID）
    let kling_native_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/text-to-video/{model_id}",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/image-to-video/{model_id}",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/omni-video/{model_id}",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/draft-to-video/{model_id}",
            post(crate::relay::video::video_generations),
        )
        .route("/tasks", get(crate::relay::task::kling_tasks_query))
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    // 6.7 Vidu Native Relay（Vidu 官方原生端点）
    let vidu_native_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/ent/v2/text2video",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/ent/v2/img2video",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/ent/v2/start-end2video",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/ent/v2/reference2video",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/ent/v2/tasks/{task_id}/creations",
            get(crate::relay::task::task_status),
        )
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    // 6.8 MAGI-2 Native & Ark-Compatible Relay（Sand.ai 官方原生与 Ark 兼容端点）
    let magi_native_routes: Router<Arc<AppState>> = Router::new()
        .route(
            "/v2/generations",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/v2/generations/{task_id}",
            get(crate::relay::task::task_status),
        )
        .route(
            "/compatible/ark/api/v3/contents/generations/tasks",
            post(crate::relay::video::video_generations),
        )
        .route(
            "/compatible/ark/api/v3/contents/generations/tasks/{task_id}",
            get(crate::relay::task::task_status),
        )
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut))]
    let mut public_router = Router::new()
        .route("/api/health", get(|| async { "OK" }))
        .route(
            "/favicon.ico",
            get(settings::site_favicon).head(settings::site_favicon),
        )
        .route(
            "/favicon.svg",
            get(settings::site_favicon).head(settings::site_favicon),
        );
    #[cfg(feature = "commercial_plugins")]
    {
        public_router = public_router.route(
            "/manifest.webmanifest",
            get(plugins::pwa_app::site_manifest)
                .head(plugins::pwa_app::site_manifest)
                .layer(axum_middleware::from_fn_with_state(
                    state.clone(),
                    crate::middleware::guard_card_pool_public,
                )),
        );
    }

    // 火山 MediaKit 工具入口：仅插件编译时由插件自身装配并挂载至 `/api/v1`
    #[cfg(feature = "plugin_volcengine_enhance")]
    let tools_routes = plugins::volc_enhance::public_router()
        .route_layer(axum_middleware::from_fn_with_state(
            state.clone(),
            api_key_middleware,
        ))
        .with_state(state.clone());

    let seo_routes = Router::new()
        .route("/docs", get(plugins::docs_api::seo::docs_entry_root))
        .route("/docs.md", get(plugins::docs_api::seo::docs_entry_root_md))
        .route("/docs/{*rest}", get(plugins::docs_api::seo::docs_entry_rest))
        .route(
            "/models",
            get(plugins::manager::marketplace_seo::marketplace_entry_root),
        )
        .route(
            "/models.md",
            get(plugins::manager::marketplace_seo::marketplace_entry_root_md),
        )
        .route(
            "/models/{*rest}",
            get(plugins::manager::marketplace_seo::marketplace_entry_rest),
        )
        .route(
            "/sitemap.xml",
            get(plugins::docs_api::seo::unified_sitemap_xml),
        )
        .route(
            "/portal-sitemap.xml",
            get(plugins::docs_api::seo::unified_sitemap_xml),
        )
        .route(
            "/robots.txt",
            get(plugins::docs_api::seo::unified_robots_txt),
        )
        .route(
            "/portal-robots.txt",
            get(plugins::docs_api::seo::unified_robots_txt),
        )
        .route("/llms.txt", get(plugins::docs_api::seo::unified_llms_txt))
        .route(
            "/llms-full.txt",
            get(plugins::docs_api::seo::unified_llms_full_txt),
        );
    #[cfg(feature = "commercial_plugins")]
    let seo_routes = seo_routes.route_layer(axum_middleware::from_fn_with_state(
        state.clone(), plugins::merchant_center::brand::guard_portal,
    ));
    let seo_routes = seo_routes.route_layer(axum_middleware::from_fn_with_state(
        state.clone(),
        crate::middleware::guard_card_pool_public,
    ));
    let app = Router::new().merge(public_router).merge(seo_routes);
    #[cfg(all(feature = "plugin_site_portal", feature = "commercial_plugins"))]
    let app = app.merge(
        Router::new().nest("/home", plugins::site_portal::portal_pages_router())
            .layer(axum_middleware::from_fn_with_state(state.clone(), plugins::merchant_center::brand::guard_portal))
            .layer(axum_middleware::from_fn_with_state(state.clone(), crate::middleware::guard_card_pool_public))
    );
    #[cfg(all(feature = "plugin_site_portal", not(feature = "commercial_plugins")))]
    let app = app.merge(
        Router::new()
            .nest("/home", plugins::site_portal::portal_pages_router())
            .layer(axum_middleware::from_fn_with_state(
                state.clone(),
                crate::middleware::guard_card_pool_public,
            )),
    );
    #[cfg(not(feature = "plugin_site_portal"))]
    let app = app.merge(
        Router::new()
            .route(
                "/home/models",
                get(plugins::manager::marketplace_seo::redirect_legacy_models_root),
            )
            .route(
                "/home/models/{*rest}",
                get(plugins::manager::marketplace_seo::redirect_legacy_models_rest),
            )
            .layer(axum_middleware::from_fn_with_state(
                state.clone(),
                crate::middleware::guard_card_pool_public,
            )),
    );
    #[cfg(feature = "commercial_plugins")]
    let merchant_guarded_portal = Router::new()
        .nest("/home-pro", plugins::site_portal_pro::portal_pages_router())
        .route("/portal-root", get(plugins::site_portal_pro::portal_root))
        .route("/portal-about", get(plugins::site_portal_pro::portal_about))
        .route(
            "/portal-contact",
            get(plugins::site_portal_pro::portal_contact),
        )
        .route(
            "/portal-published",
            get(plugins::site_portal_pro::portal_published),
        )
        .route(
            "/portal-lang/{*rest}",
            get(plugins::site_portal_pro::portal_lang_page),
        )
        .route(
            "/portal-devdocs",
            get(plugins::site_portal_pro::static_docs::portal_devdocs),
        )
        .route(
            "/portal-devdocs/{*rest}",
            get(plugins::site_portal_pro::static_docs::portal_devdocs_rest),
        )
        .route(
            "/portal-blog",
            get(plugins::site_portal_pro::portal_blog),
        )
        .route(
            "/portal-blog/{*rest}",
            get(plugins::site_portal_pro::portal_blog_rest),
        )
        .route(
            "/portal-md/{page}",
            get(plugins::site_portal_pro::portal_md),
        )
        .route_layer(axum_middleware::from_fn_with_state(state.clone(), plugins::merchant_center::brand::guard_portal))
        .route_layer(axum_middleware::from_fn_with_state(state.clone(), crate::middleware::guard_card_pool_public));
    #[cfg(feature = "commercial_plugins")]
    let app = app.merge(merchant_guarded_portal);
    #[cfg(not(feature = "commercial_plugins"))]
    let app = app
        .route("/portal-root", get(|| async { StatusCode::IM_A_TEAPOT }))
        .route("/portal-about", get(|| async { StatusCode::IM_A_TEAPOT }))
        .route("/portal-contact", get(|| async { StatusCode::IM_A_TEAPOT }))
        .route(
            "/portal-lang/{*rest}",
            get(|| async { StatusCode::IM_A_TEAPOT }),
        )
        .route("/portal-devdocs", get(|| async { StatusCode::IM_A_TEAPOT }))
        .route(
            "/portal-devdocs/{*rest}",
            get(|| async { StatusCode::IM_A_TEAPOT }),
        )
        .route("/portal-blog", get(|| async { StatusCode::IM_A_TEAPOT }))
        .route(
            "/portal-blog/{*rest}",
            get(|| async { StatusCode::IM_A_TEAPOT }),
        )
        .route("/portal-md/{page}", get(|| async { StatusCode::IM_A_TEAPOT }));
    #[cfg(all(feature = "commercial_plugins", plugin_pay, plugin_payment))]
    let app = app.nest("/api/open/v1/pay", plugins::merchant_pay::public_router());
    let app = app.merge(
        Router::new()
            .nest("/legal", legal::legal_pages_router())
            .layer(axum_middleware::from_fn_with_state(
                state.clone(),
                crate::middleware::guard_card_pool_public,
            )),
    );
    let admin_prefix = crate::config::INTERNAL_ADMIN_API_PREFIX;
    // 登录、二次验证和初始化也必须经过域名检查，业务路由仍单独执行管理员鉴权。
    let admin_v1_router = admin_v1_router.nest("/auth", admin_auth_routes);
    #[cfg(feature = "commercial_plugins")]
    let admin_v1_router = admin_v1_router.route_layer(axum_middleware::from_fn_with_state(
        state.clone(), plugins::merchant_center::brand::guard_platform_api,
    ));
    let app = app
        .nest("/api/v1/auth", auth_routes)
        .nest("/api/v1", public_v1_routes)
        .nest("/api/v1", management_routes)
        .nest(admin_prefix, admin_v1_router);
    #[cfg(feature = "commercial_plugins")]
    let app = {
        let mcp_page = plugins::mcp_service::page_router()
            .route_layer(axum_middleware::from_fn_with_state(
                state.clone(),
                crate::middleware::guard_card_pool_public,
            ))
            .with_state(state.clone());
        let mcp_oauth = plugins::mcp_service::oauth::router().with_state(state.clone());
        let mcp_api = plugins::mcp_service::authed_router()
            .route_layer(axum_middleware::from_fn_with_state(
                state.clone(),
                api_key_middleware,
            ))
            .with_state(state.clone());
        app.merge(mcp_page).merge(mcp_oauth).merge(mcp_api)
    };

    // 1. 控制台与站点后台路由：生产环境严格受控于 CORS_ORIGINS 白名单（未设置时默认拒绝跨域）
    let console_app = app
        .with_state(state.clone())
        .layer(build_console_cors_layer());

    // 2. 开放中继路由（100% 由 api_key_middleware 鉴权，无 Cookie/控制台会话）：允许第三方 Web 客户端跨域直连
    let site_advanced_open_routes = plugins::site_advanced_api::open_router().route_layer(
        axum_middleware::from_fn_with_state(
            state.clone(),
            plugins::site_advanced_api::account_api_key_middleware,
        ),
    );
    let relay_open_app = Router::new()
        .nest("/v1", relay_routes)
        .nest("/api/open/v1", site_advanced_open_routes)
        .merge(dashscope_native_routes)
        .merge(google_native_routes)
        .merge(minimax_native_routes)
        .merge(volcengine_native_routes)
        .merge(kling_native_routes)
        .merge(vidu_native_routes)
        .merge(magi_native_routes);
    #[cfg(feature = "commercial_plugins")]
    let relay_open_app = relay_open_app.merge(
        plugins::kling_extension_apis::public_router()
            .route_layer(axum_middleware::from_fn_with_state(
                state.clone(),
                api_key_middleware,
            ))
            .route_layer(axum_middleware::from_fn_with_state(
                (state.clone(), plugins::kling_extension_apis::PLUGIN),
                plugins::plugin_route_gate,
            )),
    );
    #[cfg(feature = "commercial_plugins")]
    let relay_open_app = relay_open_app.merge(
        plugins::file_library::public_router()
            .route_layer(axum_middleware::from_fn_with_state(
                state.clone(),
                api_key_middleware,
            ))
            .route_layer(axum_middleware::from_fn_with_state(
                (state.clone(), plugins::file_library::PLUGIN),
                plugins::plugin_route_gate,
            )),
    );
    #[cfg(feature = "plugin_volcengine_enhance")]
    let relay_open_app = relay_open_app.nest("/api/v1", tools_routes);
    let relay_open_app = relay_open_app
        .with_state(state.clone())
        .layer(build_open_relay_cors_layer());

    let app = console_app
        .merge(relay_open_app)
        .layer(axum::extract::DefaultBodyLimit::max(50 * 1024 * 1024));
    // 集成测试直接挂载 build_router，复用生产入口在路由匹配前执行的前缀转换。
    #[cfg(test)]
    let app = Router::new().fallback_service(tower::Layer::layer(&admin_api_prefix_layer(state), app));
    app
}

pub(crate) fn admin_api_prefix_layer(
    state: Arc<AppState>,
) -> tower::util::MapRequestLayer<impl Fn(axum::extract::Request) -> axum::extract::Request + Clone> {
    tower::util::MapRequestLayer::new(move |req: axum::extract::Request| {
        if !req.uri().path().starts_with("/api/_") {
            return req;
        }
        rewrite_admin_api_uri(req, &state.current_admin_api_prefix())
    })
}

/// 同步重写管理端 API 外部随机前缀为固定内部哨兵前缀（仅由外层 `/api/_*` 短路后调用）
pub(crate) fn rewrite_admin_api_uri<B>(
    mut req: axum::http::Request<B>,
    active_prefix: &str,
) -> axum::http::Request<B> {
    let path = req.uri().path();
    let internal = crate::config::INTERNAL_ADMIN_API_PREFIX;
    if path
        .strip_prefix(internal)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    {
        // 封死外部直调内部哨兵路径，交由 Router 返回带 CORS 头的空体 404
        *req.uri_mut() = axum::http::Uri::from_static("/api/__blocked_internal__");
        return req;
    }
    let Some(rest) = path
        .strip_prefix(active_prefix)
        .filter(|r| r.is_empty() || r.starts_with('/'))
    else {
        return req;
    };
    let mut parts = req.uri().clone().into_parts();
    let pq = match parts.path_and_query.as_ref().and_then(|pq| pq.query()) {
        Some(q) => format!("{internal}{rest}?{q}"),
        None => format!("{internal}{rest}"),
    };
    if let Ok(parsed) = pq.parse() {
        parts.path_and_query = Some(parsed);
        if let Ok(uri) = axum::http::Uri::from_parts(parts) {
            *req.uri_mut() = uri;
        }
    }
    req
}

fn build_console_cors_layer() -> tower_http::cors::CorsLayer {
    let origins_env = std::env::var("CORS_ORIGINS").ok();
    let app_env = std::env::var("APP_ENV").unwrap_or_default().to_lowercase();
    let is_dev = matches!(app_env.as_str(), "development" | "dev");
    build_console_cors_layer_from(origins_env.as_deref(), is_dev, &app_env)
}

fn build_console_cors_layer_from(
    origins_env: Option<&str>,
    is_dev: bool,
    app_env: &str,
) -> tower_http::cors::CorsLayer {
    match origins_env {
        Some(origins) if !origins.trim().is_empty() => {
            let allowed: Vec<axum::http::HeaderValue> = origins
                .split(',')
                .filter_map(|o| o.trim().parse().ok())
                .collect();
            tower_http::cors::CorsLayer::new()
                .allow_origin(allowed)
                .allow_methods(tower_http::cors::Any)
                .allow_headers(tower_http::cors::Any)
        }
        _ if is_dev => {
            tracing::warn!(
                "CORS_ORIGINS unset with APP_ENV={}; using permissive CORS (dev only)",
                app_env
            );
            tower_http::cors::CorsLayer::permissive()
        }
        _ => {
            tracing::warn!(
                "CORS_ORIGINS unset outside development — denying cross-origin browser access for console APIs. Set CORS_ORIGINS to your frontend origin(s)."
            );
            // 不调用 allow_origin：默认拒绝控制台跨域
            tower_http::cors::CorsLayer::new()
                .allow_methods(tower_http::cors::Any)
                .allow_headers(tower_http::cors::Any)
        }
    }
}

fn build_open_relay_cors_layer() -> tower_http::cors::CorsLayer {
    tower_http::cors::CorsLayer::new()
        .allow_origin(tower_http::cors::Any)
        .allow_methods(tower_http::cors::Any)
        .allow_headers(tower_http::cors::Any)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{header, Method, StatusCode};

    fn test_separated_cors_router(origins_env: Option<&str>, is_dev: bool) -> Router {
        let console_app = Router::new()
            .route("/api/v1/settings", get(|| async { "settings" }))
            .route("/api/v1/auth/login", post(|| async { "login" }))
            .layer(build_console_cors_layer_from(
                origins_env,
                is_dev,
                "production",
            ));

        let relay_open_app = Router::new()
            .route("/v1/models", get(|| async { "models" }))
            .route("/v1/chat/completions", post(|| async { "chat" }))
            .route("/api/v3/models", get(|| async { "ark_models" }))
            .layer(build_open_relay_cors_layer());

        console_app.merge(relay_open_app)
    }

    async fn spawn_test_server(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn open_relay_routes_allow_any_cross_origin_in_production() {
        let base = spawn_test_server(test_separated_cors_router(None, false)).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();

        // 1. OPTIONS 预检请求 (/v1/models) 携带 Authorization 预检头
        let res = client
            .request(Method::OPTIONS, format!("{base}/v1/models"))
            .header(header::ORIGIN, "http://localhost:3001")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "GET")
            .header(header::ACCESS_CONTROL_REQUEST_HEADERS, "authorization")
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|v| v.to_str().ok()),
            Some("*")
        );

        // 2. 实际 GET 请求 (/v1/models)
        let res = client
            .get(format!("{base}/v1/models"))
            .header(header::ORIGIN, "http://localhost:3001")
            .header(header::AUTHORIZATION, "Bearer sk-test")
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|v| v.to_str().ok()),
            Some("*")
        );
    }

    #[tokio::test]
    async fn console_routes_strictly_deny_unlisted_cross_origin_in_production() {
        // 生产环境未配置 CORS_ORIGINS：控制台接口拒绝跨域
        let base = spawn_test_server(test_separated_cors_router(None, false)).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();

        let res = client
            .request(Method::OPTIONS, format!("{base}/api/v1/auth/login"))
            .header(header::ORIGIN, "http://localhost:3001")
            .header(header::ACCESS_CONTROL_REQUEST_METHOD, "POST")
            .header(
                header::ACCESS_CONTROL_REQUEST_HEADERS,
                "authorization,content-type",
            )
            .send()
            .await
            .unwrap();
        assert!(
            res.headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .is_none(),
            "console route must not emit Access-Control-Allow-Origin when CORS_ORIGINS is unset"
        );

        // 配置了白名单时：仅白名单域名放行，非白名单域名拒绝
        let base_whitelist = spawn_test_server(test_separated_cors_router(
            Some("https://console.example.com"),
            false,
        ))
        .await;

        let res_blocked = client
            .get(format!("{base_whitelist}/api/v1/settings"))
            .header(header::ORIGIN, "http://evil.example.com")
            .send()
            .await
            .unwrap();
        assert!(res_blocked
            .headers()
            .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
            .is_none());

        let res_allowed = client
            .get(format!("{base_whitelist}/api/v1/settings"))
            .header(header::ORIGIN, "https://console.example.com")
            .send()
            .await
            .unwrap();
        assert_eq!(
            res_allowed
                .headers()
                .get(header::ACCESS_CONTROL_ALLOW_ORIGIN)
                .and_then(|v| v.to_str().ok()),
            Some("https://console.example.com")
        );
    }

    #[tokio::test]
    async fn admin_api_prefix_rewrite_supports_hot_rotation_blocks_sentinel_and_skips_relay() {
        use axum::extract::Path;
        use tower::Layer;

        let active_prefix = Arc::new(std::sync::RwLock::new(Arc::<str>::from("/api/_k7m2p9x4/v1")));
        let admin_sub = Router::new().route(
            "/items/{id}",
            get(
                |Path(id): Path<i64>, axum::extract::RawQuery(q): axum::extract::RawQuery| async move {
                    format!("{id}:{}", q.unwrap_or_default())
                },
            ),
        );
        let router = Router::new()
            .nest(crate::config::INTERNAL_ADMIN_API_PREFIX, admin_sub)
            .route("/v1/models", get(|| async { "relay_models" }))
            .route("/api/v3/models", get(|| async { "ark_models" }))
            .layer(build_console_cors_layer_from(None, false, "production"));

        let prefix_ref = active_prefix.clone();
        let svc = tower::util::MapRequestLayer::new(move |req: axum::extract::Request| {
            if !req.uri().path().starts_with("/api/_") {
                return req;
            }
            let current = prefix_ref.read().unwrap().clone();
            rewrite_admin_api_uri(req, &current)
        })
        .layer(router);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, axum::ServiceExt::into_make_service(svc))
                .await
                .unwrap();
        });
        let base = format!("http://{addr}");
        let client = reqwest::Client::new();

        // 1. 活跃前缀命中带 Path<i64> 和 query 的管理端接口
        let res = client
            .get(format!("{base}/api/_k7m2p9x4/v1/items/42?tab=sec"))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.text().await.unwrap(), "42:tab=sec");

        // 2. 外部直调内部哨兵路径必须被拦截并返回空体 404
        let res = client
            .get(format!(
                "{base}{}/items/42",
                crate::config::INTERNAL_ADMIN_API_PREFIX
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        assert!(res.text().await.unwrap().is_empty());

        // 3. 热轮换前缀：旧前缀立即返回空体 404，新前缀立即可用
        *active_prefix.write().unwrap() = Arc::from("/api/_z9x2q4w8/v1");
        let old_res = client
            .get(format!("{base}/api/_k7m2p9x4/v1/items/42"))
            .send()
            .await
            .unwrap();
        assert_eq!(old_res.status(), StatusCode::NOT_FOUND);
        assert!(old_res.text().await.unwrap().is_empty());

        let new_res = client
            .get(format!("{base}/api/_z9x2q4w8/v1/items/99"))
            .send()
            .await
            .unwrap();
        assert_eq!(new_res.status(), StatusCode::OK);
        assert_eq!(new_res.text().await.unwrap(), "99:");

        // 4. Relay 路由原样放行不受影响
        let relay1 = client.get(format!("{base}/v1/models")).send().await.unwrap();
        assert_eq!(relay1.status(), StatusCode::OK);
        assert_eq!(relay1.text().await.unwrap(), "relay_models");
        let relay2 = client
            .get(format!("{base}/api/v3/models"))
            .send()
            .await
            .unwrap();
        assert_eq!(relay2.status(), StatusCode::OK);
        assert_eq!(relay2.text().await.unwrap(), "ark_models");
    }
}
