/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#![allow(dead_code)]
use crate::time_system::DbTs;
use serde::{Deserialize, Serialize};

/// 令牌周期额度键：按 **timedisplay**（用户/站点显示时区）计算自然日/周/月。
/// 底层时钟仍为 UTC（timesystem）；切勿传入进程 Local。
pub fn quota_period_keys(tz_name: &str) -> (String, String, String) {
    let keys = crate::time_system::local_period_keys(tz_name);
    (keys.day, keys.week, keys.month)
}

fn default_token_type() -> String {
    crate::api::tokens::TOKEN_TYPE_STANDARD.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ApiToken {
    pub id: i64,
    pub user_id: String,
    /// 0=个人密钥；大于 0 时为团队密钥（受成员日/周/月配额约束，实付直扣创建者账户）
    #[sqlx(default)]
    pub team_id: i64,
    pub token_key: String,
    /// AES-256-GCM 密文（仅服务端内部还原明文，严禁序列化下发）
    #[sqlx(default)]
    #[serde(default, skip_serializing)]
    pub token_key_enc: String,
    /// 预计算脱敏展示串（首 10 尾 6，避免列表/管理端无谓解密，严禁序列化下发）
    #[sqlx(default)]
    #[serde(default, skip_serializing)]
    pub token_key_masked: String,
    #[sqlx(default)]
    pub kid: Option<String>,
    pub name: String,
    pub quota_limit: f64, // -1 = unlimited
    pub quota_used: f64,
    pub allowed_models: String, // JSON array
    pub allowed_ips: String,
    pub rps_limit: i64,
    pub rpm_limit: i64,
    pub expires_at: Option<DbTs>,

    pub is_active: i64,
    pub created_at: DbTs,
    pub updated_at: DbTs,
    #[sqlx(default)]
    pub last_used_at: Option<DbTs>,
    #[sqlx(default)]
    pub only_playground: i64,
    #[sqlx(default)]
    pub only_playground_2026: i64,
    /// 令牌类型：`standard`（常规调用密钥）| `model_source`（TKEAPI 模型源插件专用密钥）
    #[sqlx(default)]
    #[serde(default = "default_token_type")]
    pub token_type: String,
    #[sqlx(default)]
    pub high_availability: i64,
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
    pub usage_limit: i64, // -1 = unlimited
    #[sqlx(default)]
    pub usage_used: i64,
    #[sqlx(default)]
    pub last_reset_day: Option<String>,
    #[sqlx(default)]
    pub last_reset_week: Option<String>,
    #[sqlx(default)]
    pub last_reset_month: Option<String>,
    /// 额度统计方式：0=按站点折后实付价（默认），1=按模型调用原价（不打折）
    #[sqlx(default)]
    #[serde(default)]
    pub quota_billing_mode: i64,
    /// 当前日周期有效已用（非 DB 列，列表/详情由后端填充）
    #[sqlx(default)]
    #[serde(default)]
    pub current_daily_quota_used: Option<f64>,
    #[sqlx(default)]
    #[serde(default)]
    pub current_weekly_quota_used: Option<f64>,
    #[sqlx(default)]
    #[serde(default)]
    pub current_monthly_quota_used: Option<f64>,
    /// 开关开启但网关会拒绝的原因（非 DB 列，列表/详情由后端填充）：
    /// `arrears` / `no_funds` / `expired` / `quota_total` / `quota_daily` / `quota_weekly` / `quota_monthly` / `quota_count`；开关关闭或可用时为 None
    #[sqlx(default)]
    #[serde(default)]
    pub unavailable_reason: Option<String>,
    /// 接口托管路由模式：0=站点公共渠道（默认），1=仅走我的托管路由，2=我的托管优先失败回退站点
    #[sqlx(default)]
    #[serde(default)]
    pub hosting_route_mode: i64,
    /// 绑定的个人智能路由组 ID（NULL=自动使用个人默认路由组或全部启用托管账号）
    #[sqlx(default)]
    #[serde(default)]
    pub hosting_route_id: Option<i64>,
}

impl ApiToken {
    pub fn get_allowed_models(&self) -> Vec<String> {
        serde_json::from_str(&self.allowed_models).unwrap_or_default()
    }

    pub fn is_model_allowed(&self, model: &str) -> bool {
        let models = self.get_allowed_models();
        if models.is_empty() {
            return true; // Empty = all models allowed
        }
        models.iter().any(|m| m == model)
    }

    pub fn is_expired(&self) -> bool {
        if let Some(ref expires) = self.expires_at {
            if let Some(exp) = expires.to_utc() {
                return exp < chrono::Utc::now();
            }
        }
        false
    }

    /// 是否为站内创作中心、移动端 App 或系统受限专用令牌（不支持外部通用 `/v1` 调用）
    pub fn is_playground_or_mobile_restricted(&self) -> bool {
        self.only_playground == 1 || self.only_playground_2026 == 1
    }

    /// 是否为 TKEAPI 模型源插件专用密钥（兼容 `token_type = 'model_source'` 与历史命名记录）
    #[inline]
    pub fn is_model_source(&self) -> bool {
        crate::api::tokens::is_model_source_token(
            &self.name,
            self.only_playground_2026,
            &self.token_type,
        )
    }

    /// 外部通用 API 令牌与外部专用密钥（TKEAPI 模型源）的任务与日志隔离 ID：
    /// 强制仅能操作当前单把令牌自身记录，仅站内创作中心/移动端受限令牌豁免。
    #[inline]
    pub fn isolated_task_token_id(&self) -> Option<i64> {
        let is_external_dedicated = self.is_model_source();
        if (!self.is_playground_or_mobile_restricted() || is_external_dedicated) && self.id > 0 {
            Some(self.id)
        } else {
            None
        }
    }

    /// 令牌是否已超过 30 天未调用且未手动重新激活（仅针对可外部通用调用的令牌；创作中心与移动端App等受限令牌豁免）
    pub fn is_idle_expired(&self) -> bool {
        self.is_idle_expired_at(chrono::Utc::now())
    }

    pub fn is_idle_expired_at(&self, now: chrono::DateTime<chrono::Utc>) -> bool {
        if self.is_playground_or_mobile_restricted() {
            return false;
        }
        let latest = [
            self.last_used_at.as_ref().and_then(|ts| ts.to_utc()),
            self.updated_at.to_utc(),
            self.created_at.to_utc(),
        ]
        .into_iter()
        .flatten()
        .max();
        let Some(last_active) = latest else {
            return false;
        };
        now.signed_duration_since(last_active) > chrono::Duration::days(TOKEN_IDLE_DISABLE_DAYS)
    }

    pub fn effective_daily_used(&self, now_day: &str) -> f64 {
        if self.last_reset_day.as_deref().unwrap_or("") != now_day {
            0.0
        } else {
            self.daily_quota_used
        }
    }

    pub fn effective_weekly_used(&self, now_week: &str) -> f64 {
        if self.last_reset_week.as_deref().unwrap_or("") != now_week {
            0.0
        } else {
            self.weekly_quota_used
        }
    }

    pub fn effective_monthly_used(&self, now_month: &str) -> f64 {
        if self.last_reset_month.as_deref().unwrap_or("") != now_month {
            0.0
        } else {
            self.monthly_quota_used
        }
    }

    pub fn fill_current_period_usage(&mut self, now_day: &str, now_week: &str, now_month: &str) {
        self.current_daily_quota_used = Some(self.effective_daily_used(now_day));
        self.current_weekly_quota_used = Some(self.effective_weekly_used(now_week));
        self.current_monthly_quota_used = Some(self.effective_monthly_used(now_month));
    }

    #[inline]
    pub fn has_any_quota_limit(&self) -> bool {
        self.quota_limit >= 0.0
            || self.daily_quota_limit >= 0.0
            || self.weekly_quota_limit >= 0.0
            || self.monthly_quota_limit >= 0.0
            || self.usage_limit >= 0
    }

    pub fn check_quota_limits(
        &self,
        now_day: &str,
        now_week: &str,
        now_month: &str,
    ) -> Result<(), String> {
        match self.exhausted_quota(now_day, now_week, now_month) {
            None => Ok(()),
            Some(kind) => Err(kind.message().to_string()),
        }
    }

    /// 第一个已耗尽的额度/次数维度（总 → 日 → 周 → 月 → 次），与网关 `check_quota_limits` 同一判定
    pub fn exhausted_quota(
        &self,
        now_day: &str,
        now_week: &str,
        now_month: &str,
    ) -> Option<QuotaExhausted> {
        if self.quota_limit >= 0.0 && self.quota_used >= self.quota_limit {
            return Some(QuotaExhausted::Total);
        }
        if self.daily_quota_limit >= 0.0
            && self.effective_daily_used(now_day) >= self.daily_quota_limit
        {
            return Some(QuotaExhausted::Daily);
        }
        if self.weekly_quota_limit >= 0.0
            && self.effective_weekly_used(now_week) >= self.weekly_quota_limit
        {
            return Some(QuotaExhausted::Weekly);
        }
        if self.monthly_quota_limit >= 0.0
            && self.effective_monthly_used(now_month) >= self.monthly_quota_limit
        {
            return Some(QuotaExhausted::Monthly);
        }
        if self.usage_limit >= 0 && self.usage_used >= self.usage_limit {
            return Some(QuotaExhausted::UsageCount);
        }
        None
    }

    /// 填充 `unavailable_reason`：令牌处于禁用态（0=用户手动禁用，2=随账号封禁连带禁用）时不填；
    /// 启用态（1）按 账户欠费(arrears) → 无可用额度(no_funds) → 令牌过期(expired) → 额度耗尽(quota_*) 顺序取第一个
    pub fn fill_unavailable_reason(
        &mut self,
        account_arrears: bool,
        account_no_funds: bool,
        now_day: &str,
        now_week: &str,
        now_month: &str,
    ) {
        self.unavailable_reason = if self.is_active != TOKEN_ACTIVE {
            None
        } else if account_arrears {
            Some("arrears".to_string())
        } else if account_no_funds {
            Some("no_funds".to_string())
        } else if self.is_expired() {
            Some("expired".to_string())
        } else {
            self.exhausted_quota(now_day, now_week, now_month)
                .map(|kind| kind.code().to_string())
        };
    }
}

/// 令牌启用/禁用四态（`api_tokens.is_active`，BIGINT / i64）：
/// - `0`: 用户手动禁用（解封用户时绝不自动打开）
/// - `1`: 启用
/// - `2`: 因归属用户被管理员禁用而由系统自动连带禁用（解封用户时自动恢复为 1）
/// - `3`: 因超过 30 天未调用而由系统自动关闭（需用户在控制台手动重新开启，解封用户时不自动打开）
pub const TOKEN_DISABLED_BY_USER: i64 = 0;
pub const TOKEN_ACTIVE: i64 = 1;
pub const TOKEN_DISABLED_BY_ACCOUNT: i64 = 2;
pub const TOKEN_DISABLED_BY_INACTIVITY: i64 = 3;

pub const TOKEN_IDLE_DISABLE_DAYS: i64 = 30;
pub const TOKEN_INACTIVE_30D_ERROR_MSG: &str =
    "API key automatically disabled due to 30 days of inactivity. Please re-enable it manually in the console.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotaExhausted {
    Total,
    Daily,
    Weekly,
    Monthly,
    UsageCount,
}

impl QuotaExhausted {
    pub fn code(self) -> &'static str {
        match self {
            Self::Total => "quota_total",
            Self::Daily => "quota_daily",
            Self::Weekly => "quota_weekly",
            Self::Monthly => "quota_monthly",
            Self::UsageCount => "quota_count",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Total => "令牌总额度已耗尽",
            Self::Daily => "令牌今日额度已耗尽",
            Self::Weekly => "令牌本周额度已耗尽",
            Self::Monthly => "令牌本月额度已耗尽",
            Self::UsageCount => "令牌调用次数已耗尽",
        }
    }
}

fn deserialize_optional_nullable_string<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(deserializer).map(Some)
}

/// 解析令牌失效时间请求字段：
/// - `None` / 空串 / `"permanent"` / `"never"` -> `Ok(None)`（长期使用，DB 存 `NULL`，避免 `DbTs("")` 被编码为当前时刻）
/// - `YYYY-MM-DD`（10 位纯日期）-> 当天 `23:59:59.000Z`
/// - RFC3339 / 朴素 UTC 时间串 -> 归一化为 `DbTs::from_utc`
pub fn parse_token_expires_at(raw: Option<&str>) -> Result<Option<DbTs>, String> {
    let Some(trimmed) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    if trimmed.eq_ignore_ascii_case("permanent") || trimmed.eq_ignore_ascii_case("never") {
        return Ok(None);
    }
    let candidate = if trimmed.len() == 10 && trimmed.as_bytes().get(4) == Some(&b'-') {
        format!("{trimmed}T23:59:59.000Z")
    } else {
        trimmed.to_string()
    };
    let Some(dt) = crate::time_system::parse_flexible_ts(&candidate) else {
        return Err("无效的令牌失效时间".to_string());
    };
    Ok(Some(DbTs::from_utc(dt)))
}

#[derive(Debug, Deserialize)]
pub struct CreateTokenRequest {
    pub name: Option<String>,
    pub quota_limit: Option<f64>,
    pub allowed_models: Option<Vec<String>>,
    pub allowed_ips: Option<String>,
    pub rps_limit: Option<i64>,
    pub rpm_limit: Option<i64>,
    pub expires_at: Option<String>,
    #[serde(default)]
    pub is_active: Option<i64>,
    pub only_playground: Option<i64>,
    pub only_playground_2026: Option<i64>,
    #[serde(default)]
    pub token_type: Option<String>,
    pub high_availability: Option<i64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    pub usage_limit: Option<i64>,
    #[serde(default)]
    pub totp_code: Option<String>,
    #[serde(default)]
    pub hosting_route_mode: Option<i64>,
    #[serde(default)]
    pub hosting_route_id: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct UpdateTokenRequest {
    pub name: Option<String>,
    pub quota_limit: Option<f64>,
    pub allowed_models: Option<Vec<String>>,
    pub allowed_ips: Option<String>,
    pub rps_limit: Option<i64>,
    pub rpm_limit: Option<i64>,
    /// `None` = 请求未传该字段（如列表快捷启停开关），保持原 `expires_at` 不变；
    /// `Some(None)` 或 `Some(Some(""))` = 显式清空为长期使用（`NULL`）；
    /// `Some(Some("..."))` = 更新为指定失效时间。
    #[serde(default, deserialize_with = "deserialize_optional_nullable_string")]
    pub expires_at: Option<Option<String>>,
    pub is_active: Option<i64>,
    pub only_playground: Option<i64>,
    pub only_playground_2026: Option<i64>,
    pub high_availability: Option<i64>,
    pub daily_quota_limit: Option<f64>,
    pub weekly_quota_limit: Option<f64>,
    pub monthly_quota_limit: Option<f64>,
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    pub usage_limit: Option<i64>,
    #[serde(default)]
    pub totp_code: Option<String>,
    #[serde(default)]
    pub hosting_route_mode: Option<i64>,
    #[serde(default)]
    pub hosting_route_id: Option<Option<i64>>,
}

#[derive(Debug, Serialize)]
pub struct TokenListResponse {
    pub data: Vec<ApiToken>,
    pub total: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token() -> ApiToken {
        ApiToken {
            id: 1,
            user_id: "u1".into(),
            token_key: "sk-test".into(),
            token_key_enc: String::new(),
            token_key_masked: String::new(),
            kid: None,
            name: "t".into(),
            quota_limit: -1.0,
            quota_used: 0.0,
            allowed_models: "[]".into(),
            allowed_ips: String::new(),
            rps_limit: 0,
            rpm_limit: 0,
            expires_at: None,
            is_active: 1,
            created_at: DbTs::default(),
            updated_at: DbTs::default(),
            last_used_at: None,
            only_playground: 0,
            only_playground_2026: 0,
            token_type: "standard".into(),
            high_availability: 0,
            daily_quota_limit: -1.0,
            daily_quota_used: 0.0,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: -1.0,
            monthly_quota_used: 0.0,
            usage_limit: -1,
            usage_used: 0,
            last_reset_day: None,
            last_reset_week: None,
            last_reset_month: None,
            quota_billing_mode: 0,
            current_daily_quota_used: None,
            current_weekly_quota_used: None,
            current_monthly_quota_used: None,
            unavailable_reason: None,
            team_id: 0,
            hosting_route_mode: 0,
            hosting_route_id: None,
        }
    }

    fn reason(t: &mut ApiToken, arrears: bool, no_funds: bool) -> Option<String> {
        t.fill_unavailable_reason(arrears, no_funds, "2026-10-25", "2026-W43", "2026-10");
        t.unavailable_reason.clone()
    }

    #[test]
    fn available_token_has_no_reason() {
        assert_eq!(reason(&mut token(), false, false), None);
    }

    #[test]
    fn switched_off_token_never_reports_reason() {
        let mut t = token();
        t.is_active = TOKEN_DISABLED_BY_USER;
        t.expires_at = Some(DbTs::from("2000-01-01 00:00:00"));
        assert_eq!(reason(&mut t, true, true), None);

        t.is_active = TOKEN_DISABLED_BY_ACCOUNT;
        assert_eq!(reason(&mut t, true, true), None);

        t.is_active = TOKEN_DISABLED_BY_INACTIVITY;
        assert_eq!(reason(&mut t, true, true), None);
    }

    #[test]
    fn idle_expiry_respects_30d_and_manual_reenable() {
        use chrono::TimeZone;
        let now = chrono::Utc.with_ymd_and_hms(2026, 11, 1, 12, 0, 0).unwrap();
        let mut t = token();
        t.created_at = DbTs::from("2026-09-15T00:00:00Z");
        t.updated_at = DbTs::from("2026-09-15T00:00:00Z");
        assert!(t.is_idle_expired_at(now));

        // 最近 30 天内有调用 → 未闲置过期
        t.last_used_at = Some(DbTs::from("2026-10-10T00:00:00Z"));
        assert!(!t.is_idle_expired_at(now));

        // 超过 30 天未调用，但用户刚刚手动重新开启（updated_at 刷新）→ 不立即再次触发闲置关闭
        t.last_used_at = Some(DbTs::from("2026-09-20T00:00:00Z"));
        t.updated_at = DbTs::from("2026-11-01T11:59:00Z");
        assert!(!t.is_idle_expired_at(now));

        // 创作中心2026 / 移动端APP（only_playground_2026=1）与创作中心受限令牌豁免 30 天闲置自动关闭
        let mut pg_token = token();
        pg_token.only_playground_2026 = 1;
        pg_token.created_at = DbTs::from("2026-01-01T00:00:00Z");
        pg_token.updated_at = DbTs::from("2026-01-01T00:00:00Z");
        assert!(!pg_token.is_idle_expired_at(now));

        // expires_at 兼容 RFC3339 TIMESTAMPTZ 与旧朴素格式
        t.expires_at = Some(DbTs::from("2020-01-01T00:00:00.000Z"));
        assert!(t.is_expired());
        t.expires_at = Some(DbTs::from("2099-01-01T00:00:00.000Z"));
        assert!(!t.is_expired());
    }

    #[test]
    fn reason_precedence_arrears_then_no_funds_then_expired_then_quota() {
        let mut t = token();
        t.expires_at = Some(DbTs::from("2000-01-01 00:00:00"));
        t.quota_limit = 1.0;
        t.quota_used = 1.0;
        assert_eq!(reason(&mut t, true, true).as_deref(), Some("arrears"));
        assert_eq!(reason(&mut t, false, true).as_deref(), Some("no_funds"));
        assert_eq!(reason(&mut t, false, false).as_deref(), Some("expired"));
        t.expires_at = None;
        assert_eq!(reason(&mut t, false, false).as_deref(), Some("quota_total"));
    }

    #[test]
    fn period_quota_only_counts_current_period() {
        let mut t = token();
        t.daily_quota_limit = 5.0;
        t.daily_quota_used = 5.0;
        t.last_reset_day = Some("2026-10-24".into());
        assert_eq!(reason(&mut t, false, false), None);
        t.last_reset_day = Some("2026-10-25".into());
        assert_eq!(reason(&mut t, false, false).as_deref(), Some("quota_daily"));
        assert_eq!(
            t.check_quota_limits("2026-10-25", "2026-W43", "2026-10"),
            Err("令牌今日额度已耗尽".to_string())
        );
    }

    #[test]
    fn usage_count_limit_exhausted() {
        let mut t = token();
        t.usage_limit = 3;
        t.usage_used = 2;
        assert!(t.has_any_quota_limit());
        assert_eq!(reason(&mut t, false, false), None);

        t.usage_used = 3;
        assert_eq!(reason(&mut t, false, false).as_deref(), Some("quota_count"));
        assert_eq!(
            t.check_quota_limits("2026-10-25", "2026-W43", "2026-10"),
            Err("令牌调用次数已耗尽".to_string())
        );
    }

    #[test]
    fn all_eight_limit_combinations_and_priority_order() {
        let (d, w, m) = ("2026-10-25", "2026-W43", "2026-10");

        // 组合 1：全关闭 (-1, -1, -1)
        let mut t = token();
        assert!(!t.has_any_quota_limit());
        assert_eq!(t.exhausted_quota(d, w, m), None);

        // 组合 2：仅开启总额度
        t.quota_limit = 10.0;
        t.quota_used = 10.0;
        assert!(t.has_any_quota_limit());
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Total));

        // 组合 3：仅开启周期额度（日/周/月）
        let mut t = token();
        t.daily_quota_limit = 5.0;
        t.weekly_quota_limit = 20.0;
        t.monthly_quota_limit = 50.0;
        t.last_reset_day = Some(d.into());
        t.last_reset_week = Some(w.into());
        t.last_reset_month = Some(m.into());
        t.daily_quota_used = 5.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Daily));
        t.daily_quota_used = 4.0;
        t.weekly_quota_used = 20.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Weekly));
        t.weekly_quota_used = 10.0;
        t.monthly_quota_used = 50.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Monthly));

        // 组合 4：仅开启按次限制
        let mut t = token();
        t.usage_limit = 5;
        t.usage_used = 5;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::UsageCount));

        // 组合 5：总额度 + 周期额度（短板拦截）
        let mut t = token();
        t.quota_limit = 100.0;
        t.daily_quota_limit = 10.0;
        t.last_reset_day = Some(d.into());
        t.quota_used = 10.0;
        t.daily_quota_used = 10.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Daily));

        // 组合 6：总额度 + 按次限制（短板拦截）
        let mut t = token();
        t.quota_limit = 100.0;
        t.usage_limit = 10;
        t.quota_used = 2.5;
        t.usage_used = 10;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::UsageCount));
        t.quota_used = 100.0;
        t.usage_used = 3;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Total));

        // 组合 7：周期额度 + 按次限制（跨天周期归零但次数不归零）
        let mut t = token();
        t.daily_quota_limit = 10.0;
        t.usage_limit = 5;
        t.last_reset_day = Some("2026-10-24".into());
        t.daily_quota_used = 10.0; // 昨日已满，今日自动归零
        t.usage_used = 5; // 次数跨天不归零
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::UsageCount));

        // 组合 8：总额度 + 周期额度（日/周/月）+ 按次限制 全部开启且同时触顶时，按总->日->周->月->次顺序返回
        let mut t = token();
        t.quota_limit = 50.0;
        t.daily_quota_limit = 5.0;
        t.weekly_quota_limit = 15.0;
        t.monthly_quota_limit = 30.0;
        t.usage_limit = 10;
        t.last_reset_day = Some(d.into());
        t.last_reset_week = Some(w.into());
        t.last_reset_month = Some(m.into());
        t.quota_used = 50.0;
        t.daily_quota_used = 5.0;
        t.weekly_quota_used = 15.0;
        t.monthly_quota_used = 30.0;
        t.usage_used = 10;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Total));
        t.quota_used = 49.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Daily));
        t.daily_quota_used = 4.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Weekly));
        t.weekly_quota_used = 14.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::Monthly));
        t.monthly_quota_used = 29.0;
        assert_eq!(t.exhausted_quota(d, w, m), Some(QuotaExhausted::UsageCount));
        t.usage_used = 9;
        assert_eq!(t.exhausted_quota(d, w, m), None);
    }

    #[test]
    fn token_expires_at_parse_and_update_three_state_deserialization() {
        // 1. 请求未传 expires_at（如快捷启停）-> None（保持原值不变）
        let toggle_only: UpdateTokenRequest = serde_json::from_str(r#"{"is_active": 0}"#).unwrap();
        assert_eq!(toggle_only.expires_at, None);

        // 2. 显式传 null（改回长期使用）-> Some(None) -> 解析为 None (SQL NULL)
        let clear_null: UpdateTokenRequest =
            serde_json::from_str(r#"{"expires_at": null}"#).unwrap();
        assert_eq!(clear_null.expires_at, Some(None));
        assert_eq!(
            parse_token_expires_at(clear_null.expires_at.unwrap().as_deref()),
            Ok(None)
        );

        // 3. 显式传空串或 permanent -> 同样解析为 None，绝不产生空 DbTs("")
        let clear_empty: UpdateTokenRequest =
            serde_json::from_str(r#"{"expires_at": "   "}"#).unwrap();
        assert_eq!(
            parse_token_expires_at(clear_empty.expires_at.unwrap().as_deref()),
            Ok(None)
        );
        assert_eq!(parse_token_expires_at(Some("permanent")), Ok(None));

        // 4. 合法 RFC3339 与纯日期正常归一化，非法时间报错拦截
        let valid_iso = parse_token_expires_at(Some("2026-12-31T16:00:00Z"))
            .unwrap()
            .unwrap();
        assert_eq!(valid_iso.as_str(), "2026-12-31T16:00:00.000Z");

        let valid_date = parse_token_expires_at(Some("2026-12-31")).unwrap().unwrap();
        assert_eq!(valid_date.as_str(), "2026-12-31T23:59:59.000Z");

        assert!(parse_token_expires_at(Some("not-a-timestamp")).is_err());
    }
}
