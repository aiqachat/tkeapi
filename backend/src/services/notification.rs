/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 用户通知订阅：低余额邮件/短信/机器人提醒 + 每日/每周/每月定时账单消耗汇总推送
//! 尊重 users.notification_preferences 与站点 notification_settings

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};
use std::time::Duration as StdDuration;

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use chrono::{Datelike, Duration, NaiveDate, Timelike, Utc, Weekday};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Sha256;

use crate::error::{AppError, AppResult};
use crate::services::email::EmailService;
use crate::services::sms::SmsService;
use crate::AppState;

type HmacSha256 = Hmac<Sha256>;

/// 并发领取锁时长（秒）；进程崩溃后超时可重试
const CLAIM_TTL_SECS: i64 = 90;
/// 用户通知偏好 JSON 最大允许字节数（防止恶意塞入巨型 JSON 膨胀数据库）
const MAX_PREFS_JSON_BYTES: usize = 16_384;
/// 单账号最多可同时绑定的机器人平台数量（对应 6 大官方平台）
const MAX_BOTS_PER_USER: usize = 6;
/// 单个 Webhook URL / Token 最大字符长度
const MAX_WEBHOOK_LEN: usize = 512;
/// 单个加签密钥 Secret 最大字符长度
const MAX_SECRET_LEN: usize = 256;
/// Telegram Chat ID 最大字符长度
const MAX_CHAT_ID_LEN: usize = 128;
/// 机器人 HTTP 响应体最大读取字节数（防止恶意或异常上游流式大包耗尽内存）
const MAX_BOT_RESP_BYTES: usize = 8_192;
/// 同一平台低余额预警最小重发冷却（秒）；防止余额跌破阈值期间高频篡改 Webhook 地址刷屏第三方群
const LOW_BALANCE_REBIND_COOLDOWN_SECS: i64 = 300;
/// 低余额提醒阈值合法上限
const MAX_THRESHOLD_VALUE: f64 = 1_000_000_000.0;

/// 全局复用机器人出站客户端：严禁跟随 3xx 重定向（防 Open Redirect 绕过白名单探测内网）
static BOT_HTTP_CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(StdDuration::from_secs(5))
        .timeout(StdDuration::from_secs(10))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
});

fn default_true() -> bool {
    true
}
fn default_threshold() -> f64 {
    100.0
}
fn default_bot_platform() -> String {
    "feishu".to_string()
}
pub fn default_push_time() -> String {
    "09:00".to_string()
}

/// 校验并规范化定时推送时间（24 小时制 `HH:MM`，默认 `09:00`）
pub fn normalize_push_time(raw: &str) -> AppResult<String> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(default_push_time());
    }
    let Some((h_str, m_str)) = s.split_once(':') else {
        return Err(AppError::BadRequest(
            "定时推送时间格式无效，应为 HH:MM（00:00 ~ 23:59）".to_string(),
        ));
    };
    if h_str.is_empty()
        || h_str.len() > 2
        || m_str.is_empty()
        || m_str.len() > 2
        || !h_str.chars().all(|c| c.is_ascii_digit())
        || !m_str.chars().all(|c| c.is_ascii_digit())
    {
        return Err(AppError::BadRequest(
            "定时推送时间格式无效，应为 HH:MM（00:00 ~ 23:59）".to_string(),
        ));
    };
    let h: u32 = h_str.parse().unwrap_or(99);
    let m: u32 = m_str.parse().unwrap_or(99);
    if h > 23 || m > 59 {
        return Err(AppError::BadRequest(
            "定时推送时间超出范围，应为 00:00 ~ 23:59".to_string(),
        ));
    }
    Ok(format!("{h:02}:{m:02}"))
}

/// 解析定时推送时间 `(hour, minute)`，异常历史值回退 `(9, 0)`
pub fn parse_push_time_hm(raw: &str) -> (u32, u32) {
    let Ok(norm) = normalize_push_time(raw) else {
        return (9, 0);
    };
    let Some((h_str, m_str)) = norm.split_once(':') else {
        return (9, 0);
    };
    (h_str.parse().unwrap_or(9), m_str.parse().unwrap_or(0))
}

/// 单个机器人平台独立绑定与订阅配置
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UserBotConfig {
    /// 机器人平台：feishu | wecom | dingtalk | slack | discord | telegram
    #[serde(default = "default_bot_platform")]
    pub platform: String,
    /// 该平台独立启用开关
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 机器人 Webhook URL（Telegram 可填 Bot Token 或完整 URL）
    #[serde(default)]
    pub webhook_url: String,
    /// 机器人加签密钥（飞书 / 钉钉可选）
    #[serde(default)]
    pub secret: String,
    /// Telegram 专用 Chat ID
    #[serde(default)]
    pub chat_id: String,
    /// 是否订阅账户余额不足通知（默认开启）
    #[serde(default = "default_true")]
    pub balance_notify: bool,
    /// 是否订阅每日汇总（默认开启）
    #[serde(default = "default_true")]
    pub digest_daily: bool,
    /// 是否订阅每周汇总（默认开启）
    #[serde(default = "default_true")]
    pub digest_weekly: bool,
    /// 是否订阅每月汇总（默认开启）
    #[serde(default = "default_true")]
    pub digest_monthly: bool,
    /// 定时推送时间 HH:MM（默认每天早上 09:00）
    #[serde(default = "default_push_time")]
    pub push_time: String,
    /// [内部状态] 本轮低余额预警该平台是否已成功发送
    #[serde(default)]
    pub low_balance_notified: bool,
    /// [内部状态] 已发送的最近一次日报周期键（YYYY-MM-DD）
    #[serde(default)]
    pub last_daily_digest_key: Option<String>,
    /// [内部状态] 已发送的最近一次周报周期键（YYYY-MM-DD~YYYY-MM-DD）
    #[serde(default)]
    pub last_weekly_digest_key: Option<String>,
    /// [内部状态] 已发送的最近一次月报周期键（YYYY-MM）
    #[serde(default)]
    pub last_monthly_digest_key: Option<String>,
}

impl UserBotConfig {
    pub fn normalized_platform(&self) -> String {
        detect_bot_platform(&self.webhook_url, Some(&self.platform))
    }

    pub fn has_valid_endpoint(&self) -> bool {
        validate_and_resolve_bot_endpoint(&self.platform, &self.webhook_url, &self.chat_id).is_ok()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserNotificationPrefs {
    #[serde(default = "default_true")]
    pub web_notification: bool,
    #[serde(default)]
    pub email_notification: bool,
    #[serde(default)]
    pub push_notification: bool,
    #[serde(default)]
    pub sms_notification: bool,
    /// 机器人通知总开关（None 时兼容旧数据）
    #[serde(default)]
    pub bot_enabled: Option<bool>,
    /// 多平台机器人独立绑定与订阅配置（None 时兼容旧单平台字段自动派生）
    #[serde(default)]
    pub bots: Option<Vec<UserBotConfig>>,
    /// 兼容旧数据：是否开启机器人低余额预警通知
    #[serde(default)]
    pub bot_notification: bool,
    /// 兼容旧数据：弹窗内是否勾选账户余额通知
    #[serde(default)]
    pub bot_balance_notify: Option<bool>,
    /// 兼容旧数据：机器人平台 feishu | wecom | dingtalk | slack | discord | telegram
    #[serde(default = "default_bot_platform")]
    pub bot_platform: String,
    /// 兼容旧数据：机器人 Webhook URL
    #[serde(default)]
    pub bot_webhook_url: String,
    /// 兼容旧数据：机器人加签密钥
    #[serde(default)]
    pub bot_secret: String,
    /// 兼容旧数据：Telegram Chat ID
    #[serde(default)]
    pub bot_chat_id: String,
    /// 兼容旧数据：定时账单消耗汇总订阅总开关
    #[serde(default)]
    pub digest_enabled: Option<bool>,
    /// 兼容旧数据：每日汇总
    #[serde(default)]
    pub digest_daily: bool,
    /// 兼容旧数据：每周汇总
    #[serde(default)]
    pub digest_weekly: bool,
    /// 兼容旧数据：每月汇总
    #[serde(default)]
    pub digest_monthly: bool,
    #[serde(default = "default_threshold")]
    pub low_balance_threshold: f64,
    /// 勿扰：开启后屏蔽全部通道
    #[serde(default)]
    pub do_not_disturb: bool,
    /// 兼容旧字段 mute_preference: "none" | "all"
    #[serde(default)]
    pub mute_preference: Option<String>,
    /// 本轮是否已完成全部所需通道（兼容旧数据；新逻辑由分通道标记驱动）
    #[serde(default)]
    pub low_balance_alert_active: bool,
    /// 本轮邮件是否已成功发送
    #[serde(default)]
    pub low_balance_email_notified: bool,
    /// 本轮短信是否已成功发送
    #[serde(default)]
    pub low_balance_sms_notified: bool,
    /// 本轮机器人是否已成功发送
    #[serde(default)]
    pub low_balance_bot_notified: bool,
    /// 并发领取截止时间（unix 秒）；> now 表示其他任务持有中
    #[serde(default)]
    pub low_balance_claim_until: i64,
    /// 已发送的最近一次日报周期键（YYYY-MM-DD）
    #[serde(default)]
    pub last_daily_digest_key: Option<String>,
    /// 已发送的最近一次周报周期键（YYYY-MM-DD~YYYY-MM-DD）
    #[serde(default)]
    pub last_weekly_digest_key: Option<String>,
    /// 已发送的最近一次月报周期键（YYYY-MM）
    #[serde(default)]
    pub last_monthly_digest_key: Option<String>,
    /// [内部防刷状态] 各平台最近已发送的账单汇总周期键（解绑再重绑同平台不可重置，防刷屏）
    #[serde(default)]
    pub bot_digest_history: HashMap<String, BotDigestHistory>,
    /// [内部防刷状态] 各平台最近一次低余额预警发送时间戳（unix 秒；余额回升时自动清零）
    #[serde(default)]
    pub bot_low_balance_sent_at: HashMap<String, i64>,
}

/// 平台级账单汇总已推送周期记录（防解绑重绑重复刷推）
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotDigestHistory {
    #[serde(default)]
    pub daily_key: Option<String>,
    #[serde(default)]
    pub weekly_key: Option<String>,
    #[serde(default)]
    pub monthly_key: Option<String>,
}

/// 用户端不可覆盖的内部状态字段
const INTERNAL_PREF_KEYS: &[&str] = &[
    "low_balance_alert_active",
    "low_balance_email_notified",
    "low_balance_sms_notified",
    "low_balance_bot_notified",
    "low_balance_claim_until",
    "last_daily_digest_key",
    "last_weekly_digest_key",
    "last_monthly_digest_key",
    "bot_digest_history",
    "bot_low_balance_sent_at",
];

/// 允许用户端提交并落库的合法偏好键白名单（拦截任意未知垃圾字段注入）
const ALLOWED_USER_PREF_KEYS: &[&str] = &[
    "web_notification",
    "email_notification",
    "push_notification",
    "sms_notification",
    "bot_enabled",
    "bots",
    "bot_notification",
    "bot_balance_notify",
    "bot_platform",
    "bot_webhook_url",
    "bot_secret",
    "bot_chat_id",
    "digest_enabled",
    "digest_daily",
    "digest_weekly",
    "digest_monthly",
    "low_balance_threshold",
    "do_not_disturb",
    "mute_preference",
];

impl Default for UserNotificationPrefs {
    fn default() -> Self {
        Self {
            web_notification: true,
            email_notification: false,
            push_notification: false,
            sms_notification: false,
            bot_enabled: Some(false),
            bots: None,
            bot_notification: false,
            bot_balance_notify: None,
            bot_platform: default_bot_platform(),
            bot_webhook_url: String::new(),
            bot_secret: String::new(),
            bot_chat_id: String::new(),
            digest_enabled: Some(false),
            digest_daily: true,
            digest_weekly: true,
            digest_monthly: true,
            low_balance_threshold: 100.0,
            do_not_disturb: false,
            mute_preference: None,
            low_balance_alert_active: false,
            low_balance_email_notified: false,
            low_balance_sms_notified: false,
            low_balance_bot_notified: false,
            low_balance_claim_until: 0,
            last_daily_digest_key: None,
            last_weekly_digest_key: None,
            last_monthly_digest_key: None,
            bot_digest_history: HashMap::new(),
            bot_low_balance_sent_at: HashMap::new(),
        }
    }
}

impl UserNotificationPrefs {
    pub fn from_json(raw: Option<&str>) -> Self {
        let mut prefs = raw
            .and_then(|s| serde_json::from_str::<UserNotificationPrefs>(s).ok())
            .unwrap_or_default();
        if !prefs.do_not_disturb {
            if let Some(ref m) = prefs.mute_preference {
                if m == "all" {
                    prefs.do_not_disturb = true;
                }
            }
        }
        prefs
    }

    pub fn is_digest_enabled(&self) -> bool {
        self.digest_enabled
            .unwrap_or(self.digest_daily || self.digest_weekly || self.digest_monthly)
    }

    /// 机器人通知总开关是否启用（兼容旧版单机器人开关）
    pub fn is_bot_master_enabled(&self) -> bool {
        self.bot_enabled
            .unwrap_or_else(|| self.bot_notification || self.is_digest_enabled())
    }

    /// 获取当前生效的全部已绑定机器人列表（自动无损兼容旧版单平台字段）
    pub fn effective_bots(&self) -> Vec<UserBotConfig> {
        if let Some(ref list) = self.bots {
            return list
                .iter()
                .filter(|b| !b.webhook_url.trim().is_empty())
                .cloned()
                .collect();
        }
        if self.bot_webhook_url.trim().is_empty() {
            return Vec::new();
        }
        let norm_plat = detect_bot_platform(&self.bot_webhook_url, Some(&self.bot_platform));
        vec![UserBotConfig {
            platform: norm_plat,
            enabled: true,
            webhook_url: self.bot_webhook_url.trim().to_string(),
            secret: self.bot_secret.trim().to_string(),
            chat_id: self.bot_chat_id.trim().to_string(),
            balance_notify: self.bot_balance_notify.unwrap_or(self.bot_notification),
            digest_daily: self.digest_daily,
            digest_weekly: self.digest_weekly,
            digest_monthly: self.digest_monthly,
            push_time: default_push_time(),
            low_balance_notified: self.low_balance_bot_notified,
            last_daily_digest_key: self.last_daily_digest_key.clone(),
            last_weekly_digest_key: self.last_weekly_digest_key.clone(),
            last_monthly_digest_key: self.last_monthly_digest_key.clone(),
        }]
    }

    /// 旧数据仅有 alert_active、无分通道标记：整轮已提醒过（不推断各通道，以免日后新开通道被误跳过）
    fn legacy_cycle_locked(&self) -> bool {
        self.low_balance_alert_active
            && !self.low_balance_email_notified
            && !self.low_balance_sms_notified
            && !self.low_balance_bot_notified
            && !self
                .bots
                .as_ref()
                .is_some_and(|bs| bs.iter().any(|b| b.low_balance_notified))
    }

    fn clear_cycle_flags(&mut self) {
        self.low_balance_alert_active = false;
        self.low_balance_email_notified = false;
        self.low_balance_sms_notified = false;
        self.low_balance_bot_notified = false;
        self.low_balance_claim_until = 0;
        self.bot_low_balance_sent_at.clear();
        if let Some(ref mut bs) = self.bots {
            for b in bs {
                b.low_balance_notified = false;
            }
        }
    }

    fn cycle_complete(&self, want_email: bool, want_sms: bool, want_bot: bool) -> bool {
        (!want_email || self.low_balance_email_notified)
            && (!want_sms || self.low_balance_sms_notified)
            && (!want_bot || self.low_balance_bot_notified)
            && (want_email || want_sms || want_bot)
    }

    fn sync_alert_active(&mut self, want_email: bool, want_sms: bool, want_bot: bool) {
        self.low_balance_alert_active = self.cycle_complete(want_email, want_sms, want_bot);
    }

    fn has_cycle_flags(&self) -> bool {
        self.low_balance_alert_active
            || self.low_balance_email_notified
            || self.low_balance_sms_notified
            || self.low_balance_bot_notified
            || self.low_balance_claim_until != 0
            || !self.bot_low_balance_sent_at.is_empty()
            || self
                .bots
                .as_ref()
                .is_some_and(|bs| bs.iter().any(|b| b.low_balance_notified))
    }
}

/// 根据 URL 域名自动识别机器人平台；无法识别时回退到传入的 platform
pub fn detect_bot_platform(webhook_or_token: &str, explicit_platform: Option<&str>) -> String {
    let trimmed = webhook_or_token.trim();
    if let Ok(parsed) = reqwest::Url::parse(trimmed) {
        if let Some(host) = parsed.host_str() {
            let h = host.to_ascii_lowercase();
            if h == "open.feishu.cn" || h == "open.larksuite.com" {
                return "feishu".to_string();
            }
            if h == "qyapi.weixin.qq.com" {
                return "wecom".to_string();
            }
            if h == "oapi.dingtalk.com" {
                return "dingtalk".to_string();
            }
            if h == "hooks.slack.com" {
                return "slack".to_string();
            }
            if h == "discord.com" || h == "discordapp.com" {
                return "discord".to_string();
            }
            if h == "api.telegram.org" {
                return "telegram".to_string();
            }
        }
    }
    let fallback = explicit_platform
        .unwrap_or("feishu")
        .trim()
        .to_ascii_lowercase();
    match fallback.as_str() {
        "feishu" | "lark" => "feishu".to_string(),
        "wecom" | "wechat" | "wxwork" => "wecom".to_string(),
        "dingtalk" | "dingding" => "dingtalk".to_string(),
        "slack" => "slack".to_string(),
        "discord" => "discord".to_string(),
        "telegram" | "tg" => "telegram".to_string(),
        _ => "feishu".to_string(),
    }
}

fn is_valid_telegram_bot_token(token: &str) -> bool {
    let Some((bot_id, secret)) = token.split_once(':') else {
        return false;
    };
    token.len() >= 10
        && token.len() <= 128
        && !bot_id.is_empty()
        && bot_id.chars().all(|c| c.is_ascii_digit())
        && secret.len() >= 6
        && secret
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn is_valid_telegram_chat_id(chat_id: &str) -> bool {
    let s = chat_id.trim();
    if s.is_empty() || s.len() > MAX_CHAT_ID_LEN {
        return false;
    }
    if let Some(username) = s.strip_prefix('@') {
        return username.len() >= 3
            && username.len() <= 64
            && username
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_');
    }
    let digits = s.strip_prefix('-').unwrap_or(s);
    !digits.is_empty() && digits.len() <= 24 && digits.chars().all(|c| c.is_ascii_digit())
}

/// 严格校验机器人配置（HTTPS + 官方域名与路径精确白名单防 SSRF / 路径穿越 / 接口越权），返回 `(normalized_platform, target_url)`
pub fn validate_and_resolve_bot_endpoint(
    platform: &str,
    webhook_or_token: &str,
    chat_id: &str,
) -> AppResult<(String, String)> {
    let raw = webhook_or_token.trim();
    if raw.is_empty() {
        return Err(AppError::BadRequest(
            "请填写机器人 Webhook 地址或 Token".to_string(),
        ));
    }
    if raw.len() > MAX_WEBHOOK_LEN {
        return Err(AppError::BadRequest(
            "机器人 Webhook 地址长度超出限制".to_string(),
        ));
    }
    if raw.contains("..") || raw.contains('\\') || raw.chars().any(|c| c.is_control()) {
        return Err(AppError::BadRequest(
            "机器人 Webhook 地址包含非法字符或路径".to_string(),
        ));
    }

    let norm_platform = detect_bot_platform(raw, Some(platform));

    if norm_platform == "telegram" {
        if chat_id.trim().is_empty() {
            return Err(AppError::BadRequest(
                "使用 Telegram 机器人时，请填写 Chat ID".to_string(),
            ));
        }
        if !is_valid_telegram_chat_id(chat_id) {
            return Err(AppError::BadRequest(
                "Telegram Chat ID 格式无效（示例：-100123456789 或 @channel_name）".to_string(),
            ));
        }
        let parsed;
        let token = if raw.starts_with("https://") || raw.starts_with("http://") {
            parsed = reqwest::Url::parse(raw)
                .map_err(|_| AppError::BadRequest("Telegram Webhook URL 格式无效".to_string()))?;
            if parsed.scheme() != "https"
                || parsed.host_str() != Some("api.telegram.org")
                || parsed.port().is_some()
                || !parsed.username().is_empty()
                || parsed.password().is_some()
                || parsed.query().is_some()
                || parsed.fragment().is_some()
            {
                return Err(AppError::BadRequest(
                    "Telegram URL 仅支持标准 https://api.telegram.org/bot<TOKEN>/sendMessage"
                        .to_string(),
                ));
            }
            let trimmed_path = parsed.path().trim_end_matches('/');
            let bot_seg = trimmed_path
                .strip_suffix("/sendMessage")
                .unwrap_or(trimmed_path);
            let Some(extracted) = bot_seg.strip_prefix("/bot") else {
                return Err(AppError::BadRequest(
                    "Telegram URL 路径格式应为 /bot<TOKEN>/sendMessage".to_string(),
                ));
            };
            extracted
        } else {
            raw.strip_prefix("bot").unwrap_or(raw)
        };

        if !is_valid_telegram_bot_token(token) {
            return Err(AppError::BadRequest(
                "Telegram Bot Token 格式无效（示例：123456789:AAH...）".to_string(),
            ));
        }
        return Ok((
            "telegram".to_string(),
            format!("https://api.telegram.org/bot{token}/sendMessage"),
        ));
    }

    let parsed = reqwest::Url::parse(raw)
        .map_err(|_| AppError::BadRequest("机器人 Webhook URL 格式无效".to_string()))?;
    if parsed.scheme() != "https" {
        return Err(AppError::BadRequest(
            "安全限制：机器人 Webhook URL 必须使用 https:// 协议".to_string(),
        ));
    }
    if parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.fragment().is_some()
    {
        return Err(AppError::BadRequest(
            "安全限制：机器人 Webhook URL 不允许包含自定义端口、账号凭证或锚点".to_string(),
        ));
    }

    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let path = parsed.path();

    match norm_platform.as_str() {
        "feishu" => {
            let hook_id = path
                .trim_end_matches('/')
                .strip_prefix("/open-apis/bot/v2/hook/")
                .unwrap_or("");
            if (host != "open.feishu.cn" && host != "open.larksuite.com")
                || hook_id.is_empty()
                || hook_id.contains('/')
                || parsed.query().is_some()
            {
                return Err(AppError::BadRequest(
                    "飞书 / Lark 机器人 URL 必须为标准的 https://open.feishu.cn/open-apis/bot/v2/hook/<KEY> 或 https://open.larksuite.com/open-apis/bot/v2/hook/<KEY>".to_string(),
                ));
            }
        }
        "wecom" => {
            let has_key = parsed
                .query_pairs()
                .any(|(k, v)| k == "key" && !v.trim().is_empty());
            if host != "qyapi.weixin.qq.com" || path != "/cgi-bin/webhook/send" || !has_key {
                return Err(AppError::BadRequest(
                    "企业微信机器人 URL 必须为 https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=..."
                        .to_string(),
                ));
            }
        }
        "dingtalk" => {
            let has_token = parsed
                .query_pairs()
                .any(|(k, v)| k == "access_token" && !v.trim().is_empty());
            let has_injected_sign = parsed
                .query_pairs()
                .any(|(k, _)| k == "timestamp" || k == "sign");
            if host != "oapi.dingtalk.com"
                || path != "/robot/send"
                || !has_token
                || has_injected_sign
            {
                return Err(AppError::BadRequest(
                    "钉钉机器人 URL 必须为标准的 https://oapi.dingtalk.com/robot/send?access_token=...（加签密钥请填入下方 Secret 栏）"
                        .to_string(),
                ));
            }
        }
        "slack" => {
            let valid_path = (path.starts_with("/services/") && path.len() > 10)
                || (path.starts_with("/workflows/") && path.len() > 11);
            if host != "hooks.slack.com" || !valid_path || parsed.query().is_some() {
                return Err(AppError::BadRequest(
                    "Slack 机器人 URL 必须以 https://hooks.slack.com/services/ 或 /workflows/ 开头"
                        .to_string(),
                ));
            }
        }
        "discord" => {
            let rest = path
                .trim_end_matches('/')
                .strip_prefix("/api/webhooks/")
                .unwrap_or("");
            let valid_query = parsed.query_pairs().all(|(k, v)| {
                (k == "thread_id" && !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
                    || (k == "wait" && (v == "true" || v == "false"))
            });
            if (host != "discord.com" && host != "discordapp.com")
                || !rest.contains('/')
                || !valid_query
            {
                return Err(AppError::BadRequest(
                    "Discord 机器人 URL 必须为标准的 https://discord.com/api/webhooks/<ID>/<TOKEN>"
                        .to_string(),
                ));
            }
        }
        _ => {
            return Err(AppError::BadRequest("不支持的机器人平台类型".to_string()));
        }
    }

    Ok((norm_platform, parsed.to_string()))
}

/// 计算飞书自定义机器人签名：key = "{timestamp}\n{secret}", msg = ""
fn compute_feishu_sign(timestamp: i64, secret: &str) -> AppResult<String> {
    let string_to_sign = format!("{timestamp}\n{secret}");
    let mut mac = HmacSha256::new_from_slice(string_to_sign.as_bytes())
        .map_err(|_| AppError::Internal("飞书机器人签名初始化失败".to_string()))?;
    mac.update(b"");
    Ok(BASE64_STANDARD.encode(mac.finalize().into_bytes()))
}

/// 计算钉钉自定义机器人签名：key = "{secret}", msg = "{timestamp_ms}\n{secret}"
fn compute_dingtalk_sign(timestamp_ms: i64, secret: &str) -> AppResult<String> {
    let string_to_sign = format!("{timestamp_ms}\n{secret}");
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| AppError::Internal("钉钉机器人签名初始化失败".to_string()))?;
    mac.update(string_to_sign.as_bytes());
    let b64 = BASE64_STANDARD.encode(mac.finalize().into_bytes());
    Ok(urlencoding::encode(&b64).into_owned())
}

/// 向指定平台机器人发送文本通知（禁止 3xx 跳转 + 限制响应体积防内存放大）
pub async fn send_bot_message(
    platform: &str,
    webhook_or_token: &str,
    secret: &str,
    chat_id: &str,
    text: &str,
) -> AppResult<()> {
    let secret_trimmed = secret.trim();
    if secret_trimmed.len() > MAX_SECRET_LEN {
        return Err(AppError::BadRequest(
            "机器人加签密钥长度超出限制".to_string(),
        ));
    }
    let (norm_platform, mut target_url) =
        validate_and_resolve_bot_endpoint(platform, webhook_or_token, chat_id)?;
    let chat_id_trimmed = chat_id.trim();

    let body: Value = match norm_platform.as_str() {
        "feishu" => {
            if !secret_trimmed.is_empty() {
                let ts = Utc::now().timestamp();
                let sign = compute_feishu_sign(ts, secret_trimmed)?;
                json!({
                    "timestamp": ts.to_string(),
                    "sign": sign,
                    "msg_type": "text",
                    "content": { "text": text }
                })
            } else {
                json!({
                    "msg_type": "text",
                    "content": { "text": text }
                })
            }
        }
        "wecom" => json!({
            "msgtype": "text",
            "text": { "content": text }
        }),
        "dingtalk" => {
            if !secret_trimmed.is_empty() {
                let ts_ms = Utc::now().timestamp_millis();
                let sign = compute_dingtalk_sign(ts_ms, secret_trimmed)?;
                let sep = if target_url.contains('?') { '&' } else { '?' };
                target_url = format!("{target_url}{sep}timestamp={ts_ms}&sign={sign}");
            }
            json!({
                "msgtype": "text",
                "text": { "content": text }
            })
        }
        "slack" => json!({
            "text": text
        }),
        "discord" => json!({
            "content": text
        }),
        "telegram" => json!({
            "chat_id": chat_id_trimmed,
            "text": text
        }),
        _ => {
            return Err(AppError::BadRequest("不支持的机器人平台".to_string()));
        }
    };

    let mut resp = BOT_HTTP_CLIENT
        .post(&target_url)
        .json(&body)
        .send()
        .await
        .map_err(|e| AppError::BadRequest(format!("机器人 Webhook 请求失败: {e}")))?;

    let status = resp.status();
    let mut resp_bytes = Vec::with_capacity(256);
    while let Ok(Some(chunk)) = resp.chunk().await {
        let remain = MAX_BOT_RESP_BYTES.saturating_sub(resp_bytes.len());
        if remain == 0 {
            break;
        }
        let take_len = chunk.len().min(remain);
        resp_bytes.extend_from_slice(&chunk[..take_len]);
        if resp_bytes.len() >= MAX_BOT_RESP_BYTES {
            break;
        }
    }
    let resp_text = String::from_utf8_lossy(&resp_bytes);

    if status.is_redirection() {
        return Err(AppError::BadRequest(
            "安全限制：拒绝跟随机器人 Webhook 重定向响应".to_string(),
        ));
    }
    if !status.is_success() {
        let brief: String = resp_text.chars().take(200).collect();
        return Err(AppError::BadRequest(format!(
            "机器人平台返回 HTTP {}: {}",
            status.as_u16(),
            brief
        )));
    }

    // 校验飞书 / 企微 / 钉钉 / Telegram 在 HTTP 200 下的业务错误码
    if let Ok(val) = serde_json::from_str::<Value>(&resp_text) {
        if let Some(code) = val.get("code").and_then(|v| v.as_i64()) {
            if code != 0 {
                let msg = val
                    .get("msg")
                    .and_then(|v| v.as_str())
                    .unwrap_or("未知错误");
                return Err(AppError::BadRequest(format!(
                    "机器人返回错误 (code={code}): {msg}"
                )));
            }
        }
        if let Some(errcode) = val.get("errcode").and_then(|v| v.as_i64()) {
            if errcode != 0 {
                let errmsg = val
                    .get("errmsg")
                    .and_then(|v| v.as_str())
                    .unwrap_or("未知错误");
                return Err(AppError::BadRequest(format!(
                    "机器人返回错误 (errcode={errcode}): {errmsg}"
                )));
            }
        }
        if norm_platform == "telegram" {
            if let Some(ok) = val.get("ok").and_then(|v| v.as_bool()) {
                if !ok {
                    let desc = val
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Telegram 发送失败");
                    return Err(AppError::BadRequest(format!("Telegram 返回错误: {desc}")));
                }
            }
        }
    }

    Ok(())
}

/// 获取站点展示名称（用于通知模版 `{{site_name}}`）
pub fn resolve_site_name(settings: &crate::models::AllSettings) -> String {
    let smtp_name = settings.smtp.from_name.trim();
    if !smtp_name.is_empty() {
        return smtp_name.to_string();
    }
    let site_name = settings.site.name.trim();
    if !site_name.is_empty() {
        return site_name.to_string();
    }
    "Tkeapi".to_string()
}

const LOW_BALANCE_THROTTLE_TTL: StdDuration = StdDuration::from_secs(60);

static LOW_BALANCE_THROTTLE: LazyLock<dashmap::DashMap<String, std::time::Instant>> =
    LazyLock::new(dashmap::DashMap::new);

fn should_run_throttled_low_balance_check(
    map: &dashmap::DashMap<String, std::time::Instant>,
    user_id: &str,
    now: std::time::Instant,
) -> bool {
    if user_id.is_empty()
        || map
            .get(user_id)
            .is_some_and(|prev| now.saturating_duration_since(*prev) < LOW_BALANCE_THROTTLE_TTL)
    {
        return false;
    }
    match map.entry(user_id.to_string()) {
        dashmap::mapref::entry::Entry::Occupied(mut e) => {
            if now.saturating_duration_since(*e.get()) < LOW_BALANCE_THROTTLE_TTL {
                return false;
            }
            e.insert(now);
        }
        dashmap::mapref::entry::Entry::Vacant(e) => {
            e.insert(now);
        }
    }
    true
}

fn spawn_low_balance_task(state: Arc<AppState>, uid: String) {
    tokio::spawn(async move {
        if let Err(e) = check_and_notify_low_balance_inner(&state, &uid).await {
            tracing::warn!("[LowBalanceNotify] user={} err={}", uid, e);
        }
    });
}

/// 异步触发低余额检查（直通入口先清冷却以确保充值/调账即时解除周期标志）
pub fn spawn_low_balance_check(state: Arc<AppState>, user_id: impl Into<String>) {
    let uid = user_id.into();
    LOW_BALANCE_THROTTLE.remove(&uid);
    spawn_low_balance_task(state, uid);
}

/// 异步触发低余额检查（高频结算专用：同户 60s 冷却，未到期零分配）
pub fn spawn_low_balance_check_throttled(state: &Arc<AppState>, user_id: &str) {
    if should_run_throttled_low_balance_check(
        &LOW_BALANCE_THROTTLE,
        user_id,
        std::time::Instant::now(),
    ) {
        spawn_low_balance_task(Arc::clone(state), user_id.to_owned());
    }
}

/// 清理超过 60 秒的低余额节流条目
pub fn vacuum_low_balance_throttle() {
    let now = std::time::Instant::now();
    LOW_BALANCE_THROTTLE
        .retain(|_, ts| now.saturating_duration_since(*ts) < LOW_BALANCE_THROTTLE_TTL);
}

async fn check_and_notify_low_balance_inner(state: &Arc<AppState>, user_id: &str) -> AppResult<()> {
    let row: Option<(f64, f64, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        &state.db.format_query(
            "SELECT balance, gift_balance, email, mobile, notification_preferences FROM users WHERE id = ?",
        ),
    )
    .bind(user_id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some((balance, gift_balance, email, mobile, prefs_raw)) = row else {
        return Ok(());
    };

    let site_notif =
        crate::relay::relay_settings::get_cached_notification_settings(&state.db).await;

    let mut prefs = UserNotificationPrefs::from_json(prefs_raw.as_deref());
    // 用户未自定义阈值时，用站点默认
    if prefs_raw.is_none() {
        prefs.low_balance_threshold = site_notif.low_balance_threshold;
    }

    let total = balance + gift_balance;
    let threshold = if prefs.low_balance_threshold > 0.0 {
        prefs.low_balance_threshold
    } else {
        site_notif.low_balance_threshold
    };

    // 余额回升：无论站点通知开关是否打开，都清本轮标记（避免关站期间回升后重开仍被锁死）
    if total >= threshold {
        if prefs.has_cycle_flags() {
            prefs.clear_cycle_flags();
            prefs.mute_preference = None;
            let _ = save_prefs_cas(state, user_id, prefs_raw.as_deref(), &prefs).await?;
        }
        return Ok(());
    }

    if !site_notif.site_notification_enabled {
        return Ok(());
    }

    // 管理端关闭勿扰能力时，忽略用户勿扰偏好
    if prefs.do_not_disturb && site_notif.do_not_disturb_enabled {
        return Ok(());
    }

    let want_email = site_notif.email_balance_notification && prefs.email_notification;
    let want_sms = site_notif.sms_balance_notification && prefs.sms_notification;
    let eligible_bots: Vec<UserBotConfig> =
        if site_notif.bot_balance_notification && prefs.is_bot_master_enabled() {
            prefs
                .effective_bots()
                .into_iter()
                .filter(|b| {
                    b.enabled
                        && b.balance_notify
                        && b.has_valid_endpoint()
                        && site_notif.is_bot_platform_enabled(&b.normalized_platform())
                })
                .collect()
        } else {
            Vec::new()
        };
    let want_bot = !eligible_bots.is_empty();
    let all_bots_done = want_bot && eligible_bots.iter().all(|b| b.low_balance_notified);

    if !want_email && !want_sms && !want_bot {
        return Ok(());
    }

    let need_email = want_email && !prefs.low_balance_email_notified;
    let need_sms = want_sms && !prefs.low_balance_sms_notified;
    let need_bot = want_bot && !all_bots_done;

    // 旧整轮锁 或 所需通道均已成功
    if prefs.legacy_cycle_locked() || (!need_email && !need_sms && !need_bot) {
        return Ok(());
    }

    let now = Utc::now().timestamp();
    if prefs.low_balance_claim_until > now {
        return Ok(());
    }

    // CAS 领取，防止并发计费重复发送
    prefs.low_balance_claim_until = now + CLAIM_TTL_SECS;
    prefs.mute_preference = None;
    if !save_prefs_cas(state, user_id, prefs_raw.as_deref(), &prefs).await? {
        return Ok(());
    }

    let settings = crate::api::settings::load_all_settings(state).await?;

    let mut email_ok = prefs.low_balance_email_notified;
    let mut sms_ok = prefs.low_balance_sms_notified;
    let mut succeeded_bots: Vec<(String, String)> = Vec::new();

    let balance_str = crate::money::format_money(total);
    let threshold_str = crate::money::format_money(threshold);

    if need_email {
        if let Some(ref to) = email {
            if !to.is_empty() && !to.ends_with("@tokensbyte.local") {
                match EmailService::new(&settings.smtp) {
                    Ok(svc) => {
                        let subject_tpl = if site_notif.low_balance_email_subject.trim().is_empty()
                        {
                            crate::models::default_low_balance_email_subject()
                        } else {
                            site_notif.low_balance_email_subject.clone()
                        };
                        let html_tpl = if site_notif.low_balance_email_html.trim().is_empty() {
                            crate::models::default_low_balance_email_html()
                        } else {
                            site_notif.low_balance_email_html.clone()
                        };
                        match svc
                            .send_low_balance_alert(
                                to,
                                &balance_str,
                                &threshold_str,
                                &subject_tpl,
                                &html_tpl,
                            )
                            .await
                        {
                            Ok(()) => email_ok = true,
                            Err(e) => tracing::warn!(
                                "[LowBalanceNotify] email failed user={}: {}",
                                user_id,
                                e
                            ),
                        }
                    }
                    Err(e) => {
                        tracing::warn!("[LowBalanceNotify] smtp init failed: {}", e);
                    }
                }
            }
        }
    }

    if need_sms {
        if let Some(ref phone) = mobile {
            if !phone.is_empty() {
                match settings.sms.as_ref() {
                    Some(sms_settings) if sms_settings.balance_template_configured() => {
                        let svc = SmsService::new(sms_settings);
                        match svc
                            .send_balance_alert(phone, sms_settings.balance_template_id_effective())
                            .await
                        {
                            Ok(_) => sms_ok = true,
                            Err(e) => {
                                tracing::warn!(
                                    "[LowBalanceNotify] sms failed user={}: {}",
                                    user_id,
                                    e
                                );
                            }
                        }
                    }
                    Some(_) | None => {
                        tracing::warn!(
                            "[LowBalanceNotify] sms skipped user={}: balance_template_id not configured while sms_balance_notification is on",
                            user_id
                        );
                    }
                }
            }
        }
    }

    if need_bot {
        let site_name = resolve_site_name(&settings);
        let bot_tpl = if site_notif.low_balance_bot_template.trim().is_empty() {
            crate::models::default_low_balance_bot_template()
        } else {
            site_notif.low_balance_bot_template.clone()
        };
        let text = crate::models::render_low_balance_template(
            &bot_tpl,
            &site_name,
            &balance_str,
            &threshold_str,
        );
        for b in eligible_bots.iter().filter(|b| !b.low_balance_notified) {
            match send_bot_message(&b.platform, &b.webhook_url, &b.secret, &b.chat_id, &text).await
            {
                Ok(()) => {
                    succeeded_bots.push((b.normalized_platform(), b.webhook_url.clone()));
                }
                Err(e) => {
                    tracing::warn!(
                        "[LowBalanceNotify] bot failed user={} platform={}: {}",
                        user_id,
                        b.platform,
                        e
                    );
                }
            }
        }
    }

    let bot_ok = want_bot
        && eligible_bots.iter().all(|b| {
            b.low_balance_notified
                || succeeded_bots
                    .iter()
                    .any(|(p, u)| p == &b.normalized_platform() && u == &b.webhook_url)
        });

    // 持锁方写回：重读后只合并周期标记，避免覆盖用户并发修改的订阅开关
    persist_cycle_state(
        state,
        user_id,
        email_ok,
        sms_ok,
        bot_ok,
        &succeeded_bots,
        want_email,
        want_sms,
        want_bot,
    )
    .await?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn persist_cycle_state(
    state: &Arc<AppState>,
    user_id: &str,
    email_notified: bool,
    sms_notified: bool,
    bot_notified: bool,
    succeeded_bots: &[(String, String)],
    want_email: bool,
    want_sms: bool,
    want_bot: bool,
) -> AppResult<()> {
    let now = Utc::now().timestamp();
    for _ in 0..3 {
        let row: Option<(Option<String>,)> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT notification_preferences FROM users WHERE id = ?"),
        )
        .bind(user_id)
        .fetch_optional(&state.db.pool)
        .await?;
        let raw = row.and_then(|r| r.0);

        let mut prefs = UserNotificationPrefs::from_json(raw.as_deref());
        if !succeeded_bots.is_empty() {
            for (plat, _) in succeeded_bots {
                prefs.bot_low_balance_sent_at.insert(plat.clone(), now);
            }
            if let Some(ref mut list) = prefs.bots {
                for b in list.iter_mut() {
                    let plat = b.normalized_platform();
                    if succeeded_bots
                        .iter()
                        .any(|(p, u)| p == &plat && u == &b.webhook_url)
                    {
                        b.low_balance_notified = true;
                    }
                }
            }
        }
        // 成功标记只升不降，防止并发写回把已成功通道打回未发送
        prefs.low_balance_email_notified = prefs.low_balance_email_notified || email_notified;
        prefs.low_balance_sms_notified = prefs.low_balance_sms_notified || sms_notified;
        prefs.low_balance_bot_notified = prefs.low_balance_bot_notified || bot_notified;
        prefs.low_balance_claim_until = 0;
        prefs.sync_alert_active(want_email, want_sms, want_bot);
        prefs.mute_preference = None;
        if save_prefs_cas(state, user_id, raw.as_deref(), &prefs).await? {
            break;
        }
    }
    Ok(())
}

/// 仅当库中 prefs 仍等于 expected_raw 时写入，返回是否抢占成功
async fn save_prefs_cas(
    state: &Arc<AppState>,
    user_id: &str,
    expected_raw: Option<&str>,
    prefs: &UserNotificationPrefs,
) -> AppResult<bool> {
    let json = serde_json::to_string(prefs).unwrap_or_else(|_| "{}".to_string());
    let result = if let Some(old) = expected_raw {
        sqlx::query(&state.db.format_query(
            "UPDATE users SET notification_preferences = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ? AND notification_preferences = ?",
        ))
        .bind(&json)
        .bind(user_id)
        .bind(old)
        .execute(&state.db.pool)
        .await?
    } else {
        sqlx::query(&state.db.format_query(
            "UPDATE users SET notification_preferences = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ? AND notification_preferences IS NULL",
        ))
        .bind(&json)
        .bind(user_id)
        .execute(&state.db.pool)
        .await?
    };
    Ok(result.rows_affected() > 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DigestKind {
    Daily,
    Weekly,
    Monthly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestPeriodSpec {
    pub kind: DigestKind,
    pub period_key: String,
    pub period_label: &'static str,
    pub period_range: String,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
}

/// 根据站点运营时区当前时间与默认时间（09:00）计算已到期的账单汇总周期
#[cfg(test)]
pub fn compute_due_digest_periods(
    now_local: chrono::DateTime<chrono_tz::Tz>,
) -> Vec<DigestPeriodSpec> {
    compute_due_digest_periods_at(now_local, 9, 0)
}

/// 根据站点运营时区当前时间与目标推送时刻 `(push_hour, push_minute)` 计算已到期的账单汇总周期
pub fn compute_due_digest_periods_at(
    now_local: chrono::DateTime<chrono_tz::Tz>,
    push_hour: u32,
    push_minute: u32,
) -> Vec<DigestPeriodSpec> {
    if (now_local.hour(), now_local.minute()) < (push_hour, push_minute) {
        return Vec::new();
    }
    let today = now_local.date_naive();
    let yesterday = today - Duration::days(1);
    let mut specs = Vec::with_capacity(3);

    // 1. 每日汇总（昨日）
    let daily_str = yesterday.format("%Y-%m-%d").to_string();
    specs.push(DigestPeriodSpec {
        kind: DigestKind::Daily,
        period_key: daily_str.clone(),
        period_label: "昨日",
        period_range: daily_str,
        start_date: yesterday,
        end_date: yesterday,
    });

    // 2. 每周汇总（周一推送上周一至上周日）
    if now_local.weekday() == Weekday::Mon {
        let last_mon = today - Duration::days(7);
        let last_sun = yesterday;
        let start_s = last_mon.format("%Y-%m-%d").to_string();
        let end_s = last_sun.format("%Y-%m-%d").to_string();
        specs.push(DigestPeriodSpec {
            kind: DigestKind::Weekly,
            period_key: format!("{start_s}~{end_s}"),
            period_label: "上周",
            period_range: format!("{start_s} ~ {end_s}"),
            start_date: last_mon,
            end_date: last_sun,
        });
    }

    // 3. 每月汇总（每月 1 日推送上月全月）
    if today.day() == 1 {
        if let Some(first_of_last_month) =
            NaiveDate::from_ymd_opt(yesterday.year(), yesterday.month(), 1)
        {
            let start_s = first_of_last_month.format("%Y-%m-%d").to_string();
            let end_s = yesterday.format("%Y-%m-%d").to_string();
            specs.push(DigestPeriodSpec {
                kind: DigestKind::Monthly,
                period_key: yesterday.format("%Y-%m").to_string(),
                period_label: "上月",
                period_range: format!("{start_s} ~ {end_s}"),
                start_date: first_of_last_month,
                end_date: yesterday,
            });
        }
    }

    specs
}

/// 定时巡检并向订阅了每日/每周/每月账单汇总的用户推送机器人消息
pub async fn run_billing_digest_tick(state: Arc<AppState>) {
    if let Err(e) = run_billing_digest_inner(&state).await {
        tracing::warn!("[BillingDigestNotify] tick failed: {}", e);
    }
}

async fn run_billing_digest_inner(state: &Arc<AppState>) -> AppResult<()> {
    let site_notif =
        crate::relay::relay_settings::get_cached_notification_settings(&state.db).await;
    if !site_notif.site_notification_enabled || !site_notif.bot_billing_digest_enabled {
        return Ok(());
    }

    let tz_name = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let tz = crate::time_system::parse_timedisplay(&tz_name);
    let now_local = Utc::now().with_timezone(&tz);
    let candidate_periods = compute_due_digest_periods_at(now_local, 0, 0);
    if candidate_periods.is_empty() {
        return Ok(());
    }

    // 扫描配置了机器人或账单汇总偏好的活跃用户
    let rows: Vec<(String, f64, f64, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, balance, gift_balance, notification_preferences \
             FROM users \
             WHERE is_active = 1 \
               AND notification_preferences IS NOT NULL \
               AND (notification_preferences LIKE '%\"digest_%' \
                    OR notification_preferences LIKE '%\"bots\"%')",
    ))
    .fetch_all(&state.db.pool)
    .await?;

    if rows.is_empty() {
        return Ok(());
    }

    let settings = crate::api::settings::load_all_settings(state).await?;
    let site_name = resolve_site_name(&settings);
    let digest_tpl = if site_notif.billing_digest_bot_template.trim().is_empty() {
        crate::models::default_billing_digest_bot_template()
    } else {
        site_notif.billing_digest_bot_template.clone()
    };
    let now_hm = (now_local.hour(), now_local.minute());
    let mut stats_synced = false;

    for (user_id, balance, gift_balance, prefs_raw) in rows {
        let prefs = UserNotificationPrefs::from_json(Some(&prefs_raw));
        if prefs.do_not_disturb && site_notif.do_not_disturb_enabled {
            continue;
        }
        if !prefs.is_bot_master_enabled() {
            continue;
        }
        if prefs.bots.is_none() && !prefs.is_digest_enabled() {
            continue;
        }

        let bots = prefs.effective_bots();
        if bots.is_empty() {
            continue;
        }

        let balance_str = crate::money::format_money(balance + gift_balance);
        let mut usage_cache: HashMap<DigestKind, (i64, i64, f64)> = HashMap::new();
        let mut updates: Vec<(String, String, DigestKind, String)> = Vec::new();

        for bot in &bots {
            let norm_plat = bot.normalized_platform();
            if !bot.enabled
                || !bot.has_valid_endpoint()
                || !site_notif.is_bot_platform_enabled(&norm_plat)
            {
                continue;
            }
            let push_hm = parse_push_time_hm(&bot.push_time);
            if now_hm < push_hm {
                continue;
            }

            let hist = prefs.bot_digest_history.get(&norm_plat);

            for spec in &candidate_periods {
                let need_send = match spec.kind {
                    DigestKind::Daily => {
                        let sent = bot
                            .last_daily_digest_key
                            .as_deref()
                            .or_else(|| hist.and_then(|h| h.daily_key.as_deref()));
                        bot.digest_daily && sent != Some(spec.period_key.as_str())
                    }
                    DigestKind::Weekly => {
                        let sent = bot
                            .last_weekly_digest_key
                            .as_deref()
                            .or_else(|| hist.and_then(|h| h.weekly_key.as_deref()));
                        bot.digest_weekly && sent != Some(spec.period_key.as_str())
                    }
                    DigestKind::Monthly => {
                        let sent = bot
                            .last_monthly_digest_key
                            .as_deref()
                            .or_else(|| hist.and_then(|h| h.monthly_key.as_deref()));
                        bot.digest_monthly && sent != Some(spec.period_key.as_str())
                    }
                };
                if !need_send {
                    continue;
                }

                if !stats_synced {
                    let _ = crate::relay::usage_stats::sync_daily_stats(state).await;
                    stats_synced = true;
                }

                let (total_reqs, total_tokens, total_cost) = if let Some(&cached) =
                    usage_cache.get(&spec.kind)
                {
                    cached
                } else {
                    let u =
                        query_user_period_usage(state, &user_id, spec.start_date, spec.end_date)
                            .await?;
                    usage_cache.insert(spec.kind, u);
                    u
                };

                let cost_str = crate::money::format_money(total_cost);
                let reqs_str = total_reqs.to_string();
                let tokens_str = total_tokens.to_string();
                let text = crate::models::render_billing_digest_template(
                    &digest_tpl,
                    &site_name,
                    spec.period_label,
                    &spec.period_range,
                    &cost_str,
                    &reqs_str,
                    &tokens_str,
                    &balance_str,
                );

                match send_bot_message(
                    &bot.platform,
                    &bot.webhook_url,
                    &bot.secret,
                    &bot.chat_id,
                    &text,
                )
                .await
                {
                    Ok(()) => {
                        updates.push((
                            norm_plat.clone(),
                            bot.webhook_url.clone(),
                            spec.kind,
                            spec.period_key.clone(),
                        ));
                    }
                    Err(e) => {
                        tracing::warn!(
                            "[BillingDigestNotify] send failed user={} platform={} period={}: {}",
                            user_id,
                            norm_plat,
                            spec.period_key,
                            e
                        );
                    }
                }
            }
        }

        if !updates.is_empty() {
            let _ = persist_bot_digest_keys(state, &user_id, &updates).await;
        }
    }

    Ok(())
}

async fn query_user_period_usage(
    state: &Arc<AppState>,
    user_id: &str,
    start_date: NaiveDate,
    end_date: NaiveDate,
) -> AppResult<(i64, i64, f64)> {
    let sql = state.db.format_query(
        "SELECT COALESCE(CAST(SUM(total_requests) AS BIGINT), 0), \
                COALESCE(CAST(SUM(total_tokens) AS BIGINT), 0), \
                COALESCE(SUM(total_cost), 0.0) \
         FROM usage_daily_stats \
         WHERE user_id = ? AND stat_date >= ? AND stat_date <= ?",
    );
    let row: (i64, i64, f64) = sqlx::query_as(&sql)
        .bind(user_id)
        .bind(start_date)
        .bind(end_date)
        .fetch_one(&state.db.pool)
        .await
        .unwrap_or((0, 0, 0.0));
    Ok(row)
}

async fn persist_bot_digest_keys(
    state: &Arc<AppState>,
    user_id: &str,
    updates: &[(String, String, DigestKind, String)],
) -> AppResult<()> {
    for _ in 0..3 {
        let row: Option<(Option<String>,)> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT notification_preferences FROM users WHERE id = ?"),
        )
        .bind(user_id)
        .fetch_optional(&state.db.pool)
        .await?;
        let raw = row.and_then(|r| r.0);
        let mut prefs = UserNotificationPrefs::from_json(raw.as_deref());

        for (up_plat, _, kind, key) in updates {
            let entry = prefs.bot_digest_history.entry(up_plat.clone()).or_default();
            match kind {
                DigestKind::Daily => entry.daily_key = Some(key.clone()),
                DigestKind::Weekly => entry.weekly_key = Some(key.clone()),
                DigestKind::Monthly => entry.monthly_key = Some(key.clone()),
            }
        }

        if let Some(ref mut list) = prefs.bots {
            for b in list.iter_mut() {
                let plat = b.normalized_platform();
                for (up_plat, up_url, kind, key) in updates {
                    if &plat == up_plat && &b.webhook_url == up_url {
                        match kind {
                            DigestKind::Daily => b.last_daily_digest_key = Some(key.clone()),
                            DigestKind::Weekly => b.last_weekly_digest_key = Some(key.clone()),
                            DigestKind::Monthly => b.last_monthly_digest_key = Some(key.clone()),
                        }
                    }
                }
            }
        } else {
            for (_, _, kind, key) in updates {
                match kind {
                    DigestKind::Daily => prefs.last_daily_digest_key = Some(key.clone()),
                    DigestKind::Weekly => prefs.last_weekly_digest_key = Some(key.clone()),
                    DigestKind::Monthly => prefs.last_monthly_digest_key = Some(key.clone()),
                }
            }
        }

        prefs.mute_preference = None;
        if save_prefs_cas(state, user_id, raw.as_deref(), &prefs).await? {
            break;
        }
    }
    Ok(())
}

/// 校验并合并用户提交的偏好 JSON（默认无站点限制，供内部与单测调用）
#[cfg(test)]
pub fn merge_user_prefs_json(existing: Option<&str>, incoming: &str) -> AppResult<String> {
    merge_user_prefs_json_with_site(existing, incoming, None)
}

/// 判断前端提交的机器人凭证是否为服务端脱敏回显占位符
pub fn is_masked_bot_value(raw: &str) -> bool {
    raw.contains("****")
}

fn mask_secret_segment(raw: &str) -> String {
    let chars: Vec<char> = raw.trim().chars().collect();
    if chars.is_empty() {
        return String::new();
    }
    if chars.len() <= 8 {
        return "****".to_string();
    }
    let prefix: String = chars[..4].iter().collect();
    let suffix: String = chars[chars.len() - 4..].iter().collect();
    format!("{prefix}****{suffix}")
}

/// 机器人加签密钥脱敏回显（与 `is_masked_bot_value` 配套，绝不下发明文）
pub fn mask_bot_secret(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if is_masked_bot_value(t) {
        return t.to_string();
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.len() <= 8 {
        "****".to_string()
    } else {
        let prefix: String = chars[..3].iter().collect();
        let suffix: String = chars[chars.len() - 3..].iter().collect();
        format!("{prefix}****{suffix}")
    }
}

/// 机器人 Webhook URL / Telegram Bot Token 脱敏回显：
/// 保留平台域名与路径前缀以兼容前端平台识别（`detectBotPlatform`），遮蔽路径末段 Token 与 Query 敏感参数。
pub fn mask_bot_webhook_url(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    if is_masked_bot_value(t) {
        return t.to_string();
    }
    // Telegram 裸 Bot Token（形如 123456789:AAH...）
    if !t.contains("://") {
        if let Some((bot_id, token)) = t.split_once(':') {
            return format!("{bot_id}:{}", mask_secret_segment(token));
        }
        return mask_secret_segment(t);
    }
    let Ok(parsed) = reqwest::Url::parse(t) else {
        return mask_secret_segment(t);
    };
    let origin = parsed.origin().ascii_serialization();
    let raw_path = parsed.path();
    let mut masked_path = if raw_path.starts_with("/bot") {
        // https://api.telegram.org/bot<id>:<token>/sendMessage
        let rest = &raw_path[4..];
        let (tok_part, tail) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, ""),
        };
        let masked_tok = match tok_part.split_once(':') {
            Some((bid, tok)) => format!("{bid}:{}", mask_secret_segment(tok)),
            None => mask_secret_segment(tok_part),
        };
        format!("/bot{masked_tok}{tail}")
    } else if raw_path.starts_with("/services/") {
        // Slack: /services/T.../B.../XXX
        let segs: Vec<&str> = raw_path.trim_start_matches('/').split('/').collect();
        if segs.len() >= 2 {
            let mut out = vec![segs[0].to_string()];
            for seg in &segs[1..] {
                out.push(mask_secret_segment(seg));
            }
            format!("/{}", out.join("/"))
        } else {
            raw_path.to_string()
        }
    } else if raw_path.contains("/webhooks/") {
        // Discord: /api/webhooks/<id>/<token>
        let segs: Vec<&str> = raw_path.trim_start_matches('/').split('/').collect();
        let last_idx = segs.len().saturating_sub(1);
        let mapped: Vec<String> = segs
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if i == last_idx && !s.is_empty() {
                    mask_secret_segment(s)
                } else {
                    (*s).to_string()
                }
            })
            .collect();
        format!("/{}", mapped.join("/"))
    } else {
        // 飞书 /hook/<token> 等末段路径含密钥时遮蔽末段
        let segs: Vec<&str> = raw_path.trim_start_matches('/').split('/').collect();
        if segs.len() >= 2 && parsed.query().is_none() {
            let last_idx = segs.len() - 1;
            let mapped: Vec<String> = segs
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    if i == last_idx && !s.is_empty() {
                        mask_secret_segment(s)
                    } else {
                        (*s).to_string()
                    }
                })
                .collect();
            format!("/{}", mapped.join("/"))
        } else {
            raw_path.to_string()
        }
    };

    let masked_query = parsed.query().map(|q| {
        q.split('&')
            .map(|pair| match pair.split_once('=') {
                Some((k, v)) => format!("{k}={}", mask_secret_segment(v)),
                None => mask_secret_segment(pair),
            })
            .collect::<Vec<_>>()
            .join("&")
    });

    if let Some(q) = masked_query {
        let out = format!("{origin}{masked_path}?{q}");
        if is_masked_bot_value(&out) {
            return out;
        }
    }
    if !is_masked_bot_value(&masked_path) {
        masked_path = format!("{masked_path}/****");
    }
    format!("{origin}{masked_path}")
}

/// 对 `users.notification_preferences` JSON 中的机器人 Webhook URL / Bot Token 与加签 Secret 做服务端脱敏回显
pub fn sanitize_notification_preferences_json(raw: Option<&str>) -> Option<String> {
    let s = raw?;
    if s.trim().is_empty() {
        return Some(s.to_string());
    }
    let Ok(mut val) = serde_json::from_str::<Value>(s) else {
        return Some(s.to_string());
    };
    let Some(obj) = val.as_object_mut() else {
        return Some(s.to_string());
    };
    if let Some(bots) = obj.get_mut("bots").and_then(|v| v.as_array_mut()) {
        for b in bots {
            if let Some(b_obj) = b.as_object_mut() {
                if let Some(u) = b_obj.get("webhook_url").and_then(|v| v.as_str()) {
                    b_obj.insert("webhook_url".into(), Value::String(mask_bot_webhook_url(u)));
                }
                if let Some(sec) = b_obj.get("secret").and_then(|v| v.as_str()) {
                    b_obj.insert("secret".into(), Value::String(mask_bot_secret(sec)));
                }
            }
        }
    }
    if let Some(u) = obj.get("bot_webhook_url").and_then(|v| v.as_str()) {
        obj.insert("bot_webhook_url".into(), Value::String(mask_bot_webhook_url(u)));
    }
    if let Some(sec) = obj.get("bot_secret").and_then(|v| v.as_str()) {
        obj.insert("bot_secret".into(), Value::String(mask_bot_secret(sec)));
    }
    serde_json::to_string(&val).ok().or_else(|| Some(s.to_string()))
}

/// 测试发送机器人通知时，若前端回传的是脱敏占位符，自动从用户已存偏好还原真实 Webhook URL 与加签 Secret
pub fn resolve_bot_credentials_for_test(
    existing_prefs: Option<&str>,
    platform: &str,
    webhook_url: &str,
    secret: &str,
) -> (String, String) {
    let raw_url = webhook_url.trim();
    let raw_sec = secret.trim();
    if !is_masked_bot_value(raw_url) && !is_masked_bot_value(raw_sec) {
        return (raw_url.to_string(), raw_sec.to_string());
    }
    let prefs = UserNotificationPrefs::from_json(existing_prefs);
    let target_plat = detect_bot_platform(raw_url, Some(platform));
    let matched = prefs
        .effective_bots()
        .into_iter()
        .find(|b| b.normalized_platform() == target_plat);
    let resolved_url = if is_masked_bot_value(raw_url) {
        matched
            .as_ref()
            .map(|b| b.webhook_url.trim().to_string())
            .unwrap_or_else(|| raw_url.to_string())
    } else {
        raw_url.to_string()
    };
    let resolved_sec = if is_masked_bot_value(raw_sec) {
        matched
            .as_ref()
            .map(|b| b.secret.trim().to_string())
            .unwrap_or_default()
    } else {
        raw_sec.to_string()
    };
    (resolved_url, resolved_sec)
}

/// 校验并合并用户提交的偏好 JSON，强校验白名单、体积、防重绑刷屏与平台开放状态
pub fn merge_user_prefs_json_with_site(
    existing: Option<&str>,
    incoming: &str,
    site_notif: Option<&crate::models::NotificationSettings>,
) -> AppResult<String> {
    if incoming.len() > MAX_PREFS_JSON_BYTES {
        return Err(AppError::BadRequest("通知偏好配置体积超出限制".to_string()));
    }

    let old_prefs = UserNotificationPrefs::from_json(existing);
    let old_bots_by_plat: HashMap<String, UserBotConfig> = old_prefs
        .effective_bots()
        .into_iter()
        .map(|b| (b.normalized_platform(), b))
        .collect();
    let now_ts = Utc::now().timestamp();

    let mut base: Value = existing
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_else(|| Value::Object(Default::default()));
    let new_val: Value = serde_json::from_str(incoming)
        .map_err(|_| AppError::BadRequest("通知偏好 JSON 格式无效".to_string()))?;

    let Some(new_obj) = new_val.as_object() else {
        return Err(AppError::BadRequest("通知偏好必须为 JSON 对象".to_string()));
    };
    if !base.is_object() {
        base = Value::Object(Default::default());
    }
    let base_obj = base.as_object_mut().unwrap();

    // 清理存量未知垃圾字段，仅保留合法用户键与内部状态键
    base_obj.retain(|k, _| {
        ALLOWED_USER_PREF_KEYS.contains(&k.as_str()) || INTERNAL_PREF_KEYS.contains(&k.as_str())
    });

    let old_url = base_obj
        .get("bot_webhook_url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let old_chat_id = base_obj
        .get("bot_chat_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();

    for (k, v) in new_obj {
        if INTERNAL_PREF_KEYS.contains(&k.as_str()) || !ALLOWED_USER_PREF_KEYS.contains(&k.as_str())
        {
            continue;
        }
        base_obj.insert(k.clone(), v.clone());
    }

    if let Some(th_val) = base_obj.get("low_balance_threshold") {
        let Some(th) = th_val.as_f64() else {
            return Err(AppError::BadRequest("低余额预警阈值格式无效".to_string()));
        };
        if !th.is_finite() || !(0.0..=MAX_THRESHOLD_VALUE).contains(&th) {
            return Err(AppError::BadRequest(
                "低余额预警阈值超出合理范围".to_string(),
            ));
        }
    }

    if let Some(raw_bots_val) = new_obj.get("bots") {
        let incoming_bots: Vec<UserBotConfig> = serde_json::from_value(raw_bots_val.clone())
            .map_err(|_| AppError::BadRequest("机器人平台列表格式无效".to_string()))?;
        if incoming_bots.len() > MAX_BOTS_PER_USER {
            return Err(AppError::BadRequest(
                "最多支持同时配置 6 个官方机器人平台".to_string(),
            ));
        }

        let mut clean_bots: Vec<UserBotConfig> = Vec::with_capacity(incoming_bots.len());
        for item in incoming_bots {
            let raw_url = item.webhook_url.trim();
            if raw_url.is_empty() {
                continue;
            }
            let prelim_plat = detect_bot_platform(raw_url, Some(&item.platform));
            let prev_for_mask = old_bots_by_plat.get(&prelim_plat);
            // 若前端原样回传了脱敏占位符（含 `****`），自动保留库内已保存的真实 Webhook URL 与加签密钥
            let url = if is_masked_bot_value(raw_url) {
                let Some(prev) = prev_for_mask else {
                    return Err(AppError::BadRequest(
                        "请重新填写完整的机器人 Webhook 地址或 Bot Token".to_string(),
                    ));
                };
                prev.webhook_url.trim().to_string()
            } else {
                raw_url.to_string()
            };
            let chat_id = item.chat_id.trim().to_string();
            let raw_secret = item.secret.trim();
            let secret = if is_masked_bot_value(raw_secret) {
                prev_for_mask
                    .map(|p| p.secret.trim().to_string())
                    .unwrap_or_default()
            } else {
                raw_secret.to_string()
            };
            if secret.len() > MAX_SECRET_LEN {
                return Err(AppError::BadRequest(
                    "机器人加签密钥长度超出限制".to_string(),
                ));
            }
            let (norm_plat, _) = validate_and_resolve_bot_endpoint(&item.platform, &url, &chat_id)?;
            let norm_time = normalize_push_time(&item.push_time)?;

            let prev_opt = old_bots_by_plat.get(&norm_plat);
            let target_changed = prev_opt
                .map(|p| p.webhook_url.trim() != url || p.chat_id.trim() != chat_id)
                .unwrap_or(true);

            // 若管理后台已关闭该机器人平台，拒绝新增或修改该平台绑定（存量未改动项允许保留以免阻塞其他设置保存）
            if target_changed {
                if let Some(sn) = site_notif {
                    if !sn.is_bot_platform_enabled(&norm_plat) {
                        return Err(AppError::BadRequest("该机器人平台当前未开放".to_string()));
                    }
                }
            }

            let hist = old_prefs.bot_digest_history.get(&norm_plat);
            let last_sent_ts = old_prefs
                .bot_low_balance_sent_at
                .get(&norm_plat)
                .copied()
                .unwrap_or(0);
            let in_rebind_cooldown =
                last_sent_ts > 0 && (now_ts - last_sent_ts) < LOW_BALANCE_REBIND_COOLDOWN_SECS;

            let (low_notified, last_d, last_w, last_m) = if let Some(prev) = prev_opt {
                (
                    if target_changed {
                        in_rebind_cooldown
                    } else {
                        prev.low_balance_notified
                    },
                    prev.last_daily_digest_key
                        .clone()
                        .or_else(|| hist.and_then(|h| h.daily_key.clone())),
                    prev.last_weekly_digest_key
                        .clone()
                        .or_else(|| hist.and_then(|h| h.weekly_key.clone())),
                    prev.last_monthly_digest_key
                        .clone()
                        .or_else(|| hist.and_then(|h| h.monthly_key.clone())),
                )
            } else {
                (
                    in_rebind_cooldown,
                    hist.and_then(|h| h.daily_key.clone()),
                    hist.and_then(|h| h.weekly_key.clone()),
                    hist.and_then(|h| h.monthly_key.clone()),
                )
            };

            let normalized_bot = UserBotConfig {
                platform: norm_plat.clone(),
                enabled: item.enabled,
                webhook_url: url,
                secret,
                chat_id,
                balance_notify: item.balance_notify,
                digest_daily: item.digest_daily,
                digest_weekly: item.digest_weekly,
                digest_monthly: item.digest_monthly,
                push_time: norm_time,
                low_balance_notified: low_notified,
                last_daily_digest_key: last_d,
                last_weekly_digest_key: last_w,
                last_monthly_digest_key: last_m,
            };

            if let Some(pos) = clean_bots.iter().position(|x| x.platform == norm_plat) {
                clean_bots[pos] = normalized_bot;
            } else {
                clean_bots.push(normalized_bot);
            }
        }

        // 将存量机器人的已发送周期键同步固化进 bot_digest_history，防止解绑再重绑绕过幂等锁重复刷推
        let mut merged_hist = old_prefs.bot_digest_history.clone();
        for (_, prev_b) in &old_bots_by_plat {
            let entry = merged_hist.entry(prev_b.platform.clone()).or_default();
            if entry.daily_key.is_none() {
                entry.daily_key = prev_b.last_daily_digest_key.clone();
            }
            if entry.weekly_key.is_none() {
                entry.weekly_key = prev_b.last_weekly_digest_key.clone();
            }
            if entry.monthly_key.is_none() {
                entry.monthly_key = prev_b.last_monthly_digest_key.clone();
            }
        }
        if !merged_hist.is_empty() {
            if let Ok(v) = serde_json::to_value(&merged_hist) {
                base_obj.insert("bot_digest_history".into(), v);
            }
        }

        let master_on = !clean_bots.is_empty()
            && new_obj
                .get("bot_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or_else(|| clean_bots.iter().any(|b| b.enabled));

        base_obj.insert("bot_enabled".into(), Value::Bool(master_on));
        base_obj.insert(
            "bots".into(),
            serde_json::to_value(&clean_bots).unwrap_or_else(|_| Value::Array(Vec::new())),
        );

        // 同步首条机器人到旧版顶层兼容字段，确保任意读取端状态一致
        if let Some(primary) = clean_bots
            .iter()
            .find(|b| b.enabled)
            .or_else(|| clean_bots.first())
        {
            let any_balance = master_on && clean_bots.iter().any(|b| b.enabled && b.balance_notify);
            let any_digest = master_on
                && clean_bots
                    .iter()
                    .any(|b| b.enabled && (b.digest_daily || b.digest_weekly || b.digest_monthly));
            let all_bal_notified = any_balance
                && clean_bots
                    .iter()
                    .filter(|b| b.enabled && b.balance_notify)
                    .all(|b| b.low_balance_notified);

            base_obj.insert(
                "bot_platform".into(),
                Value::String(primary.platform.clone()),
            );
            base_obj.insert(
                "bot_webhook_url".into(),
                Value::String(primary.webhook_url.clone()),
            );
            base_obj.insert("bot_secret".into(), Value::String(primary.secret.clone()));
            base_obj.insert("bot_chat_id".into(), Value::String(primary.chat_id.clone()));
            base_obj.insert("bot_notification".into(), Value::Bool(any_balance));
            base_obj.insert(
                "bot_balance_notify".into(),
                Value::Bool(primary.balance_notify),
            );
            base_obj.insert("digest_enabled".into(), Value::Bool(any_digest));
            base_obj.insert("digest_daily".into(), Value::Bool(primary.digest_daily));
            base_obj.insert("digest_weekly".into(), Value::Bool(primary.digest_weekly));
            base_obj.insert("digest_monthly".into(), Value::Bool(primary.digest_monthly));
            base_obj.insert(
                "low_balance_bot_notified".into(),
                Value::Bool(all_bal_notified),
            );
        } else {
            base_obj.insert("bot_webhook_url".into(), Value::String(String::new()));
            base_obj.insert("bot_secret".into(), Value::String(String::new()));
            base_obj.insert("bot_chat_id".into(), Value::String(String::new()));
            base_obj.insert("bot_notification".into(), Value::Bool(false));
            base_obj.insert("digest_enabled".into(), Value::Bool(false));
            base_obj.insert("digest_daily".into(), Value::Bool(false));
            base_obj.insert("digest_weekly".into(), Value::Bool(false));
            base_obj.insert("digest_monthly".into(), Value::Bool(false));
            base_obj.insert("low_balance_bot_notified".into(), Value::Bool(false));
        }
    } else {
        // 兼容旧版未传 bots 数组的单平台提交（同样支持脱敏占位符保留原值）
        let raw_new_url = base_obj
            .get("bot_webhook_url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let new_url = if is_masked_bot_value(&raw_new_url) && !old_url.is_empty() {
            base_obj.insert("bot_webhook_url".into(), Value::String(old_url.clone()));
            old_url.clone()
        } else {
            raw_new_url
        };
        let new_platform = base_obj
            .get("bot_platform")
            .and_then(|v| v.as_str())
            .unwrap_or("feishu")
            .trim()
            .to_string();
        let new_chat_id = base_obj
            .get("bot_chat_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let raw_new_secret = base_obj
            .get("bot_secret")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let new_secret = if is_masked_bot_value(&raw_new_secret) {
            let prev_sec = old_prefs.bot_secret.trim().to_string();
            base_obj.insert("bot_secret".into(), Value::String(prev_sec.clone()));
            prev_sec
        } else {
            raw_new_secret
        };
        if new_secret.len() > MAX_SECRET_LEN {
            return Err(AppError::BadRequest(
                "机器人加签密钥长度超出限制".to_string(),
            ));
        }

        if !new_url.is_empty() {
            let (norm_plat, _) =
                validate_and_resolve_bot_endpoint(&new_platform, &new_url, &new_chat_id)?;
            if new_url != old_url {
                if let Some(sn) = site_notif {
                    if !sn.is_bot_platform_enabled(&norm_plat) {
                        return Err(AppError::BadRequest("该机器人平台当前未开放".to_string()));
                    }
                }
            }
            base_obj.insert("bot_platform".into(), Value::String(norm_plat));
        } else if new_obj.contains_key("bot_webhook_url") || base_obj.get("bots").is_none() {
            base_obj.insert("bot_notification".into(), Value::Bool(false));
            base_obj.insert("digest_daily".into(), Value::Bool(false));
            base_obj.insert("digest_weekly".into(), Value::Bool(false));
            base_obj.insert("digest_monthly".into(), Value::Bool(false));
        }

        if new_obj.contains_key("bot_webhook_url")
            || new_obj.contains_key("bot_platform")
            || new_obj.contains_key("bot_chat_id")
        {
            base_obj.remove("bots");
            base_obj.remove("bot_enabled");
        }

        if new_url != old_url || new_chat_id != old_chat_id {
            base_obj.insert("low_balance_bot_notified".into(), Value::Bool(false));
        }
    }

    // 新开关 do_not_disturb 优先；若只传了 mute_preference 也归一化
    if let Some(dnd) = base_obj.get("do_not_disturb").and_then(|v| v.as_bool()) {
        if dnd {
            base_obj.insert("mute_preference".into(), Value::String("all".into()));
        } else {
            base_obj.insert("mute_preference".into(), Value::String("none".into()));
        }
    } else if let Some(m) = base_obj.get("mute_preference").and_then(|v| v.as_str()) {
        base_obj.insert("do_not_disturb".into(), Value::Bool(m == "all"));
    }

    Ok(serde_json::to_string(&base).unwrap_or_else(|_| "{}".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn bot_endpoint_whitelist_and_auto_detection() {
        // 1. 飞书 & Lark
        let (p, u) = validate_and_resolve_bot_endpoint(
            "feishu",
            "https://open.feishu.cn/open-apis/bot/v2/hook/123456",
            "",
        )
        .unwrap();
        assert_eq!(p, "feishu");
        assert!(u.starts_with("https://open.feishu.cn/"));

        let (p_lark, _) = validate_and_resolve_bot_endpoint(
            "wecom", // 即使选错平台也能根据 URL 自动修正为 feishu
            "https://open.larksuite.com/open-apis/bot/v2/hook/abcdef",
            "",
        )
        .unwrap();
        assert_eq!(p_lark, "feishu");

        // 2. 企业微信
        let (p_wecom, _) = validate_and_resolve_bot_endpoint(
            "wecom",
            "https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=abc-123",
            "",
        )
        .unwrap();
        assert_eq!(p_wecom, "wecom");

        // 3. 钉钉
        let (p_ding, _) = validate_and_resolve_bot_endpoint(
            "dingtalk",
            "https://oapi.dingtalk.com/robot/send?access_token=xyz",
            "",
        )
        .unwrap();
        assert_eq!(p_ding, "dingtalk");

        // 4. Slack
        let (p_slack, _) = validate_and_resolve_bot_endpoint(
            "slack",
            "https://hooks.slack.com/services/T000/B000/XXXX",
            "",
        )
        .unwrap();
        assert_eq!(p_slack, "slack");

        // 5. Discord
        let (p_discord, _) = validate_and_resolve_bot_endpoint(
            "discord",
            "https://discord.com/api/webhooks/12345/tokenAbc",
            "",
        )
        .unwrap();
        assert_eq!(p_discord, "discord");

        // 6. Telegram (Token 模式 & URL 模式)
        let (p_tg, u_tg) = validate_and_resolve_bot_endpoint(
            "telegram",
            "000000000:FIX_testToken-001",
            "-100987654321",
        )
        .unwrap();
        assert_eq!(p_tg, "telegram");
        assert_eq!(
            u_tg,
            "https://api.telegram.org/bot000000000:FIX_testToken-001/sendMessage"
        );

        // SSRF 与越权拦截测试：禁止 http、内网 IP、非白名单域名、自定义端口、路径穿越、Telegram 非 sendMessage 方法注入
        assert!(validate_and_resolve_bot_endpoint(
            "feishu",
            "http://open.feishu.cn/open-apis/bot/v2/hook/123",
            ""
        )
        .is_err());
        assert!(validate_and_resolve_bot_endpoint(
            "feishu",
            "https://127.0.0.1/open-apis/bot/v2/hook/123",
            ""
        )
        .is_err());
        assert!(validate_and_resolve_bot_endpoint(
            "feishu",
            "https://open.feishu.cn:8443/open-apis/bot/v2/hook/123",
            ""
        )
        .is_err());
        assert!(validate_and_resolve_bot_endpoint(
            "feishu",
            "https://open.feishu.cn/open-apis/bot/v2/hook/../../admin",
            ""
        )
        .is_err());
        assert!(validate_and_resolve_bot_endpoint(
            "slack",
            "https://evil.example.com/services/T000",
            ""
        )
        .is_err());
        assert!(
            validate_and_resolve_bot_endpoint("telegram", "000000000:FIX_testToken", "").is_err()
        );
        assert!(validate_and_resolve_bot_endpoint(
            "telegram",
            "https://api.telegram.org/bot000000000:FIX_testToken/setWebhook?url=https://evil.com&x=/sendMessage",
            "-100987654321"
        )
        .is_err());
        assert!(validate_and_resolve_bot_endpoint(
            "dingtalk",
            "https://oapi.dingtalk.com/robot/send?access_token=xyz&sign=forged",
            ""
        )
        .is_err());
    }

    #[test]
    fn feishu_and_dingtalk_signatures_are_deterministic() {
        let feishu_sig = compute_feishu_sign(1599360473, "demo_secret").unwrap();
        assert!(!feishu_sig.is_empty());

        let ding_sig = compute_dingtalk_sign(1599360473000, "SEC_demo").unwrap();
        assert!(!ding_sig.is_empty());
    }

    #[test]
    fn due_digest_periods_respect_hour_weekday_and_month_start() {
        let tz = chrono_tz::Asia::Shanghai;

        // 1. 08:59 不触发默认 09:00 汇总
        let before_9 = tz.with_ymd_and_hms(2026, 6, 1, 8, 59, 0).unwrap();
        assert!(compute_due_digest_periods(before_9).is_empty());

        // 2. 2026-06-01 是周一且是月初 1 号，09:05 应同时触发昨日日报、上周周报、上月月报
        let mon_first = tz.with_ymd_and_hms(2026, 6, 1, 9, 5, 0).unwrap();
        let specs = compute_due_digest_periods(mon_first);
        assert_eq!(specs.len(), 3);
        assert_eq!(specs[0].kind, DigestKind::Daily);
        assert_eq!(specs[0].period_key, "2026-05-31");
        assert_eq!(specs[1].kind, DigestKind::Weekly);
        assert_eq!(specs[1].period_key, "2026-05-25~2026-05-31");
        assert_eq!(specs[2].kind, DigestKind::Monthly);
        assert_eq!(specs[2].period_key, "2026-05");
        assert_eq!(specs[2].period_range, "2026-05-01 ~ 2026-05-31");

        // 3. 自定义推送时间 18:30：18:29 不触发，18:30 准时触发
        let at_1829 = tz.with_ymd_and_hms(2026, 6, 2, 18, 29, 0).unwrap();
        assert!(compute_due_digest_periods_at(at_1829, 18, 30).is_empty());
        let at_1830 = tz.with_ymd_and_hms(2026, 6, 2, 18, 30, 0).unwrap();
        let custom_specs = compute_due_digest_periods_at(at_1830, 18, 30);
        assert_eq!(custom_specs.len(), 1);
        assert_eq!(custom_specs[0].period_key, "2026-06-01");
    }

    #[test]
    fn push_time_normalization_and_validation() {
        assert_eq!(normalize_push_time("").unwrap(), "09:00");
        assert_eq!(normalize_push_time("9:5").unwrap(), "09:05");
        assert_eq!(normalize_push_time("18:30").unwrap(), "18:30");
        assert_eq!(normalize_push_time("00:00").unwrap(), "00:00");
        assert_eq!(normalize_push_time("23:59").unwrap(), "23:59");
        assert!(normalize_push_time("24:00").is_err());
        assert!(normalize_push_time("09:60").is_err());
        assert!(normalize_push_time("invalid").is_err());
    }

    #[test]
    fn merge_user_prefs_preserves_internal_keys_and_resets_bot_flag_on_url_change() {
        let existing = r#"{
            "web_notification": true,
            "bot_notification": true,
            "bot_platform": "feishu",
            "bot_webhook_url": "https://open.feishu.cn/open-apis/bot/v2/hook/old",
            "low_balance_bot_notified": true,
            "last_daily_digest_key": "2026-11-05"
        }"#;
        let incoming = r#"{
            "bot_webhook_url": "https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=new_key",
            "last_daily_digest_key": "hacked",
            "arbitrary_junk_field": "should_be_stripped"
        }"#;
        let merged_str = merge_user_prefs_json(Some(existing), incoming).unwrap();
        assert!(!merged_str.contains("arbitrary_junk_field"));
        let merged = UserNotificationPrefs::from_json(Some(&merged_str));
        assert_eq!(merged.bot_platform, "wecom");
        assert!(!merged.low_balance_bot_notified);
        assert_eq!(merged.last_daily_digest_key.as_deref(), Some("2026-11-05"));
    }

    #[test]
    fn multi_bot_merge_preserves_per_platform_state_and_blocks_rebind_digest_spam() {
        let existing = r#"{
            "bot_enabled": true,
            "bots": [
                {
                    "platform": "feishu",
                    "enabled": true,
                    "webhook_url": "https://open.feishu.cn/open-apis/bot/v2/hook/keep_same",
                    "balance_notify": true,
                    "digest_daily": true,
                    "digest_weekly": false,
                    "digest_monthly": false,
                    "push_time": "09:00",
                    "low_balance_notified": true,
                    "last_daily_digest_key": "2026-11-17"
                }
            ]
        }"#;

        let incoming = r#"{
            "bot_enabled": true,
            "bots": [
                {
                    "platform": "feishu",
                    "enabled": true,
                    "webhook_url": "https://open.feishu.cn/open-apis/bot/v2/hook/keep_same",
                    "balance_notify": true,
                    "digest_daily": false,
                    "digest_weekly": false,
                    "digest_monthly": false,
                    "push_time": "08:30",
                    "low_balance_notified": false,
                    "last_daily_digest_key": "forged"
                },
                {
                    "platform": "telegram",
                    "enabled": true,
                    "webhook_url": "123456789:AAH_tgToken_abc",
                    "chat_id": "-10099887766",
                    "balance_notify": false,
                    "digest_daily": true,
                    "digest_weekly": true,
                    "digest_monthly": true,
                    "push_time": "18:15"
                }
            ]
        }"#;

        let merged_str = merge_user_prefs_json(Some(existing), incoming).unwrap();
        let merged = UserNotificationPrefs::from_json(Some(&merged_str));
        let bots = merged.effective_bots();
        assert_eq!(bots.len(), 2);

        // 飞书 URL 未变：内部幂等状态保留，且允许用户取消全部汇总只保留余额预警
        assert_eq!(bots[0].platform, "feishu");
        assert_eq!(bots[0].push_time, "08:30");
        assert!(bots[0].balance_notify);
        assert!(!bots[0].digest_daily);
        assert!(bots[0].low_balance_notified);
        assert_eq!(bots[0].last_daily_digest_key.as_deref(), Some("2026-11-17"));

        // Telegram 新增绑定：独立订阅项与 18:15 定时推送时间生效
        assert_eq!(bots[1].platform, "telegram");
        assert_eq!(bots[1].push_time, "18:15");
        assert!(!bots[1].balance_notify);
        assert!(bots[1].digest_daily && bots[1].digest_weekly && bots[1].digest_monthly);
        assert!(!bots[1].low_balance_notified);
        assert!(bots[1].last_daily_digest_key.is_none());

        // 解绑全部平台后再重新绑定飞书：当日已发送的日报周期键仍从 bot_digest_history 恢复，杜绝重绑刷屏
        let unbound_str =
            merge_user_prefs_json(Some(&merged_str), r#"{"bot_enabled":false,"bots":[]}"#).unwrap();
        let rebound_str = merge_user_prefs_json(
            Some(&unbound_str),
            r#"{"bot_enabled":true,"bots":[{"platform":"feishu","webhook_url":"https://open.feishu.cn/open-apis/bot/v2/hook/new_hook"}]}"#,
        )
        .unwrap();
        let rebound = UserNotificationPrefs::from_json(Some(&rebound_str));
        let rb_bots = rebound.effective_bots();
        assert_eq!(rb_bots.len(), 1);
        assert_eq!(
            rb_bots[0].last_daily_digest_key.as_deref(),
            Some("2026-11-17")
        );
    }

    #[test]
    fn low_balance_throttle_respects_ttl_and_isolation() {
        let map = dashmap::DashMap::new();
        let t0 = std::time::Instant::now();

        assert!(!should_run_throttled_low_balance_check(&map, "", t0));
        assert!(should_run_throttled_low_balance_check(&map, "u1", t0));
        // 60 秒冷却期内同用户短路，不同用户立即放行
        assert!(!should_run_throttled_low_balance_check(
            &map,
            "u1",
            t0 + StdDuration::from_secs(30)
        ));
        assert!(should_run_throttled_low_balance_check(
            &map,
            "u2",
            t0 + StdDuration::from_secs(30)
        ));
        // 超过 60 秒后再次放行
        assert!(should_run_throttled_low_balance_check(
            &map,
            "u1",
            t0 + LOW_BALANCE_THROTTLE_TTL
        ));
        // 直通入口清理后立刻放行
        map.remove("u1");
        assert!(should_run_throttled_low_balance_check(
            &map,
            "u1",
            t0 + LOW_BALANCE_THROTTLE_TTL + StdDuration::from_secs(1)
        ));
    }

    #[test]
    fn bot_credentials_mask_and_preserve_on_roundtrip() {
        let tg_token = "123456789:AAHxyzSecretTokenValue987654";
        let feishu_url = "https://open.feishu.cn/open-apis/bot/v2/hook/abcdef12-3456-7890-abcd-ef1234567890";
        let secret = "SEC_very_secret_signing_key";
        let existing = serde_json::json!({
            "bot_enabled": true,
            "bots": [
                {
                    "platform": "feishu",
                    "enabled": true,
                    "webhook_url": feishu_url,
                    "secret": secret,
                    "chat_id": "",
                    "balance_notify": true,
                    "digest_daily": false,
                    "digest_weekly": false,
                    "digest_monthly": false,
                    "push_time": "09:00"
                },
                {
                    "platform": "telegram",
                    "enabled": true,
                    "webhook_url": tg_token,
                    "secret": "",
                    "chat_id": "10001",
                    "balance_notify": true,
                    "digest_daily": false,
                    "digest_weekly": false,
                    "digest_monthly": false,
                    "push_time": "09:00"
                }
            ],
            "bot_webhook_url": feishu_url,
            "bot_secret": secret
        })
        .to_string();

        let sanitized = sanitize_notification_preferences_json(Some(&existing)).unwrap();
        assert!(!sanitized.contains("ef1234567890"));
        assert!(!sanitized.contains("AAHxyzSecretTokenValue"));
        assert!(!sanitized.contains(secret));
        assert!(sanitized.contains("open.feishu.cn"));
        assert!(sanitized.contains("****"));

        // 回传脱敏值修改 push_time 必须原样保留库内真实 webhook_url 与 secret
        let mut incoming: Value = serde_json::from_str(&sanitized).unwrap();
        incoming["bots"][0]["push_time"] = Value::String("10:30".to_string());
        let merged = merge_user_prefs_json(Some(&existing), &incoming.to_string()).unwrap();
        let merged_prefs = UserNotificationPrefs::from_json(Some(&merged));
        let bots = merged_prefs.effective_bots();
        let feishu = bots.iter().find(|b| b.platform == "feishu").unwrap();
        let tg = bots.iter().find(|b| b.platform == "telegram").unwrap();
        assert_eq!(feishu.webhook_url, feishu_url);
        assert_eq!(feishu.secret, secret);
        assert_eq!(feishu.push_time, "10:30");
        assert_eq!(tg.webhook_url, tg_token);

        // 测试接口回传脱敏占位符同样还原真实凭证
        let (test_url, test_sec) = resolve_bot_credentials_for_test(
            Some(&existing),
            "feishu",
            &mask_bot_webhook_url(feishu_url),
            &mask_bot_secret(secret),
        );
        assert_eq!(test_url, feishu_url);
        assert_eq!(test_sec, secret);
    }
}
