/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 外部模块兼容门面（SSOT 统一转发至各业务子模块，保证 `models.rs`、`channels.rs`、`channel_configs.rs` 等调用方零改动）。

pub use super::managed::{
    cleanup_bindings_for_deleted_local_model, count_running_async_tasks_for_mid,
    is_tkeapi_source_bound_model, load_managed_billing_source_codes, load_managed_resource_maps,
    load_model_tkeapi_sources_map, match_managed_billing_rule_source, on_local_model_changed,
    reject_if_managed_billing_rule, reject_if_managed_channel, reject_if_managed_channel_config,
    sync_all_managed_channels,
};
pub use super::mirror::{
    find_active_mirror_source, reject_if_mirror_blocks_local_model_mutation,
    EXCLUDE_TKEAPI_SOURCE_MODELS_FROM_LIBRARY_SQL,
};
pub use super::pricing_guard::{
    reconcile_all_sources_from_cached_snapshots, resolve_currency_context_with_loaded,
    resolve_currency_symbol,
};
pub use super::types::{
    ActiveMirrorInfo, MANAGED_CHANNEL_GROUP_AID_PREFIX, MANAGED_CONFIG_YID_PREFIX,
};
