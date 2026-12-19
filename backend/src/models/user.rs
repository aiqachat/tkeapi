/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#![allow(dead_code)]
use crate::time_system::DbTs;
use chrono::Datelike;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub uid: String,
    pub username: String,
    pub email: String,
    #[serde(skip_serializing)]
    pub password_hash: String,
    pub nickname: Option<String>,
    /// 名
    #[sqlx(default)]
    pub first_name: Option<String>,
    /// 姓氏
    #[sqlx(default)]
    pub last_name: Option<String>,
    /// 出生年月，格式 YYYY-MM
    #[sqlx(default)]
    pub birth_ym: Option<String>,
    /// 头像 URL
    #[sqlx(default)]
    pub avatar: Option<String>,
    pub mobile: Option<String>,
    pub wechat_id: Option<String>,
    pub wechat_name: Option<String>,
    /// 谷歌 OAuth 唯一标识
    pub google_id: Option<String>,
    pub google_name: Option<String>,
    pub role: String,
    pub balance: f64,
    #[sqlx(default)]
    pub used_quota: f64,
    pub user_group: String,
    /// 普通用户类型：self_dev=自拓，existing=存量，official=官网，assigned=指派
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_type: Option<String>,
    #[sqlx(default)]
    pub level_name: Option<String>,
    #[sqlx(default)]
    pub level_id: Option<i64>,
    #[sqlx(default)]
    pub allow_view_log_details: Option<i64>,
    #[sqlx(default)]
    pub invoice_enabled: Option<i64>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invoice_mode: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invoice_config: Option<String>,
    /// 等级是否开启专属推广（注册邀请奖励）
    #[sqlx(default)]
    pub marketing_enabled: Option<i64>,
    /// 等级返利比例，0 到 1
    #[sqlx(default)]
    pub commission_ratio: Option<f64>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_group_id: Option<i64>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    #[sqlx(skip)]
    pub permissions: Option<Vec<String>>,
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    #[sqlx(skip)]
    pub edit_permissions: Option<Vec<String>>,
    pub is_active: i64,
    pub referred_by: Option<String>,
    #[sqlx(default)]
    pub commission_balance: f64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    /// 用户首次注册来源（创建后只读不可变）
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub register_source: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub register_ip: Option<String>,
    /// 注册 IP 归属地摘要（由 IPBot 解析持久化）
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub register_ip_region: Option<String>,
    /// 最近一次登录或接口请求看到的客户端 IP
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_active_ip: Option<String>,
    /// 最后活跃 IP 归属地摘要（由 IPBot 解析持久化）
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_active_ip_region: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_remark: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub referral_history: Option<String>,
    #[sqlx(default)]
    pub gift_balance: f64,
    #[sqlx(default)]
    pub gift_used_quota: f64,
    /// 用户模型单独折扣(JSON: {"mid": discount})，优先于等级折扣
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_discounts: Option<String>,
    #[sqlx(default)]
    pub timezone: Option<String>,
    #[sqlx(default)]
    pub language: Option<String>,
    /// 信控额度：管理员设置的信用额度
    #[sqlx(default)]
    pub credit_limit: f64,
    /// 是否允许在线支付：1-允许，0-禁止
    #[sqlx(default)]
    pub pay_enabled: i64,
    /// 当前控制台身份：0=个人
    #[sqlx(default)]
    pub current_team_id: i64,
    /// NULL 跟随等级
    #[sqlx(default)]
    pub team_max_owned_override: Option<i64>,
    #[sqlx(default)]
    pub team_max_joined_override: Option<i64>,
    #[sqlx(default)]
    pub team_max_members_override: Option<i64>,
    /// NULL 跟随等级，1 单独开启，0 单独关闭
    #[sqlx(default)]
    pub team_enabled_override: Option<i64>,
    /// 来自用户等级，不是 users 列
    #[sqlx(default)]
    pub team_enabled: Option<i64>,
    #[sqlx(default)]
    pub notification_preferences: Option<String>,
    /// 密码最后修改时间，早于此时间的 JWT 凭据判定为失效
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password_changed_at: Option<DbTs>,
    /// 是否已启用两步验证（2FA / TOTP）：0-未启用，1-已启用
    #[sqlx(default)]
    #[serde(default)]
    pub totp_enabled: i64,
    /// AES-256-GCM 加密后的 Base32 TOTP 密钥（仅服务端内部校验使用，绝不下发客户端）
    #[sqlx(default)]
    #[serde(skip_serializing)]
    pub totp_secret: Option<String>,
    /// 一次性备用恢复码 SHA-256 哈希 JSON 数组（仅服务端内部校验使用，绝不下发客户端）
    #[sqlx(default)]
    #[serde(skip_serializing)]
    pub totp_backup_codes: Option<String>,
    /// 列表接口填充：是否已通过个人实名
    #[sqlx(skip)]
    #[serde(default)]
    pub kyc_personal: bool,
    /// 列表接口填充：是否已通过企业实名
    #[sqlx(skip)]
    #[serde(default)]
    pub kyc_enterprise: bool,
    /// 列表接口填充：个人实名最新审核状态 none|pending|approved|rejected|expired
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kyc_personal_status: Option<String>,
    /// 列表接口填充：企业实名最新审核状态 none|pending|approved|rejected|expired
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kyc_enterprise_status: Option<String>,
    /// 团队创建者进入「查看成员空间」只读视角标记（仅视图会话下发）
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team_view_readonly: Option<bool>,
    /// 管理员后台「登录此用户」代入会话标记（仅代入会话下发，用于前端识别卡池模式授权视角）
    #[sqlx(skip)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admin_impersonated: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    #[serde(default)]
    pub email: String,
    pub password: String,
    pub group: Option<String>, // Keep for compatibility
    pub user_group: Option<String>,
    /// 普通用户类型：self_dev=自拓，existing=存量，official=官网，assigned=指派
    pub user_type: Option<String>,
    pub admin_group_id: Option<i64>,
    pub aff: Option<String>,
    #[serde(default)]
    pub merchant_code: Option<String>,
    #[serde(default)]
    pub expected_merchant_id: Option<String>,
    /// 通过邀请专属注册链接直接进入注册页时 URL 携带的 aff（用于校验邀请人等级是否单独开放用户名/邮箱注册）
    #[serde(default)]
    pub invite_aff: Option<String>,
    pub referred_by: Option<String>,
    pub role: Option<String>,
    /// 团队邀请码，注册后自动加入对应团队
    pub team: Option<String>,
    /// 用户端注册时的浏览器 IANA 时区
    #[serde(default)]
    pub timezone: Option<String>,
    pub mobile: Option<String>,
    pub wechat_id: Option<String>,
    pub nickname: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// 出生年月，格式 YYYY-MM；空字符串表示清空
    pub birth_ym: Option<String>,
    pub balance: Option<f64>,
    pub gift_balance: Option<f64>,
    /// 是否允许在线支付
    pub pay_enabled: Option<i64>,
    /// 缺省不改；JSON null 表示跟随等级
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_max_owned_override: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_max_joined_override: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_max_members_override: Option<Option<i64>>,
    /// 缺省不改；JSON null 跟随等级，1 单独开启，0 单独关闭
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_enabled_override: Option<Option<i64>>,
}

pub fn deserialize_some_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    pub username: Option<String>,
    pub email: Option<String>,
    pub password: Option<String>,
    pub nickname: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// 出生年月，格式 YYYY-MM；空字符串表示清空
    pub birth_ym: Option<String>,
    pub mobile: Option<String>,
    pub wechat_id: Option<String>,
    pub google_id: Option<String>,
    pub role: Option<String>,
    pub balance: Option<f64>,
    pub user_group: Option<String>,
    /// 普通用户类型：self_dev=自拓，existing=存量，official=官网，assigned=指派
    pub user_type: Option<String>,
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub admin_group_id: Option<Option<i64>>,
    pub is_active: Option<i64>,
    pub commission_balance: Option<f64>,
    pub admin_remark: Option<String>,
    pub referral_history: Option<String>,
    pub referred_by: Option<String>,
    pub gift_balance: Option<f64>,
    pub gift_used_quota: Option<f64>,
    /// 用户模型单独折扣(JSON: {"mid": discount})
    pub model_discounts: Option<String>,
    pub timezone: Option<String>,
    pub language: Option<String>,
    /// 信控额度
    pub credit_limit: Option<f64>,
    /// 是否允许在线支付
    pub pay_enabled: Option<i64>,
    pub notification_preferences: Option<String>,
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_max_owned_override: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_max_joined_override: Option<Option<i64>>,
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_max_members_override: Option<Option<i64>>,
    /// 缺省不改；JSON null 跟随等级，1 单独开启，0 单独关闭
    #[serde(default, deserialize_with = "deserialize_some_option")]
    pub team_enabled_override: Option<Option<i64>>,
}

#[derive(Debug, Deserialize)]
pub struct ProfileUpdateRequest {
    pub nickname: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    /// 出生年月，格式 YYYY-MM；空字符串表示清空
    pub birth_ym: Option<String>,
    pub old_password: Option<String>,
    pub password: Option<String>,
    pub email: Option<String>,
    pub mobile: Option<String>,
    pub wechat_id: Option<String>,
    pub timezone: Option<String>,
    pub language: Option<String>,
    pub notification_preferences: Option<String>,
    /// 用户开启 2FA 时修改密码等敏感操作必须提供的两步验证动态口令或备用恢复代码
    pub totp_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct RechargeRecord {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arts_channel: Option<String>,
    pub id: i64,
    pub amount: f64,
    pub recharge_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wallet_type: Option<String>,
    #[sqlx(default)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub order_no: Option<String>,
    /// 在线充值对应订单的支付手续费（不入余额）；非在线充值为 0
    pub fee_amount: f64,
    pub created_at: DbTs,
}

#[derive(Debug, Deserialize)]
pub struct RechargeRequest {
    pub amount: f64,
    pub remark: Option<String>,
    /// wallet_type: 'system'=系统钱包, 'gift'=赠送钱包
    #[serde(default)]
    pub wallet_type: String,
    /// 系统钱包调整时是否联动上级返佣。加款缺省为是，扣款缺省为否。扣回先扣佣金钱包，差额再扣系统钱包。
    #[serde(default)]
    pub apply_commission: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UserDiscountedModel {
    pub mid: String,
    pub name: String,
    pub model_id: String,
    pub actual_discount: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discount: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<f64>,
    /// 聊天模型缓存读取专属折扣（已受缓存读取底价约束，仅含读缓项的聊天模型且单独配置时返回）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_discount: Option<f64>,
    /// 聊天模型缓存读取原始配置折扣（仅被缓存读取底价抬高时返回）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_raw_discount: Option<f64>,
    /// 聊天模型缓存读取保底限价（仅被缓存读取底价抬高时返回）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_limit: Option<f64>,
    /// Seedance 2 按分辨率专属折扣（已受模型底价约束，仅 seedance2.0 且配置了分分辨率折扣时返回）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_discounts: Option<std::collections::BTreeMap<String, f64>>,
    /// 专属折扣到期时间（站点运营时区墙钟 `YYYY-MM-DD HH:mm:ss`；None 表示长期有效）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delisted: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_disabled: bool,
}

/// 单条用户模型专属折扣配置（兼容旧版纯数字 `0.85` 与新版对象 `{ discount, cache_read_discount, resolution_discounts, end_at }`）
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct UserModelDiscountEntry {
    /// 通用单折扣（或 Seedance 2 未命中特定分辨率时的兜底折扣）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discount: Option<f64>,
    /// 聊天模型缓存读取单独折扣倍率（None 表示跟随常规 `discount`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_discount: Option<f64>,
    /// Seedance 2 按分辨率专属折扣（key 统一小写，如 `480p` / `720p` / `1080p`）
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub resolution_discounts: std::collections::BTreeMap<String, f64>,
    /// 到期时间（站点运营时区墙钟 `YYYY-MM-DD HH:mm:ss`），None 表示长期有效
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_at: Option<String>,
}

/// 对外/展示层解析后的生效中用户专属模型折扣（已按站点底价保底并剔除过期项）
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedUserModelDiscount {
    /// 展示用代表折扣（分分辨率时取各档最小有效值，否则取单值）
    pub discount: f64,
    /// 原始配置最低折扣（仅受底价钳制时用于向用户说明）
    pub raw_discount: f64,
    /// 是否被模型底价钳制抬高
    pub limited: bool,
    /// 触发保底钳制的模型限价（仅 `limited = true` 时为 Some）
    pub limit: Option<f64>,
    /// Seedance 2 分分辨率已保底折扣映射（仅 seedance2.0 且非空时为 Some）
    pub resolution_discounts: Option<std::collections::BTreeMap<String, f64>>,
    /// 非空到期时间（站点运营时区）
    pub end_at: Option<String>,
}

impl UserModelDiscountEntry {
    /// 判断该专属折扣在指定站点运营时区墙钟时刻是否处于有效期内
    pub fn is_active_at(&self, current_dt: chrono::NaiveDateTime) -> bool {
        let Some(end_raw) = self.end_at.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
            return true;
        };
        let Some(end_dt) = super::model::parse_limited_end_at(end_raw) else {
            return false;
        };
        current_dt < end_dt
    }

    /// 计费链路取值：Seedance 2 优先按命中分辨率取专属折扣，未命中则回退通用单折扣；非 Seedance 2 仅认通用单折扣；过期返回 None
    pub fn resolve_for_billing(
        &self,
        is_seedance2: bool,
        tier: Option<&str>,
        current_dt: chrono::NaiveDateTime,
    ) -> Option<f64> {
        if !self.is_active_at(current_dt) {
            return None;
        }
        if is_seedance2 {
            if let Some(v) = tier
                .map(crate::relay::usage_extractor::normalize_resolution_label)
                .filter(|s| !s.is_empty())
                .and_then(|t| self.resolution_discounts.get(&t).copied())
                .filter(|v| v.is_finite() && *v > 0.0)
            {
                return Some(v);
            }
        }
        self.discount.filter(|v| v.is_finite() && *v > 0.0)
    }

    /// 聊天模型缓存读取计费链路取值：优先取单独配置的 `cache_read_discount`，未单独配置时回退常规 `discount`；过期返回 None
    pub fn resolve_cache_read_for_billing(
        &self,
        current_dt: chrono::NaiveDateTime,
    ) -> Option<f64> {
        if !self.is_active_at(current_dt) {
            return None;
        }
        self.cache_read_discount
            .or(self.discount)
            .filter(|v| v.is_finite() && *v > 0.0)
    }

    /// 聊天模型缓存读取展示/公开接口取值：过滤过期项并对倍率施加缓存读取底价保底，返回 `(eff, raw, limited, limit)`。
    /// `explicit_only = true` 仅在单独配置了 `cache_read_discount` 时返回；`false` 时未单设则回退 `discount`。
    pub fn resolve_cache_read_summary(
        &self,
        site_discount_enabled: i64,
        cache_read_site_discount: f64,
        current_dt: chrono::NaiveDateTime,
        explicit_only: bool,
    ) -> Option<(f64, f64, bool, Option<f64>)> {
        if !self.is_active_at(current_dt) {
            return None;
        }
        let raw_val = if explicit_only {
            self.cache_read_discount
        } else {
            self.cache_read_discount.or(self.discount)
        }
        .filter(|v| v.is_finite() && *v > 0.0)?;
        let round4 = |v: f64| (v * 10000.0).round() / 10000.0;
        let has_floor = site_discount_enabled == 1
            && cache_read_site_discount.is_finite()
            && cache_read_site_discount > 0.0;
        let clamped = has_floor && raw_val < cache_read_site_discount - 1e-6;
        let eff = if clamped { cache_read_site_discount } else { raw_val };
        Some((
            round4(eff),
            round4(raw_val),
            clamped,
            clamped.then_some(round4(cache_read_site_discount)),
        ))
    }

    /// 展示/公开接口取值：过滤过期项并对所有折扣值施加模型底价保底，避免对外泄露低于底价的配置值
    pub fn resolve_summary(
        &self,
        is_seedance2: bool,
        site_discount_enabled: i64,
        site_discount: f64,
        current_dt: chrono::NaiveDateTime,
    ) -> Option<ResolvedUserModelDiscount> {
        self.resolve_summary_with_floors(
            is_seedance2,
            site_discount_enabled,
            site_discount,
            None,
            current_dt,
        )
    }

    /// 展示/公开接口取值（支持 Seedance 2 按分辨率独立限价保底）：未单设限价的分辨率回退 `site_discount`
    pub fn resolve_summary_with_floors(
        &self,
        is_seedance2: bool,
        site_discount_enabled: i64,
        site_discount: f64,
        resolution_floors: Option<&std::collections::HashMap<String, f64>>,
        current_dt: chrono::NaiveDateTime,
    ) -> Option<ResolvedUserModelDiscount> {
        if !self.is_active_at(current_dt) {
            return None;
        }
        let round4 = |v: f64| (v * 10000.0).round() / 10000.0;
        let clamp = |raw_val: f64, floor: f64| -> (f64, bool, Option<f64>) {
            let has_floor = site_discount_enabled == 1 && floor.is_finite() && floor > 0.0;
            let clamped = has_floor && raw_val < floor - 1e-6;
            let eff = if clamped { floor } else { raw_val };
            (round4(eff), clamped, clamped.then_some(round4(floor)))
        };
        let end_at = self
            .end_at
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string);

        if is_seedance2 && !self.resolution_discounts.is_empty() {
            let mut clamped_map = std::collections::BTreeMap::new();
            let mut min_eff = f64::MAX;
            let mut min_raw = f64::MAX;
            let mut any_limited = false;
            let mut clamped_limit: Option<f64> = None;
            for (k, &v) in &self.resolution_discounts {
                if !v.is_finite() || v <= 0.0 {
                    continue;
                }
                let tier_floor = resolution_floors
                    .and_then(|fm| fm.get(k).copied())
                    .unwrap_or(site_discount);
                let (eff, lim, lim_floor) = clamp(v, tier_floor);
                clamped_map.insert(k.clone(), eff);
                if eff < min_eff {
                    min_eff = eff;
                }
                if v < min_raw {
                    min_raw = v;
                }
                if lim {
                    any_limited = true;
                    if let Some(lf) = lim_floor {
                        clamped_limit = Some(match clamped_limit {
                            Some(cur) => cur.min(lf),
                            None => lf,
                        });
                    }
                }
            }
            if !clamped_map.is_empty() {
                if let Some(d) = self.discount.filter(|v| v.is_finite() && *v > 0.0) {
                    let (eff, lim, lim_floor) = clamp(d, site_discount);
                    if eff < min_eff {
                        min_eff = eff;
                    }
                    if d < min_raw {
                        min_raw = d;
                    }
                    if lim {
                        any_limited = true;
                        if let Some(lf) = lim_floor {
                            clamped_limit = Some(match clamped_limit {
                                Some(cur) => cur.min(lf),
                                None => lf,
                            });
                        }
                    }
                }
                return Some(ResolvedUserModelDiscount {
                    discount: min_eff,
                    raw_discount: round4(min_raw),
                    limited: any_limited,
                    limit: clamped_limit,
                    resolution_discounts: Some(clamped_map),
                    end_at,
                });
            }
        }

        let raw_val = self.discount.filter(|v| v.is_finite() && *v > 0.0)?;
        let (eff, limited, limit) = clamp(raw_val, site_discount);
        Some(ResolvedUserModelDiscount {
            discount: eff,
            raw_discount: round4(raw_val),
            limited,
            limit,
            resolution_discounts: None,
            end_at,
        })
    }
}

fn parse_single_user_model_discount_value(v: &serde_json::Value) -> Option<UserModelDiscountEntry> {
    if let Some(num) = v.as_f64() {
        return (num.is_finite() && num > 0.0).then(|| UserModelDiscountEntry {
            discount: Some(num),
            cache_read_discount: None,
            resolution_discounts: std::collections::BTreeMap::new(),
            end_at: None,
        });
    }
    let obj = v.as_object()?;
    let discount = obj
        .get("discount")
        .and_then(serde_json::Value::as_f64)
        .filter(|n| n.is_finite() && *n > 0.0);
    let cache_read_discount = obj
        .get("cache_read_discount")
        .and_then(serde_json::Value::as_f64)
        .filter(|n| n.is_finite() && *n > 0.0);
    let mut resolution_discounts = std::collections::BTreeMap::new();
    if let Some(res_obj) = obj
        .get("resolution_discounts")
        .and_then(serde_json::Value::as_object)
    {
        for (rk, rv) in res_obj {
            let norm = crate::relay::usage_extractor::normalize_resolution_label(rk);
            let Some(num) = rv.as_f64() else { continue };
            if !norm.is_empty() && num.is_finite() && num > 0.0 {
                resolution_discounts.insert(norm, num);
            }
        }
    }
    let end_at = obj
        .get("end_at")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if discount.is_none() && cache_read_discount.is_none() && resolution_discounts.is_empty() {
        return None;
    }
    Some(UserModelDiscountEntry {
        discount,
        cache_read_discount,
        resolution_discounts,
        end_at,
    })
}

/// 解析 `users.model_discounts` JSON（兼容旧版 `{mid: 0.85}` 与新版 `{mid: {discount, resolution_discounts, end_at}}`）
pub fn parse_user_model_discounts(
    raw: Option<&str>,
) -> std::collections::BTreeMap<String, UserModelDiscountEntry> {
    let mut out = std::collections::BTreeMap::new();
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return out;
    };
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(s) else {
        return out;
    };
    for (k, v) in map {
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        if let Some(entry) = parse_single_user_model_discount_value(&v) {
            out.insert(key.to_string(), entry);
        }
    }
    out
}

/// 校验并规范化后台提交的 `users.model_discounts` JSON：
/// - 兼容旧版 `{mid: 0.85}` 与新版 `{mid: {discount, resolution_discounts, end_at}}`；
/// - 仅含普通单值且无到期时间/无分分辨率时仍紧凑序列化为数字，保持最大向后兼容；
/// - 若传入 `current_dt`（站点运营时区当前墙钟），则对**新增或已修改**的条目强制校验到期时间必须晚于当前时间（未变动的历史已过期条目放行，不阻塞编辑用户其它字段）。
pub fn validate_and_normalize_user_model_discounts(
    raw: &str,
    prev_raw: Option<&str>,
    current_dt: Option<chrono::NaiveDateTime>,
) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "{}" {
        return Ok(None);
    }
    let serde_json::Value::Object(map) = serde_json::from_str::<serde_json::Value>(trimmed)
        .map_err(|_| "用户模型专属折扣格式无效".to_string())?
    else {
        return Err("用户模型专属折扣格式无效".to_string());
    };
    let prev_map = current_dt.map(|_| parse_user_model_discounts(prev_raw));
    let mut normalized = serde_json::Map::new();
    let validate_rate = |val: f64| -> Result<f64, String> {
        if !val.is_finite() || val <= 0.0 || val > 1000.0 {
            return Err("用户模型专属折扣倍率必须大于 0 且不超过 1000".to_string());
        }
        Ok(val)
    };
    for (mid, v) in map {
        let mid_key = mid.trim();
        if mid_key.is_empty() {
            return Err("用户模型专属折扣包含空模型标识".to_string());
        }
        if let Some(num) = v.as_f64() {
            let valid = validate_rate(num)?;
            normalized.insert(mid_key.to_string(), serde_json::json!(valid));
            continue;
        }
        let Some(obj) = v.as_object() else {
            return Err("用户模型专属折扣格式无效".to_string());
        };
        let discount = match obj.get("discount") {
            None | Some(serde_json::Value::Null) => None,
            Some(val) => Some(validate_rate(
                val.as_f64()
                    .ok_or_else(|| "用户模型专属折扣倍率必须大于 0 且不超过 1000".to_string())?,
            )?),
        };
        let cache_read_discount = match obj.get("cache_read_discount") {
            None | Some(serde_json::Value::Null) => None,
            Some(val) => Some(validate_rate(
                val.as_f64()
                    .ok_or_else(|| "用户模型缓存读取折扣倍率必须大于 0 且不超过 1000".to_string())?,
            )?),
        };
        let mut res_map = serde_json::Map::new();
        let mut res_btree = std::collections::BTreeMap::new();
        if let Some(res_val) = obj.get("resolution_discounts") {
            if !res_val.is_null() {
                let res_obj = res_val
                    .as_object()
                    .ok_or_else(|| "用户模型分分辨率折扣格式无效".to_string())?;
                for (rk, rv) in res_obj {
                    let norm_k = crate::relay::usage_extractor::normalize_resolution_label(rk);
                    if norm_k.is_empty() {
                        return Err("用户模型分分辨率折扣包含空分辨率".to_string());
                    }
                    let num = rv
                        .as_f64()
                        .ok_or_else(|| "用户模型专属折扣倍率必须大于 0 且不超过 1000".to_string())?;
                    let valid = validate_rate(num)?;
                    res_btree.insert(norm_k.clone(), valid);
                    res_map.insert(norm_k, serde_json::json!(valid));
                }
            }
        }
        if discount.is_none() && cache_read_discount.is_none() && res_map.is_empty() {
            return Err("请至少设置通用折扣倍率、缓存读取折扣倍率或一个分辨率折扣倍率".to_string());
        }
        let (end_at, end_dt_opt) = match obj.get("end_at") {
            None | Some(serde_json::Value::Null) => (None, None),
            Some(val) => {
                let s = val
                    .as_str()
                    .ok_or_else(|| "用户模型专属折扣到期时间格式无效".to_string())?
                    .trim();
                if s.is_empty() {
                    (None, None)
                } else {
                    let dt = super::model::parse_limited_end_at(s)
                        .ok_or_else(|| "用户模型专属折扣到期时间格式无效".to_string())?;
                    (Some(dt.format("%Y-%m-%d %H:%M:%S").to_string()), Some(dt))
                }
            }
        };
        if let (Some(now_dt), Some(end_dt)) = (current_dt, end_dt_opt) {
            let candidate = UserModelDiscountEntry {
                discount,
                cache_read_discount,
                resolution_discounts: res_btree,
                end_at: end_at.clone(),
            };
            let unchanged = prev_map
                .as_ref()
                .and_then(|pm| pm.get(mid_key))
                .is_some_and(|prev| prev == &candidate);
            if !unchanged && end_dt <= now_dt {
                return Err("用户模型专属折扣到期时间不得早于当前时间".to_string());
            }
        }
        if cache_read_discount.is_none() && res_map.is_empty() && end_at.is_none() {
            if let Some(d) = discount {
                normalized.insert(mid_key.to_string(), serde_json::json!(d));
                continue;
            }
        }
        let mut out_obj = serde_json::Map::new();
        if let Some(d) = discount {
            out_obj.insert("discount".to_string(), serde_json::json!(d));
        }
        if let Some(crd) = cache_read_discount {
            out_obj.insert("cache_read_discount".to_string(), serde_json::json!(crd));
        }
        if !res_map.is_empty() {
            out_obj.insert(
                "resolution_discounts".to_string(),
                serde_json::Value::Object(res_map),
            );
        }
        if let Some(end) = end_at {
            out_obj.insert("end_at".to_string(), serde_json::json!(end));
        }
        normalized.insert(mid_key.to_string(), serde_json::Value::Object(out_obj));
    }
    if normalized.is_empty() {
        return Ok(None);
    }
    serde_json::to_string(&serde_json::Value::Object(normalized))
        .map(Some)
        .map_err(|_| "用户模型专属折扣序列化失败".to_string())
}

#[derive(Debug, Serialize)]
pub struct WalletStats {
    pub balance: f64,
    pub gift_balance: f64,
    pub credit_limit: f64,
    pub total_consumption: f64,
    /// 系统钱包累计已消费（纯现金实扣）
    pub used_quota: f64,
    /// 赠送金累计已消费
    pub gift_used_quota: f64,
    pub commission_balance: f64,
    pub total_referred: i64,
    pub marketing_enabled: bool,
    pub commission_ratio: f64,
    /// consumption=按系统钱包实际消费，recharge=按充值入账
    #[serde(default = "default_wallet_commission_basis")]
    pub commission_basis: String,
    /// 单次划转下限，0 为不限制
    #[serde(default)]
    pub commission_transfer_min: f64,
    /// 单次划转上限，0 为不限制
    #[serde(default)]
    pub commission_transfer_max: f64,
    /// 是否允许在线支付
    pub pay_enabled: bool,
    /// 用户单独优惠模型列表（仅包含页面展示字段）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discounted_models: Vec<UserDiscountedModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merchant_models: Option<Vec<MerchantWalletModel>>,
}

#[derive(Debug, Serialize)]
pub struct MerchantWalletModel {
    pub mid: String,
    pub name: String,
    pub model_id: String,
    pub price_factor: f64,
}

fn default_wallet_commission_basis() -> String {
    "consumption".to_string()
}

/// 用户名+密码登录（保持原有接口兼容）
#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub login_type: Option<String>,
    pub username: String,
    pub password: String,
    /// 邮箱/手机命中多个账号时，指定要登录的 UID
    #[serde(default)]
    pub uid: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub token: String,
    pub user: User,
    /// 仅首次初始化超级管理员时下发本次自动生成的后台入口路径，常规登录恒省略
    #[serde(skip_serializing_if = "Option::is_none")]
    pub admin_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LoginCandidate {
    pub uid: String,
    pub username: String,
    pub nickname: Option<String>,
}

impl From<&User> for LoginCandidate {
    fn from(user: &User) -> Self {
        Self {
            uid: user.uid.clone(),
            username: user.username.clone(),
            nickname: user.nickname.clone(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct LoginSelectResponse {
    pub need_select: bool,
    pub candidates: Vec<LoginCandidate>,
}

/// 登录首步验证通过后要求进行 TOTP 两步验证的响应
#[derive(Debug, Serialize)]
pub struct LoginTotpChallengeResponse {
    pub require_totp: bool,
    pub totp_ticket: String,
    pub uid: String,
    pub username: String,
}

/// 提交登录 TOTP 动态码或备用恢复码完成登录
#[derive(Debug, Deserialize)]
pub struct LoginTotpVerifyRequest {
    pub totp_ticket: String,
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct UserListResponse {
    pub data: Vec<User>,
    pub total: i64,
}

/// 发送邮箱验证码请求
#[derive(Debug, Deserialize)]
pub struct SendCodeRequest {
    pub email: String,
    pub purpose: String, // register, reset_password, bind_email
    #[serde(default)]
    pub invite_aff: Option<String>,
    /// 换绑已绑定邮箱第 2 步必填：第 1 步原邮箱验证通过后签发的短时凭证
    #[serde(default)]
    pub rebind_ticket: Option<String>,
}

/// 发送短信验证码请求
#[derive(Debug, Deserialize)]
pub struct SendSmsCodeRequest {
    pub mobile: String,
    pub purpose: String, // register, reset_password, bind_mobile
    /// 换绑已绑定手机号第 2 步必填：第 1 步原手机号验证通过后签发的短时凭证
    #[serde(default)]
    pub rebind_ticket: Option<String>,
}

/// 公开用户名注册请求（与管理端 `CreateUserRequest` 物理隔离，仅暴露合法自助注册字段）
#[derive(Debug, Deserialize)]
pub struct RegisterUserRequest {
    pub username: String,
    pub password: String,
    pub aff: Option<String>,
    #[serde(default)]
    pub merchant_code: Option<String>,
    #[serde(default)]
    pub invite_aff: Option<String>,
    /// 团队邀请码，注册后自动加入对应团队
    pub team: Option<String>,
    /// 用户端注册时的浏览器 IANA 时区
    #[serde(default)]
    pub timezone: Option<String>,
}

/// 邮箱注册请求
#[derive(Debug, Deserialize)]
pub struct EmailRegisterRequest {
    pub email: String,
    pub code: String,
    pub password: String,
    pub aff: Option<String>,
    #[serde(default)]
    pub merchant_code: Option<String>,
    #[serde(default)]
    pub invite_aff: Option<String>,
    /// 团队邀请码，注册后自动加入对应团队
    pub team: Option<String>,
    /// 用户端注册时的浏览器 IANA 时区
    #[serde(default)]
    pub timezone: Option<String>,
    /// 该邮箱/手机已有账号时，确认继续注册新 UID
    #[serde(default)]
    pub confirm_new_account: bool,
}

/// 手机号注册请求
#[derive(Debug, Deserialize)]
pub struct MobileRegisterRequest {
    pub mobile: String,
    pub code: String,
    pub password: String,
    pub aff: Option<String>,
    #[serde(default)]
    pub merchant_code: Option<String>,
    /// 团队邀请码，注册后自动加入对应团队
    pub team: Option<String>,
    /// 用户端注册时的浏览器 IANA 时区
    #[serde(default)]
    pub timezone: Option<String>,
    /// 该邮箱/手机已有账号时，确认继续注册新 UID
    #[serde(default)]
    pub confirm_new_account: bool,
}

/// 重置密码请求
#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    /// 找回方式（可选）："email" | "mobile" | "totp"；缺省时按提交的唯一标识字段推断
    #[serde(default)]
    pub method: Option<String>,
    pub email: Option<String>,
    pub mobile: Option<String>,
    /// 2FA 找回密码时的账号标识（支持用户名 / UID / 唯一绑定的邮箱或手机号）
    #[serde(default)]
    pub account: Option<String>,
    pub code: String,
    pub new_password: String,
    /// 同一邮箱/手机绑定多个账号时指定 UID
    #[serde(default)]
    pub uid: Option<String>,
}

/// 换绑第 1 步：向当前已绑定的手机号或邮箱发送安全验证码（目标由服务端从登录态用户表读取，不接受前端指定目标）
#[derive(Debug, Deserialize)]
pub struct SendCurrentBindCodeRequest {
    /// "mobile" 或 "email"
    pub channel: String,
}

/// 换绑第 1 步：核验当前已绑定手机号或邮箱的验证码，签发短时换绑安全凭证
#[derive(Debug, Deserialize)]
pub struct VerifyCurrentBindCodeRequest {
    /// "mobile" 或 "email"
    pub channel: String,
    pub code: String,
}

/// 绑定/换绑手机请求
#[derive(Debug, Deserialize)]
pub struct BindMobileRequest {
    /// 换绑第 1 步签发的短时安全凭证（已绑定手机号换绑时必填）
    #[serde(default)]
    pub rebind_ticket: Option<String>,
    /// 新手机号
    pub mobile: String,
    /// 新手机验证码
    pub code: String,
}

/// 绑定/换绑邮箱请求
#[derive(Debug, Deserialize)]
pub struct BindEmailRequest {
    /// 换绑第 1 步签发的短时安全凭证（已绑定真实邮箱换绑时必填）
    #[serde(default)]
    pub rebind_ticket: Option<String>,
    /// 新邮箱
    pub email: String,
    /// 新邮箱验证码
    pub code: String,
}

/// 解绑第三方请求
#[derive(Debug, Deserialize)]
pub struct UnbindRequest {
    /// 当前登录密码（安全校验）
    pub password: String,
}

pub const USER_TYPE_SELF_DEV: &str = "self_dev";
pub const USER_TYPE_EXISTING: &str = "existing";
pub const USER_TYPE_OFFICIAL: &str = "official";
pub const USER_TYPE_ASSIGNED: &str = "assigned";

/// 校验并归一普通用户类型（self_dev=自拓，existing=存量，official=官网，assigned=指派）。
pub fn normalize_user_type(value: &str) -> Result<&'static str, String> {
    match value.trim() {
        USER_TYPE_SELF_DEV => Ok(USER_TYPE_SELF_DEV),
        USER_TYPE_EXISTING => Ok(USER_TYPE_EXISTING),
        USER_TYPE_OFFICIAL => Ok(USER_TYPE_OFFICIAL),
        USER_TYPE_ASSIGNED => Ok(USER_TYPE_ASSIGNED),
        _ => Err("无效的用户类型，仅支持自拓、存量、官网、指派".to_string()),
    }
}

pub fn user_type_label(value: &str) -> &'static str {
    match value.trim() {
        USER_TYPE_SELF_DEV => "自拓",
        USER_TYPE_EXISTING => "存量",
        USER_TYPE_OFFICIAL => "官网",
        USER_TYPE_ASSIGNED => "指派",
        _ => "官网",
    }
}

pub const REGISTER_SOURCE_SYSTEM_ADD: &str = "system_add";
pub const REGISTER_SOURCE_USERNAME: &str = "username";
pub const REGISTER_SOURCE_EMAIL: &str = "email";
pub const REGISTER_SOURCE_MOBILE: &str = "mobile";
pub const REGISTER_SOURCE_WECHAT: &str = "wechat";
pub const REGISTER_SOURCE_GOOGLE: &str = "google";
pub const REGISTER_SOURCE_INVITE: &str = "invite";
pub const REGISTER_SOURCE_INVITE_USERNAME: &str = "invite_username";
pub const REGISTER_SOURCE_INVITE_EMAIL: &str = "invite_email";
pub const REGISTER_SOURCE_INVITE_MOBILE: &str = "invite_mobile";
pub const REGISTER_SOURCE_INVITE_WECHAT: &str = "invite_wechat";
pub const REGISTER_SOURCE_INVITE_GOOGLE: &str = "invite_google";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterAuthChannel {
    Username,
    Email,
    Mobile,
    Wechat,
    Google,
}

/// 根据自助注册鉴权通道与是否有效邀请归因，生成首次注册来源编码。
pub fn resolve_self_register_source(
    channel: RegisterAuthChannel,
    is_invited: bool,
) -> &'static str {
    match (is_invited, channel) {
        (false, RegisterAuthChannel::Username) => REGISTER_SOURCE_USERNAME,
        (false, RegisterAuthChannel::Email) => REGISTER_SOURCE_EMAIL,
        (false, RegisterAuthChannel::Mobile) => REGISTER_SOURCE_MOBILE,
        (false, RegisterAuthChannel::Wechat) => REGISTER_SOURCE_WECHAT,
        (false, RegisterAuthChannel::Google) => REGISTER_SOURCE_GOOGLE,
        (true, RegisterAuthChannel::Username) => REGISTER_SOURCE_INVITE_USERNAME,
        (true, RegisterAuthChannel::Email) => REGISTER_SOURCE_INVITE_EMAIL,
        (true, RegisterAuthChannel::Mobile) => REGISTER_SOURCE_INVITE_MOBILE,
        (true, RegisterAuthChannel::Wechat) => REGISTER_SOURCE_INVITE_WECHAT,
        (true, RegisterAuthChannel::Google) => REGISTER_SOURCE_INVITE_GOOGLE,
    }
}

pub fn register_source_label(value: &str) -> &'static str {
    match value.trim() {
        REGISTER_SOURCE_SYSTEM_ADD => "系统添加",
        REGISTER_SOURCE_USERNAME => "用户名注册",
        REGISTER_SOURCE_EMAIL => "邮箱注册",
        REGISTER_SOURCE_MOBILE => "手机号注册",
        REGISTER_SOURCE_WECHAT => "微信授权",
        REGISTER_SOURCE_GOOGLE => "Google 授权",
        REGISTER_SOURCE_INVITE => "邀请注册",
        REGISTER_SOURCE_INVITE_USERNAME => "邀请注册（用户名注册）",
        REGISTER_SOURCE_INVITE_EMAIL => "邀请注册（邮箱注册）",
        REGISTER_SOURCE_INVITE_MOBILE => "邀请注册（手机号注册）",
        REGISTER_SOURCE_INVITE_WECHAT => "邀请注册（微信授权）",
        REGISTER_SOURCE_INVITE_GOOGLE => "邀请注册（Google 授权）",
        _ => "未知",
    }
}

const PERSON_NAME_MAX: usize = 32;
const NICKNAME_MIN: usize = 4;
const NICKNAME_MAX: usize = 30;

fn is_valid_nickname_chars(s: &str) -> bool {
    use std::sync::OnceLock;
    static ALLOWED_RE: OnceLock<regex::Regex> = OnceLock::new();
    static ZALGO_RE: OnceLock<regex::Regex> = OnceLock::new();
    let allowed =
        ALLOWED_RE.get_or_init(|| regex::Regex::new(r"^[\p{L}\p{M}\p{N}_&-]+$").unwrap());
    let zalgo = ZALGO_RE.get_or_init(|| regex::Regex::new(r"^\p{M}|\p{M}{4,}").unwrap());
    allowed.is_match(s) && !zalgo.is_match(s)
}

fn has_nickname_letter_or_digit(s: &str) -> bool {
    use std::sync::OnceLock;
    static HAS_ALNUM_RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = HAS_ALNUM_RE.get_or_init(|| regex::Regex::new(r"[\p{L}\p{N}]").unwrap());
    re.is_match(s)
}

/// 用户昵称强校验（必填场景）：4–30 个字符，支持各国语言文字、数字及英文符号 `-`、`_`、`&`，禁止其他标点与纯符号乱输。
pub fn validate_nickname(value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err("昵称不能为空".to_string());
    }
    let count = trimmed.chars().count();
    if count < NICKNAME_MIN {
        return Err(format!("昵称长度不能少于 {NICKNAME_MIN} 个字符"));
    }
    if count > NICKNAME_MAX {
        return Err(format!("昵称长度最多不能超过 {NICKNAME_MAX} 个字符"));
    }
    if !is_valid_nickname_chars(trimmed) {
        return Err(
            "昵称仅支持各国语言文字、数字及英文符号 - _ &，不能包含其他标点或特殊字符".to_string(),
        );
    }
    if !has_nickname_letter_or_digit(trimmed) {
        return Err("昵称不能全为符号，须包含文字或数字".to_string());
    }
    Ok(trimmed.to_string())
}

/// 用户昵称归一与校验（管理端创建/编辑用户：空白视为清空为 None，非空须满足 4–30 字符规范）。
pub fn normalize_nickname(value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    validate_nickname(trimmed).map(Some)
}

/// 第三方 OAuth 登录默认昵称清洗：保留各国语言文字、数字及 `-`、`_`、`&` 并截断至 30 字符，不合规或不足 4 字符则返回 None。
pub fn sanitize_oauth_nickname(value: Option<&str>) -> Option<String> {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"[^\p{L}\p{M}\p{N}_&-]+").unwrap());
    let raw = value?.trim();
    if raw.is_empty() {
        return None;
    }
    let cleaned: String = re.replace_all(raw, "").chars().take(NICKNAME_MAX).collect();
    validate_nickname(&cleaned).ok()
}

/// 名 / 姓氏：空白视为清空，超长拒绝。
pub fn normalize_person_name(value: &str, label: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > PERSON_NAME_MAX {
        return Err(format!(
            "{label}长度最多不能超过 {PERSON_NAME_MAX} 个字符"
        ));
    }
    Ok(Some(trimmed.to_string()))
}

/// 出生年月：空白视为清空，只接受 YYYY-MM，且不能晚于当前月。
pub fn normalize_birth_ym(value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut parts = trimmed.split('-');
    let year_s = parts.next().unwrap_or("");
    let month_s = parts.next().unwrap_or("");
    if parts.next().is_some() || year_s.len() != 4 || month_s.len() != 2 {
        return Err("出生年月格式应为 YYYY-MM".to_string());
    }
    let year: i32 = year_s
        .parse()
        .map_err(|_| "出生年月格式应为 YYYY-MM".to_string())?;
    let month: u32 = month_s
        .parse()
        .map_err(|_| "出生年月格式应为 YYYY-MM".to_string())?;
    if !(1900..=2100).contains(&year) || !(1..=12).contains(&month) {
        return Err("出生年月不合法".to_string());
    }
    let now = chrono::Utc::now();
    if year > now.year() || (year == now.year() && month > now.month()) {
        return Err("出生年月不能晚于当前月份".to_string());
    }
    Ok(Some(format!("{year:04}-{month:02}")))
}

/// 请求里出现的字段才覆盖；缺省字段保持原值。空字符串清空。
pub fn assign_profile_identity(
    first_name: &mut Option<String>,
    last_name: &mut Option<String>,
    birth_ym: &mut Option<String>,
    req_first: Option<String>,
    req_last: Option<String>,
    req_birth: Option<String>,
) -> Result<(), String> {
    if let Some(value) = req_first {
        *first_name = normalize_person_name(&value, "名")?;
    }
    if let Some(value) = req_last {
        *last_name = normalize_person_name(&value, "姓氏")?;
    }
    if let Some(value) = req_birth {
        *birth_ym = normalize_birth_ym(&value)?;
    }
    Ok(())
}

const LANGUAGE_CODE_MAX: usize = 32;

/// 用户界面语言偏好归一与校验：空白视为清空为 None（跟随站点默认语言），非空须为合法语言标签字符（字母/数字/`-`/`_`）。
pub fn normalize_user_language(value: &str) -> Result<Option<String>, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > LANGUAGE_CODE_MAX
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("界面语言代码格式不合法".to_string());
    }
    Ok(Some(trimmed.replace('_', "-")))
}

#[cfg(test)]
mod profile_identity_tests {
    use super::*;

    #[test]
    fn person_name_trims_and_rejects_overlong() {
        assert_eq!(normalize_person_name("  明  ", "名").unwrap().as_deref(), Some("明"));
        assert_eq!(normalize_person_name("   ", "名").unwrap(), None);
        let long = "名".repeat(33);
        assert!(normalize_person_name(&long, "名").is_err());
    }

    #[test]
    fn birth_ym_normalizes_month() {
        assert_eq!(normalize_birth_ym("1990-01").unwrap().as_deref(), Some("1990-01"));
        assert_eq!(normalize_birth_ym("  ").unwrap(), None);
        assert!(normalize_birth_ym("1990-13").is_err());
        assert!(normalize_birth_ym("1990-1").is_err());
        assert!(normalize_birth_ym("2999-01").is_err());
    }

    #[test]
    fn nickname_validates_multilingual_and_rejects_short_or_punctuation() {
        assert_eq!(
            validate_nickname("测试用户昵称").unwrap(),
            "测试用户昵称"
        );
        assert_eq!(
            validate_nickname("TokensByte2026").unwrap(),
            "TokensByte2026"
        );
        assert_eq!(
            validate_nickname("テストユーザー1").unwrap(),
            "テストユーザー1"
        );
        assert_eq!(
            validate_nickname("테스트사용자닉네임").unwrap(),
            "테스트사용자닉네임"
        );
        assert_eq!(
            validate_nickname("Пользователь12").unwrap(),
            "Пользователь12"
        );
        assert_eq!(
            validate_nickname("ผู้ใช้งานใหม่12").unwrap(),
            "ผู้ใช้งานใหม่12"
        );
        assert_eq!(
            validate_nickname("测试_用户-昵称&2026").unwrap(),
            "测试_用户-昵称&2026"
        );
        assert_eq!(normalize_nickname("   ").unwrap(), None);
        assert_eq!(validate_nickname("小汽车车").unwrap(), "小汽车车");
        assert!(validate_nickname("短昵称").is_err());
        assert!(validate_nickname("abc").is_err());
        assert!(validate_nickname(&"中".repeat(30)).is_ok());
        assert!(validate_nickname(&"中".repeat(31)).is_err());
        assert!(validate_nickname("------").is_err());
        assert!(validate_nickname("______").is_err());
        assert!(validate_nickname("&&&&&&").is_err());
        assert!(validate_nickname("_-_&-_").is_err());
        assert!(validate_nickname("测试用户，昵称").is_err());
        assert!(validate_nickname("测试用户!@#").is_err());
        assert!(validate_nickname("测试用户 昵称").is_err());
        assert_eq!(sanitize_oauth_nickname(Some("短名")), None);
        assert_eq!(sanitize_oauth_nickname(Some("------")), None);
        assert_eq!(
            sanitize_oauth_nickname(Some("Hello_World-1&2!")).as_deref(),
            Some("Hello_World-1&2")
        );
    }

    #[test]
    fn user_type_normalizes_and_rejects_unknown() {
        assert_eq!(normalize_user_type(" self_dev ").unwrap(), USER_TYPE_SELF_DEV);
        assert_eq!(normalize_user_type("existing").unwrap(), USER_TYPE_EXISTING);
        assert_eq!(normalize_user_type("official").unwrap(), USER_TYPE_OFFICIAL);
        assert_eq!(normalize_user_type("assigned").unwrap(), USER_TYPE_ASSIGNED);
        assert_eq!(user_type_label("self_dev"), "自拓");
        assert_eq!(user_type_label("existing"), "存量");
        assert_eq!(user_type_label("official"), "官网");
        assert_eq!(user_type_label("assigned"), "指派");
        assert!(normalize_user_type("unknown").is_err());
        assert!(normalize_user_type("").is_err());
    }

    #[test]
    fn register_source_resolves_and_formats_labels() {
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Username, false),
            REGISTER_SOURCE_USERNAME
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Email, false),
            REGISTER_SOURCE_EMAIL
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Mobile, false),
            REGISTER_SOURCE_MOBILE
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Wechat, false),
            REGISTER_SOURCE_WECHAT
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Google, false),
            REGISTER_SOURCE_GOOGLE
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Username, true),
            REGISTER_SOURCE_INVITE_USERNAME
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Email, true),
            REGISTER_SOURCE_INVITE_EMAIL
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Mobile, true),
            REGISTER_SOURCE_INVITE_MOBILE
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Wechat, true),
            REGISTER_SOURCE_INVITE_WECHAT
        );
        assert_eq!(
            resolve_self_register_source(RegisterAuthChannel::Google, true),
            REGISTER_SOURCE_INVITE_GOOGLE
        );
        assert_eq!(register_source_label("system_add"), "系统添加");
        assert_eq!(register_source_label("wechat"), "微信授权");
        assert_eq!(
            register_source_label("invite_wechat"),
            "邀请注册（微信授权）"
        );
        assert_eq!(register_source_label("invite"), "邀请注册");
        assert_eq!(register_source_label(""), "未知");
    }

    #[test]
    fn user_language_normalizes_and_validates() {
        assert_eq!(normalize_user_language(" zh ").unwrap().as_deref(), Some("zh"));
        assert_eq!(normalize_user_language("zh_TW").unwrap().as_deref(), Some("zh-TW"));
        assert_eq!(normalize_user_language("en").unwrap().as_deref(), Some("en"));
        assert_eq!(normalize_user_language("   ").unwrap(), None);
        assert!(normalize_user_language("zh/../../etc").is_err());
        assert!(normalize_user_language(&"a".repeat(33)).is_err());
    }

    #[test]
    fn user_model_discounts_support_legacy_resolution_and_expiry() {
        let raw = r#"{
            "301": 0.8,
            "302": {"discount": 0.85, "end_at": "2026-12-01 23:59:59"},
            "303": {"resolution_discounts": {"480P": 0.9, "1080": 0.75}, "end_at": "2026-12-01 00:00"}
        }"#;
        let before = chrono::NaiveDate::from_ymd_opt(2026, 11, 20)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap();
        let after = chrono::NaiveDate::from_ymd_opt(2026, 12, 2)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap();
        let normalized = validate_and_normalize_user_model_discounts(raw, None, Some(before))
            .expect("valid")
            .expect("non-empty");
        let map = parse_user_model_discounts(Some(&normalized));
        assert_eq!(map.len(), 3);

        // 新增/修改条目到期时间早于或等于当前时间 -> 拦截
        assert!(validate_and_normalize_user_model_discounts(
            r#"{"302":{"discount":0.85,"end_at":"2026-11-20 12:00:00"}}"#,
            None,
            Some(before)
        )
        .is_err());
        // 已落库的历史已过期条目未修改时放行（不阻塞编辑用户其它字段），但修改其倍率却不延长到期时间时拦截
        assert!(validate_and_normalize_user_model_discounts(
            &normalized,
            Some(&normalized),
            Some(after)
        )
        .is_ok());
        assert!(validate_and_normalize_user_model_discounts(
            r#"{"302":{"discount":0.7,"end_at":"2026-12-01 23:59:59"}}"#,
            Some(&normalized),
            Some(after)
        )
        .is_err());

        assert_eq!(map["301"].resolve_for_billing(false, None, after), Some(0.8));
        assert_eq!(map["302"].resolve_for_billing(false, None, before), Some(0.85));
        assert_eq!(map["302"].resolve_for_billing(false, None, after), None);
        assert_eq!(
            map["303"].resolve_for_billing(true, Some("1080P"), before),
            Some(0.75)
        );
        assert_eq!(
            map["303"].resolve_for_billing(true, Some("720p"), before),
            None
        );
        // 非 seedance2 模型忽略分分辨率配置
        assert_eq!(
            map["303"].resolve_for_billing(false, Some("1080p"), before),
            None
        );
        // 展示层底价保底：底价 0.8 钳制 1080p(0.75)->0.8，保留 480p(0.9)
        let summary = map["303"]
            .resolve_summary(true, 1, 0.8, before)
            .expect("active summary");
        assert_eq!(summary.discount, 0.8);
        assert!(summary.limited);
        assert_eq!(summary.end_at.as_deref(), Some("2026-12-01 00:00:00"));
        let res = summary.resolution_discounts.expect("res map");
        assert_eq!(res.get("480p").copied(), Some(0.9));
        assert_eq!(res.get("1080p").copied(), Some(0.8));
        assert_eq!(summary.limit, Some(0.8));
        assert!(map["303"].resolve_summary(true, 1, 0.8, after).is_none());

        // 分辨率独立限价保底：480p 限价 0.3 不钳制 0.9，1080p 限价 0.85 钳制 0.75 -> 0.85
        let mut floors = std::collections::HashMap::new();
        floors.insert("480p".to_string(), 0.3);
        floors.insert("1080p".to_string(), 0.85);
        let res_summary = map["303"]
            .resolve_summary_with_floors(true, 1, 0.3, Some(&floors), before)
            .expect("res floors summary");
        assert!(res_summary.limited);
        assert_eq!(res_summary.limit, Some(0.85));
        let res_map = res_summary.resolution_discounts.expect("clamped res map");
        assert_eq!(res_map.get("480p").copied(), Some(0.9));
        assert_eq!(res_map.get("1080p").copied(), Some(0.85));

        // 非法时间或无倍率拦截
        assert!(validate_and_normalize_user_model_discounts(
            r#"{"303":{"discount":0.8,"end_at":"2026/12/01"}}"#,
            None,
            Some(before)
        )
        .is_err());
        assert!(validate_and_normalize_user_model_discounts(
            r#"{"303":{"end_at":"2026-12-01 00:00:00"}}"#,
            None,
            Some(before)
        )
        .is_err());

        // 聊天模型缓存读取单独折扣：解析、保底钳制、未单设回退常规折扣、支持仅设读缓折扣与过期失效
        let cr_raw = r#"{"401":{"discount":0.7,"cache_read_discount":0.9,"end_at":"2026-12-01 23:59:59"},"402":0.75,"403":{"cache_read_discount":0.6}}"#;
        let cr_norm = validate_and_normalize_user_model_discounts(cr_raw, None, Some(before))
            .expect("valid cache read discounts")
            .expect("non-empty");
        let cr_map = parse_user_model_discounts(Some(&cr_norm));
        assert_eq!(cr_map["401"].resolve_for_billing(false, None, before), Some(0.7));
        assert_eq!(cr_map["401"].resolve_cache_read_for_billing(before), Some(0.9));
        assert_eq!(cr_map["401"].resolve_cache_read_for_billing(after), None);
        // 402 未单独设置缓存读取折扣 -> 计费回退常规 0.75，explicit_only 展示返回 None
        assert_eq!(cr_map["402"].resolve_cache_read_for_billing(before), Some(0.75));
        assert!(cr_map["402"].resolve_cache_read_summary(1, 0.8, before, true).is_none());
        assert_eq!(
            cr_map["402"].resolve_cache_read_summary(1, 0.8, before, false),
            Some((0.8, 0.75, true, Some(0.8)))
        );
        // 403 仅设缓存读取折扣 0.6 -> 常规 None，读缓 0.6 且受读缓底价 0.85 保底
        assert_eq!(cr_map["403"].resolve_for_billing(false, None, before), None);
        assert_eq!(cr_map["403"].resolve_cache_read_for_billing(before), Some(0.6));
        assert_eq!(
            cr_map["403"].resolve_cache_read_summary(1, 0.85, before, true),
            Some((0.85, 0.6, true, Some(0.85)))
        );
    }
}
