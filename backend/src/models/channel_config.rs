/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::time_system::DbTs;
use serde::{Deserialize, Serialize};

fn default_rate() -> f64 {
    1.0
}

fn default_weight() -> i64 {
    1
}

fn default_status() -> i64 {
    1
}

fn default_currency_rate() -> f64 {
    1.0
}

fn default_sync_mode() -> String {
    crate::services::upstream_rate_sync::SYNC_MODE_APPLY.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ChannelConfig {
    pub id: i64,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    /// 备用站点地址列表（JSON 数组字符串，如 `["https://api2.example.com"]`），主域名不通时自动切换
    #[sqlx(default)]
    #[serde(default)]
    pub backup_base_urls: String,
    #[serde(skip_serializing)]
    pub api_key: String,
    pub remark: Option<String>,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    #[sqlx(default)]
    pub yid: String,
    #[sqlx(default)]
    pub sort_order: i64,
    pub rate: f64,
    #[sqlx(default)]
    pub priority: i64,
    #[sqlx(default)]
    pub weight: i64,
    #[sqlx(default)]
    pub quota_limit: f64,
    #[sqlx(default)]
    pub quota_used: f64,
    #[sqlx(default)]
    pub daily_quota_limit: f64,
    #[sqlx(default)]
    pub daily_quota_used: f64,
    #[sqlx(default)]
    pub weekly_quota_limit: f64,
    #[sqlx(default)]
    pub weekly_quota_used: f64,
    #[sqlx(default)]
    pub monthly_quota_limit: f64,
    #[sqlx(default)]
    pub monthly_quota_used: f64,
    #[sqlx(default)]
    pub last_reset_day: String,
    #[sqlx(default)]
    pub last_reset_week: String,
    #[sqlx(default)]
    pub last_reset_month: String,
    /// 日额度刷新时（0-23），站点时区；默认 0 即自然日 00:00
    #[sqlx(default)]
    pub daily_reset_hour: i64,
    /// 日额度刷新分（0-59）
    #[sqlx(default)]
    pub daily_reset_minute: i64,
    /// 到达刷新时刻后再冷却多少分钟才真正刷新日已用（0=立即）
    #[sqlx(default)]
    pub daily_reset_cooldown_minutes: i64,
    /// 额度统计方式：0=按模型折后实付价（默认），1=按站点模型计费规则原价（不打折）
    #[sqlx(default)]
    #[serde(default)]
    pub quota_billing_mode: i64,
    /// 1=启用, 0=禁用（迁移后列恒有值；缺列时 sqlx 回退为 0）
    #[sqlx(default)]
    pub status: i64,
    /// 上游分类（复用 channel_categories）
    #[sqlx(default)]
    pub category_id: Option<i64>,
    /// 上游分类列表（JSON 数组，如 "[1,2,3]"）
    #[sqlx(default)]
    pub category_ids: String,
    /// 上游系统：兼容 / 官方 / newapi / Tkeapi / 火山引擎 / 阿里云，空=未选
    #[sqlx(default)]
    pub upstream_system: String,
    /// 已选同步分组名
    #[sqlx(default)]
    pub upstream_group: String,
    /// 自动同步间隔分钟，0=关闭
    #[sqlx(default)]
    pub upstream_sync_interval_minutes: i64,
    /// 同步时叠加到分组倍率的增量，0=不叠加
    #[sqlx(default)]
    pub upstream_sync_rate_add: f64,
    /// 上游倍率同步模式：apply=应用上游倍率（覆盖 rate），display=展示上游倍率（仅记录参考值，不修改 rate）
    #[sqlx(default)]
    pub upstream_sync_mode: String,
    /// 最近一次同步计算得到的上游参考倍率（含币种换算与叠加增量）
    #[sqlx(default)]
    pub upstream_synced_rate: Option<f64>,
    /// 上游计价货币单位，如 CNY/USD，空=同本站
    #[sqlx(default)]
    pub upstream_currency: String,
    /// 本站计价货币单位，如 USD/CNY，空=同系统
    #[sqlx(default)]
    pub site_currency: String,
    /// 货币换算汇率，如 7.2
    #[sqlx(default)]
    pub upstream_currency_rate: f64,
    /// 上游用户数字 ID（NewAPI 拉取私有/专属分组倍率时作为 New-Api-User 请求头）
    #[sqlx(default)]
    pub upstream_user_id: String,
    /// 上游系统访问令牌（NewAPI 安全设置中的系统访问令牌，拉取 /api/user/self/groups）
    #[serde(skip_serializing)]
    #[sqlx(default)]
    pub upstream_access_token: String,
    /// 上次成功同步时间
    #[sqlx(default)]
    pub upstream_synced_at: Option<DbTs>,
    /// 火山引擎 Access Key ID（用于查询上游账户余额）
    #[serde(skip_serializing)]
    #[sqlx(default)]
    pub volc_ak: String,
    /// 火山引擎 Secret Access Key（用于查询上游账户余额）
    #[serde(skip_serializing)]
    #[sqlx(default)]
    pub volc_sk: String,
    /// 最近一次查询到的上游账户可用余额
    #[sqlx(default)]
    pub upstream_balance: Option<f64>,
    /// 最近一次查询上游账户余额的时间
    #[sqlx(default)]
    pub upstream_balance_updated_at: Option<DbTs>,
    /// 当前渠道分组内该子渠道的每分钟请求数限制（0=不限制，由 Channel::resolve_upstream_config 叠加覆盖）
    #[sqlx(default)]
    #[serde(default)]
    pub rpm_limit: i64,
    /// 来源用户托管账号 ID（仅 API 接口托管路由插件桥接子渠道有值）
    #[sqlx(default)]
    #[serde(default)]
    pub hosting_account_id: Option<i64>,
    /// 来源用户托管账号归属用户 ID（用于高可用选路防自采自供与供站积分结算）
    #[sqlx(default)]
    #[serde(default)]
    pub hosting_owner_uid: String,
}

impl ChannelConfig {
    pub fn parsed_backup_base_urls(&self) -> Vec<String> {
        crate::relay::domain_pool::parse_backup_base_urls(&self.backup_base_urls)
    }

    pub fn parsed_category_ids(&self) -> Vec<i64> {
        let mut ids: Vec<i64> = if !self.category_ids.trim().is_empty() {
            serde_json::from_str::<Vec<i64>>(&self.category_ids).unwrap_or_default()
        } else {
            Vec::new()
        };
        if ids.is_empty() {
            if let Some(cid) = self.category_id {
                ids.push(cid);
            }
        }
        ids
    }

    /// 按本配置的刷新时刻 + 冷却，计算当前额度日键
    pub fn quota_day_key(&self, tz_name: &str) -> String {
        crate::time_system::quota_day_key_with_cutover(
            tz_name,
            self.daily_reset_hour,
            self.daily_reset_minute,
            self.daily_reset_cooldown_minutes,
        )
    }

    #[inline]
    pub fn has_any_quota_limit(&self) -> bool {
        self.quota_limit >= 0.0
            || self.daily_quota_limit >= 0.0
            || self.weekly_quota_limit >= 0.0
            || self.monthly_quota_limit >= 0.0
    }

    pub fn check_quota_limits(
        &self,
        tz_name: &str,
        now_week: &str,
        now_month: &str,
    ) -> Result<(), &'static str> {
        crate::models::channel_quota::check_remaining_quota(
            self.db_remaining_min_micros(tz_name, now_week, now_month),
            || crate::relay::channel_quota::pending_extra_config_micros(self.id),
            0.0,
        )
    }

    pub fn has_available_quota(&self, tz_name: &str, now_week: &str, now_month: &str) -> bool {
        self.check_quota_limits(tz_name, now_week, now_month).is_ok()
    }

    pub fn has_available_quota_with_cost(
        &self,
        tz_name: &str,
        now_week: &str,
        now_month: &str,
        req_cost: f64,
    ) -> bool {
        crate::models::channel_quota::check_remaining_quota(
            self.db_remaining_min_micros(tz_name, now_week, now_month),
            || crate::relay::channel_quota::pending_extra_config_micros(self.id),
            req_cost,
        )
        .is_ok()
    }

    pub fn db_remaining_min_micros(
        &self,
        tz_name: &str,
        now_week: &str,
        now_month: &str,
    ) -> Option<(u64, &'static str)> {
        if !self.has_any_quota_limit() {
            return None;
        }
        let now_day = if self.daily_quota_limit >= 0.0 {
            self.quota_day_key(tz_name)
        } else {
            String::new()
        };
        crate::models::channel_quota::db_remaining_min_micros(
            self.quota_limit,
            self.quota_used,
            self.daily_quota_limit,
            self.daily_quota_used,
            &self.last_reset_day,
            &now_day,
            self.weekly_quota_limit,
            self.weekly_quota_used,
            &self.last_reset_week,
            now_week,
            self.monthly_quota_limit,
            self.monthly_quota_used,
            &self.last_reset_month,
            now_month,
            true,
        )
    }

    /// 判定本预设是否因已消耗额度（DB 已用 + 内存已结算待刷缓冲，不含瞬态在途预占）耗尽限额。
    /// 返回 `Some("quota_exhausted:<dim>")` 表示已耗尽，`None` 表示未限额或仍有余量。
    pub fn quota_exhausted_reason(
        &self,
        tz_name: &str,
        now_week: &str,
        now_month: &str,
    ) -> Option<&'static str> {
        let (db_rem, msg) = self.db_remaining_min_micros(tz_name, now_week, now_month)?;
        let buffered = crate::relay::channel_quota::pending_buffered_config_micros(self.id);
        (db_rem <= buffered)
            .then(|| crate::models::channel_quota::quota_exhausted_reason_from_msg(msg))
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateChannelConfigRequest {
    pub name: String,
    #[serde(default)]
    pub provider_type: String,
    pub base_url: String,
    #[serde(default)]
    pub backup_base_urls: Option<Vec<String>>,
    #[serde(default)]
    pub api_key: String,
    pub remark: Option<String>,
    #[serde(default)]
    pub sort_order: i64,
    #[serde(default = "default_rate")]
    pub rate: f64,
    #[serde(default)]
    pub priority: i64,
    #[serde(default = "default_weight")]
    pub weight: i64,
    pub quota_limit: Option<f64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    /// 日额度刷新时（0-23）
    pub daily_reset_hour: Option<i64>,
    /// 日额度刷新分（0-59）
    pub daily_reset_minute: Option<i64>,
    /// 刷新冷却分钟（0=立即）
    pub daily_reset_cooldown_minutes: Option<i64>,
    /// 额度统计方式：0=按模型折后实付价（默认），1=按站点模型计费规则原价
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    /// 1=启用, 0=禁用；缺省为启用
    #[serde(default = "default_status")]
    pub status: i64,
    pub category_id: Option<i64>,
    #[serde(default)]
    pub category_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub upstream_system: String,
    #[serde(default)]
    pub upstream_group: String,
    #[serde(default)]
    pub upstream_sync_interval_minutes: i64,
    #[serde(default)]
    pub upstream_sync_rate_add: f64,
    #[serde(default = "default_sync_mode")]
    pub upstream_sync_mode: String,
    #[serde(default)]
    pub upstream_synced_rate: Option<f64>,
    #[serde(default)]
    pub upstream_currency: String,
    #[serde(default)]
    pub site_currency: String,
    #[serde(default = "default_currency_rate")]
    pub upstream_currency_rate: f64,
    #[serde(default)]
    pub upstream_user_id: String,
    #[serde(default)]
    pub upstream_access_token: String,
    #[serde(default)]
    pub volc_ak: String,
    #[serde(default)]
    pub volc_sk: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateChannelConfigRequest {
    pub name: Option<String>,
    pub provider_type: Option<String>,
    pub base_url: Option<String>,
    pub backup_base_urls: Option<Vec<String>>,
    pub api_key: Option<String>,
    pub remark: Option<String>,
    pub sort_order: Option<i64>,
    pub rate: Option<f64>,
    pub priority: Option<i64>,
    pub weight: Option<i64>,
    pub quota_limit: Option<f64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    /// 日额度刷新时（0-23）
    pub daily_reset_hour: Option<i64>,
    /// 日额度刷新分（0-59）
    pub daily_reset_minute: Option<i64>,
    /// 刷新冷却分钟（0=立即）
    pub daily_reset_cooldown_minutes: Option<i64>,
    /// 额度统计方式：0=按模型折后实付价（默认），1=按站点模型计费规则原价
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    /// 1=启用, 0=禁用
    pub status: Option<i64>,
    /// None = 未传不改；Some(None) = 清空；Some(Some(id)) = 设置
    #[serde(
        default,
        deserialize_with = "crate::models::user::deserialize_some_option"
    )]
    pub category_id: Option<Option<i64>>,
    /// None = 未传不改；Some(None) = 清空；Some(Some(ids)) = 设置
    #[serde(
        default,
        deserialize_with = "crate::models::user::deserialize_some_option"
    )]
    pub category_ids: Option<Option<Vec<i64>>>,
    pub upstream_system: Option<String>,
    pub upstream_group: Option<String>,
    pub upstream_sync_interval_minutes: Option<i64>,
    pub upstream_sync_rate_add: Option<f64>,
    pub upstream_sync_mode: Option<String>,
    /// None = 未传不改；Some(None) = 清空；Some(Some(v)) = 设置
    #[serde(
        default,
        deserialize_with = "crate::models::user::deserialize_some_option"
    )]
    pub upstream_synced_rate: Option<Option<f64>>,
    pub upstream_currency: Option<String>,
    pub site_currency: Option<String>,
    pub upstream_currency_rate: Option<f64>,
    pub upstream_user_id: Option<String>,
    pub upstream_access_token: Option<String>,
    pub volc_ak: Option<String>,
    pub volc_sk: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ChannelConfigListResponse {
    pub data: Vec<ChannelConfigSafe>,
    pub total: i64,
}

/// 渠道分组内针对特定上游配置 (channel_configs.id) 的独立调度覆盖参数（优先级、权重与本组启用状态）。
/// 未设置（None）的字段自动回退使用上游渠道配置的默认值；渠道倍率固定跟随上游配置。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpstreamScheduleOverride {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<i64>,
    /// 当前渠道分组内该上游子渠道的启用状态（`Some(0)` = 本组关闭不参与上游调用；`None` = 启用并遵循高可用熔断规则）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<i64>,
    /// 当前渠道分组内该上游子渠道的每分钟请求数上限（`Some(rpm)` 且 `rpm > 0` 生效；`None` = 不限制）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpm_limit: Option<i64>,
    /// 系统自动关闭本组子渠道的原因（如 `"asset_domain:bad.cdn.com"`；手动关闭为 `None`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disable_reason: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct BoundChannelSummary {
    pub id: i64,
    pub name: String,
    pub group_aid: Option<String>,
    pub is_ha: bool,
    pub status: i64,
    pub effective_priority: i64,
    pub effective_weight: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_priority: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_weight: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_rpm_limit: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_disable_reason: Option<String>,
    /// 单上游渠道分组被系统自动暂时禁用的原因（如 `"quota_exhausted:daily"`；手动禁用为 `None`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_disable_reason: Option<String>,
    pub has_custom_schedule: bool,
    /// 若由系统插件自动托管（如 `tkeapi_model_source`），标识托管插件名（只读）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_by_plugin: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ChannelConfigSafe {
    pub id: i64,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    #[serde(default)]
    pub backup_base_urls: Vec<String>,
    pub api_key: String,
    pub has_api_key: bool,
    pub remark: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub yid: String,
    pub sort_order: i64,
    pub rate: f64,
    pub priority: i64,
    pub weight: i64,
    pub quota_limit: f64,
    pub quota_used: f64,
    pub daily_quota_limit: f64,
    pub daily_quota_used: f64,
    pub weekly_quota_limit: f64,
    pub weekly_quota_used: f64,
    pub monthly_quota_limit: f64,
    pub monthly_quota_used: f64,
    pub last_reset_day: String,
    pub last_reset_week: String,
    pub last_reset_month: String,
    pub daily_reset_hour: i64,
    pub daily_reset_minute: i64,
    pub daily_reset_cooldown_minutes: i64,
    pub quota_billing_mode: i64,
    pub status: i64,
    pub category_id: Option<i64>,
    #[serde(default)]
    pub category_ids: Vec<i64>,
    pub upstream_system: String,
    pub upstream_group: String,
    pub upstream_sync_interval_minutes: i64,
    pub upstream_sync_rate_add: f64,
    pub upstream_sync_mode: String,
    pub upstream_synced_rate: Option<f64>,
    pub upstream_currency: String,
    /// 上游货币符号（由上游同步符号或标准货币目录解析；未指定时为 None，前端默认按本站货币单位）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_currency_symbol: Option<String>,
    pub site_currency: String,
    pub upstream_currency_rate: f64,
    /// 托管源跨币种汇率模式（`auto` 支付设置实时汇率 / `manual` 手动指定，仅 TKEAPI 模型源托管配置透出）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency_rate_mode: Option<String>,
    pub upstream_user_id: String,
    pub upstream_access_token: String,
    pub has_upstream_access_token: bool,
    pub upstream_synced_at: Option<String>,
    pub volc_ak: String,
    pub volc_sk: String,
    pub has_volc_credentials: bool,
    pub upstream_balance: Option<f64>,
    pub upstream_balance_updated_at: Option<String>,
    #[serde(default)]
    pub bound_channel_count: i64,
    #[serde(default)]
    pub bound_channels: Vec<BoundChannelSummary>,
    /// 若由系统插件自动托管（如 `tkeapi_model_source`），标识托管插件名（只读，不可在渠道管理编辑）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_by_plugin: Option<String>,
    /// 托管插件业务源 ID（如 `tkeapi_model_sources.id`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_source_id: Option<i64>,
    /// 托管插件业务源名称（用于标签与只读提示）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_source_name: Option<String>,
}

impl From<ChannelConfig> for ChannelConfigSafe {
    /// 构建安全响应：始终脱敏上游密钥、访问令牌与火山 AK/SK，明文导出须经独立 2FA 守卫接口
    fn from(c: ChannelConfig) -> Self {
        let key = crate::models::channel::mask_secret(&c.api_key);
        let access_token = crate::models::channel::mask_secret(&c.upstream_access_token);
        let volc_ak = crate::models::channel::mask_secret(&c.volc_ak);
        let volc_sk = crate::models::channel::mask_secret(&c.volc_sk);
        let has_volc_credentials = !c.volc_ak.trim().is_empty() && !c.volc_sk.trim().is_empty();
        let cat_ids = c.parsed_category_ids();
        let cat_id = c.category_id.or_else(|| cat_ids.first().copied());
        let backup_base_urls = c.parsed_backup_base_urls();
        ChannelConfigSafe {
            id: c.id,
            name: c.name,
            provider_type: c.provider_type,
            base_url: c.base_url,
            backup_base_urls,
            has_api_key: !c.api_key.is_empty(),
            api_key: key,
            remark: c.remark,
            created_at: c.created_at.into_string(),
            updated_at: c.updated_at.into_string(),
            yid: c.yid,
            sort_order: c.sort_order,
            rate: c.rate,
            priority: c.priority,
            weight: c.weight,
            quota_limit: c.quota_limit,
            quota_used: c.quota_used,
            daily_quota_limit: c.daily_quota_limit,
            daily_quota_used: c.daily_quota_used,
            weekly_quota_limit: c.weekly_quota_limit,
            weekly_quota_used: c.weekly_quota_used,
            monthly_quota_limit: c.monthly_quota_limit,
            monthly_quota_used: c.monthly_quota_used,
            last_reset_day: c.last_reset_day,
            last_reset_week: c.last_reset_week,
            last_reset_month: c.last_reset_month,
            daily_reset_hour: c.daily_reset_hour,
            daily_reset_minute: c.daily_reset_minute,
            daily_reset_cooldown_minutes: c.daily_reset_cooldown_minutes,
            quota_billing_mode: crate::models::channel_quota::normalize_quota_billing_mode(
                c.quota_billing_mode,
            ),
            status: c.status,
            category_id: cat_id,
            category_ids: cat_ids,
            upstream_system: c.upstream_system,
            upstream_group: c.upstream_group,
            upstream_sync_interval_minutes: c.upstream_sync_interval_minutes,
            upstream_sync_rate_add: c.upstream_sync_rate_add,
            upstream_sync_mode: crate::services::upstream_rate_sync::sanitize_sync_mode(
                &c.upstream_sync_mode,
            ),
            upstream_synced_rate: c.upstream_synced_rate,
            upstream_currency: c.upstream_currency,
            upstream_currency_symbol: None,
            site_currency: c.site_currency,
            upstream_currency_rate: c.upstream_currency_rate,
            currency_rate_mode: None,
            has_upstream_access_token: !c.upstream_access_token.is_empty(),
            upstream_user_id: c.upstream_user_id,
            upstream_access_token: access_token,
            upstream_synced_at: c.upstream_synced_at.map(|t| t.into_string()),
            volc_ak,
            volc_sk,
            has_volc_credentials,
            upstream_balance: c.upstream_balance,
            upstream_balance_updated_at: c.upstream_balance_updated_at.map(|t| t.into_string()),
            bound_channel_count: 0,
            bound_channels: Vec::new(),
            managed_by_plugin: None,
            managed_source_id: None,
            managed_source_name: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ChannelConfigSyncLog {
    pub id: i64,
    pub config_id: i64,
    pub upstream_system: String,
    pub upstream_group: String,
    pub upstream_ratio: f64,
    pub rate_add: f64,
    pub upstream_currency: String,
    pub site_currency: String,
    pub currency_rate: f64,
    pub previous_rate: f64,
    pub applied_rate: f64,
    pub sync_interval_minutes: i64,
    pub trigger_type: String,
    pub status: i64,
    pub error_message: String,
    pub created_at: DbTs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelConfigSyncLogDto {
    pub id: i64,
    pub config_id: i64,
    pub upstream_system: String,
    pub upstream_group: String,
    pub upstream_ratio: f64,
    pub rate_add: f64,
    pub upstream_currency: String,
    pub site_currency: String,
    pub currency_rate: f64,
    pub previous_rate: f64,
    pub applied_rate: f64,
    pub sync_interval_minutes: i64,
    pub trigger_type: String,
    pub status: i64,
    pub error_message: String,
    pub created_at: String,
}

impl From<ChannelConfigSyncLog> for ChannelConfigSyncLogDto {
    fn from(log: ChannelConfigSyncLog) -> Self {
        Self {
            id: log.id,
            config_id: log.config_id,
            upstream_system: log.upstream_system,
            upstream_group: log.upstream_group,
            upstream_ratio: log.upstream_ratio,
            rate_add: log.rate_add,
            upstream_currency: log.upstream_currency,
            site_currency: log.site_currency,
            currency_rate: log.currency_rate,
            previous_rate: log.previous_rate,
            applied_rate: log.applied_rate,
            sync_interval_minutes: log.sync_interval_minutes,
            trigger_type: log.trigger_type,
            status: log.status,
            error_message: log.error_message,
            created_at: log.created_at.into_string(),
        }
    }
}
