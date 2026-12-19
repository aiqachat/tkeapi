/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 插件核心常量、数据库行模型、响应视图与请求 DTO（SSOT）。

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::time_system::DbTs;

pub const PLUGIN_NAME: &str = "tkeapi_model_source";
pub(crate) const MAX_SOURCES: i64 = 100;
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
pub(crate) const MAX_ACCOUNT_BODY_BYTES: usize = 256 * 1024;
pub(crate) const MAX_MODELS_BODY_BYTES: usize = 16 * 1024 * 1024;
pub(crate) const MAX_HISTORY_BODY_BYTES: usize = 2 * 1024 * 1024;

pub const MANAGED_CONFIG_YID_PREFIX: &str = "tms_src_";
pub const MANAGED_CHANNEL_GROUP_AID_PREFIX: &str = "tms_grp_";

pub(crate) const MIRROR_SYNC_BATCH_SIZE: usize = 30;
pub(crate) const MIRROR_DELIST_BATCH_SIZE: usize = 50;
pub(crate) const MIRROR_DEFAULT_SYNC_INTERVAL_MINUTES: i64 = 30;
pub(crate) const MIRROR_MIN_SYNC_INTERVAL_MINUTES: i64 = 5;
pub(crate) const MIRROR_KEEP_RECENT_JOBS: i64 = 20;

/// 显式列清单替代 `SELECT *`：防止未来蓝绿热更新对表 `ALTER TABLE ADD COLUMN` 时触发 PostgreSQL
/// `cached plan must not change result type` 错误。
pub(crate) const SOURCE_SELECT_COLS: &str = "id, source_code, name, base_url, backup_base_urls, account_api_key, key_masked, remark, \
    is_enabled, sort_order, remote_site_name, remote_user_id, remote_uid, remote_username, \
    remote_level_name, remote_level_discount, remote_balance, remote_gift_balance, \
    remote_credit_limit, remote_available_funds, remote_cash_in_arrears, remote_used_quota, \
    remote_currency, remote_currency_symbol, remote_currency_unit, account_api_supported, \
    model_count, models_snapshot_json, last_sync_status, last_sync_error, last_synced_at, \
    llm_api_key, llm_key_masked, llm_key_verified, llm_token_id, llm_token_kid, llm_token_name, \
    llm_token_allowed_models, llm_token_expires_at, managed_channel_config_id, \
    managed_channel_id, currency_rate, currency_rate_mode, auto_sync_interval_minutes, \
    price_guard_mode, auto_price_sync, min_balance_pause, paused_by_balance, \
    default_access_mode, default_user_groups, default_exclude_user_groups, \
    mirror_enabled, mirror_pricing_mode, mirror_markup_value, mirror_sync_metadata, \
    mirror_excluded_mids, mirror_empty_strike, mirror_backup_json, \
    created_at, updated_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct TkeapiModelSourceRow {
    pub(crate) id: i64,
    #[sqlx(default)]
    pub(crate) source_code: String,
    pub(crate) name: String,
    pub(crate) base_url: String,
    #[sqlx(default)]
    pub(crate) backup_base_urls: String,
    pub(crate) account_api_key: String,
    pub(crate) key_masked: String,
    pub(crate) remark: String,
    pub(crate) is_enabled: i64,
    pub(crate) sort_order: i64,
    pub(crate) remote_site_name: String,
    pub(crate) remote_user_id: String,
    pub(crate) remote_uid: String,
    pub(crate) remote_username: String,
    pub(crate) remote_level_name: String,
    pub(crate) remote_level_discount: Option<f64>,
    pub(crate) remote_balance: Option<f64>,
    pub(crate) remote_gift_balance: Option<f64>,
    pub(crate) remote_credit_limit: Option<f64>,
    pub(crate) remote_available_funds: Option<f64>,
    pub(crate) remote_cash_in_arrears: i64,
    pub(crate) remote_used_quota: Option<f64>,
    pub(crate) remote_currency: String,
    pub(crate) remote_currency_symbol: String,
    pub(crate) remote_currency_unit: String,
    pub(crate) account_api_supported: i64,
    pub(crate) model_count: i64,
    pub(crate) models_snapshot_json: String,
    pub(crate) last_sync_status: String,
    pub(crate) last_sync_error: String,
    pub(crate) last_synced_at: Option<DbTs>,
    #[sqlx(default)]
    pub(crate) llm_api_key: String,
    #[sqlx(default)]
    pub(crate) llm_key_masked: String,
    #[sqlx(default)]
    pub(crate) llm_key_verified: i64,
    #[sqlx(default)]
    pub(crate) llm_token_id: Option<i64>,
    #[sqlx(default)]
    pub(crate) llm_token_kid: String,
    #[sqlx(default)]
    pub(crate) llm_token_name: String,
    #[sqlx(default)]
    pub(crate) llm_token_allowed_models: String,
    #[sqlx(default)]
    pub(crate) llm_token_expires_at: Option<DbTs>,
    #[sqlx(default)]
    pub(crate) managed_channel_config_id: Option<i64>,
    #[sqlx(default)]
    pub(crate) managed_channel_id: Option<i64>,
    #[sqlx(default)]
    pub(crate) currency_rate: f64,
    #[sqlx(default)]
    pub(crate) currency_rate_mode: String,
    #[sqlx(default)]
    pub(crate) auto_sync_interval_minutes: i64,
    #[sqlx(default)]
    pub(crate) price_guard_mode: String,
    #[sqlx(default)]
    pub(crate) auto_price_sync: i64,
    #[sqlx(default)]
    pub(crate) min_balance_pause: Option<f64>,
    #[sqlx(default)]
    pub(crate) paused_by_balance: i64,
    #[sqlx(default)]
    pub(crate) default_access_mode: i64,
    #[sqlx(default)]
    pub(crate) default_user_groups: String,
    #[sqlx(default)]
    pub(crate) default_exclude_user_groups: String,
    #[sqlx(default)]
    pub(crate) mirror_enabled: i64,
    #[sqlx(default)]
    pub(crate) mirror_pricing_mode: String,
    #[sqlx(default)]
    pub(crate) mirror_markup_value: f64,
    #[sqlx(default)]
    pub(crate) mirror_sync_metadata: i64,
    #[sqlx(default)]
    pub(crate) mirror_excluded_mids: String,
    #[sqlx(default)]
    pub(crate) mirror_empty_strike: i64,
    #[sqlx(default)]
    pub(crate) mirror_backup_json: String,
    pub(crate) created_at: DbTs,
    pub(crate) updated_at: DbTs,
}

impl TkeapiModelSourceRow {
    pub(crate) fn parsed_backup_base_urls(&self) -> Vec<String> {
        crate::relay::domain_pool::parse_backup_base_urls(&self.backup_base_urls)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TkeapiModelSourceView {
    pub id: i64,
    pub source_code: String,
    pub name: String,
    pub base_url: String,
    pub backup_base_urls: Vec<String>,
    pub key_masked: String,
    pub has_key: bool,
    pub has_llm_key: bool,
    pub llm_key_masked: String,
    pub llm_key_verified: i64,
    pub llm_token_id: Option<i64>,
    pub llm_token_kid: String,
    pub llm_token_name: String,
    pub llm_token_allowed_models: Vec<String>,
    pub llm_token_expires_at: Option<DbTs>,
    pub managed_channel_config_id: Option<i64>,
    pub managed_channel_id: Option<i64>,
    pub currency_rate: f64,
    pub currency_rate_mode: String,
    pub site_currency: String,
    pub site_currency_symbol: String,
    pub currency_same: bool,
    pub fx_live_rate: Option<f64>,
    pub effective_currency_rate: f64,
    pub auto_sync_interval_minutes: i64,
    pub price_guard_mode: String,
    pub auto_price_sync: i64,
    pub min_balance_pause: Option<f64>,
    pub paused_by_balance: i64,
    /// 上游源默认访问用户组模式：0=全员可用，1=仅允许指定用户组，2=排除指定用户组
    pub default_access_mode: i64,
    pub default_user_groups: Vec<String>,
    pub default_exclude_user_groups: Vec<String>,
    pub mirror_enabled: i64,
    pub mirror_pricing_mode: String,
    pub mirror_markup_value: f64,
    pub mirror_sync_metadata: i64,
    pub mirror_excluded_mids: Vec<String>,
    pub mirror_empty_strike: i64,
    pub has_mirror_backup: bool,
    /// 当前站点存在其他上游源开启「源站镜像」时为 true（本源处于镜像接管失效态）
    pub locked_by_mirror: bool,
    pub bound_count: i64,
    pub published_count: i64,
    pub price_sync_count: i64,
    pub inverted_count: i64,
    pub missing_count: i64,
    pub remark: String,
    pub is_enabled: i64,
    pub sort_order: i64,
    pub remote_site_name: String,
    pub remote_user_id: String,
    pub remote_uid: String,
    pub remote_username: String,
    pub remote_level_name: String,
    pub remote_level_discount: Option<f64>,
    pub remote_balance: Option<f64>,
    pub remote_gift_balance: Option<f64>,
    pub remote_credit_limit: Option<f64>,
    pub remote_available_funds: Option<f64>,
    pub remote_cash_in_arrears: i64,
    pub remote_used_quota: Option<f64>,
    pub remote_currency: String,
    pub remote_currency_symbol: String,
    pub remote_currency_unit: String,
    pub account_api_supported: i64,
    pub model_count: i64,
    pub last_sync_status: String,
    pub last_sync_error: String,
    pub last_synced_at: Option<DbTs>,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

impl TkeapiModelSourceView {
    pub(crate) fn from_row_with_fx(
        r: TkeapiModelSourceRow,
        counts: Option<&SourceBindingCounts>,
        fx: Option<&SourceCurrencyContext>,
    ) -> Self {
        let has_key = !r.account_api_key.trim().is_empty();
        let has_llm_key = !r.llm_api_key.trim().is_empty();
        let allowed_models: Vec<String> =
            serde_json::from_str(&r.llm_token_allowed_models).unwrap_or_default();
        let c = counts.cloned().unwrap_or_default();
        let manual_rate = super::pricing_guard::sanitize_fx_rate(r.currency_rate, 1.0);
        let mode = super::pricing_guard::normalize_currency_rate_mode(Some(&r.currency_rate_mode));
        let (site_currency, site_currency_symbol, currency_same, fx_live_rate, effective_currency_rate) =
            match fx {
                Some(ctx) => (
                    ctx.site_currency.clone(),
                    ctx.site_currency_symbol.clone(),
                    ctx.currency_same,
                    ctx.fx_live_rate,
                    ctx.effective_currency_rate,
                ),
                None => (String::new(), String::new(), true, None, manual_rate),
            };
        let remote_currency = r.remote_currency.trim().to_ascii_uppercase();
        let remote_currency_symbol =
            super::pricing_guard::resolve_currency_symbol(&r.remote_currency_symbol, &remote_currency);
        let backup_base_urls = r.parsed_backup_base_urls();
        let default_user_groups: Vec<String> =
            serde_json::from_str(&r.default_user_groups).unwrap_or_default();
        let default_exclude_user_groups: Vec<String> =
            serde_json::from_str(&r.default_exclude_user_groups).unwrap_or_default();
        let default_access_mode = match r.default_access_mode {
            SOURCE_ACCESS_ALLOW => SOURCE_ACCESS_ALLOW,
            SOURCE_ACCESS_EXCLUDE => SOURCE_ACCESS_EXCLUDE,
            _ => SOURCE_ACCESS_ALL,
        };
        let mirror_pricing_mode =
            super::mirror::normalize_mirror_pricing_mode(Some(&r.mirror_pricing_mode));
        let mirror_markup_value =
            super::mirror::normalize_mirror_markup_value(&mirror_pricing_mode, r.mirror_markup_value);
        let mirror_excluded_mids =
            super::mirror::parse_mirror_excluded_mids(&r.mirror_excluded_mids);
        let has_mirror_backup = !r.mirror_backup_json.trim().is_empty()
            && r.mirror_backup_json.trim() != "{}";
        Self {
            id: r.id,
            source_code: r.source_code,
            name: r.name,
            base_url: r.base_url,
            backup_base_urls,
            key_masked: r.key_masked,
            has_key,
            has_llm_key,
            llm_key_masked: r.llm_key_masked,
            llm_key_verified: r.llm_key_verified,
            llm_token_id: r.llm_token_id,
            llm_token_kid: r.llm_token_kid,
            llm_token_name: r.llm_token_name,
            llm_token_allowed_models: allowed_models,
            llm_token_expires_at: r.llm_token_expires_at,
            managed_channel_config_id: r.managed_channel_config_id,
            managed_channel_id: r.managed_channel_id,
            currency_rate: manual_rate,
            currency_rate_mode: mode,
            site_currency,
            site_currency_symbol,
            currency_same,
            fx_live_rate,
            effective_currency_rate,
            auto_sync_interval_minutes: r.auto_sync_interval_minutes,
            price_guard_mode: super::pricing_guard::normalize_price_guard_mode(Some(&r.price_guard_mode)),
            auto_price_sync: i64::from(r.auto_price_sync == 1),
            min_balance_pause: r.min_balance_pause,
            paused_by_balance: r.paused_by_balance,
            default_access_mode,
            default_user_groups,
            default_exclude_user_groups,
            mirror_enabled: i64::from(r.mirror_enabled == 1),
            mirror_pricing_mode,
            mirror_markup_value,
            mirror_sync_metadata: i64::from(r.mirror_sync_metadata != 0),
            mirror_excluded_mids,
            mirror_empty_strike: r.mirror_empty_strike.max(0),
            has_mirror_backup,
            locked_by_mirror: false,
            bound_count: c.bound_count,
            published_count: c.published_count,
            price_sync_count: c.price_sync_count,
            inverted_count: c.inverted_count,
            missing_count: c.missing_count,
            remark: r.remark,
            is_enabled: r.is_enabled,
            sort_order: r.sort_order,
            remote_site_name: r.remote_site_name,
            remote_user_id: r.remote_user_id,
            remote_uid: r.remote_uid,
            remote_username: r.remote_username,
            remote_level_name: r.remote_level_name,
            remote_level_discount: r.remote_level_discount,
            remote_balance: r.remote_balance,
            remote_gift_balance: r.remote_gift_balance,
            remote_credit_limit: r.remote_credit_limit,
            remote_available_funds: r.remote_available_funds,
            remote_cash_in_arrears: r.remote_cash_in_arrears,
            remote_used_quota: r.remote_used_quota,
            remote_currency,
            remote_currency_symbol,
            remote_currency_unit: r.remote_currency_unit,
            account_api_supported: r.account_api_supported,
            model_count: r.model_count,
            last_sync_status: r.last_sync_status,
            last_sync_error: r.last_sync_error,
            last_synced_at: r.last_synced_at,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }

    pub(crate) fn with_active_mirror(mut self, active_mirror_source_id: Option<i64>) -> Self {
        self.locked_by_mirror = active_mirror_source_id.is_some_and(|mid| mid != self.id);
        self
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct CreateSourceRequest {
    pub(crate) name: String,
    pub(crate) base_url: String,
    #[serde(default)]
    pub(crate) backup_base_urls: Option<Vec<String>>,
    pub(crate) account_api_key: String,
    #[serde(default)]
    pub(crate) llm_api_key: Option<String>,
    #[serde(default)]
    pub(crate) currency_rate: Option<f64>,
    #[serde(default)]
    pub(crate) currency_rate_mode: Option<String>,
    #[serde(default)]
    pub(crate) auto_sync_interval_minutes: Option<i64>,
    #[serde(default)]
    pub(crate) price_guard_mode: Option<String>,
    #[serde(default)]
    pub(crate) auto_price_sync: Option<i64>,
    #[serde(default)]
    pub(crate) min_balance_pause: Option<f64>,
    #[serde(default)]
    pub(crate) default_access_mode: Option<i64>,
    #[serde(default)]
    pub(crate) default_user_groups: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) default_exclude_user_groups: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) remark: String,
    #[serde(default = "default_enabled")]
    pub(crate) is_enabled: i64,
    #[serde(default)]
    pub(crate) sort_order: i64,
    #[serde(default = "default_true")]
    pub(crate) auto_sync: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct UpdateSourceRequest {
    pub(crate) name: String,
    pub(crate) base_url: String,
    #[serde(default)]
    pub(crate) backup_base_urls: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) account_api_key: Option<String>,
    #[serde(default)]
    pub(crate) llm_api_key: Option<String>,
    #[serde(default)]
    pub(crate) clear_llm_api_key: bool,
    #[serde(default)]
    pub(crate) currency_rate: Option<f64>,
    #[serde(default)]
    pub(crate) currency_rate_mode: Option<String>,
    #[serde(default)]
    pub(crate) auto_sync_interval_minutes: Option<i64>,
    #[serde(default)]
    pub(crate) price_guard_mode: Option<String>,
    #[serde(default)]
    pub(crate) auto_price_sync: Option<i64>,
    #[serde(default)]
    pub(crate) min_balance_pause: Option<f64>,
    #[serde(default)]
    pub(crate) clear_min_balance_pause: bool,
    #[serde(default)]
    pub(crate) default_access_mode: Option<i64>,
    #[serde(default)]
    pub(crate) default_user_groups: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) default_exclude_user_groups: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) remark: String,
    #[serde(default = "default_enabled")]
    pub(crate) is_enabled: i64,
    #[serde(default)]
    pub(crate) sort_order: i64,
    #[serde(default)]
    pub(crate) auto_sync: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct TestConnectionRequest {
    pub(crate) base_url: String,
    #[serde(default)]
    pub(crate) backup_base_urls: Option<Vec<String>>,
    #[serde(default)]
    pub(crate) account_api_key: Option<String>,
    #[serde(default)]
    pub(crate) llm_api_key: Option<String>,
    #[serde(default)]
    pub(crate) source_id: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SourceModelsQuery {
    #[serde(default)]
    pub(crate) refresh: i64,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SourcePriceHistoryQuery {
    pub(crate) model_id: Option<String>,
    pub(crate) change_type: Option<String>,
    pub(crate) limit: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct DeleteSourceQuery {
    /// "unlist"（默认，源自模型源的孤儿模型直接从站点删除，仓库来源孤儿退回仓库）| "keep"（仅摘除路由，保留本站上架状态）
    pub(crate) orphan_model_action: Option<String>,
    /// 1 = 即使存在在途异步任务也强制删除
    #[serde(default)]
    pub(crate) force_with_running_tasks: i64,
    /// 1 = 尝试同步吊销上游调用密钥（DELETE /api/open/v1/tokens/{kid}）
    #[serde(default)]
    pub(crate) revoke_remote_llm_token: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RemoteAccountInfo {
    pub(crate) site_name: String,
    pub(crate) user_id: String,
    pub(crate) uid: String,
    pub(crate) username: String,
    pub(crate) level_name: String,
    pub(crate) level_discount: Option<f64>,
    pub(crate) balance: Option<f64>,
    pub(crate) gift_balance: Option<f64>,
    pub(crate) credit_limit: Option<f64>,
    pub(crate) available_funds: Option<f64>,
    pub(crate) cash_in_arrears: i64,
    pub(crate) used_quota: Option<f64>,
    pub(crate) currency: String,
    pub(crate) currency_symbol: String,
    pub(crate) currency_unit: String,
}

pub(crate) enum RemoteAccountFetch {
    Ok(RemoteAccountInfo),
    Unsupported,
    Err(String),
}

impl RemoteAccountFetch {
    pub(crate) fn as_ref_uid(&self) -> Option<String> {
        match self {
            Self::Ok(info) => {
                let candidate = if !info.uid.trim().is_empty() {
                    info.uid.trim()
                } else {
                    info.user_id.trim()
                };
                (!candidate.is_empty()).then(|| candidate.to_string())
            }
            _ => None,
        }
    }
}

fn default_enabled() -> i64 {
    1
}

fn default_true() -> bool {
    true
}

pub(crate) const BINDING_SELECT_COLS: &str = "id, source_id, remote_mid, remote_model_id, local_model_id, \
    local_mid, markup_mode, markup_value, last_remote_effective_discount, cost_inverted, \
    remote_missing, is_active, sync_discount_schedule, auto_raise_both_mode, \
    COALESCE(auto_sync_minutes, -1) AS auto_sync_minutes, last_price_synced_at, \
    access_scope_mode, user_groups, exclude_user_groups, created_at, updated_at";

pub const PRICE_GUARD_WARN: &str = "warn";
pub const PRICE_GUARD_AUTO_RAISE: &str = "auto_raise";
pub const PRICE_GUARD_AUTO_RAISE_BOTH: &str = "auto_raise_both";
pub const PRICE_GUARD_AUTO_PAUSE: &str = "auto_pause";

/// 单模型「自动提底价和销售价」覆写模式（仅加点 `add` / 系数 `mul` 策略支持）：
/// `0` = 跟随上游源护栏设置；`1` = 单独开启；`2` = 单独关闭（即使上游源全量开启也排除此模型）。
pub const AUTO_RAISE_BOTH_INHERIT: i64 = 0;
pub const AUTO_RAISE_BOTH_ON: i64 = 1;
pub const AUTO_RAISE_BOTH_OFF: i64 = 2;

/// 单模型定时价格同步策略：`-1` = 跟随上游源定时巡检频率；`0` = 此模型例外关闭自动同步（仅单模型手动刷新/保存时同步）；`> 0` = 单模型独立同步周期（分钟）。
pub const BINDING_AUTO_SYNC_FOLLOW_SOURCE: i64 = -1;
pub const BINDING_AUTO_SYNC_OFF: i64 = 0;

/// 上游源默认访问用户组模式：`0` = 全员可用；`1` = 仅允许指定用户组；`2` = 排除指定用户组。
pub const SOURCE_ACCESS_ALL: i64 = 0;
pub const SOURCE_ACCESS_ALLOW: i64 = 1;
pub const SOURCE_ACCESS_EXCLUDE: i64 = 2;

/// 单模型绑定访问用户组模式：`0` = 跟随上游源；`1` = 仅允许指定用户组；`2` = 排除指定用户组；`3` = 全员可用（覆盖上游源默认限制）。
pub const BINDING_ACCESS_INHERIT: i64 = 0;
pub const BINDING_ACCESS_ALLOW: i64 = 1;
pub const BINDING_ACCESS_EXCLUDE: i64 = 2;
pub const BINDING_ACCESS_ALL: i64 = 3;

/// 单模型生效访问范围状态码（返回前端视图用）：
/// `0` = 全员可用；`1` = 仅允许指定用户组；`2` = 排除指定用户组；`-1` = 白名单所选用户组已全部删除（自动停路由保护，防误向全员开放）。
pub const EFFECTIVE_ACCESS_BLOCKED_EMPTY_WHITELIST: i64 = -1;

pub const CURRENCY_MODE_AUTO: &str = "auto";
pub const CURRENCY_MODE_MANUAL: &str = "manual";

pub const MARKUP_FIXED: &str = "fixed";
pub const MARKUP_SYNC: &str = "sync";
pub const MARKUP_ADD: &str = "add";
pub const MARKUP_MUL: &str = "mul";

#[derive(Debug, Clone, Serialize)]
pub struct SourceCurrencyContext {
    pub site_currency: String,
    pub site_currency_symbol: String,
    pub remote_currency: String,
    pub currency_same: bool,
    pub currency_rate_mode: String,
    /// 从后台「支付设置」实时汇率换算得到的 1 remote_currency = ? site_currency（同币种为 1.0，无可用汇率快照时为 None）
    pub fx_live_rate: Option<f64>,
    /// 最终生效的拿货成本换算系数（同币种恒为 1.0；跨币种 auto 优先取 fx_live_rate，manual 取手填值）
    pub effective_currency_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifiedLlmTokenInfo {
    #[serde(default)]
    pub id: i64,
    pub kid: Option<String>,
    pub name: String,
    pub is_active: i64,
    #[serde(default)]
    pub usable: Option<bool>,
    pub expires_at: Option<String>,
    pub quota_limit: f64,
    pub quota_used: f64,
    #[serde(default = "default_neg_one_f64")]
    pub daily_quota_limit: f64,
    #[serde(default)]
    pub daily_quota_used: f64,
    #[serde(default = "default_neg_one_f64")]
    pub weekly_quota_limit: f64,
    #[serde(default)]
    pub weekly_quota_used: f64,
    #[serde(default = "default_neg_one_f64")]
    pub monthly_quota_limit: f64,
    #[serde(default)]
    pub monthly_quota_used: f64,
    #[serde(default = "default_neg_one_i64")]
    pub usage_limit: i64,
    #[serde(default)]
    pub usage_used: i64,
    pub allowed_models: Vec<String>,
    pub allowed_ips: String,
    pub rpm_limit: i64,
    pub rps_limit: i64,
    pub key_masked: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmKeyVerifyResult {
    pub supported: bool,
    pub exists: bool,
    pub same_account: bool,
    pub usable: bool,
    pub reason: String,
    pub token: Option<VerifiedLlmTokenInfo>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct BindingRow {
    pub id: i64,
    pub source_id: i64,
    pub remote_mid: String,
    pub remote_model_id: String,
    pub local_model_id: i64,
    pub local_mid: String,
    pub markup_mode: String,
    pub markup_value: f64,
    pub last_remote_effective_discount: Option<f64>,
    pub cost_inverted: i64,
    pub remote_missing: i64,
    pub is_active: i64,
    #[sqlx(default)]
    pub sync_discount_schedule: i64,
    #[sqlx(default)]
    pub auto_raise_both_mode: i64,
    #[sqlx(default)]
    pub auto_sync_minutes: i64,
    #[sqlx(default)]
    pub last_price_synced_at: Option<DbTs>,
    #[sqlx(default)]
    pub access_scope_mode: i64,
    #[sqlx(default)]
    pub user_groups: String,
    #[sqlx(default)]
    pub exclude_user_groups: String,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LocalUserLevelOption {
    pub id: i64,
    pub name: String,
    pub group_key: String,
    #[sqlx(default)]
    pub is_default: i64,
    #[sqlx(default)]
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LocalClassificationOption {
    pub id: i64,
    pub name: String,
    pub name_en: String,
    pub is_active: i64,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LocalClassificationsBundle {
    pub providers: Vec<LocalClassificationOption>,
    pub api_providers: Vec<LocalClassificationOption>,
    pub types: Vec<LocalClassificationOption>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BindingDetailView {
    pub id: i64,
    pub source_id: i64,
    pub remote_mid: String,
    pub remote_model_id: String,
    pub local_model_id: i64,
    pub local_mid: String,
    pub local_model_key: String,
    pub local_model_name: String,
    pub local_is_active: i64,
    pub local_is_listed: i64,
    pub local_provider_id: Option<i64>,
    pub local_provider_name: String,
    pub local_api_provider_id: Option<i64>,
    pub local_api_provider_name: String,
    pub local_type_id: Option<i64>,
    pub local_type_name: String,
    pub local_billing_rule_id: Option<i64>,
    pub local_billing_rule_name: String,
    pub local_billing_rule_pid: String,
    /// 本站模型当前绑定的计费规则是否非本源自动镜像规则（即管理员在「模型列表」中手动切换为了其他计费规则）
    pub custom_billing_rule: bool,
    pub local_site_discount: f64,
    pub local_site_discount_enabled: i64,
    pub local_global_discount: f64,
    pub local_global_discount_enabled: i64,
    pub local_discount_schedule: String,
    pub sync_discount_schedule: i64,
    /// 单模型「自动提底价和销售价」覆写模式：0=跟随上游源，1=单独开启，2=单独关闭
    pub auto_raise_both_mode: i64,
    /// 当前是否实际生效「自动提底价和销售价」（综合源护栏、单模型覆写及加点/系数策略）
    pub auto_raise_both_effective: bool,
    /// 单模型定时价格同步策略：-1=跟随源站巡检频率，0=此模型例外关闭自动同步，>0=此模型独立同步间隔（分钟）
    pub auto_sync_minutes: i64,
    /// 单模型最近一次执行价格同步的时间
    pub last_price_synced_at: Option<String>,
    /// 单模型访问用户组配置：0=跟随上游源，1=仅允许指定用户组，2=排除指定用户组，3=全员可用
    pub access_scope_mode: i64,
    pub user_groups: Vec<String>,
    pub exclude_user_groups: Vec<String>,
    /// 综合上游源默认规则与存量有效用户组解析后的最终生效范围：0=全员，1=白名单，2=黑名单，-1=白名单失效已停路由
    pub effective_access_mode: i64,
    pub effective_user_groups: Vec<String>,
    pub effective_exclude_user_groups: Vec<String>,
    pub markup_mode: String,
    pub markup_value: f64,
    pub last_remote_effective_discount: Option<f64>,
    pub effective_cost_rate: Option<f64>,
    /// 上游计费原价相对本站绑定 `billing_rules` 的膨胀系数（同价镜像为 `Some(1.0)`；无法比对/本站为 0 为 `None`）
    pub billing_inflation: Option<f64>,
    /// 本站绑定计费规则与上游计费类型/单价结构不兼容或本站漏配为 0（必定触发防亏倒挂）
    pub billing_mismatch: bool,
    pub cost_inverted: i64,
    pub remote_missing: i64,
    pub is_active: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Default)]
pub struct SourceBindingCounts {
    pub bound_count: i64,
    pub published_count: i64,
    pub price_sync_count: i64,
    pub inverted_count: i64,
    pub missing_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeletePreviewOrphanModel {
    pub local_model_id: i64,
    pub local_mid: String,
    pub model_id: String,
    pub name: String,
    pub is_listed: i64,
    pub from_library: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteSourcePreview {
    pub source_id: i64,
    pub source_name: String,
    pub total_bindings: i64,
    pub shared_models_count: i64,
    pub orphan_models: Vec<DeletePreviewOrphanModel>,
    pub running_async_tasks: i64,
    pub external_config_refs: i64,
    pub has_remote_llm_token: bool,
    pub llm_token_id: Option<i64>,
    pub llm_token_kid: String,
    pub llm_token_name: String,
    pub llm_key_masked: String,
    pub mirror_enabled: bool,
    #[serde(skip_serializing)]
    pub resolved_channel_ids: Vec<i64>,
    #[serde(skip_serializing)]
    pub resolved_config_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct DeleteSourceOptions {
    pub orphan_model_action: String,
    pub force_with_running_tasks: bool,
    pub revoke_remote_llm_token: bool,
}

impl Default for DeleteSourceOptions {
    fn default() -> Self {
        Self {
            orphan_model_action: "unlist".to_string(),
            force_with_running_tasks: false,
            revoke_remote_llm_token: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DeleteSourceSummary {
    pub deleted_bindings: i64,
    pub deleted_orphan_models: i64,
    pub unlisted_orphan_models: i64,
    pub deleted_billing_rules: i64,
    pub shared_models_kept: i64,
    pub preserved_channel_config: bool,
    pub remote_token_revoked: bool,
    pub remote_token_revoke_warning: String,
}

#[derive(Debug, Deserialize)]
pub struct GenerateLlmKeyRequest {
    pub base_url: String,
    #[serde(default)]
    pub backup_base_urls: Option<Vec<String>>,
    #[serde(default)]
    pub account_api_key: Option<String>,
    #[serde(default)]
    pub source_id: Option<i64>,
    #[serde(default)]
    pub token_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PublishRemoteModelItem {
    pub remote_mid: String,
    #[serde(default)]
    pub target_local_model_id: Option<i64>,
    #[serde(default)]
    pub local_name: Option<String>,
    #[serde(default)]
    pub local_model_id: Option<String>,
    /// `None` = 未传（新建模型按源站名称自动匹配/创建，编辑既有模型保留原值）；
    /// `Some(None)` = 显式清空为 NULL；`Some(Some(id))` = 显式绑定本站分类 ID。
    #[serde(default, deserialize_with = "deserialize_double_option_i64")]
    pub provider_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_double_option_i64")]
    pub api_provider_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_double_option_i64")]
    pub type_id: Option<Option<i64>>,
    /// "bind" = 绑定本站已有计费规则；"create_from_upstream" = 按上游原价在本站新建独立计费规则
    #[serde(default = "default_billing_mode")]
    pub billing_mode: String,
    #[serde(default)]
    pub billing_rule_id: Option<i64>,
    #[serde(default)]
    pub forward_rule_ids: Option<Vec<i64>>,
    #[serde(default = "default_one_f64")]
    pub site_discount: f64,
    #[serde(default = "default_true")]
    pub site_discount_enabled: bool,
    #[serde(default = "default_one_f64")]
    pub global_discount: f64,
    #[serde(default)]
    pub global_discount_enabled: bool,
    #[serde(default)]
    pub markup_mode: Option<String>,
    #[serde(default)]
    pub markup_value: f64,
    /// 是否自动同步上游分时段/限时折扣计划到本站模型（1=B模式同步分时段，0=A模式按上游峰值成本保底）
    #[serde(default = "default_true")]
    pub sync_discount_schedule: bool,
    /// 单模型「自动提底价和销售价」覆写模式：None=沿用既有（新建默认0），Some(0)=跟随上游源，Some(1)=单独开启，Some(2)=单独关闭（仅加点/系数支持）
    #[serde(default)]
    pub auto_raise_both_mode: Option<i64>,
    /// 单模型定时同步策略：None=沿用既有（新建默认-1=跟随源站），Some(-1)=跟随源站，Some(0)=此模型例外关闭自动同步，Some(>0)=此模型独立同步间隔（分钟）
    #[serde(default)]
    pub auto_sync_minutes: Option<i64>,
    /// 单模型访问用户组模式：None=沿用既有（新建默认0=跟随上游源），Some(0/1/2/3)
    #[serde(default)]
    pub access_scope_mode: Option<i64>,
    #[serde(default)]
    pub user_groups: Option<Vec<String>>,
    #[serde(default)]
    pub exclude_user_groups: Option<Vec<String>>,
}

fn deserialize_double_option_i64<'de, D>(deserializer: D) -> Result<Option<Option<i64>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<i64>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
pub struct PublishModelsRequest {
    pub items: Vec<PublishRemoteModelItem>,
}

pub const COPY_MODE_FULL: &str = "full";
pub const COPY_MODE_MODEL_ONLY: &str = "model_only";
pub const COPY_MODE_BILLING_ONLY: &str = "billing_only";

/// 复制上游模型快照到本站独立运营模型 / 独立计费规则（不建立模型源绑定，不受后续同步或解绑影响）。
#[derive(Debug, Deserialize)]
pub struct CopyModelToLocalRequest {
    pub remote_mid: String,
    /// `full` = 完整复制（新建运营模型 + 新建独立 `6xxxx` 计费规则）；
    /// `model_only` = 只复制模型（新建运营模型并绑定已有启用计费规则）；
    /// `billing_only` = 只复制计费规则（仅新建独立 `6xxxx` 计费规则）。
    pub mode: String,
    #[serde(default)]
    pub local_name: Option<String>,
    #[serde(default)]
    pub local_model_id: Option<String>,
    #[serde(default)]
    pub billing_rule_name: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option_i64")]
    pub provider_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_double_option_i64")]
    pub api_provider_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_double_option_i64")]
    pub type_id: Option<Option<i64>>,
    /// `model_only` 模式必填：绑定的本站已有启用计费规则 ID
    #[serde(default)]
    pub billing_rule_id: Option<i64>,
    /// `None` 时自动按上游 `forward_rules.eid`/名称匹配本站启用非托管转发规则；`Some([])` 表示显式留空
    #[serde(default)]
    pub forward_rule_ids: Option<Vec<i64>>,
    /// 新建运营模型是否立即启用（默认 `false`，待配置渠道与折扣后再启用）
    #[serde(default)]
    pub is_active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UnpublishModelsRequest {
    pub remote_mids: Vec<String>,
    #[serde(default)]
    pub unlist_local_if_orphan: bool,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBindingPricingItem {
    pub remote_mid: String,
    pub site_discount: f64,
    #[serde(default = "default_true")]
    pub site_discount_enabled: bool,
    pub global_discount: f64,
    #[serde(default)]
    pub global_discount_enabled: bool,
    #[serde(default)]
    pub billing_rule_id: Option<i64>,
    #[serde(default)]
    pub markup_mode: Option<String>,
    #[serde(default)]
    pub markup_value: Option<f64>,
    #[serde(default)]
    pub sync_discount_schedule: Option<bool>,
    #[serde(default)]
    pub auto_raise_both_mode: Option<i64>,
    #[serde(default)]
    pub auto_sync_minutes: Option<i64>,
    #[serde(default)]
    pub access_scope_mode: Option<i64>,
    #[serde(default)]
    pub user_groups: Option<Vec<String>>,
    #[serde(default)]
    pub exclude_user_groups: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBindingsPricingRequest {
    pub items: Vec<UpdateBindingPricingItem>,
}

fn default_billing_mode() -> String {
    "bind".to_string()
}
fn default_one_f64() -> f64 {
    1.0
}
fn default_neg_one_f64() -> f64 {
    -1.0
}
fn default_neg_one_i64() -> i64 {
    -1
}

/// 上游插件专用调用密钥实时详情与用量（含总额度、日/周/月周期额度、调用次数、限频与状态）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteLlmTokenDetail {
    #[serde(default)]
    pub id: i64,
    pub kid: Option<String>,
    pub name: String,
    pub key_masked: String,
    pub is_active: i64,
    pub is_system_locked: bool,
    pub quota_limit: f64,
    pub quota_used: f64,
    pub daily_quota_limit: f64,
    pub daily_quota_used: f64,
    pub weekly_quota_limit: f64,
    pub weekly_quota_used: f64,
    pub monthly_quota_limit: f64,
    pub monthly_quota_used: f64,
    pub usage_limit: i64,
    pub usage_used: i64,
    pub rpm_limit: i64,
    pub rps_limit: i64,
    pub expires_at: Option<String>,
    pub allowed_models: Vec<String>,
    pub allowed_ips: String,
    pub last_used_at: Option<String>,
    pub unavailable_reason: Option<String>,
    pub supports_manage: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateRemoteLlmTokenRequest {
    pub name: Option<String>,
    /// 缺省不改；`< 0`（如 `-1`）取消限额
    pub quota_limit: Option<f64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    /// 缺省不改；`< 0`（如 `-1`）取消次数上限
    pub usage_limit: Option<i64>,
    /// 缺省不改；`<= 0` 取消限频
    pub rpm_limit: Option<i64>,
    pub rps_limit: Option<i64>,
    pub is_active: Option<i64>,
    /// `None` = 不改；`Some("")` = 清除过期时间（永不过期）；`Some(ts)` = 设置过期时间
    pub expires_at: Option<String>,
    pub allowed_ips: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ResetRemoteLlmTokenUsageRequest {
    /// `all` | `total` | `daily` | `weekly` | `monthly` | `usage_count`
    pub target: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SetBindingsStatusRequest {
    pub remote_mids: Vec<String>,
    pub is_active: i64,
}

#[derive(Debug, Deserialize)]
pub struct SetBindingsAutoRaiseRequest {
    pub remote_mids: Vec<String>,
    /// 0=跟随上游源，1=单独开启，2=单独关闭（仅加点/系数定价策略模型支持）
    pub auto_raise_both_mode: i64,
}

#[derive(Debug, Deserialize)]
pub struct SetBindingsUserGroupsRequest {
    pub remote_mids: Vec<String>,
    /// 0=跟随上游源，1=仅允许指定用户组，2=排除指定用户组，3=全员可用
    pub access_scope_mode: i64,
    #[serde(default)]
    pub user_groups: Vec<String>,
    #[serde(default)]
    pub exclude_user_groups: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct RefreshSingleModelRequest {
    #[serde(default)]
    pub remote_mid: Option<String>,
    #[serde(default)]
    pub remote_model_id: Option<String>,
}

/// 当前站点处于活跃「源站镜像」模式的上游模型源摘要（供模型管理与插件跨模块复用）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActiveMirrorInfo {
    pub source_id: i64,
    pub source_name: String,
    pub source_code: String,
}

/// 开启源站镜像前记录的站点恢复快照（关闭镜像时可一键还原）。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct MirrorBackupSnapshot {
    #[serde(default)]
    pub unlisted_local_model_ids: Vec<i64>,
    #[serde(default)]
    pub disabled_other_source_ids: Vec<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disabled_other_binding_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub disabled_manual_channel_ids: Vec<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MirrorBackupSummary {
    pub unlisted_local_models: i64,
    pub disabled_other_sources: i64,
    pub disabled_manual_channels: i64,
}

impl MirrorBackupSnapshot {
    pub fn is_empty(&self) -> bool {
        self.unlisted_local_model_ids.is_empty()
            && self.disabled_other_source_ids.is_empty()
            && self.disabled_other_binding_ids.as_ref().is_none_or(Vec::is_empty)
            && self.disabled_manual_channel_ids.is_empty()
    }

    pub fn summary(&self) -> MirrorBackupSummary {
        MirrorBackupSummary {
            unlisted_local_models: self.unlisted_local_model_ids.len() as i64,
            disabled_other_sources: self.disabled_other_source_ids.len() as i64,
            disabled_manual_channels: self.disabled_manual_channel_ids.len() as i64,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct MirrorPreviewResponse {
    pub active_mirror: Option<ActiveMirrorInfo>,
    pub local_listed_models_to_unlist: i64,
    pub other_enabled_sources_count: i64,
    pub other_enabled_source_names: Vec<String>,
    pub active_manual_channels_count: i64,
    pub wildcard_manual_channels_count: i64,
    pub has_backup_snapshot: bool,
    pub backup_summary: MirrorBackupSummary,
}

#[derive(Debug, Default, Deserialize)]
pub struct EnableMirrorRequest {
    #[serde(default)]
    pub pricing_mode: Option<String>,
    #[serde(default)]
    pub markup_value: Option<f64>,
    #[serde(default)]
    pub sync_metadata: Option<bool>,
    #[serde(default)]
    pub disable_manual_channels: Option<bool>,
    #[serde(default)]
    pub auto_sync_interval_minutes: Option<i64>,
    #[serde(default)]
    pub confirm_switch_from_other: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct DisableMirrorRequest {
    #[serde(default)]
    pub restore_backup: bool,
    #[serde(default)]
    pub unlist_mirror_models: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateMirrorConfigRequest {
    #[serde(default)]
    pub pricing_mode: Option<String>,
    #[serde(default)]
    pub markup_value: Option<f64>,
    #[serde(default)]
    pub sync_metadata: Option<bool>,
    #[serde(default)]
    pub auto_sync_interval_minutes: Option<i64>,
    #[serde(default)]
    pub trigger_sync: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
pub struct TriggerMirrorSyncRequest {
    #[serde(default)]
    pub force_allow_empty: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetMirrorExcludedRequest {
    pub remote_mids: Vec<String>,
    pub excluded: bool,
}

#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct MirrorJobRow {
    pub(crate) id: i64,
    pub(crate) source_id: i64,
    pub(crate) action: String,
    pub(crate) trigger_type: String,
    pub(crate) status: String,
    pub(crate) phase: String,
    pub(crate) total_items: i64,
    pub(crate) processed_items: i64,
    pub(crate) created_count: i64,
    pub(crate) relisted_count: i64,
    pub(crate) updated_count: i64,
    pub(crate) delisted_count: i64,
    pub(crate) excluded_count: i64,
    pub(crate) skipped_count: i64,
    pub(crate) cleared_local_models: i64,
    pub(crate) disabled_other_sources: i64,
    pub(crate) disabled_manual_channels: i64,
    pub(crate) guard_triggered: i64,
    pub(crate) error_message: String,
    pub(crate) warnings_json: String,
    pub(crate) started_at: Option<DbTs>,
    pub(crate) heartbeat_at: Option<DbTs>,
    pub(crate) finished_at: Option<DbTs>,
    pub(crate) created_at: DbTs,
}

#[derive(Debug, Clone, Serialize)]
pub struct MirrorJobView {
    pub id: i64,
    pub source_id: i64,
    pub action: String,
    pub trigger_type: String,
    pub status: String,
    pub phase: String,
    pub total_items: i64,
    pub processed_items: i64,
    pub created_count: i64,
    pub relisted_count: i64,
    pub updated_count: i64,
    pub delisted_count: i64,
    pub excluded_count: i64,
    pub skipped_count: i64,
    pub cleared_local_models: i64,
    pub disabled_other_sources: i64,
    pub disabled_manual_channels: i64,
    pub guard_triggered: i64,
    pub error_message: String,
    pub warnings: Vec<String>,
    pub started_at: Option<DbTs>,
    pub heartbeat_at: Option<DbTs>,
    pub finished_at: Option<DbTs>,
    pub created_at: DbTs,
}

impl From<MirrorJobRow> for MirrorJobView {
    fn from(r: MirrorJobRow) -> Self {
        let warnings: Vec<String> = serde_json::from_str(&r.warnings_json).unwrap_or_default();
        Self {
            id: r.id,
            source_id: r.source_id,
            action: r.action,
            trigger_type: r.trigger_type,
            status: r.status,
            phase: r.phase,
            total_items: r.total_items,
            processed_items: r.processed_items,
            created_count: r.created_count,
            relisted_count: r.relisted_count,
            updated_count: r.updated_count,
            delisted_count: r.delisted_count,
            excluded_count: r.excluded_count,
            skipped_count: r.skipped_count,
            cleared_local_models: r.cleared_local_models,
            disabled_other_sources: r.disabled_other_sources,
            disabled_manual_channels: r.disabled_manual_channels,
            guard_triggered: r.guard_triggered,
            error_message: r.error_message,
            warnings,
            started_at: r.started_at,
            heartbeat_at: r.heartbeat_at,
            finished_at: r.finished_at,
            created_at: r.created_at,
        }
    }
}


