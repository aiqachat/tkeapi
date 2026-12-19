/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#![allow(dead_code)]
use crate::time_system::DbTs;
use serde::{Deserialize, Serialize};

fn default_rate() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Channel {
    pub id: i64,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    #[serde(skip_serializing)]
    pub api_key: String,
    pub models: String,              // JSON array string
    pub model_mapping: String,       // JSON object string
    pub user_groups: String,         // JSON array of user level ids/keys
    pub exclude_user_groups: String, // JSON array of excluded user level ids/keys (blacklist)
    #[sqlx(default)]
    pub group_aid: Option<String>,
    #[sqlx(default)]
    pub preset_id: Option<i64>,
    #[sqlx(default)]
    pub category_id: Option<i64>,
    #[sqlx(default)]
    pub yid: Option<String>,
    pub sort_order: i64,
    pub priority: i64,
    pub weight: i64,
    pub status: i64, // 1=active, 0=disabled, 2=testing
    pub balance: Option<f64>,
    pub max_rps: Option<i64>,
    pub quota_limit: f64, // 渠道使用最大额度（上限），-1 即代表无限额
    pub quota_used: f64,  // 该渠道累计真实消耗金额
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
    /// 额度统计方式：0=按站点折后实付价（默认），1=按模型调用原价（不打折）
    #[sqlx(default)]
    #[serde(default)]
    pub quota_billing_mode: i64,
    pub config: String, // JSON extras
    pub rate: f64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    #[sqlx(default)]
    #[serde(default)]
    pub last_used_at: Option<DbTs>,
    /// 本次选路看到的高可用节点代际。失败或新的探测会推进代际，过期值不能改节点。
    #[sqlx(skip)]
    #[serde(skip)]
    pub ha_probe_generation: Option<u64>,
    /// 本次请求是否取得了单飞探测令牌。其它请求即使代际相同也不能改降级状态。
    #[sqlx(default)]
    #[serde(skip)]
    pub ha_probe_owner: bool,
    /// 运行期瞬态字段：托管路由模式（""=普通站点渠道，"self_byok"=用户自用托管，"site_supply"=站点调用用户供站托管）
    #[sqlx(skip)]
    #[serde(skip)]
    pub hosting_mode: String,
    /// 运行期瞬态字段：命中的用户托管账号 ID
    #[sqlx(skip)]
    #[serde(skip)]
    pub hosting_account_id: Option<i64>,
    /// 运行期瞬态字段：供站托管账号归属用户 ID
    #[sqlx(skip)]
    #[serde(skip)]
    pub hosting_owner_uid: Option<String>,
    /// 运行期瞬态字段：本次请求锁定的供站结算折扣（相对官方基准价 1.0）
    #[sqlx(skip)]
    #[serde(skip)]
    pub hosting_locked_discount: Option<f64>,
    /// 运行期瞬态字段：自用托管模式下的平台路由服务费率（默认 0.0 免费）
    #[sqlx(skip)]
    #[serde(skip)]
    pub hosting_self_fee_rate: f64,
    /// 运行期瞬态字段：自用托管路由允许的故障切换重试次数（含 mode=2 回退站点所需槽位）
    #[sqlx(skip)]
    #[serde(skip)]
    pub hosting_max_retries: i64,
    /// 运行期瞬态字段：上游渠道预设绑定的备用域名列表（主域名不可达时自动切换容灾）
    #[sqlx(skip)]
    #[serde(skip)]
    pub backup_base_urls: Vec<String>,
}

/// 托管模式常量（写入 logs.hosting_mode 与 Channel.hosting_mode，由基础模型持有供开源/商业双版本共享）
pub const HOSTING_MODE_SELF: &str = "self_byok";
pub const HOSTING_MODE_SUPPLY: &str = "site_supply";
/// 防递归回环请求头：托管上游出站必带，网关入站检测到即拒绝，杜绝“将本站绑回本站”的死循环攻击。
pub const HOSTING_HOP_HEADER: &str = "x-tkeapi-hosting-hop";

impl Channel {
    pub fn get_models(&self) -> Vec<String> {
        serde_json::from_str(&self.models).unwrap_or_default()
    }

    pub fn get_user_groups(&self) -> Vec<String> {
        serde_json::from_str(&self.user_groups).unwrap_or_default()
    }

    pub fn get_exclude_user_groups(&self) -> Vec<String> {
        serde_json::from_str(&self.exclude_user_groups).unwrap_or_default()
    }

    #[inline]
    pub fn has_any_quota_limit(&self) -> bool {
        self.quota_limit >= 0.0
            || self.daily_quota_limit >= 0.0
            || self.weekly_quota_limit >= 0.0
            || self.monthly_quota_limit >= 0.0
    }

    #[inline]
    pub fn has_available_quota(&self, now_day: &str, now_week: &str, now_month: &str) -> bool {
        self.has_available_quota_with_cost(now_day, now_week, now_month, 0.0)
    }

    #[inline]
    pub fn has_available_quota_with_cost(
        &self,
        now_day: &str,
        now_week: &str,
        now_month: &str,
        req_cost: f64,
    ) -> bool {
        crate::models::channel_quota::check_remaining_quota(
            self.db_remaining_min_micros(now_day, now_week, now_month),
            || crate::relay::channel_quota::pending_extra_channel_micros(self.id),
            req_cost,
        )
        .is_ok()
    }

    #[inline]
    pub fn matches_model(&self, pattern_model: &str, pattern_mids: &[String]) -> bool {
        let m = self.models.trim();
        m.contains(pattern_model) || pattern_mids.iter().any(|p| m.contains(p))
    }

    #[inline]
    pub fn matches_user_group(&self, ug_str: &str, level_str: &str) -> bool {
        let ug = self.user_groups.trim();
        ug.is_empty() || ug == "[]" || ug.contains(ug_str) || ug.contains(level_str)
    }

    pub fn get_model_mapping(&self) -> std::collections::HashMap<String, String> {
        serde_json::from_str(&self.model_mapping).unwrap_or_default()
    }

    /// 按精确 key（如模型唯一 `mid`）查找渠道映射，未命中返回 `None`。
    pub fn resolve_model_by_exact_key(&self, key: &str) -> Option<String> {
        let k = key.trim();
        if k.is_empty() {
            return None;
        }
        self.get_model_mapping().get(k).cloned()
    }

    pub fn resolve_model(&self, model: &str) -> String {
        let mapping = self.get_model_mapping();

        // 1. Exact match
        if let Some(target) = mapping.get(model) {
            return target.clone();
        }

        // 2. Regex match (keys starting with '/')
        for (pattern, target) in &mapping {
            if pattern.starts_with('/') {
                let p = pattern.trim_matches('/');
                if let Ok(re) = regex::Regex::new(p) {
                    if re.is_match(model) {
                        return target.clone();
                    }
                }
            }
        }

        model.to_string()
    }

    /// 获取渠道的 TOS 存储配置：返回 Some(过期天数) 表示开启，None 表示未开启
    pub fn tos_storage(&self) -> Option<i64> {
        let cfg: serde_json::Value = serde_json::from_str(&self.config).ok()?;
        if !cfg.get("tos_storage_enabled")?.as_bool()? {
            return None;
        }
        Some(
            cfg.get("tos_storage_days")
                .and_then(|d| d.as_i64())
                .unwrap_or(1),
        )
    }

    /// 渠道指定的站点对象存储配置 ID（如 `tos_xxx`，兼容旧版厂商名 `tos`/`cos`）；空则跟随站点默认存储
    pub fn tos_storage_provider(&self) -> Option<String> {
        let cfg: serde_json::Value = serde_json::from_str(&self.config).ok()?;
        cfg.get("tos_storage_provider")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    /// 对象存储转存上下文：`(channel_id, 过期天数, 可选厂商)`；未开启则 None
    pub fn storage_persist(&self) -> Option<(i64, i64, Option<String>)> {
        let days = self.tos_storage()?;
        Some((self.id, days, self.tos_storage_provider()))
    }

    /// 渠道是否转存 base64 数据（未显式关闭时默认为开 true）
    pub fn tos_storage_b64(&self) -> bool {
        let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&self.config) else {
            return true;
        };
        cfg.get("tos_storage_b64_enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    pub fn check_quota_limits(
        &self,
        now_day: &str,
        now_week: &str,
        now_month: &str,
    ) -> Result<(), &'static str> {
        crate::models::channel_quota::check_remaining_quota(
            self.db_remaining_min_micros(now_day, now_week, now_month),
            || crate::relay::channel_quota::pending_extra_channel_micros(self.id),
            0.0,
        )
    }

    #[inline]
    pub fn db_remaining_min_micros(
        &self,
        now_day: &str,
        now_week: &str,
        now_month: &str,
    ) -> Option<(u64, &'static str)> {
        if !self.has_any_quota_limit() {
            return None;
        }
        crate::models::channel_quota::db_remaining_min_micros(
            self.quota_limit,
            self.quota_used,
            self.daily_quota_limit,
            self.daily_quota_used,
            &self.last_reset_day,
            now_day,
            self.weekly_quota_limit,
            self.weekly_quota_used,
            &self.last_reset_week,
            now_week,
            self.monthly_quota_limit,
            self.monthly_quota_used,
            &self.last_reset_month,
            now_month,
            false,
        )
    }

    /// 获取当前渠道分组针对指定上游配置 (channel_configs.id) 的独立调度覆盖参数（优先级、权重与本组启用状态）
    pub fn get_upstream_override(
        &self,
        config_id: i64,
    ) -> Option<crate::models::channel_config::UpstreamScheduleOverride> {
        if !self.config.contains("upstream_overrides") {
            return None;
        }
        let cfg_val: serde_json::Value = serde_json::from_str(&self.config).ok()?;
        extract_upstream_override(&cfg_val, config_id)
    }

    /// 是否为用户自用托管路由渠道（BYOK）
    #[inline]
    pub fn is_self_hosting(&self) -> bool {
        self.hosting_mode == HOSTING_MODE_SELF
    }

    /// 是否为站点调用用户供站托管渠道
    #[inline]
    pub fn is_site_supply_hosting(&self) -> bool {
        self.hosting_mode == HOSTING_MODE_SUPPLY
    }

    /// 是否属于任意接口托管路由渠道（自用或供站；转发时须加防环头并走安全出站校验）
    #[inline]
    pub fn is_any_hosting(&self) -> bool {
        !self.hosting_mode.is_empty()
    }

    /// 是否由「TKEAPI模型源运营」插件自动托管的渠道（出站转发时自动附加插件专用头，配合上游专用密钥隔离）
    #[inline]
    pub fn is_tkeapi_model_source_managed(&self) -> bool {
        self.yid.as_deref().is_some_and(|y| {
            y.starts_with(
                crate::api::plugins::tkeapi_model_source::resale::MANAGED_CONFIG_YID_PREFIX,
            )
        }) || self.group_aid.as_deref().is_some_and(|g| {
            g.starts_with(
                crate::api::plugins::tkeapi_model_source::resale::MANAGED_CHANNEL_GROUP_AID_PREFIX,
            )
        })
    }

    /// 落库锁定费率/折扣快照：自用模式锁提交时刻服务费率，供站模式锁供给折扣
    #[inline]
    pub fn effective_hosting_locked_rate(&self) -> Option<f64> {
        if self.is_self_hosting() {
            Some(self.hosting_self_fee_rate)
        } else {
            self.hosting_locked_discount
        }
    }

    /// 将当前渠道分组的独立覆盖参数（优先级、权重、本组启用状态、RPM 限制）叠加到上游默认配置，未单独设置的字段回退使用上游默认值；渠道倍率固定使用上游配置值
    pub fn resolve_upstream_config(
        &self,
        cfg: &crate::models::ChannelConfig,
    ) -> crate::models::ChannelConfig {
        apply_upstream_override(cfg, self.get_upstream_override(cfg.id))
    }
}

/// 复用已解析的渠道分组 `cfg_val` 叠加覆盖参数（避免循环内对同一 `config` JSON 重复反序列化）
#[inline]
pub fn resolve_upstream_config_with_val(
    cfg_val: &serde_json::Value,
    cfg: &crate::models::ChannelConfig,
) -> crate::models::ChannelConfig {
    apply_upstream_override(cfg, extract_upstream_override(cfg_val, cfg.id))
}

#[inline]
fn apply_upstream_override(
    cfg: &crate::models::ChannelConfig,
    ov: Option<crate::models::channel_config::UpstreamScheduleOverride>,
) -> crate::models::ChannelConfig {
    let mut resolved = cfg.clone();
    if let Some(ov) = ov {
        if let Some(priority) = ov.priority {
            resolved.priority = priority;
        }
        if let Some(weight) = ov.weight {
            resolved.weight = weight;
        }
        if ov.status == Some(0) {
            resolved.status = 0;
        }
        if let Some(rpm) = ov.rpm_limit {
            resolved.rpm_limit = rpm.max(0);
        }
    }
    resolved
}

/// 从渠道分组 `config` JSON 顶层提取单上游渠道分组的系统自动暂时禁用原因（如 `"quota_exhausted:daily"`）
pub fn extract_channel_disable_reason(cfg_val: &serde_json::Value) -> Option<String> {
    cfg_val
        .get("disable_reason")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 从渠道分组 `config` JSON 中提取指定上游配置 (`config_id`) 的调度覆盖参数（优先级、权重、本组启用状态、RPM 限制）
pub fn extract_upstream_override(
    cfg_val: &serde_json::Value,
    config_id: i64,
) -> Option<crate::models::channel_config::UpstreamScheduleOverride> {
    let map = cfg_val.get("upstream_overrides")?.as_object()?;
    let entry = map.get(&config_id.to_string())?;
    let mut ov: crate::models::channel_config::UpstreamScheduleOverride =
        serde_json::from_value(entry.clone()).ok()?;
    if let Some(w) = ov.weight {
        if w < 1 {
            ov.weight = Some(1);
        }
    }
    if ov.status.is_some() && ov.status != Some(0) {
        ov.status = None;
    }
    if ov.status != Some(0) {
        ov.disable_reason = None;
    }
    if let Some(rpm) = ov.rpm_limit {
        if rpm <= 0 {
            ov.rpm_limit = None;
        }
    }
    if ov.priority.is_none()
        && ov.weight.is_none()
        && ov.status.is_none()
        && ov.rpm_limit.is_none()
    {
        None
    } else {
        Some(ov)
    }
}

/// 从渠道分组 `config` JSON 中提取指定模型在高可用组下被显式禁用的子渠道 ID 集合 (`ha_model_disabled_subs`)
/// 兼容 key 为请求 `model` 或模型 `mids` 的情况
pub fn extract_ha_model_disabled_subs(
    cfg_val: &serde_json::Value,
    model: &str,
    mids: &[String],
) -> std::collections::HashSet<i64> {
    let Some(map) = cfg_val
        .get("ha_model_disabled_subs")
        .and_then(|v| v.as_object())
    else {
        return std::collections::HashSet::new();
    };
    std::iter::once(model)
        .chain(mids.iter().map(String::as_str))
        .filter_map(|k| map.get(k)?.as_array())
        .flatten()
        .filter_map(|v| v.as_i64().or_else(|| v.as_str()?.trim().parse().ok()))
        .filter(|&id| id > 0)
        .collect()
}

#[derive(Debug, Deserialize)]
pub struct CreateChannelRequest {
    pub name: String,
    pub provider_type: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub models: Vec<String>,
    pub model_mapping: Option<std::collections::HashMap<String, String>>,
    pub user_groups: Option<Vec<String>>,
    pub exclude_user_groups: Option<Vec<String>>,
    pub group_aid: Option<String>,
    pub preset_id: Option<i64>,
    pub category_id: Option<i64>,
    pub sort_order: Option<i64>,
    pub priority: Option<i64>,
    pub weight: Option<i64>,
    pub max_rps: Option<i64>,
    pub quota_limit: Option<f64>,
    pub quota_used: Option<f64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    pub config: Option<serde_json::Value>,
    #[serde(default = "default_rate")]
    pub rate: f64,
}

#[derive(Debug, Deserialize)]
pub struct UpdateChannelRequest {
    pub name: Option<String>,
    pub provider_type: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
    pub models: Option<Vec<String>>,
    pub model_mapping: Option<std::collections::HashMap<String, String>>,
    pub user_groups: Option<Vec<String>>,
    pub exclude_user_groups: Option<Vec<String>>,
    pub group_aid: Option<String>,
    #[serde(
        default,
        deserialize_with = "crate::models::user::deserialize_some_option"
    )]
    pub preset_id: Option<Option<i64>>,
    /// None = 未传不改；Some(None) = 清空；Some(Some(id)) = 设置
    #[serde(
        default,
        deserialize_with = "crate::models::user::deserialize_some_option"
    )]
    pub category_id: Option<Option<i64>>,
    pub sort_order: Option<i64>,
    pub priority: Option<i64>,
    pub weight: Option<i64>,
    pub status: Option<i64>,
    pub max_rps: Option<i64>,
    pub quota_limit: Option<f64>,
    pub quota_used: Option<f64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    pub config: Option<serde_json::Value>,
    pub rate: Option<f64>,
    /// 显式将因额度耗尽自动暂停的渠道分组转为手动永久禁用（清除顶层 `config.disable_reason`，后续额度恢复不再自动启用）
    #[serde(default)]
    pub clear_auto_disable_reason: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct SiteStorageProfileBrief {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub bucket: String,
    pub region: String,
    pub is_default: bool,
}

#[derive(Debug, Serialize)]
pub struct SiteStorageBrief {
    pub default_provider: String,
    pub configured_providers: Vec<&'static str>,
    pub default_profile_id: String,
    pub profiles: Vec<SiteStorageProfileBrief>,
}

#[derive(Debug, Serialize)]
pub struct ChannelListResponse {
    pub data: Vec<ChannelSafe>,
    pub total: i64,
    pub meltdown_map: std::collections::HashMap<i64, serde_json::Value>,
    pub site_storage: SiteStorageBrief,
}

/// Channel without API key for safe serialization
#[derive(Debug, Serialize)]
pub struct ChannelSafe {
    pub id: i64,
    pub name: String,
    pub provider_type: String,
    pub base_url: String,
    pub api_key: String,
    pub models: Vec<String>,
    pub model_mapping: std::collections::HashMap<String, String>,
    pub user_groups: Vec<String>,
    pub exclude_user_groups: Vec<String>,
    pub group_aid: Option<String>,
    pub preset_id: Option<i64>,
    pub category_id: Option<i64>,
    pub sort_order: i64,
    pub priority: i64,
    pub weight: i64,
    pub status: i64,
    pub balance: Option<f64>,
    pub max_rps: Option<i64>,
    pub quota_limit: f64, // 渠道额度上限
    pub quota_used: f64,  // 当前消耗总计
    pub daily_quota_limit: f64,
    pub daily_quota_used: f64,
    pub weekly_quota_limit: f64,
    pub weekly_quota_used: f64,
    pub monthly_quota_limit: f64,
    pub monthly_quota_used: f64,
    pub last_reset_day: String,
    pub last_reset_week: String,
    pub last_reset_month: String,
    pub quota_billing_mode: i64,
    pub rate: f64,
    pub created_at: String,
    pub updated_at: String,
    pub last_used_at: Option<String>,
    pub config: serde_json::Value,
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

impl From<Channel> for ChannelSafe {
    /// 构建安全响应：始终脱敏上游 `api_key`，杜绝列表或写后回显透传明文密钥
    fn from(ch: Channel) -> Self {
        let models = ch.get_models();
        let model_mapping = ch.get_model_mapping();
        let user_groups = ch.get_user_groups();
        let exclude_user_groups = ch.get_exclude_user_groups();
        let key = mask_secret(&ch.api_key);
        Self {
            id: ch.id,
            name: ch.name,
            provider_type: ch.provider_type,
            base_url: ch.base_url,
            api_key: key,
            models,
            model_mapping,
            user_groups,
            exclude_user_groups,
            group_aid: ch.group_aid,
            preset_id: ch.preset_id,
            category_id: ch.category_id,
            sort_order: ch.sort_order,
            priority: ch.priority,
            weight: ch.weight,
            status: ch.status,
            balance: ch.balance,
            max_rps: ch.max_rps,
            quota_limit: ch.quota_limit,
            quota_used: ch.quota_used,
            daily_quota_limit: ch.daily_quota_limit,
            daily_quota_used: ch.daily_quota_used,
            weekly_quota_limit: ch.weekly_quota_limit,
            weekly_quota_used: ch.weekly_quota_used,
            monthly_quota_limit: ch.monthly_quota_limit,
            monthly_quota_used: ch.monthly_quota_used,
            last_reset_day: ch.last_reset_day,
            last_reset_week: ch.last_reset_week,
            last_reset_month: ch.last_reset_month,
            quota_billing_mode: crate::models::channel_quota::normalize_quota_billing_mode(
                ch.quota_billing_mode,
            ),
            rate: ch.rate,
            created_at: ch.created_at.into_string(),
            updated_at: ch.updated_at.into_string(),
            last_used_at: ch.last_used_at.map(|t| t.into_string()),
            config: serde_json::from_str(&ch.config).unwrap_or(serde_json::json!({})),
            managed_by_plugin: None,
            managed_source_id: None,
            managed_source_name: None,
        }
    }
}

/// 渠道分组分类（图片 / 视频 / 聊天等，支持一级与二级分类）
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ChannelCategory {
    pub id: i64,
    #[sqlx(default)]
    #[serde(default)]
    pub parent_id: Option<i64>,
    pub name: String,
    #[sqlx(default)]
    pub name_en: String,
    pub sort_order: i64,
    pub is_active: i64,
    #[serde(default)]
    pub is_system: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

#[derive(Debug, Deserialize)]
pub struct ChannelCategoryRequest {
    pub name: String,
    pub name_en: Option<String>,
    pub sort_order: i64,
    pub is_active: i64,
    #[serde(default)]
    pub parent_id: Option<i64>,
}

/// 脱敏工具：保留前4后4字符，中间用 ****** 替代；短于8字符则全部隐藏
pub fn mask_secret(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() > 8 {
        let prefix: String = chars[..4].iter().collect();
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        format!("{}******{}", prefix, suffix)
    } else if !s.is_empty() {
        "******".to_string()
    } else {
        String::new()
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TestChannelRequest {
    pub model: Option<String>,
    #[serde(default)]
    pub model_mid: Option<String>,
    pub forward_rule_id: Option<i64>,
    pub sub_channel_id: Option<i64>,
    pub entry_path: Option<String>,
    pub scenario: Option<String>,
    pub custom_body: Option<serde_json::Value>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ChannelConfig;
    use crate::time_system::DbTs;

    fn sample_config() -> ChannelConfig {
        ChannelConfig {
            id: 42,
            name: "Default Preset".to_string(),
            provider_type: "openai".to_string(),
            base_url: "https://api.example.com".to_string(),
            backup_base_urls: "[]".to_string(),
            api_key: "sk-test".to_string(),
            remark: None,
            created_at: DbTs::default(),
            updated_at: DbTs::default(),
            yid: "30042".to_string(),
            sort_order: 0,
            rate: 1.0,
            priority: 5,
            weight: 2,
            quota_limit: -1.0,
            quota_used: 0.0,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            last_reset_day: String::new(),
            last_reset_week: String::new(),
            last_reset_month: String::new(),
            daily_reset_hour: 0,
            daily_reset_minute: 0,
            daily_reset_cooldown_minutes: 0,
            quota_billing_mode: 0,
            status: 1,
            category_id: None,
            category_ids: "[]".to_string(),
            upstream_system: String::new(),
            upstream_group: String::new(),
            upstream_sync_interval_minutes: 0,
            upstream_sync_rate_add: 0.0,
            upstream_sync_mode: "apply".to_string(),
            upstream_synced_rate: None,
            upstream_currency: String::new(),
            site_currency: String::new(),
            upstream_currency_rate: 1.0,
            upstream_user_id: String::new(),
            upstream_access_token: String::new(),
            upstream_synced_at: None,
            volc_ak: String::new(),
            volc_sk: String::new(),
            upstream_balance: None,
            upstream_balance_updated_at: None,
            rpm_limit: 0,
            hosting_account_id: None,
            hosting_owner_uid: String::new(),
        }
    }

    fn sample_channel(config_json: &str) -> Channel {
        Channel {
            id: 1,
            name: "Group A".to_string(),
            provider_type: "high_availability_group".to_string(),
            base_url: String::new(),
            api_key: String::new(),
            models: "[]".to_string(),
            model_mapping: "{}".to_string(),
            user_groups: "[]".to_string(),
            exclude_user_groups: "[]".to_string(),
            group_aid: Some("1001".to_string()),
            preset_id: None,
            category_id: None,
            yid: None,
            sort_order: 0,
            priority: 0,
            weight: 1,
            status: 1,
            balance: None,
            max_rps: None,
            quota_limit: -1.0,
            quota_used: 0.0,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            last_reset_day: String::new(),
            last_reset_week: String::new(),
            last_reset_month: String::new(),
            quota_billing_mode: 0,
            config: config_json.to_string(),
            rate: 1.0,
            created_at: DbTs::default(),
            updated_at: DbTs::default(),
            last_used_at: None,
            ha_probe_generation: None,
            ha_probe_owner: false,
            hosting_mode: String::new(),
            hosting_account_id: None,
            hosting_owner_uid: None,
            hosting_locked_discount: None,
            hosting_self_fee_rate: 0.0,
            hosting_max_retries: 0,
            backup_base_urls: Vec::new(),
        }
    }

    #[test]
    fn resolve_upstream_config_falls_back_to_default_when_not_overridden() {
        let cfg = sample_config();
        let ch = sample_channel(r#"{"sub_channels":[42]}"#);
        assert!(ch.get_upstream_override(42).is_none());
        let resolved = ch.resolve_upstream_config(&cfg);
        assert!((resolved.rate - 1.0).abs() < 1e-6);
        assert_eq!(resolved.priority, 5);
        assert_eq!(resolved.weight, 2);
    }

    #[test]
    fn resolve_upstream_config_applies_partial_and_full_overrides() {
        let cfg = sample_config();
        let ch_partial = sample_channel(
            r#"{"sub_channels":[42],"upstream_overrides":{"42":{"priority":20}}}"#,
        );
        let resolved_partial = ch_partial.resolve_upstream_config(&cfg);
        assert!((resolved_partial.rate - 1.0).abs() < 1e-6);
        assert_eq!(resolved_partial.priority, 20);
        assert_eq!(resolved_partial.weight, 2); // falls back to cfg.weight

        let ch_full = sample_channel(
            r#"{"sub_channels":[42],"upstream_overrides":{"42":{"rate":0.75,"priority":10,"weight":8}}}"#,
        );
        let resolved_full = ch_full.resolve_upstream_config(&cfg);
        // 渠道倍率不可按分组覆盖，始终保持上游预设默认值 1.0
        assert!((resolved_full.rate - 1.0).abs() < 1e-6);
        assert_eq!(resolved_full.priority, 10);
        assert_eq!(resolved_full.weight, 8);
        assert_eq!(resolved_full.status, 1);

        let ch_disabled = sample_channel(
            r#"{"sub_channels":[42],"upstream_overrides":{"42":{"status":0}}}"#,
        );
        let resolved_disabled = ch_disabled.resolve_upstream_config(&cfg);
        assert_eq!(resolved_disabled.status, 0);
        assert_eq!(resolved_disabled.priority, 5);
        assert_eq!(resolved_disabled.weight, 2);
        assert_eq!(resolved_disabled.rpm_limit, 0);

        let ch_rpm = sample_channel(
            r#"{"sub_channels":[42],"upstream_overrides":{"42":{"rpm_limit":3}}}"#,
        );
        let resolved_rpm = ch_rpm.resolve_upstream_config(&cfg);
        assert_eq!(resolved_rpm.rpm_limit, 3);
        assert_eq!(resolved_rpm.priority, 5);
        assert_eq!(resolved_rpm.weight, 2);

        let ch_reason = sample_channel(
            r#"{"sub_channels":[42],"upstream_overrides":{"42":{"status":0,"disable_reason":"asset_domain:bad.cdn.com"}}}"#,
        );
        let ov_reason = ch_reason.get_upstream_override(42).unwrap();
        assert_eq!(ov_reason.status, Some(0));
        assert_eq!(
            ov_reason.disable_reason.as_deref(),
            Some("asset_domain:bad.cdn.com")
        );

        // 未禁用时残留的 disable_reason 自动剥离
        let ch_stale = sample_channel(
            r#"{"sub_channels":[42],"upstream_overrides":{"42":{"disable_reason":"asset_domain:bad.cdn.com"}}}"#,
        );
        assert!(ch_stale.get_upstream_override(42).is_none());
    }

    #[test]
    fn extract_ha_model_disabled_subs_matches_model_and_mids() {
        let cfg: serde_json::Value = serde_json::from_str(
            r#"{"sub_channels":[10,20,30],"ha_model_disabled_subs":{"doubao-4.0":[20],"303225":["30"]}}"#,
        )
        .unwrap();
        let disabled = extract_ha_model_disabled_subs(&cfg, "doubao-4.0", &["303225".to_string()]);
        assert!(disabled.contains(&20));
        assert!(disabled.contains(&30));
        assert!(!disabled.contains(&10));

        let other = extract_ha_model_disabled_subs(&cfg, "doubao-4.5", &[]);
        assert!(other.is_empty());
    }
}
