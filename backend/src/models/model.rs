/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#![allow(dead_code)]
use crate::time_system::DbTs;
use chrono::{Datelike, Timelike};
use serde::{Deserialize, Serialize};

/// 模型绑定的 TKEAPI 上游模型源摘要（仅后台模型列表查询填充，非表字段）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelTkeapiSourceRef {
    pub source_id: i64,
    pub source_name: String,
    pub remote_model_id: String,
    pub is_active: i64,
    /// 当前绑定是否实际生效「自动提底价和销售价」（仅加点/系数定价策略支持）
    #[serde(default)]
    pub auto_raise_both: bool,
    /// 当前绑定是否处于「价格同步」模式（1:1 实时跟随源站拿货成本双向自动同步）
    #[serde(default)]
    pub price_sync: bool,
    /// 当前绑定是否显式例外关闭后台定时自动同步（`auto_sync_minutes == 0`）
    #[serde(default)]
    pub auto_sync_off: bool,
}

/// 模型归属的系统插件摘要（仅后台模型列表查询填充，非表字段）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPluginSource {
    pub plugin_name: String,
    pub plugin_title: String,
}

#[inline]
fn default_discount_one() -> f64 {
    1.0
}

/// 规范化正倍率：非有限或 <= 0 回退为 1.0（原价不打折）
#[inline]
pub fn normalize_positive_discount(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        1.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Model {
    pub id: i64,
    pub mid: String, // 6位系统识别码，永久不变
    pub name: String,
    pub model_id: String,
    #[sqlx(default)]
    pub original_id: String,
    #[sqlx(default)]
    pub model_id_alias: String, // 模型ID别名映射值，非空时上游请求使用此ID替代model_id
    pub provider_id: Option<i64>,
    pub type_id: Option<i64>,
    pub api_provider_id: Option<i64>,
    pub billing_rule_id: Option<i64>,
    pub pre_deduction: f64,
    pub is_active: i64,
    pub forward_rule_ids: Option<String>,
    pub enable_log_content: i64,
    #[sqlx(default)]
    pub site_discount: f64, // API折扣限价倍率（开启时折扣不低于此值，1.0=原价）
    #[sqlx(default)]
    pub site_discount_enabled: i64, // API折扣限价开关（0=关，1=开）
    #[sqlx(default)]
    #[serde(default)]
    pub voucher_site_discount: f64, // 卡券折扣限价倍率（开启时卡券/会员面值折扣不低于此值，1.0=原价）
    #[sqlx(default)]
    #[serde(default)]
    pub voucher_site_discount_enabled: i64, // 卡券折扣限价开关（0=未设置回退遵循API折扣限价，1=独立启用）
    #[sqlx(default)]
    pub global_discount: f64, // 全站折扣倍率
    #[sqlx(default)]
    pub global_discount_enabled: i64, // 全站折扣开关（0=关，1=开）
    /// 聊天模型缓存读取 API 折扣限价倍率（site_discount_enabled=1 且 cache_read_site_discount_enabled=1 时生效，未单独开启时跟随 site_discount）
    #[sqlx(default)]
    #[serde(default = "default_discount_one")]
    pub cache_read_site_discount: f64,
    /// 聊天模型缓存读取 API 折扣限价独立开关（0=跟随模型 API 折扣限价，1=单独设置）
    #[sqlx(default)]
    #[serde(default)]
    pub cache_read_site_discount_enabled: i64,
    /// 聊天模型缓存读取卡券折扣限价倍率（voucher_site_discount_enabled=1 且 cache_read_voucher_site_discount_enabled=1 时生效，未单独开启时跟随 voucher_site_discount）
    #[sqlx(default)]
    #[serde(default = "default_discount_one")]
    pub cache_read_voucher_site_discount: f64,
    /// 聊天模型缓存读取卡券折扣限价独立开关（0=跟随模型卡券折扣限价，1=单独设置）
    #[sqlx(default)]
    #[serde(default)]
    pub cache_read_voucher_site_discount_enabled: i64,
    /// 聊天模型缓存读取全站折扣倍率（global_discount_enabled=1 且 cache_read_global_discount_enabled=1 时生效，未单独开启时跟随 global_discount）
    #[sqlx(default)]
    #[serde(default = "default_discount_one")]
    pub cache_read_global_discount: f64,
    /// 聊天模型缓存读取全站折扣独立开关（0=跟随模型全站折扣，1=单独设置）
    #[sqlx(default)]
    #[serde(default)]
    pub cache_read_global_discount_enabled: i64,
    /// 折扣限价 / 全站折扣的按天时段规划。`enabled=false` 或空串时使用上面的统一折扣
    #[sqlx(default)]
    #[serde(default)]
    pub discount_schedule: String,
    /// 聊天模型缓存命中控制策略 JSON（默认空串关闭；仅 models 表持有，model_library 缺省为空）
    #[sqlx(default)]
    #[serde(default)]
    pub cache_hit_policy: String,
    #[sqlx(default)]
    pub logo: Option<String>,
    #[sqlx(default)]
    pub remark: Option<String>,
    #[sqlx(default)]
    pub description: Option<String>,
    #[sqlx(default)]
    pub feature_attributes: Option<String>,
    /// 来源模型库 mid；自建上架为空
    #[sqlx(default)]
    #[serde(default)]
    pub library_mid: Option<String>,
    /// 1=上架（可调用/进渠道/进广场），0=下架（在模型库）
    #[sqlx(default)]
    #[serde(default)]
    pub is_listed: i64,
    /// 模型库列表：已被上架的份数（非表字段）
    #[sqlx(skip)]
    #[serde(default)]
    pub listed_count: i64,
    /// 模型库条目：catalog=预置目录，unlisted=从运营列表回到仓库的模型行。仓库界面不另标状态。
    #[sqlx(skip)]
    #[serde(default)]
    pub library_kind: Option<String>,
    #[sqlx(default)]
    #[serde(default)]
    pub sort_order: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    /// 模型最近一次真实调用时间（内存节流批量异步落库，非实时；model_library 缺省为 None）
    #[sqlx(default)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<DbTs>,
    #[sqlx(default)]
    pub type_name: Option<String>,
    /// 绑定的 TKEAPI 上游模型源列表（仅后台模型列表填充，非表字段）
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tkeapi_sources: Vec<ModelTkeapiSourceRef>,
    /// 归属的系统插件信息（非空代表系统插件模型：不可删除，标签展示来源于对应插件）
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_source: Option<ModelPluginSource>,
    /// 是否已绑定可用模型渠道（仅后台运营模型列表与更新接口填充，非表字段）
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_channel: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct BillingRule {
    pub id: i64,
    pub name: String,
    pub billing_type: String,
    pub prompt_rate: f64,
    pub completion_rate: f64,
    #[sqlx(default)]
    pub cached_rate: f64,
    #[sqlx(default)]
    pub claude_cache_creation_rate: f64,
    #[sqlx(default)]
    pub claude_cache_read_rate: f64,
    pub fixed_rate: f64,
    pub duration_rate: f64,
    pub billing_rule: String,
    pub pricing_tiers: String,
    pub extended_config: String,
    #[sqlx(default)]
    pub provider_id: Option<i64>,
    #[sqlx(default)]
    pub type_id: Option<i64>,
    pub is_active: i64,
    pub is_system: i64,
    pub pid: String,
    #[sqlx(default)]
    pub pricing_type: String,
    #[sqlx(default)]
    pub sort_order: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    #[sqlx(default)]
    #[serde(default = "default_applied_multiplier")]
    pub applied_multiplier: f64,
    #[sqlx(default)]
    #[serde(skip)]
    pub is_multiplier_applied: bool,
}

fn default_applied_multiplier() -> f64 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeMultiplier {
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub end: String,
    pub multiplier: f64,
    /// ISO 星期 1=周一 … 7=周日。空或缺省 = 每天
    #[serde(default, deserialize_with = "deserialize_days")]
    pub days: Vec<u8>,
    /// 勾选日全天生效，不看 start/end；与同日时段并存时时段优先
    #[serde(default)]
    pub all_day: bool,
}

fn deserialize_days<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<u8>, D::Error> {
    Ok(Option::<Vec<u8>>::deserialize(deserializer)?.unwrap_or_default())
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct TimeMultiplierConfig {
    #[serde(default)]
    pub(crate) enable_time_multipliers: bool,
    #[serde(default)]
    invert_time_multipliers: bool,
    /// 反向开启时，未命中时段且当天没有全天规则时用此倍率；缺省则兼容旧逻辑 `1/窗口倍率`
    #[serde(default)]
    invert_remainder_multiplier: Option<f64>,
    #[serde(default)]
    time_multipliers: Vec<TimeMultiplier>,
}

fn prev_weekday(weekday: chrono::Weekday) -> chrono::Weekday {
    use chrono::Weekday::*;
    match weekday {
        Mon => Sun,
        Tue => Mon,
        Wed => Tue,
        Thu => Wed,
        Fri => Thu,
        Sat => Fri,
        Sun => Sat,
    }
}

fn weekday_applies(days: &[u8], weekday: chrono::Weekday) -> bool {
    if days.is_empty() {
        return true;
    }
    let n = weekday.number_from_monday() as u8;
    days.contains(&n)
}

fn invert_remainder(multipliers: &[TimeMultiplier], weekday: chrono::Weekday) -> f64 {
    let Some(item) = multipliers
        .iter()
        .find(|item| !item.all_day && weekday_applies(&item.days, weekday))
    else {
        return 1.0;
    };
    if item.multiplier <= 0.0 {
        1.0
    } else {
        1.0 / item.multiplier
    }
}

fn invert_rest_rate(
    multipliers: &[TimeMultiplier],
    weekday: chrono::Weekday,
    remainder: Option<f64>,
) -> f64 {
    if let Some(r) = remainder {
        if finite_non_negative(r) {
            return r;
        }
    }
    if !multipliers
        .iter()
        .any(|item| !item.all_day && weekday_applies(&item.days, weekday))
    {
        return 1.0;
    }
    invert_remainder(multipliers, weekday)
}

fn day_has_all_day(multipliers: &[TimeMultiplier], weekday: chrono::Weekday) -> bool {
    multipliers
        .iter()
        .any(|item| item.all_day && weekday_applies(&item.days, weekday))
}

/// 半开区间 `[start, end)`；跨天窗口归属起始日，次日凌晨仍按起始日的 `days` 判定
fn interval_matches(
    item: &TimeMultiplier,
    current_time: chrono::NaiveTime,
    weekday: chrono::Weekday,
) -> bool {
    if item.all_day {
        return false;
    }
    let Ok(start_t) = chrono::NaiveTime::parse_from_str(&item.start, "%H:%M") else {
        return false;
    };
    let Ok(end_t) = chrono::NaiveTime::parse_from_str(&item.end, "%H:%M") else {
        return false;
    };
    if start_t > end_t {
        if current_time >= start_t {
            weekday_applies(&item.days, weekday)
        } else if current_time < end_t {
            weekday_applies(&item.days, prev_weekday(weekday))
        } else {
            false
        }
    } else {
        current_time >= start_t && current_time < end_t && weekday_applies(&item.days, weekday)
    }
}

fn resolve_time_multiplier(
    multipliers: &[TimeMultiplier],
    invert: bool,
    remainder: Option<f64>,
    current_time: chrono::NaiveTime,
    weekday: chrono::Weekday,
) -> f64 {
    if multipliers.is_empty() {
        return 1.0;
    }
    let has_valid_remainder = remainder.is_some_and(finite_non_negative);
    let matched = multipliers
        .iter()
        .find(|item| interval_matches(item, current_time, weekday));
    if let Some(item) = matched {
        // 未填剩余倍率时保持旧反向：窗口改成 1.00；填了则窗口用填写值（即模型当前价）
        if invert && !has_valid_remainder && !day_has_all_day(multipliers, weekday) {
            return 1.0;
        }
        return if finite_non_negative(item.multiplier) {
            item.multiplier
        } else {
            1.0
        };
    }
    if let Some(item) = multipliers
        .iter()
        .find(|item| item.all_day && weekday_applies(&item.days, weekday))
    {
        return if finite_non_negative(item.multiplier) {
            item.multiplier
        } else {
            1.0
        };
    }
    // 未规划倍率是一等配置：只要填了就生效，不必再开 invert。
    // 旧反向（invert 且未填剩余）仍走倒数。
    if has_valid_remainder || invert {
        invert_rest_rate(multipliers, weekday, remainder)
    } else {
        1.0
    }
}

/// 从计费规则 `extended_config` JSON 文本解析已启用的时段倍率配置（供中继与模型源巡检共用，避免循环内重复解析）
pub(crate) fn parse_enabled_time_multiplier_config(
    extended_config: &str,
) -> Option<TimeMultiplierConfig> {
    if extended_config.is_empty() || extended_config == "{}" {
        return None;
    }
    serde_json::from_str::<TimeMultiplierConfig>(extended_config)
        .ok()
        .filter(|c| c.enable_time_multipliers)
}

impl TimeMultiplierConfig {
    /// 按给定本地时钟与星期计算当前生效的时段倍率
    pub(crate) fn multiplier_at(
        &self,
        current_time: chrono::NaiveTime,
        weekday: chrono::Weekday,
    ) -> f64 {
        resolve_time_multiplier(
            &self.time_multipliers,
            self.invert_time_multipliers,
            self.invert_remainder_multiplier,
            current_time,
            weekday,
        )
    }
}

impl BillingRule {
    fn time_multiplier_config(&self) -> Option<TimeMultiplierConfig> {
        if self.extended_config.is_empty() || self.extended_config == "{}" {
            return None;
        }
        serde_json::from_str(&self.extended_config).ok()
    }

    /// 是否启用时间段价格倍率（须显式 `enable_time_multipliers: true`）
    fn time_multipliers_enabled(&self) -> bool {
        self.time_multiplier_config()
            .map(|c| c.enable_time_multipliers)
            .unwrap_or(false)
    }

    /// 按站点默认时区取「当前时刻」的时段倍率（请求开始时锁定用）
    pub fn get_current_multiplier(&self, default_tz: &str) -> f64 {
        if !self.time_multipliers_enabled() {
            return 1.0;
        }
        let tz: chrono_tz::Tz = default_tz.parse().unwrap_or(chrono_tz::Asia::Shanghai);
        let local_now = chrono::Utc::now().with_timezone(&tz);
        self.multiplier_at_local_datetime(local_now.time(), local_now.weekday())
    }

    /// 按给定本地时钟与星期匹配时段倍率
    pub fn multiplier_at_local_datetime(
        &self,
        current_time: chrono::NaiveTime,
        weekday: chrono::Weekday,
    ) -> f64 {
        parse_enabled_time_multiplier_config(&self.extended_config)
            .map_or(1.0, |c| c.multiplier_at(current_time, weekday))
    }

    /// 按给定本地时钟（时分秒）匹配时段倍率；半开区间 `[start, end)`，支持跨天
    pub fn multiplier_at_local_time(&self, current_time: chrono::NaiveTime) -> f64 {
        self.multiplier_at_local_datetime(current_time, chrono::Utc::now().weekday())
    }

    /// 将当前时刻倍率写入 `applied_multiplier`（请求开始锁定）
    pub fn lock_time_multiplier(&mut self, default_tz: &str) {
        self.applied_multiplier = self.get_current_multiplier(default_tz);
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
struct LimitedDiscountConfig {
    #[serde(default)]
    enabled: bool,
    /// 通用规则（不按分辨率区分）的限时折扣倍率
    #[serde(default)]
    discount: Option<f64>,
    /// Seedance 2 按分辨率区分的限时折扣倍率（如 {"480p": 0.6, "720p": 0.75}）
    #[serde(default)]
    resolution_discounts: std::collections::HashMap<String, f64>,
    /// 限时折扣期间的折扣限价；缺省沿用模型统一折扣限价，显式 0 表示限价放开到免费
    #[serde(default)]
    site_discount: Option<f64>,
    /// Seedance 2 按分辨率区分的限时折扣限价（如 {"480p": 0.3, "720p": 0.6}）；未填档位回退 `site_discount` 或模型统一折扣限价
    #[serde(default)]
    resolution_site_discounts: std::collections::HashMap<String, f64>,
    /// 有效期结束时间（站点运营时区 "YYYY-MM-DD HH:mm:ss" 或 "YYYY-MM-DD HH:mm"），空串或缺省表示长期有效
    #[serde(default)]
    end_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct DiscountScheduleFile {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    slots: Vec<DiscountSlot>,
    /// 按天规划的有效期结束时间（站点运营时区），空串或缺省表示长期有效
    #[serde(default)]
    end_at: Option<String>,
    #[serde(default)]
    limited: Option<LimitedDiscountConfig>,
}

pub(crate) fn parse_limited_end_at(raw: &str) -> Option<chrono::NaiveDateTime> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M"))
        .ok()
}

/// 将 UTC 时刻换算为站点运营时区的本地墙钟时间（与限时折扣/用户模型折扣 `end_at` 同口径）
pub fn utc_to_site_naive(utc: chrono::DateTime<chrono::Utc>, site_tz: &str) -> chrono::NaiveDateTime {
    let tz: chrono_tz::Tz = site_tz.parse().unwrap_or(chrono_tz::Asia::Shanghai);
    utc.with_timezone(&tz).naive_local()
}

/// 返回站点运营时区当前的本地墙钟时间（与限时折扣/用户模型折扣 `end_at` 同口径）
pub fn site_now_naive(site_tz: &str) -> chrono::NaiveDateTime {
    utc_to_site_naive(chrono::Utc::now(), site_tz)
}

fn is_limited_discount_active_at(
    limited: &LimitedDiscountConfig,
    current_dt: chrono::NaiveDateTime,
) -> bool {
    if !limited.enabled {
        return false;
    }
    if let Some(end_raw) = limited.end_at.as_deref() {
        let trimmed = end_raw.trim();
        if !trimmed.is_empty() {
            let Some(end_dt) = parse_limited_end_at(trimmed) else {
                return false;
            };
            if current_dt >= end_dt {
                return false;
            }
        }
    }
    true
}

/// 限时折扣的分辨率口径
#[derive(Debug, Clone, Copy)]
pub enum LimitedResolutionMode<'a> {
    /// 展示汇总（模型广场等）：分辨率表非空取最小有效值，否则取单值
    Summary,
    /// Seedance 2 计费：只按分辨率表取单价实际命中档位，未命中回退全站默认折扣，忽略单值
    Tier(&'a str),
    /// 其它计费规则：只取单值，忽略残留的分辨率表（计费规则类型变更后不再误用）
    Single,
}

/// 分辨率键规范化（与单价档位匹配同口径）：`720P`→`720p`、`1080`→`1080p`
fn resolution_key(raw: &str) -> String {
    crate::relay::usage_extractor::normalize_resolution_label(raw)
}

fn resolve_limited_global_discount(
    limited: &LimitedDiscountConfig,
    default_global_discount: f64,
    mode: LimitedResolutionMode<'_>,
) -> f64 {
    match mode {
        LimitedResolutionMode::Tier(res_raw) => {
            let res_key = resolution_key(res_raw);
            if res_key.is_empty() {
                return default_global_discount;
            }
            limited
                .resolution_discounts
                .iter()
                .find(|(k, _)| resolution_key(k) == res_key)
                .map(|(_, &rate)| rate)
                .filter(|&rate| finite_non_negative(rate))
                .unwrap_or(default_global_discount)
        }
        LimitedResolutionMode::Single => {
            scheduled_discount(limited.discount).unwrap_or(default_global_discount)
        }
        LimitedResolutionMode::Summary => {
            if !limited.resolution_discounts.is_empty() {
                // 未指定分辨率（如模型广场卡片汇总）取最小有效分辨率折扣
                let mut min_rate: Option<f64> = None;
                for &rate in limited.resolution_discounts.values() {
                    if finite_non_negative(rate) {
                        min_rate = Some(match min_rate {
                            Some(cur) => cur.min(rate),
                            None => rate,
                        });
                    }
                }
                return min_rate.unwrap_or(default_global_discount);
            }
            scheduled_discount(limited.discount).unwrap_or(default_global_discount)
        }
    }
}

fn resolve_limited_site_floor(
    limited: &LimitedDiscountConfig,
    default_site_discount: f64,
    mode: LimitedResolutionMode<'_>,
) -> f64 {
    let fallback_floor = scheduled_discount(limited.site_discount).unwrap_or(default_site_discount);
    match mode {
        LimitedResolutionMode::Tier(res_raw) => {
            let res_key = resolution_key(res_raw);
            if res_key.is_empty() {
                return fallback_floor;
            }
            limited
                .resolution_site_discounts
                .iter()
                .find(|(k, _)| resolution_key(k) == res_key)
                .map(|(_, &rate)| rate)
                .filter(|&rate| finite_non_negative(rate))
                .unwrap_or(fallback_floor)
        }
        LimitedResolutionMode::Single => fallback_floor,
        LimitedResolutionMode::Summary => {
            if limited.resolution_site_discounts.is_empty() {
                return fallback_floor;
            }
            let mut min_rate: Option<f64> = None;
            let keys = limited
                .resolution_discounts
                .keys()
                .chain(limited.resolution_site_discounts.keys());
            for k in keys {
                let tier_floor = resolve_limited_site_floor(
                    limited,
                    default_site_discount,
                    LimitedResolutionMode::Tier(k),
                );
                if finite_non_negative(tier_floor) {
                    min_rate = Some(match min_rate {
                        Some(cur) => cur.min(tier_floor),
                        None => tier_floor,
                    });
                }
            }
            min_rate.unwrap_or(fallback_floor)
        }
    }
}

/// 提交时刻锁定的 Seedance 2 分辨率限时折扣快照：终态按单价实际命中档位取值，不随结算时刻或后续配置漂移
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockedResolutionDiscounts {
    /// 各分辨率档位 `[折扣限价, 全站折扣]`（键已规范化）
    pub by_resolution: std::collections::BTreeMap<String, [f64; 2]>,
    /// 未命中任何分辨率档位时的 `[折扣限价, 全站折扣]`
    pub fallback: [f64; 2],
    /// 未经限时折扣放宽的折扣限价：限时折扣只对「全站折扣」来源放宽限价，未勾选全站折扣的用户仍按此限价保底
    pub site_floor: Option<f64>,
    /// 各分辨率档位未经放宽的严格折扣限价（Seedance 2 分辨率独立限价）
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub site_floor_by_resolution: std::collections::BTreeMap<String, f64>,
}

impl LockedResolutionDiscounts {
    /// 按单价命中档位取 `(折扣限价, 全站折扣)`
    pub fn pick(&self, tier: &str) -> (f64, f64) {
        let key = resolution_key(tier);
        let [site, global] = self
            .by_resolution
            .iter()
            .find(|(k, _)| !key.is_empty() && resolution_key(k) == key)
            .map(|(_, v)| *v)
            .unwrap_or(self.fallback);
        (site, global)
    }

    /// 按单价命中档位取未经限时折扣放宽的严格折扣限价（优先分辨率独立限价，缺省回退 `site_floor`）
    pub fn strict_floor(&self, tier: Option<&str>) -> Option<f64> {
        if let Some(t) = tier {
            let key = resolution_key(t);
            if !key.is_empty() {
                if let Some(&v) = self
                    .site_floor_by_resolution
                    .iter()
                    .find(|(k, _)| resolution_key(k) == key)
                    .map(|(_, v)| v)
                {
                    return Some(v);
                }
            }
        }
        self.site_floor
    }
}

#[derive(Debug, Clone, Deserialize)]
struct DiscountSlot {
    #[serde(default)]
    start: String,
    #[serde(default)]
    end: String,
    /// 缺省回退统一折扣；显式 0 表示该时段免费
    #[serde(default)]
    site_discount: Option<f64>,
    #[serde(default)]
    global_discount: Option<f64>,
    #[serde(default, deserialize_with = "deserialize_days")]
    days: Vec<u8>,
    #[serde(default)]
    all_day: bool,
}

fn parse_discount_schedule(raw: &str) -> Option<DiscountScheduleFile> {
    let raw = raw.trim();
    if raw.is_empty() || raw == "{}" {
        return None;
    }
    serde_json::from_str(raw).ok()
}

fn discount_slot_window(slot: &DiscountSlot) -> TimeMultiplier {
    TimeMultiplier {
        start: slot.start.clone(),
        end: slot.end.clone(),
        multiplier: 1.0,
        days: slot.days.clone(),
        all_day: slot.all_day,
    }
}

fn matching_discount_slot(
    slots: &[DiscountSlot],
    current_time: chrono::NaiveTime,
    weekday: chrono::Weekday,
) -> Option<&DiscountSlot> {
    let windows: Vec<TimeMultiplier> = slots.iter().map(discount_slot_window).collect();
    if let Some((idx, _)) = windows
        .iter()
        .enumerate()
        .find(|(_, item)| interval_matches(item, current_time, weekday))
    {
        return slots.get(idx);
    }
    let idx = windows
        .iter()
        .position(|item| item.all_day && weekday_applies(&item.days, weekday))?;
    slots.get(idx)
}

pub fn limited_discount_enabled(raw: &str) -> bool {
    parse_discount_schedule(raw)
        .and_then(|s| s.limited)
        .map(|l| l.enabled)
        .unwrap_or(false)
}

/// 当前时刻生效中的限时折扣元信息：返回 `Some(end_at)`（空串表示长期有效）；未开启、已过期或与规则口径不匹配返回 `None`
pub fn active_limited_discount_end_at(
    global_enabled: i64,
    schedule_json: &str,
    current_dt: chrono::NaiveDateTime,
    is_seedance2: bool,
) -> Option<String> {
    if global_enabled != 1 {
        return None;
    }
    let limited = parse_discount_schedule(schedule_json)?.limited?;
    if !is_limited_discount_active_at(&limited, current_dt) {
        return None;
    }
    let has_rate = if is_seedance2 {
        limited
            .resolution_discounts
            .values()
            .any(|&v| finite_non_negative(v))
    } else {
        scheduled_discount(limited.discount).is_some()
    };
    if !has_rate {
        return None;
    }
    Some(limited.end_at.unwrap_or_default().trim().to_string())
}

pub fn active_limited_resolution_discounts(
    global_enabled: i64,
    schedule_json: &str,
    current_dt: chrono::NaiveDateTime,
) -> Option<std::collections::HashMap<String, f64>> {
    if global_enabled != 1 {
        return None;
    }
    let schedule = parse_discount_schedule(schedule_json)?;
    let limited = schedule.limited?;
    if !is_limited_discount_active_at(&limited, current_dt)
        || limited.resolution_discounts.is_empty()
    {
        return None;
    }
    let normalized: std::collections::HashMap<String, f64> = limited
        .resolution_discounts
        .into_iter()
        .filter_map(|(k, rate)| {
            let key = resolution_key(&k);
            (!key.is_empty() && finite_non_negative(rate)).then_some((key, rate))
        })
        .collect();
    (!normalized.is_empty()).then_some(normalized)
}

/// 当前生效中的 Seedance 2 按分辨率活动限价表（供公开展示、用户折扣限价保底与校验共用）。
/// 返回映射覆盖限时折扣中所有配置了分辨率折扣或分辨率限价的规范化档位，未单设限价的档位回退 `limited.site_discount` / `site_discount`。
pub fn active_limited_resolution_site_floors(
    site_enabled: i64,
    site_discount: f64,
    global_enabled: i64,
    schedule_json: &str,
    current_dt: chrono::NaiveDateTime,
) -> Option<std::collections::HashMap<String, f64>> {
    if site_enabled != 1 || global_enabled != 1 {
        return None;
    }
    let limited = parse_discount_schedule(schedule_json)?.limited?;
    if !is_limited_discount_active_at(&limited, current_dt)
        || (limited.resolution_discounts.is_empty() && limited.resolution_site_discounts.is_empty())
    {
        return None;
    }
    let mut out = std::collections::HashMap::new();
    for raw_k in limited
        .resolution_discounts
        .keys()
        .chain(limited.resolution_site_discounts.keys())
    {
        let key = resolution_key(raw_k);
        if key.is_empty() || out.contains_key(&key) {
            continue;
        }
        let floor = resolve_limited_site_floor(
            &limited,
            site_discount,
            LimitedResolutionMode::Tier(&key),
        );
        if finite_non_negative(floor) {
            out.insert(key, floor);
        }
    }
    (!out.is_empty()).then_some(out)
}

fn schedule_end_reached(schedule: &DiscountScheduleFile, current_dt: chrono::NaiveDateTime) -> bool {
    schedule
        .end_at
        .as_deref()
        .and_then(parse_limited_end_at)
        .is_some_and(|end| current_dt >= end)
}

/// 按天规划已开启且已过有效期（展示层据此隐藏过期规划）
pub fn discount_slots_expired_at(raw: &str, current_dt: chrono::NaiveDateTime) -> bool {
    parse_discount_schedule(raw)
        .filter(|s| s.enabled)
        .is_some_and(|s| schedule_end_reached(&s, current_dt))
}

pub fn discount_schedule_enabled(raw: &str) -> bool {
    parse_discount_schedule(raw)
        .map(|s| {
            (s.enabled && !s.slots.is_empty())
                || s.limited.as_ref().is_some_and(|l| l.enabled)
        })
        .unwrap_or(false)
}

/// 统一折扣为底。限时折扣（优先且与时段规划互斥）或时段规划开启且命中时，替换对应折扣项。
/// `resolution`：`None` 为展示汇总口径，`Some` 为 Seedance 2 分辨率档位口径。
#[allow(clippy::too_many_arguments)]
pub fn effective_model_discounts_at_datetime(
    site_discount: f64,
    global_discount: f64,
    site_enabled: i64,
    global_enabled: i64,
    schedule_json: &str,
    current_dt: chrono::NaiveDateTime,
    weekday: chrono::Weekday,
    resolution: Option<&str>,
) -> (f64, f64) {
    effective_model_discounts_with_mode(
        site_discount,
        global_discount,
        site_enabled,
        global_enabled,
        schedule_json,
        current_dt,
        weekday,
        resolution.map_or(LimitedResolutionMode::Summary, LimitedResolutionMode::Tier),
    )
}

/// 统一折扣为底，按指定限时折扣分辨率口径解析当前生效的 `(折扣限价, 全站折扣)`。
#[allow(clippy::too_many_arguments)]
pub fn effective_model_discounts_with_mode(
    site_discount: f64,
    global_discount: f64,
    site_enabled: i64,
    global_enabled: i64,
    schedule_json: &str,
    current_dt: chrono::NaiveDateTime,
    weekday: chrono::Weekday,
    mode: LimitedResolutionMode<'_>,
) -> (f64, f64) {
    let Some(schedule) = parse_discount_schedule(schedule_json) else {
        return (site_discount, global_discount);
    };
    if global_enabled != 1 {
        return (site_discount, global_discount);
    }
    if let Some(ref limited) = schedule.limited {
        if limited.enabled {
            if !is_limited_discount_active_at(limited, current_dt) {
                return (site_discount, global_discount);
            }
            let eff_global = resolve_limited_global_discount(limited, global_discount, mode);
            let eff_site = if site_enabled == 1 {
                resolve_limited_site_floor(limited, site_discount, mode).min(eff_global)
            } else {
                site_discount
            };
            return (eff_site, eff_global);
        }
    }
    if !schedule.enabled || schedule_end_reached(&schedule, current_dt) {
        return (site_discount, global_discount);
    }
    let Some(slot) = matching_discount_slot(&schedule.slots, current_dt.time(), weekday) else {
        return (site_discount, global_discount);
    };
    let site = if site_enabled == 1 {
        scheduled_discount(slot.site_discount).unwrap_or(site_discount)
    } else {
        site_discount
    };
    let global = if global_enabled == 1 {
        scheduled_discount(slot.global_discount).unwrap_or(global_discount)
    } else {
        global_discount
    };
    (site, global)
}

/// 统一折扣为底。时段规划开启且命中时，只替换已开启的那一项。
pub fn effective_model_discounts(
    site_discount: f64,
    global_discount: f64,
    site_enabled: i64,
    global_enabled: i64,
    schedule_json: &str,
    current_time: chrono::NaiveTime,
    weekday: chrono::Weekday,
) -> (f64, f64) {
    let current_dt = chrono::Utc::now().date_naive().and_time(current_time);
    effective_model_discounts_at_datetime(
        site_discount,
        global_discount,
        site_enabled,
        global_enabled,
        schedule_json,
        current_dt,
        weekday,
        None,
    )
}

fn finite_non_negative(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}

fn scheduled_discount(raw: Option<f64>) -> Option<f64> {
    raw.filter(|v| finite_non_negative(*v))
}

fn discount_rate_label(v: f64) -> String {
    if v.abs() <= 1e-9 {
        "免费".to_string()
    } else {
        crate::relay::fmt_discount_rate(v)
    }
}

fn slot_days(days: &[u8]) -> Vec<u8> {
    if days.is_empty() {
        return vec![1, 2, 3, 4, 5, 6, 7];
    }
    let mut out: Vec<u8> = days
        .iter()
        .copied()
        .filter(|d| (1..=7).contains(d))
        .collect();
    out.sort_unstable();
    out.dedup();
    if out.is_empty() {
        vec![1, 2, 3, 4, 5, 6, 7]
    } else {
        out
    }
}

fn next_iso_day(day: u8) -> u8 {
    if day == 7 {
        1
    } else {
        day + 1
    }
}

struct DiscountInterval {
    start: u16,
    end: u16,
    day: u8,
    index: usize,
}

fn clock_minutes(raw: &str) -> Option<u16> {
    let t = chrono::NaiveTime::parse_from_str(raw, "%H:%M").ok()?;
    Some((t.hour() as u16) * 60 + t.minute() as u16)
}

fn expand_time_intervals(
    all_day: bool,
    start_raw: &str,
    end_raw: &str,
    days: &[u8],
    index: usize,
) -> Result<Vec<DiscountInterval>, String> {
    if all_day {
        return Ok(Vec::new());
    }
    let start =
        clock_minutes(start_raw).ok_or_else(|| format!("第 {} 条时段的开始时间无效", index + 1))?;
    let end =
        clock_minutes(end_raw).ok_or_else(|| format!("第 {} 条时段的结束时间无效", index + 1))?;
    if start == end {
        return Err(format!("第 {} 条时段的起止时间不能相同", index + 1));
    }
    let mut out = Vec::new();
    for day in slot_days(days) {
        if start > end {
            out.push(DiscountInterval {
                start,
                end: 1440,
                day,
                index,
            });
            out.push(DiscountInterval {
                start: 0,
                end,
                day: next_iso_day(day),
                index,
            });
        } else {
            out.push(DiscountInterval {
                start,
                end,
                day,
                index,
            });
        }
    }
    Ok(out)
}

fn check_schedule_conflicts(
    all_day: &[(usize, Vec<u8>)],
    intervals: &[DiscountInterval],
) -> Result<(), String> {
    for i in 0..all_day.len() {
        for j in (i + 1)..all_day.len() {
            if let Some(day) = all_day[i].1.iter().find(|d| all_day[j].1.contains(d)) {
                return Err(format!(
                    "星期 {} 的全天规则重复（第 {} 条与第 {} 条）",
                    day,
                    all_day[i].0 + 1,
                    all_day[j].0 + 1
                ));
            }
        }
    }
    for a in 0..intervals.len() {
        for b in (a + 1)..intervals.len() {
            let left = &intervals[a];
            let right = &intervals[b];
            if left.index == right.index || left.day != right.day {
                continue;
            }
            if left.start.max(right.start) < left.end.min(right.end) {
                return Err(format!(
                    "时段在星期 {} 重叠（第 {} 条与第 {} 条）",
                    left.day,
                    left.index + 1,
                    right.index + 1
                ));
            }
        }
    }
    Ok(())
}

/// 计费规则时段倍率保存前校验。关闭时不检查条目。
pub fn validate_time_multiplier_config(raw: &str) -> Result<(), String> {
    let raw = raw.trim();
    if raw.is_empty() || raw == "{}" || raw == "null" {
        return Ok(());
    }
    let config: TimeMultiplierConfig =
        serde_json::from_str(raw).map_err(|_| "扩展配置格式无效".to_string())?;
    if !config.enable_time_multipliers {
        return Ok(());
    }
    if config.time_multipliers.is_empty() {
        return Err("已开启时段倍率，请至少添加一条时段或全天规则".to_string());
    }
    if let Some(rem) = config.invert_remainder_multiplier {
        if !finite_non_negative(rem) {
            return Err("剩余时段倍率必须大于等于 0（0 为免费）".to_string());
        }
    }
    let mut intervals = Vec::new();
    let mut all_day: Vec<(usize, Vec<u8>)> = Vec::new();
    for (index, item) in config.time_multipliers.iter().enumerate() {
        if !finite_non_negative(item.multiplier) {
            return Err(format!(
                "第 {} 条规则的倍率必须大于等于 0（0 为免费）",
                index + 1
            ));
        }
        if item.all_day {
            all_day.push((index, slot_days(&item.days)));
            continue;
        }
        intervals.extend(expand_time_intervals(
            item.all_day,
            &item.start,
            &item.end,
            &item.days,
            index,
        )?);
    }
    check_schedule_conflicts(&all_day, &intervals)
}

/// 计费规则 TAX 税率标注解析结果（与前端 `parseBillingTaxMeta` 同源）
#[derive(Debug, Clone, PartialEq)]
pub struct BillingTaxInfo {
    /// `"included"`（含税）或 `"excluded"`（不含税）
    pub mode: String,
    /// 税率百分比（最多保留 2 位小数）；不含税通常为 `None`
    pub rate: Option<f64>,
}

/// 从 `billing_rules.extended_config` 解析 TAX 标注（仅反序列化目标两字段，跳过大配置树，未标注或非法返回 `None`）
pub fn parse_billing_tax_config(raw: &str) -> Option<BillingTaxInfo> {
    if !raw.contains("\"tax_mode\"") {
        return None;
    }
    #[derive(Deserialize)]
    struct RawTaxFields {
        #[serde(default)]
        tax_mode: Option<String>,
        #[serde(default)]
        tax_rate: Option<serde_json::Value>,
    }
    let parsed: RawTaxFields = serde_json::from_str(raw).ok()?;
    let mode = parsed.tax_mode?;
    if !matches!(mode.as_str(), "included" | "excluded") {
        return None;
    }
    let rate = parsed
        .tax_rate
        .and_then(|v| match v {
            serde_json::Value::Number(n) => n.as_f64(),
            serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
            _ => None,
        })
        .filter(|r| r.is_finite() && (0.0..=100.0).contains(r))
        .map(|r| (r * 100.0).round() / 100.0);
    Some(BillingTaxInfo { mode, rate })
}

/// 计费规则 TAX 税率标注保存前校验。未标注与不含税时不强制要求税率；标注含税时要求 0~100 有限数值（不含税若携带历史税率亦校验 0~100 范围）。
pub fn validate_billing_tax_config(raw: &str) -> Result<(), String> {
    let raw = raw.trim();
    if raw.is_empty() || raw == "{}" || raw == "null" {
        return Ok(());
    }
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|_| "扩展配置格式无效".to_string())?;
    let Some(obj) = val.as_object() else {
        return Ok(());
    };
    let mode = obj.get("tax_mode").and_then(|v| v.as_str());
    match obj.get("tax_mode") {
        None | Some(serde_json::Value::Null) => {
            if obj.get("tax_rate").is_some_and(|v| !v.is_null()) {
                return Err("请先选择 TAX 含税状态（含税）".to_string());
            }
            return Ok(());
        }
        Some(_) => {
            if !matches!(mode, Some("included" | "excluded")) {
                return Err("TAX 含税状态仅支持 included（含税）或 excluded（不含税）".to_string());
            }
        }
    }
    let raw_rate = obj.get("tax_rate");
    if mode == Some("excluded") && matches!(raw_rate, None | Some(serde_json::Value::Null)) {
        return Ok(());
    }
    let Some(rate) = raw_rate.and_then(|v| v.as_f64()) else {
        return Err(if mode == Some("included") {
            "已标注含税状态，请填写有效 TAX 税率"
        } else {
            "TAX 税率必须为有效数值"
        }
        .to_string());
    };
    if !rate.is_finite() || !(0.0..=100.0).contains(&rate) {
        return Err("TAX 税率必须在 0 到 100 之间".to_string());
    }
    Ok(())
}

/// 保存前校验。关闭规划时不检查条目。
pub fn validate_discount_schedule(
    raw: &str,
    site_enabled: bool,
    global_enabled: bool,
    site_discount: f64,
) -> Result<(), String> {
    validate_discount_schedule_with_global(raw, site_enabled, global_enabled, site_discount, None)
}

/// 保存前校验（可选传入模型统一全站折扣，以校验未单设活动折扣的分辨率是否低于其独立活动限价）。
pub fn validate_discount_schedule_with_global(
    raw: &str,
    site_enabled: bool,
    global_enabled: bool,
    site_discount: f64,
    global_discount: Option<f64>,
) -> Result<(), String> {
    let Some(schedule) = parse_discount_schedule(raw) else {
        if raw.trim().is_empty() || raw.trim() == "{}" {
            return Ok(());
        }
        return Err("时段折扣配置无法解析".to_string());
    };
    let limited_on = schedule.limited.as_ref().is_some_and(|l| l.enabled);
    if schedule.enabled && limited_on {
        return Err("限时折扣与按天规划时段折扣不能同时开启".to_string());
    }
    if let Some(ref limited) = schedule.limited {
        if limited.enabled {
            if !global_enabled {
                return Err("开启全站折扣后才能开启限时折扣".to_string());
            }
            if limited.site_discount.is_some_and(|v| !finite_non_negative(v)) {
                return Err("限时折扣的活动限价必须大于等于 0（0 为免费）".to_string());
            }
            for (res_key, &res_floor) in &limited.resolution_site_discounts {
                if !finite_non_negative(res_floor) {
                    return Err(format!(
                        "分辨率 {} 的活动限价必须大于等于 0（0 为免费）",
                        res_key
                    ));
                }
            }
            let floor = scheduled_discount(limited.site_discount).unwrap_or(site_discount);
            if !limited.resolution_discounts.is_empty() {
                for (res_key, &rate) in &limited.resolution_discounts {
                    if !finite_non_negative(rate) {
                        return Err(format!(
                            "分辨率 {} 的限时折扣必须大于等于 0（0 为免费）",
                            res_key
                        ));
                    }
                    let res_floor = resolve_limited_site_floor(
                        limited,
                        site_discount,
                        LimitedResolutionMode::Tier(res_key),
                    );
                    if site_enabled && rate < res_floor - 1e-6 {
                        return Err(format!(
                            "分辨率 {} 的活动折扣 {} 不能低于其活动限价 {}",
                            res_key,
                            discount_rate_label(rate),
                            discount_rate_label(res_floor)
                        ));
                    }
                }
                if site_enabled {
                    if let Some(gd) = global_discount.filter(|v| finite_non_negative(*v)) {
                        for (res_key, &res_floor) in &limited.resolution_site_discounts {
                            let norm = resolution_key(res_key);
                            let has_res_rate = limited
                                .resolution_discounts
                                .keys()
                                .any(|k| resolution_key(k) == norm);
                            if !has_res_rate && gd < res_floor - 1e-6 {
                                return Err(format!(
                                    "分辨率 {} 未单独设置活动折扣（沿用全站折扣 {}），不能低于其活动限价 {}",
                                    res_key,
                                    discount_rate_label(gd),
                                    discount_rate_label(res_floor)
                                ));
                            }
                        }
                    }
                }
            } else {
                let rate = scheduled_discount(limited.discount).ok_or_else(|| {
                    "请填写有效的限时折扣倍率（大于等于 0，0 为免费）".to_string()
                })?;
                if site_enabled && rate < floor - 1e-6 {
                    return Err(format!(
                        "活动折扣 {} 不能低于活动限价 {}",
                        discount_rate_label(rate),
                        discount_rate_label(floor)
                    ));
                }
            }
            if let Some(end_raw) = limited.end_at.as_deref() {
                let trimmed = end_raw.trim();
                if !trimmed.is_empty() && parse_limited_end_at(trimmed).is_none() {
                    return Err("限时折扣结束时间格式无效".to_string());
                }
            }
            return Ok(());
        }
    }
    if !schedule.enabled {
        return Ok(());
    }
    if !global_enabled {
        return Err("开启全站折扣后才能规划时段折扣".to_string());
    }
    if schedule.slots.is_empty() {
        return Err("已开启时段折扣，请至少添加一条时段或全天规则".to_string());
    }
    if let Some(end_raw) = schedule.end_at.as_deref() {
        if !end_raw.trim().is_empty() && parse_limited_end_at(end_raw).is_none() {
            return Err("时段折扣结束时间格式无效".to_string());
        }
    }
    let mut intervals = Vec::new();
    let mut all_day: Vec<(usize, Vec<u8>)> = Vec::new();
    for (index, slot) in schedule.slots.iter().enumerate() {
        let site_rate = if site_enabled {
            Some(scheduled_discount(slot.site_discount).ok_or_else(|| {
                format!("第 {} 条规则的折扣限价必须大于等于 0（0 为免费）", index + 1)
            })?)
        } else {
            None
        };
        let global_rate = if global_enabled {
            Some(scheduled_discount(slot.global_discount).ok_or_else(|| {
                format!("第 {} 条规则的全站折扣必须大于等于 0（0 为免费）", index + 1)
            })?)
        } else {
            None
        };
        if let (Some(site_rate), Some(global_rate)) = (site_rate, global_rate) {
            if global_rate < site_rate {
                return Err(format!(
                    "第 {} 条规则的全站折扣 {} 低于折扣限价 {}",
                    index + 1,
                    discount_rate_label(global_rate),
                    discount_rate_label(site_rate)
                ));
            }
        }
        if slot.all_day {
            all_day.push((index, slot_days(&slot.days)));
            continue;
        }
        intervals.extend(expand_time_intervals(
            slot.all_day,
            &slot.start,
            &slot.end,
            &slot.days,
            index,
        )?);
    }
    check_schedule_conflicts(&all_day, &intervals)
}

/// 已开启的限时折扣里免费（0）或低于折扣限价的倍率，返回 `(档位, 倍率)`；档位为分辨率或 `通用`。用于保存留痕。
pub fn limited_discount_risk_rates(
    raw: &str,
    site_discount: f64,
    site_enabled: bool,
) -> Vec<(String, f64)> {
    let Some(limited) = parse_discount_schedule(raw).and_then(|s| s.limited) else {
        return Vec::new();
    };
    if !limited.enabled {
        return Vec::new();
    }
    let floor = scheduled_discount(limited.site_discount).unwrap_or(site_discount);
    let is_risky = |rate: f64, tier_floor: f64| {
        finite_non_negative(rate)
            && (rate.abs() <= 1e-9 || (site_enabled && rate < tier_floor - 1e-6))
    };
    let mut out: Vec<(String, f64)> = limited
        .resolution_discounts
        .iter()
        .filter(|(k, &rate)| {
            let tier_floor = resolve_limited_site_floor(
                &limited,
                site_discount,
                LimitedResolutionMode::Tier(k),
            );
            is_risky(rate, tier_floor)
        })
        .map(|(k, &rate)| (resolution_key(k), rate))
        .collect();
    if let Some(rate) = scheduled_discount(limited.discount).filter(|&r| is_risky(r, floor)) {
        out.push(("通用".to_string(), rate));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

impl Model {
    /// 缓存读取生效 API 折扣限价：单独开启时取 `cache_read_site_discount`，否则跟随 `site_discount`（含时段/限时折扣后的生效限价）
    #[inline]
    pub fn effective_cache_read_site_discount(&self) -> f64 {
        if self.cache_read_site_discount_enabled == 1 {
            normalize_positive_discount(self.cache_read_site_discount)
        } else {
            self.site_discount
        }
    }

    /// 缓存读取生效卡券折扣限价（`voucher_site_discount_enabled == 1` 场景）：单独开启时取 `cache_read_voucher_site_discount`，否则跟随 `voucher_site_discount`
    #[inline]
    pub fn effective_cache_read_voucher_site_discount(&self) -> f64 {
        if self.cache_read_voucher_site_discount_enabled == 1 {
            normalize_positive_discount(self.cache_read_voucher_site_discount)
        } else {
            normalize_positive_discount(self.voucher_site_discount)
        }
    }

    /// 缓存读取生效全站折扣：单独开启时取 `cache_read_global_discount`，否则跟随 `global_discount`（含时段/限时折扣后的生效全站折扣）
    #[inline]
    pub fn effective_cache_read_global_discount(&self) -> f64 {
        if self.cache_read_global_discount_enabled == 1 {
            normalize_positive_discount(self.cache_read_global_discount)
        } else {
            self.global_discount
        }
    }

    /// 按给定时刻与限时折扣分辨率口径解析 `(折扣限价, 全站折扣)`，不修改自身
    pub fn discounts_with_mode_at(
        &self,
        current_dt: chrono::NaiveDateTime,
        weekday: chrono::Weekday,
        mode: LimitedResolutionMode<'_>,
    ) -> (f64, f64) {
        effective_model_discounts_with_mode(
            self.site_discount,
            self.global_discount,
            self.site_discount_enabled,
            self.global_discount_enabled,
            &self.discount_schedule,
            current_dt,
            weekday,
            mode,
        )
    }

    pub fn apply_discount_schedule_at_datetime(
        &mut self,
        current_dt: chrono::NaiveDateTime,
        weekday: chrono::Weekday,
        mode: LimitedResolutionMode<'_>,
    ) {
        let (site, global) = self.discounts_with_mode_at(current_dt, weekday, mode);
        self.site_discount = site;
        self.global_discount = global;
    }

    pub fn apply_discount_schedule_at(
        &mut self,
        current_time: chrono::NaiveTime,
        weekday: chrono::Weekday,
    ) {
        let now_dt = chrono::Utc::now().date_naive().and_time(current_time);
        self.apply_discount_schedule_at_datetime(now_dt, weekday, LimitedResolutionMode::Summary);
    }

    /// 按给定时刻生成 Seedance 2 全分辨率折扣快照（限时折扣未生效或无分辨率表时仅含回退值）
    pub fn resolution_discount_snapshot_at(
        &self,
        current_dt: chrono::NaiveDateTime,
        weekday: chrono::Weekday,
    ) -> LockedResolutionDiscounts {
        let keys: std::collections::BTreeSet<String> = parse_discount_schedule(&self.discount_schedule)
            .and_then(|s| s.limited)
            .filter(|l| self.global_discount_enabled == 1 && is_limited_discount_active_at(l, current_dt))
            .map(|l| {
                l.resolution_discounts
                    .into_keys()
                    .chain(l.resolution_site_discounts.into_keys())
                    .map(|k| resolution_key(&k))
                    .filter(|k| !k.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let mut by_resolution = std::collections::BTreeMap::new();
        let mut site_floor_by_resolution = std::collections::BTreeMap::new();
        for k in keys {
            let (site, global) =
                self.discounts_with_mode_at(current_dt, weekday, LimitedResolutionMode::Tier(&k));
            let strict_floor = self.strict_site_floor_with_mode_at(
                current_dt,
                weekday,
                LimitedResolutionMode::Tier(&k),
            );
            by_resolution.insert(k.clone(), [site, global]);
            site_floor_by_resolution.insert(k, strict_floor);
        }
        let (fb_site, fb_global) =
            self.discounts_with_mode_at(current_dt, weekday, LimitedResolutionMode::Tier(""));
        LockedResolutionDiscounts {
            by_resolution,
            fallback: [fb_site, fb_global],
            site_floor: Some(self.strict_site_floor_at(current_dt, weekday)),
            site_floor_by_resolution,
        }
    }

    /// 未经限时折扣放宽的折扣限价：限时折扣生效时为对应口径的活动限价（缺省为模型统一折扣限价），否则为当前时段生效的折扣限价
    pub fn strict_site_floor_with_mode_at(
        &self,
        current_dt: chrono::NaiveDateTime,
        weekday: chrono::Weekday,
        mode: LimitedResolutionMode<'_>,
    ) -> f64 {
        let active_limited = parse_discount_schedule(&self.discount_schedule)
            .and_then(|s| s.limited)
            .filter(|l| self.global_discount_enabled == 1 && is_limited_discount_active_at(l, current_dt));
        match active_limited {
            Some(l) => resolve_limited_site_floor(&l, self.site_discount, mode),
            None => self.discounts_with_mode_at(current_dt, weekday, LimitedResolutionMode::Single).0,
        }
    }

    /// 未经限时折扣放宽的折扣限价（通用单值口径）
    pub fn strict_site_floor_at(
        &self,
        current_dt: chrono::NaiveDateTime,
        weekday: chrono::Weekday,
    ) -> f64 {
        self.strict_site_floor_with_mode_at(current_dt, weekday, LimitedResolutionMode::Single)
    }

    /// 站点运营时区当前时刻的计费折扣与 Seedance 2 全分辨率快照。
    /// `tier`：Seedance 2 单价命中档位；`None` 表示非 Seedance 2 或暂无计费规则，只认单值限时折扣。
    pub fn billing_discounts_now(
        &self,
        default_tz: &str,
        tier: Option<&str>,
    ) -> ((f64, f64), LockedResolutionDiscounts) {
        let tz: chrono_tz::Tz = default_tz.parse().unwrap_or(chrono_tz::Asia::Shanghai);
        let local = chrono::Utc::now().with_timezone(&tz);
        let (now_dt, weekday) = (local.naive_local(), local.weekday());
        let mode = tier.map_or(LimitedResolutionMode::Single, LimitedResolutionMode::Tier);
        (
            self.discounts_with_mode_at(now_dt, weekday, mode),
            self.resolution_discount_snapshot_at(now_dt, weekday),
        )
    }

    pub fn apply_discount_schedule_now(&mut self, default_tz: &str) {
        let tz: chrono_tz::Tz = default_tz.parse().unwrap_or(chrono_tz::Asia::Shanghai);
        let local = chrono::Utc::now().with_timezone(&tz);
        self.apply_discount_schedule_at_datetime(
            local.naive_local(),
            local.weekday(),
            LimitedResolutionMode::Summary,
        );
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateBillingRuleRequest {
    pub name: String,
    pub billing_type: String,
    pub prompt_rate: f64,
    pub completion_rate: f64,
    #[serde(default)]
    pub cached_rate: f64,
    #[serde(default)]
    pub claude_cache_creation_rate: f64,
    #[serde(default)]
    pub claude_cache_read_rate: f64,
    pub fixed_rate: f64,
    pub duration_rate: f64,
    pub billing_rule: String,
    pub pricing_tiers: Option<serde_json::Value>,
    pub extended_config: Option<serde_json::Value>,
    pub provider_id: Option<i64>,
    pub type_id: Option<i64>,
    #[serde(default = "default_active")]
    pub is_active: i64,
    pub pid: Option<String>,
    #[serde(default = "default_pricing_type")]
    pub pricing_type: String,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateBillingRuleRequest {
    pub name: Option<String>,
    pub billing_type: Option<String>,
    pub prompt_rate: Option<f64>,
    pub completion_rate: Option<f64>,
    pub cached_rate: Option<f64>,
    pub claude_cache_creation_rate: Option<f64>,
    pub claude_cache_read_rate: Option<f64>,
    pub fixed_rate: Option<f64>,
    pub duration_rate: Option<f64>,
    pub billing_rule: Option<String>,
    pub pricing_tiers: Option<serde_json::Value>,
    pub extended_config: Option<serde_json::Value>,
    pub provider_id: Option<i64>,
    pub type_id: Option<i64>,
    pub is_active: Option<i64>,
    pub pid: Option<String>,
    pub pricing_type: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricingTier {
    pub max_prompt_tokens: f64,
    pub max_completion_tokens: Option<f64>,
    // ---- 常规费率 ----
    pub prompt_rate: f64,
    pub completion_rate: f64,
    /// 缓存命中(非音频)费率(/1M)，#[serde(default)] 兼容旧数据
    #[serde(default)]
    pub cached_rate: f64,
    /// 缓存写入费率(/1M)，GPT-5.6+ 30m / Claude 5m 等；未填(<=0)回退当档 prompt_rate
    #[serde(default)]
    pub cache_write_rate: f64,
    /// 1小时长效缓存写入费率(/1M)，Claude 阶梯等；未填(<=0)回退当档 prompt_rate
    #[serde(default)]
    pub cache_write_1h_rate: f64,
    /// 12小时长效缓存写入费率(/1M)，GPT-5.6+ 等；未填(<=0)回退当档 prompt_rate
    #[serde(default)]
    pub cache_write_12h_rate: f64,
    /// 输入(音频)费率(/1M)，豆包聊天分离计价
    #[serde(default)]
    pub audio_prompt_rate: f64,
    /// 缓存命中(音频)费率(/1M)
    #[serde(default)]
    pub audio_cached_rate: f64,
    // ---- 低延迟费率 (service_tier=fast) ----
    /// 低延迟·输入(非音频)费率(/1M)
    #[serde(default)]
    pub fast_prompt_rate: f64,
    /// 低延迟·输出费率(/1M)
    #[serde(default)]
    pub fast_completion_rate: f64,
    /// 低延迟·缓存命中(非音频)费率(/1M)
    #[serde(default)]
    pub fast_cached_rate: f64,
    /// 低延迟·输入(音频)费率(/1M)
    #[serde(default)]
    pub fast_audio_prompt_rate: f64,
    /// 低延迟·缓存命中(音频)费率(/1M)
    #[serde(default)]
    pub fast_audio_cached_rate: f64,
    // ---- 低优费率 (service_tier=flex) ----
    /// 低优·输入(非音频)费率(/1M)
    #[serde(default)]
    pub flex_prompt_rate: f64,
    /// 低优·输出费率(/1M)
    #[serde(default)]
    pub flex_completion_rate: f64,
    /// 低优·缓存命中(非音频)费率(/1M)
    #[serde(default)]
    pub flex_cached_rate: f64,
    /// 低优·输入(音频)费率(/1M)
    #[serde(default)]
    pub flex_audio_prompt_rate: f64,
    /// 低优·缓存命中(音频)费率(/1M)
    #[serde(default)]
    pub flex_audio_cached_rate: f64,
}

pub const FORWARD_SOURCE_CUSTOM: i64 = 0;
pub const FORWARD_SOURCE_SYSTEM: i64 = 1;
pub const FORWARD_SOURCE_PLUGIN: i64 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ForwardRule {
    pub id: i64,
    pub name: String,
    pub rule_type: String,
    pub category: String,
    pub config_json: String,
    pub description: Option<String>,
    pub is_active: i64,
    pub is_system: i64, // 0=自定义, 1=系统内置, 2=插件内置
    #[sqlx(default)]
    #[serde(default)]
    pub plugin_name: String,
    #[sqlx(skip)]
    #[serde(default)]
    pub has_default: bool,
    pub eid: String,
    #[sqlx(default)]
    pub sort_order: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

#[derive(Debug, Deserialize)]
pub struct CreateRuleRequest {
    pub name: String,
    pub rule_type: String,
    pub category: Option<String>,
    pub config_json: Option<String>,
    pub description: Option<String>,
    #[serde(default = "default_active")]
    pub is_active: i64,
    pub eid: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateRuleRequest {
    pub name: Option<String>,
    pub rule_type: Option<String>,
    pub category: Option<String>,
    pub config_json: Option<String>,
    pub description: Option<String>,
    pub is_active: Option<i64>,
    pub eid: Option<String>,
    pub sort_order: Option<i64>,
}

pub fn default_active() -> i64 {
    1
}

pub fn default_pricing_type() -> String {
    "custom".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ModelProvider {
    pub id: i64,
    pub name: String,
    #[sqlx(default)]
    pub name_en: String,
    pub sort_order: i64,
    pub is_active: i64,
    #[serde(default)]
    pub is_system: i64,
    pub remark: Option<String>,
    #[sqlx(default)]
    pub logo: Option<String>,
    #[sqlx(default)]
    pub model_count: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ModelType {
    pub id: i64,
    pub name: String,
    #[sqlx(default)]
    pub name_en: String,
    pub sort_order: i64,
    pub is_active: i64,
    #[serde(default)]
    pub is_system: i64,
    #[sqlx(default)]
    pub logo: Option<String>,
    #[sqlx(default)]
    pub default_features: Option<String>,
    #[sqlx(default)]
    pub model_count: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ClassificationCount {
    pub id: Option<i64>,
    pub name: String,
    #[sqlx(default)]
    pub name_en: String,
    #[serde(default)]
    pub is_system: i64,
    #[sqlx(default)]
    pub logo: Option<String>,
    pub count: i64,
}

/// 运营模型 / 模型仓库在当前分类筛选下的条数，与列表接口同一口径。
#[derive(Debug, Serialize)]
pub struct SourceModelCounts {
    pub custom: i64,
    pub library: i64,
}

#[derive(Debug, Serialize)]
pub struct ClassificationsResponse {
    pub providers: Vec<ClassificationCount>,
    pub api_providers: Vec<ClassificationCount>,
    pub types: Vec<ClassificationCount>,
    #[serde(default)]
    pub unclassified_providers: i64,
    #[serde(default)]
    pub unclassified_api_providers: i64,
    #[serde(default)]
    pub unclassified_types: i64,
    pub source_counts: SourceModelCounts,
}

#[derive(Debug, Deserialize)]
pub struct CreateModelRequest {
    pub name: String,
    pub model_id: String,
    pub original_id: Option<String>,
    pub model_id_alias: Option<String>,
    pub provider_id: Option<i64>,
    pub type_id: Option<i64>,
    pub api_provider_id: Option<i64>,
    pub billing_rule_id: Option<i64>,
    pub pre_deduction: Option<f64>,
    pub forward_rule_ids: Option<Vec<i64>>,
    pub is_active: Option<i64>,
    pub enable_log_content: Option<i64>,
    pub site_discount: Option<f64>,
    pub site_discount_enabled: Option<i64>,
    pub voucher_site_discount: Option<f64>,
    pub voucher_site_discount_enabled: Option<i64>,
    pub global_discount: Option<f64>,
    pub global_discount_enabled: Option<i64>,
    pub cache_read_site_discount: Option<f64>,
    pub cache_read_site_discount_enabled: Option<i64>,
    pub cache_read_voucher_site_discount: Option<f64>,
    pub cache_read_voucher_site_discount_enabled: Option<i64>,
    pub cache_read_global_discount: Option<f64>,
    pub cache_read_global_discount_enabled: Option<i64>,
    pub discount_schedule: Option<String>,
    pub cache_hit_policy: Option<String>,
    pub logo: Option<String>,
    pub remark: Option<String>,
    pub description: Option<String>,
    pub feature_attributes: Option<String>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateModelRequest {
    pub name: Option<String>,
    pub model_id: Option<String>,
    pub original_id: Option<String>,
    pub model_id_alias: Option<String>,
    pub provider_id: Option<i64>,
    pub type_id: Option<i64>,
    pub api_provider_id: Option<i64>,
    pub billing_rule_id: Option<i64>,
    pub pre_deduction: Option<f64>,
    pub is_active: Option<i64>,
    pub forward_rule_ids: Option<Vec<i64>>,
    pub enable_log_content: Option<i64>,
    pub site_discount: Option<f64>,
    pub site_discount_enabled: Option<i64>,
    pub voucher_site_discount: Option<f64>,
    pub voucher_site_discount_enabled: Option<i64>,
    pub global_discount: Option<f64>,
    pub global_discount_enabled: Option<i64>,
    pub cache_read_site_discount: Option<f64>,
    pub cache_read_site_discount_enabled: Option<i64>,
    pub cache_read_voucher_site_discount: Option<f64>,
    pub cache_read_voucher_site_discount_enabled: Option<i64>,
    pub cache_read_global_discount: Option<f64>,
    pub cache_read_global_discount_enabled: Option<i64>,
    pub discount_schedule: Option<String>,
    pub cache_hit_policy: Option<String>,
    pub logo: Option<String>,
    pub remark: Option<String>,
    pub description: Option<String>,
    pub feature_attributes: Option<String>,
    pub sort_order: Option<i64>,
}

/// 解析模型的卡券折扣限价倍率：开启独立「卡券折扣限价」时优先使用，未开启时回退遵循「API折扣限价」
#[inline]
pub fn resolve_voucher_discount_floor(
    site_discount: f64,
    site_discount_enabled: i64,
    voucher_site_discount: f64,
    voucher_site_discount_enabled: i64,
) -> Option<f64> {
    if voucher_site_discount_enabled != 0
        && voucher_site_discount.is_finite()
        && voucher_site_discount > 0.0
    {
        Some(voucher_site_discount)
    } else if site_discount_enabled != 0 && site_discount.is_finite() && site_discount > 0.0 {
        Some(site_discount)
    } else {
        None
    }
}

#[derive(Debug, Serialize)]
pub struct ModelListResponse {
    pub data: Vec<Model>,
    pub total: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_mirror: Option<crate::api::plugins::tkeapi_model_source::resale::ActiveMirrorInfo>,
}

#[derive(Debug, Deserialize)]
pub struct ClassificationRequest {
    pub name: String,
    pub name_en: Option<String>,
    pub sort_order: i64,
    pub is_active: i64,
    pub remark: Option<String>,
    pub logo: Option<String>,
}

#[cfg(test)]
mod discount_schedule_tests {
    use super::{
        effective_model_discounts, effective_model_discounts_at_datetime, resolve_time_multiplier,
        validate_discount_schedule, validate_time_multiplier_config, TimeMultiplier,
    };
    use chrono::{NaiveTime, Weekday};

    fn at(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn disabled_schedule_keeps_unified_rates() {
        let (site, global) = effective_model_discounts(
            1.0,
            0.8,
            1,
            1,
            r#"{"enabled":false,"slots":[{"all_day":true,"days":[1],"site_discount":0.5,"global_discount":0.5}]}"#,
            at(10, 0),
            Weekday::Mon,
        );
        assert_eq!(site, 1.0);
        assert_eq!(global, 0.8);
    }

    #[test]
    fn slot_overrides_only_enabled_dimension() {
        let raw = r#"{"enabled":true,"slots":[{"start":"09:00","end":"12:00","days":[1],"site_discount":0.9,"global_discount":0.6}]}"#;
        let (site, global) =
            effective_model_discounts(1.0, 0.8, 1, 0, raw, at(10, 0), Weekday::Mon);
        assert_eq!(site, 1.0);
        assert_eq!(global, 0.8);
        let (site, global) =
            effective_model_discounts(1.0, 0.8, 1, 1, raw, at(15, 0), Weekday::Mon);
        assert_eq!(site, 1.0);
        assert_eq!(global, 0.8);
    }

    #[test]
    fn all_day_loses_to_a_narrower_slot() {
        let raw = r#"{"enabled":true,"slots":[
            {"start":"09:00","end":"12:00","days":[1],"site_discount":0.5,"global_discount":0.5},
            {"all_day":true,"days":[1],"site_discount":0.7,"global_discount":0.7}
        ]}"#;
        let (site, _) = effective_model_discounts(1.0, 1.0, 1, 1, raw, at(10, 0), Weekday::Mon);
        assert_eq!(site, 0.5);
        let (site, _) = effective_model_discounts(1.0, 1.0, 1, 1, raw, at(15, 0), Weekday::Mon);
        assert_eq!(site, 0.7);
        let (site, _) = effective_model_discounts(1.0, 1.0, 1, 1, raw, at(10, 0), Weekday::Tue);
        assert_eq!(site, 1.0);
    }

    #[test]
    fn overnight_window_belongs_to_the_start_day() {
        let raw = r#"{"enabled":true,"slots":[{"start":"22:00","end":"02:00","days":[5],"site_discount":0.4,"global_discount":0.4}]}"#;
        let (site, _) = effective_model_discounts(1.0, 1.0, 1, 1, raw, at(23, 0), Weekday::Fri);
        assert_eq!(site, 0.4);
        let (site, _) = effective_model_discounts(1.0, 1.0, 1, 1, raw, at(1, 0), Weekday::Sat);
        assert_eq!(site, 0.4);
        let (site, _) = effective_model_discounts(1.0, 1.0, 1, 1, raw, at(1, 0), Weekday::Fri);
        assert_eq!(site, 1.0);
    }

    #[test]
    fn rejects_overlap_and_floor_inversion() {
        let overlap = r#"{"enabled":true,"slots":[
            {"start":"09:00","end":"12:00","days":[1],"site_discount":1,"global_discount":1},
            {"start":"11:00","end":"13:00","days":[1],"site_discount":1,"global_discount":1}
        ]}"#;
        assert!(validate_discount_schedule(overlap, true, true, 1.0).is_err());
        let inverted = r#"{"enabled":true,"slots":[{"all_day":true,"days":[1],"site_discount":0.9,"global_discount":0.5}]}"#;
        assert!(validate_discount_schedule(inverted, true, true, 1.0).is_err());
        assert!(validate_discount_schedule(inverted, true, false, 1.0).is_err());
    }

    #[test]
    fn zero_slot_is_free_and_omitted_rate_keeps_unified() {
        let free = r#"{"enabled":true,"slots":[{"all_day":true,"days":[1],"site_discount":0,"global_discount":0}]}"#;
        let (site, global) =
            effective_model_discounts(1.0, 0.8, 1, 1, free, at(10, 0), Weekday::Mon);
        assert_eq!(site, 0.0);
        assert_eq!(global, 0.0);
        let (site, global) =
            effective_model_discounts(1.0, 0.8, 1, 1, free, at(10, 0), Weekday::Tue);
        assert_eq!(site, 1.0);
        assert_eq!(global, 0.8);
        assert!(validate_discount_schedule(free, true, true, 1.0).is_ok());

        let omitted = r#"{"enabled":true,"slots":[{"all_day":true,"days":[1]}]}"#;
        let (site, global) =
            effective_model_discounts(1.0, 0.8, 1, 1, omitted, at(10, 0), Weekday::Mon);
        assert_eq!(site, 1.0);
        assert_eq!(global, 0.8);
        assert!(validate_discount_schedule(omitted, true, true, 1.0).is_err());

        let raised = r#"{"enabled":true,"slots":[{"all_day":true,"days":[1],"site_discount":0.5,"global_discount":0}]}"#;
        assert!(validate_discount_schedule(raised, true, true, 1.0).is_err());
    }

    #[test]
    fn remainder_multiplier_applies_to_days_without_narrow_slots() {
        let multipliers = vec![TimeMultiplier {
            start: "00:00".to_string(),
            end: "00:00".to_string(),
            multiplier: 0.5,
            days: vec![6, 7],
            all_day: true,
        }];
        assert_eq!(
            resolve_time_multiplier(&multipliers, false, Some(1.2), at(10, 0), Weekday::Sat),
            0.5
        );
        assert_eq!(
            resolve_time_multiplier(&multipliers, false, Some(1.2), at(10, 0), Weekday::Mon),
            1.2
        );
        assert_eq!(
            resolve_time_multiplier(&multipliers, true, None, at(10, 0), Weekday::Mon),
            1.0
        );
    }

    #[test]
    fn validates_time_multiplier_config_conflicts_and_rates() {
        let valid = r#"{"enable_time_multipliers":true,"invert_remainder_multiplier":0,"time_multipliers":[{"start":"09:00","end":"12:00","multiplier":0.5,"days":[1],"all_day":false}]}"#;
        assert!(validate_time_multiplier_config(valid).is_ok());

        let overlap = r#"{"enable_time_multipliers":true,"time_multipliers":[
            {"start":"09:00","end":"12:00","multiplier":0.8,"days":[1],"all_day":false},
            {"start":"11:00","end":"13:00","multiplier":0.5,"days":[1],"all_day":false}
        ]}"#;
        assert!(validate_time_multiplier_config(overlap).is_err());

        let neg = r#"{"enable_time_multipliers":true,"time_multipliers":[{"all_day":true,"days":[1],"multiplier":-0.5}]}"#;
        assert!(validate_time_multiplier_config(neg).is_err());
    }

    #[test]
    fn limited_discount_supports_resolution_and_expiration_and_mutex_with_slots() {
        let dt_before =
            chrono::NaiveDateTime::parse_from_str("2026-10-25 12:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        let dt_after =
            chrono::NaiveDateTime::parse_from_str("2026-11-02 00:00:01", "%Y-%m-%d %H:%M:%S")
                .unwrap();

        // Seedance 2 按分辨率限时折扣（含到期时间）
        let sd2_raw = r#"{
            "enabled": false,
            "slots": [],
            "limited": {
                "enabled": true,
                "resolution_discounts": {"480p": 0.5, "720p": 0.75},
                "end_at": "2026-11-01 23:59:59"
            }
        }"#;
        // 开启折扣限价时，任一分辨率低于活动限价（默认沿用模型限价）拒绝保存；不低于限价或未开启限价时允许保存
        assert!(validate_discount_schedule(sd2_raw, true, true, 0.84).is_err());
        assert!(validate_discount_schedule(sd2_raw, true, true, 0.5).is_ok());
        assert!(validate_discount_schedule(sd2_raw, false, true, 0.84).is_ok());

        // 到期前：按不同分辨率返回对应限时折扣，未单独配置的分辨率回退全站默认折扣 0.9
        let (site_480, global_480) = effective_model_discounts_at_datetime(
            1.0,
            0.9,
            1,
            1,
            sd2_raw,
            dt_before,
            Weekday::Sun,
            Some("480p"),
        );
        assert_eq!(site_480, 0.5);
        assert_eq!(global_480, 0.5);

        let (site_720, global_720) = effective_model_discounts_at_datetime(
            1.0,
            0.9,
            1,
            1,
            sd2_raw,
            dt_before,
            Weekday::Sun,
            Some("720p"),
        );
        assert_eq!(site_720, 0.75);
        assert_eq!(global_720, 0.75);

        let (site_1080, global_1080) = effective_model_discounts_at_datetime(
            1.0,
            0.9,
            1,
            1,
            sd2_raw,
            dt_before,
            Weekday::Sun,
            Some("1080p"),
        );
        assert_eq!(site_1080, 0.9);
        assert_eq!(global_1080, 0.9);

        // 到期后：所有分辨率自动恢复为默认折扣 0.9 与默认限价 1.0
        let (site_exp, global_exp) = effective_model_discounts_at_datetime(
            1.0,
            0.9,
            1,
            1,
            sd2_raw,
            dt_after,
            Weekday::Mon,
            Some("480p"),
        );
        assert_eq!(site_exp, 1.0);
        assert_eq!(global_exp, 0.9);

        // 普通计费规则长期限时折扣（不区分分辨率，无结束时间）
        let single_raw = r#"{
            "enabled": false,
            "slots": [],
            "limited": {
                "enabled": true,
                "discount": 0.65,
                "end_at": ""
            }
        }"#;
        assert!(validate_discount_schedule(single_raw, true, true, 0.65).is_ok());
        assert!(validate_discount_schedule(single_raw, true, true, 0.8).is_err());
        let (site_single, global_single) = effective_model_discounts_at_datetime(
            1.0,
            0.9,
            1,
            1,
            single_raw,
            dt_after,
            Weekday::Mon,
            None,
        );
        assert_eq!(site_single, 0.65);
        assert_eq!(global_single, 0.65);

        // 与按天规划时段折扣互斥校验
        let both_on = r#"{
            "enabled": true,
            "slots": [{"all_day":true,"days":[1],"site_discount":0.8,"global_discount":0.8}],
            "limited": {"enabled": true, "discount": 0.7}
        }"#;
        assert!(validate_discount_schedule(both_on, true, true, 0.5).is_err());
    }

    #[test]
    fn limited_discount_mode_isolates_stale_config_and_snapshot_pick() {
        use super::{effective_model_discounts_with_mode, LimitedResolutionMode as Mode, LockedResolutionDiscounts};
        let dt =
            chrono::NaiveDateTime::parse_from_str("2026-10-25 12:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        let eff = |raw: &str, mode: Mode| {
            effective_model_discounts_with_mode(0.8, 0.9, 1, 1, raw, dt, Weekday::Sun, mode)
        };

        // 规则改为非 Seedance 2 后残留的分辨率表：只认单值（未填单值即恢复全站默认），不再按 720p 误用
        let stale_res = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"resolution_discounts":{"720p":0.3}}}"#;
        assert_eq!(eff(stale_res, Mode::Single), (0.8, 0.9));
        assert_eq!(eff(stale_res, Mode::Tier("720P")), (0.3, 0.3));
        // 分辨率键与单价档位同口径规范化：数字 720 视为 720p
        assert_eq!(eff(stale_res, Mode::Tier("720")), (0.3, 0.3));
        // 未命中档位回退全站默认（限价沿用原值）
        assert_eq!(eff(stale_res, Mode::Tier("1080p")), (0.8, 0.9));
        assert_eq!(eff(stale_res, Mode::Tier("")), (0.8, 0.9));

        // 规则改为 Seedance 2 后残留的单值：按分辨率口径忽略单值，非 Seedance 2 正常生效
        let stale_single = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"discount":0.5}}"#;
        assert_eq!(eff(stale_single, Mode::Tier("720p")), (0.8, 0.9));
        assert_eq!(eff(stale_single, Mode::Single), (0.5, 0.5));
        assert_eq!(eff(stale_single, Mode::Summary), (0.5, 0.5));

        // 快照按单价命中档位取值，未命中走回退值
        let mut snap = LockedResolutionDiscounts {
            fallback: [0.8, 0.9],
            ..Default::default()
        };
        snap.by_resolution.insert("480p".into(), [0.4, 0.4]);
        snap.by_resolution.insert("1080p".into(), [0.6, 0.6]);
        assert_eq!(snap.pick("1080P"), (0.6, 0.6));
        assert_eq!(snap.pick("480"), (0.4, 0.4));
        assert_eq!(snap.pick("720p"), (0.8, 0.9));
        assert_eq!(snap.pick(""), (0.8, 0.9));
    }

    #[test]
    fn resolution_discount_snapshot_locks_all_tiers_at_submit_time() {
        let raw = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"resolution_discounts":{"480P":0.5,"1080p":0.0},"end_at":"2026-11-01 00:00:00"}}"#;
        let model: super::Model = serde_json::from_value(serde_json::json!({
            "id": 1, "mid": "100001", "name": "sd2", "model_id": "sd2",
            "original_id": "", "model_id_alias": "",
            "provider_id": null, "type_id": null, "api_provider_id": null,
            "billing_rule_id": null, "pre_deduction": 1.0,
            "is_active": 1, "forward_rule_ids": null, "enable_log_content": 0,
            "site_discount": 0.8, "site_discount_enabled": 1,
            "global_discount": 0.9, "global_discount_enabled": 1,
            "discount_schedule": raw,
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        }))
        .unwrap();
        let before =
            chrono::NaiveDateTime::parse_from_str("2026-10-25 12:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        let snap = model.resolution_discount_snapshot_at(before, Weekday::Sun);
        assert_eq!(snap.pick("480p"), (0.5, 0.5));
        assert_eq!(snap.pick("1080p"), (0.0, 0.0));
        assert_eq!(snap.pick("720p"), (0.8, 0.9));
        // 未放宽的折扣限价：未勾选全站折扣的用户仍按 0.8 保底
        assert_eq!(snap.site_floor, Some(0.8));
        assert_eq!(model.strict_site_floor_at(before, Weekday::Sun), 0.8);

        // 保存留痕：免费与低于限价的档位
        let risky = super::limited_discount_risk_rates(raw, 0.8, true);
        assert_eq!(risky, vec![("1080p".to_string(), 0.0), ("480p".to_string(), 0.5)]);
        assert_eq!(
            super::limited_discount_risk_rates(raw, 0.8, false),
            vec![("1080p".to_string(), 0.0)]
        );
        let single = r#"{"limited":{"enabled":true,"discount":0.85}}"#;
        assert!(super::limited_discount_risk_rates(single, 0.8, true).is_empty());

        // 到期后生成的快照只含回退值（已恢复默认折扣）
        let after =
            chrono::NaiveDateTime::parse_from_str("2026-11-02 00:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        let expired = model.resolution_discount_snapshot_at(after, Weekday::Mon);
        assert!(expired.by_resolution.is_empty());
        assert_eq!(expired.pick("480p"), (0.8, 0.9));

        // 公开展示提取的分辨率折扣表键已规范化且到期自动清空
        let pub_res = super::active_limited_resolution_discounts(1, raw, before).unwrap();
        assert_eq!(pub_res.get("480p"), Some(&0.5));
        assert_eq!(pub_res.get("1080p"), Some(&0.0));
        assert!(super::active_limited_resolution_discounts(1, raw, after).is_none());
        assert_eq!(
            super::active_limited_discount_end_at(1, raw, before, true).as_deref(),
            Some("2026-11-01 00:00:00")
        );
        assert!(super::active_limited_discount_end_at(1, raw, before, false).is_none());
        assert!(super::active_limited_discount_end_at(1, raw, after, true).is_none());
        assert_eq!(
            super::active_limited_discount_end_at(1, single, before, false).as_deref(),
            Some("")
        );
    }

    #[test]
    fn limited_discount_site_floor_overrides_unified_floor() {
        let dt =
            chrono::NaiveDateTime::parse_from_str("2026-10-25 12:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        // 限时折扣单独配置限价 0.6：期间限价改为 0.6，且不高于活动全站折扣
        let raw = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"discount":0.7,"site_discount":0.6}}"#;
        assert!(validate_discount_schedule(raw, true, true, 0.9).is_ok());
        assert_eq!(
            effective_model_discounts_at_datetime(0.9, 0.95, 1, 1, raw, dt, Weekday::Sun, None),
            (0.6, 0.7)
        );
        // 活动折扣低于活动限价拒绝保存（历史已存数据结算时仍兼容放行）
        let high = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"discount":0.5,"site_discount":0.8}}"#;
        assert!(validate_discount_schedule(high, true, true, 0.9).is_err());
        assert_eq!(
            effective_model_discounts_at_datetime(0.9, 0.95, 1, 1, high, dt, Weekday::Sun, None),
            (0.5, 0.5)
        );
        // 限价 0 为免费；未开启折扣限价时不改写限价
        let free = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"discount":0.7,"site_discount":0}}"#;
        assert!(validate_discount_schedule(free, true, true, 0.9).is_ok());
        assert_eq!(
            effective_model_discounts_at_datetime(0.9, 0.95, 1, 1, free, dt, Weekday::Sun, None),
            (0.0, 0.7)
        );
        assert_eq!(
            effective_model_discounts_at_datetime(0.9, 0.95, 0, 1, free, dt, Weekday::Sun, None),
            (0.9, 0.7)
        );
        // 负数限价拒绝保存
        let neg = r#"{"enabled":false,"slots":[],"limited":{"enabled":true,"discount":0.7,"site_discount":-0.1}}"#;
        assert!(validate_discount_schedule(neg, true, true, 0.9).is_err());
        // 风险留痕按限时折扣限价比较：0.7 不低于 0.6
        assert!(super::limited_discount_risk_rates(raw, 0.9, true).is_empty());
    }

    #[test]
    fn limited_discount_resolution_site_floors_apply_per_tier() {
        use super::{
            active_limited_resolution_site_floors, effective_model_discounts_with_mode,
            validate_discount_schedule_with_global, LimitedResolutionMode as Mode,
        };
        let dt =
            chrono::NaiveDateTime::parse_from_str("2026-10-25 12:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        let raw = r#"{
            "enabled": false,
            "slots": [],
            "limited": {
                "enabled": true,
                "resolution_discounts": {"480p": 0.36, "720p": 0.79},
                "resolution_site_discounts": {"480p": 0.3, "720p": 0.6}
            }
        }"#;
        assert!(validate_discount_schedule_with_global(raw, true, true, 0.3, Some(0.6)).is_ok());
        assert_eq!(
            effective_model_discounts_with_mode(0.3, 0.6, 1, 1, raw, dt, Weekday::Sun, Mode::Tier("480p")),
            (0.3, 0.36)
        );
        assert_eq!(
            effective_model_discounts_with_mode(0.3, 0.6, 1, 1, raw, dt, Weekday::Sun, Mode::Tier("720P")),
            (0.6, 0.79)
        );
        // 未配置的档位回退模型统一限价与全站折扣
        assert_eq!(
            effective_model_discounts_with_mode(0.3, 0.6, 1, 1, raw, dt, Weekday::Sun, Mode::Tier("1080p")),
            (0.3, 0.6)
        );
        // 汇总口径取各档最低有效值
        assert_eq!(
            effective_model_discounts_with_mode(0.3, 0.6, 1, 1, raw, dt, Weekday::Sun, Mode::Summary),
            (0.3, 0.36)
        );

        // 720p 活动折扣低于 720p 独立限价 -> 拦截；480p 不受 720p 限价影响
        let below_720 = r#"{
            "enabled": false,
            "slots": [],
            "limited": {
                "enabled": true,
                "resolution_discounts": {"480p": 0.36, "720p": 0.55},
                "resolution_site_discounts": {"480p": 0.3, "720p": 0.6}
            }
        }"#;
        assert!(validate_discount_schedule_with_global(below_720, true, true, 0.3, Some(0.6)).is_err());

        // 720p 未单设活动折扣（沿用全站 0.6），但 720p 限价设为 0.7 -> 拦截
        let blank_below = r#"{
            "enabled": false,
            "slots": [],
            "limited": {
                "enabled": true,
                "resolution_discounts": {"480p": 0.36},
                "resolution_site_discounts": {"480p": 0.3, "720p": 0.7}
            }
        }"#;
        assert!(validate_discount_schedule_with_global(blank_below, true, true, 0.3, Some(0.6)).is_err());
        assert!(validate_discount_schedule_with_global(blank_below, true, true, 0.3, Some(0.75)).is_ok());

        // 活动限价表按档位返回，且快照锁定各档 strict_floor
        let floors = active_limited_resolution_site_floors(1, 0.3, 1, raw, dt).expect("floors");
        assert_eq!(floors.get("480p").copied(), Some(0.3));
        assert_eq!(floors.get("720p").copied(), Some(0.6));

        let model: super::Model = serde_json::from_value(serde_json::json!({
            "id": 1, "mid": "100002", "name": "sd2", "model_id": "sd2",
            "original_id": "", "model_id_alias": "",
            "provider_id": null, "type_id": null, "api_provider_id": null,
            "billing_rule_id": null, "pre_deduction": 1.0,
            "is_active": 1, "forward_rule_ids": null, "enable_log_content": 0,
            "site_discount": 0.3, "site_discount_enabled": 1,
            "global_discount": 0.6, "global_discount_enabled": 1,
            "discount_schedule": raw,
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
        }))
        .unwrap();
        let snap = model.resolution_discount_snapshot_at(dt, Weekday::Sun);
        assert_eq!(snap.pick("480p"), (0.3, 0.36));
        assert_eq!(snap.pick("720p"), (0.6, 0.79));
        assert_eq!(snap.strict_floor(Some("480p")), Some(0.3));
        assert_eq!(snap.strict_floor(Some("720p")), Some(0.6));
        assert_eq!(snap.strict_floor(Some("1080p")), Some(0.3));
        assert!(super::limited_discount_risk_rates(raw, 0.3, true).is_empty());
    }

    #[test]
    fn discount_slots_stop_after_end_at() {
        let raw = r#"{"enabled":true,"end_at":"2026-11-01 00:00:00","slots":[{"all_day":true,"days":[1,2,3,4,5,6,7],"site_discount":0.5,"global_discount":0.6}]}"#;
        assert!(validate_discount_schedule(raw, true, true, 0.9).is_ok());
        let before =
            chrono::NaiveDateTime::parse_from_str("2026-10-31 23:59:59", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        let after =
            chrono::NaiveDateTime::parse_from_str("2026-11-01 00:00:00", "%Y-%m-%d %H:%M:%S")
                .unwrap();
        // 有效期内按时段折扣，到期恢复统一折扣
        assert_eq!(
            effective_model_discounts_at_datetime(0.9, 0.95, 1, 1, raw, before, Weekday::Sat, None),
            (0.5, 0.6)
        );
        assert_eq!(
            effective_model_discounts_at_datetime(0.9, 0.95, 1, 1, raw, after, Weekday::Sun, None),
            (0.9, 0.95)
        );
        assert!(!super::discount_slots_expired_at(raw, before));
        assert!(super::discount_slots_expired_at(raw, after));
        // 无结束时间即长期有效
        let forever = r#"{"enabled":true,"end_at":"","slots":[{"all_day":true,"days":[7],"site_discount":0.5,"global_discount":0.6}]}"#;
        assert!(!super::discount_slots_expired_at(forever, after));
        // 结束时间格式无效拒绝保存
        let bad = r#"{"enabled":true,"end_at":"2026/11/01","slots":[{"all_day":true,"days":[7],"site_discount":0.5,"global_discount":0.6}]}"#;
        assert!(validate_discount_schedule(bad, true, true, 0.9).is_err());
    }

    #[test]
    fn billing_tax_config_validation() {
        use super::validate_billing_tax_config;
        assert!(validate_billing_tax_config("{}").is_ok());
        assert!(validate_billing_tax_config(r#"{"supported_models":["gpt-4o"]}"#).is_ok());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"included","tax_rate":6}"#).is_ok());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"excluded"}"#).is_ok());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"excluded","tax_rate":null}"#).is_ok());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"excluded","tax_rate":13.5}"#).is_ok());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"included","tax_rate":0}"#).is_ok());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"included","tax_rate":100}"#).is_ok());

        // 孤立税率无含税状态拒绝
        assert!(validate_billing_tax_config(r#"{"tax_rate":6}"#).is_err());
        // 非法含税状态拒绝
        assert!(validate_billing_tax_config(r#"{"tax_mode":"other","tax_rate":6}"#).is_err());
        // 缺少税率、非数值或超界拒绝
        assert!(validate_billing_tax_config(r#"{"tax_mode":"included"}"#).is_err());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"excluded","tax_rate":"x"}"#).is_err());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"excluded","tax_rate":-1}"#).is_err());
        assert!(validate_billing_tax_config(r#"{"tax_mode":"included","tax_rate":101}"#).is_err());

        use super::{parse_billing_tax_config, BillingTaxInfo};
        assert_eq!(parse_billing_tax_config("{}"), None);
        assert_eq!(
            parse_billing_tax_config(r#"{"tax_mode":"included","tax_rate":6}"#),
            Some(BillingTaxInfo {
                mode: "included".to_string(),
                rate: Some(6.0),
            })
        );
        assert_eq!(
            parse_billing_tax_config(r#"{"tax_mode":"excluded"}"#),
            Some(BillingTaxInfo {
                mode: "excluded".to_string(),
                rate: None,
            })
        );
        assert_eq!(
            parse_billing_tax_config(r#"{"tax_mode":"included","tax_rate":"13.556"}"#),
            Some(BillingTaxInfo {
                mode: "included".to_string(),
                rate: Some(13.56),
            })
        );
        assert_eq!(
            parse_billing_tax_config(r#"{"tax_mode":"other","tax_rate":6}"#),
            None
        );
    }
}
