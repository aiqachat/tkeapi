/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::models::{
    merge_payment_channels_ui, PaymentAlipaySettings, PaymentAllinpaySettings,
    PaymentAntomSettings, PaymentAnywaySettings, PaymentChannelFaultLog,
    PaymentChannelFaultsSettings, PaymentChannelsUiSettings, PaymentGatewayEnableFlags,
    PaymentHyperbcSettings, PaymentLakalaSettings, PaymentStripeSettings, PaymentWechatSettings,
};
use crate::AppState;
use dashmap::DashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

/// 单个渠道最多保留的故障日志条数
pub const MAX_FAULT_LOGS_PER_CHANNEL: usize = 100;
/// 全渠道合计最多保留的故障日志总条数
pub const MAX_TOTAL_FAULT_LOGS: usize = 100;
/// 连续异常计数滑动时间窗口（秒）：10 分钟内连续异常才累加，超期自动清零
const FAILURE_WINDOW_SECS: i64 = 600;
/// 同一用户连续点击报错防刷去重窗口（秒）：10 秒内同一用户的重复报错不重复累加熔断计数
const SAME_USER_DEDUP_SECS: i64 = 10;
/// 致命渠道故障（封控/冻结/无权限/密钥错误）触发自动下线的连续次数阈值
pub const FATAL_FAILURE_THRESHOLD: i64 = 2;
/// 网关偶发异常（超时/5xx/未知错误）触发自动下线的连续次数阈值
pub const TRANSIENT_FAILURE_THRESHOLD: i64 = 5;
/// 本地签名跳转渠道（支付宝、通联 H5）后台异步探活冷却间隔（秒）
const PROBE_COOLDOWN_SECS: u64 = 60;

/// 故障处理串行互斥锁：仅在发生异常或清理故障状态时加锁，正常下单零锁开销
static FAILOVER_LOCK: LazyLock<tokio::sync::Mutex<()>> =
    LazyLock::new(|| tokio::sync::Mutex::new(()));

/// 内存快速标记：当前是否存在任何渠道有未清零的连续失败计数（避免正常成功订单每次读库）
static HAS_ACTIVE_FAILURE_COUNTERS: AtomicBool = AtomicBool::new(true);

/// 本地签名渠道异步探活冷却表（channel_id -> 最近探活时间）
static PROBE_LAST_RUN: LazyLock<DashMap<String, Instant>> = LazyLock::new(DashMap::new);

/// 支付渠道异常分级
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultLevel {
    /// 非渠道故障（如用户未付款、查单不存在、单笔金额超限、重复单号等），忽略不计
    Ignore,
    /// 网关偶发或网络异常（超时、HTTP 5xx、系统繁忙），连续 5 次触发自动下线
    Transient,
    /// 致命渠道故障（商户封控/冻结、接口权限关闭、公私钥/证书/API Key 失效），连续 2 次触发自动下线
    Fatal,
}

impl FaultLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ignore => "ignore",
            Self::Transient => "transient",
            Self::Fatal => "fatal",
        }
    }
}

/// 渠道默认中文名称
pub fn channel_default_name_zh(channel_id: &str) -> &'static str {
    match channel_id {
        "alipay" => "支付宝",
        "wechat" => "微信支付",
        "allinpay" => "通联支付",
        "lakala" => "拉卡拉支付",
        "antom" => "Antom 全球支付",
        "stripe" => "Stripe 信用卡",
        "anyway" => "Anyway 银行卡",
        "infini" => "Infini",
        "hyperbc" => "HyperBC",
        _ => "支付渠道",
    }
}

/// 按八大支付渠道各自的协议规范，精准识别报错是否属于渠道故障及严重等级
pub fn classify_channel_error(channel_id: &str, err_msg: &str) -> FaultLevel {
    let msg = err_msg.trim();
    if msg.is_empty() {
        return FaultLevel::Ignore;
    }
    match channel_id {
        "wechat" => classify_wechat_error(msg),
        "alipay" => classify_alipay_error(msg),
        "lakala" => classify_lakala_error(msg),
        "allinpay" => classify_allinpay_error(msg),
        "antom" => classify_antom_error(msg),
        "stripe" => classify_stripe_error(msg),
        "anyway" => classify_anyway_error(msg),
        "infini" if msg.split_once("业务错误 ").and_then(|(_, detail)| detail.split_once(':'))
            .is_some_and(|(code, _)| matches!(code, "40006" | "40010" | "40013" | "40910" | "40911" | "40912")) => FaultLevel::Ignore,
        "hyperbc" => classify_hyperbc_error(msg),
        _ => classify_generic_error(msg),
    }
}

/// 1. 微信支付 (API v3) 专属异常识别
fn classify_wechat_error(msg: &str) -> FaultLevel {
    let upper = msg.to_ascii_uppercase();
    // 正常业务拦截或单笔订单自身问题，不计入渠道故障
    if upper.contains("ORDERPAID")
        || upper.contains("ORDERCLOSED")
        || upper.contains("OUT_TRADE_NO_USED")
        || upper.contains("RULELIMIT")
        || upper.contains("NOTENOUGH")
        || msg.contains("订单未支付或不存在")
    {
        return FaultLevel::Ignore;
    }
    // 致命封控 / 权限关闭 / 商户冻结 / 证书私钥错误
    if upper.contains("NO_AUTH")
        || upper.contains("ACCOUNT_FROZEN")
        || upper.contains("MCH_NOT_EXISTS")
        || upper.contains("APPID_MCHID_NOT_MATCH")
        || upper.contains("SIGN_ERROR")
        || upper.contains("[401 ")
        || upper.contains("[403 ")
        || msg.contains("Failed to parse Wechat private key")
        || msg.contains("商户号") && (msg.contains("冻结") || msg.contains("不存在") || msg.contains("关闭"))
        || msg.contains("无权限")
        || msg.contains("未开通")
        || msg.contains("封禁")
        || msg.contains("暂停")
        || msg.contains("受限")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

/// 2. 支付宝官方 (OpenAPI) 专属异常识别
fn classify_alipay_error(msg: &str) -> FaultLevel {
    let upper = msg.to_ascii_uppercase();
    // 查单未创建或交易关闭属正常情况
    if upper.contains("ACQ.TRADE_NOT_EXIST")
        || upper.contains("ACQ.TRADE_HAS_SUCCESS")
        || upper.contains("ACQ.TRADE_HAS_CLOSE")
        || upper.contains("ACQ.TOTAL_FEE_EXCEED")
    {
        return FaultLevel::Ignore;
    }
    // 致命封控 / 权限不足 / 卖家账户受限 / 签名或私钥错误
    if upper.contains("ACQ.ACCESS_FORBIDDEN")
        || upper.contains("ACQ.SELLER_BEEN_BLOCKED")
        || upper.contains("ACQ.INVALID_PARTNER_ID")
        || upper.contains("ACQ.MERCHANT_STATUS_NOT_NORMAL")
        || upper.contains("INSUFFICIENT-ISV-PERMISSIONS")
        || upper.contains("INSUFFICIENT_ISV_PERMISSIONS")
        || upper.contains("INVALID-SIGNATURE")
        || upper.contains("INVALID-APP-ID")
        || upper.contains("CODE=40002")
        || upper.contains("CODE=40006")
        || msg.contains("Failed to parse Alipay private key")
        || msg.contains("权限不足")
        || msg.contains("冻结")
        || msg.contains("封控")
        || msg.contains("风险")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

/// 3. 拉卡拉聚合收银台 (CCSS v3.0) 专属异常识别
fn classify_lakala_error(msg: &str) -> FaultLevel {
    let upper = msg.to_ascii_uppercase();
    if upper.contains("金额超限")
        || upper.contains("单笔限额")
        || upper.contains("订单已存在")
        || upper.contains("重复下单")
    {
        return FaultLevel::Ignore;
    }
    // OP90001 = API无访问权限；以及商户冻结/注销/终端异常/私钥验签错误
    if upper.contains("OP90001")
        || upper.contains("HTTP 401")
        || upper.contains("HTTP 403")
        || msg.contains("无访问权限")
        || msg.contains("无权限")
        || msg.contains("支付权限")
        || msg.contains("权限已关闭")
        || msg.contains("未开通")
        || msg.contains("已停用")
        || msg.contains("商户状态")
        || msg.contains("商户已冻结")
        || msg.contains("商户已注销")
        || msg.contains("终端状态")
        || msg.contains("冻结")
        || msg.contains("封控")
        || msg.contains("暂停")
        || msg.contains("签名")
        || msg.contains("证书")
        || msg.contains("解析拉卡拉商户私钥失败")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

/// 4. 通联收银宝 (Allinpay) 专属异常识别
fn classify_allinpay_error(msg: &str) -> FaultLevel {
    if msg.contains("单笔限额") || msg.contains("金额超限") || msg.contains("订单号重复") {
        return FaultLevel::Ignore;
    }
    if msg.contains("商户状态")
        || msg.contains("冻结")
        || msg.contains("关闭")
        || msg.contains("风控")
        || msg.contains("封控")
        || msg.contains("权限")
        || msg.contains("未开通")
        || msg.contains("签名")
        || msg.contains("非法商户")
        || msg.contains("商户不存在")
        || msg.contains("解析通联商户私钥失败")
        || msg.contains("HTTP 401")
        || msg.contains("HTTP 403")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

/// 5. Antom 蚂蚁国际 (AMS CKP) 专属异常识别
fn classify_antom_error(msg: &str) -> FaultLevel {
    let upper = msg.to_ascii_uppercase();
    if upper.contains("AMOUNT_LIMIT")
        || upper.contains("INVALID_AMOUNT")
        || upper.contains("ORDER_IS_CLOSED")
        || upper.contains("REPEAT_REQ_INCONSISTENT")
    {
        return FaultLevel::Ignore;
    }
    if upper.contains("ACCESS_DENIED")
        || upper.contains("INVALID_CLIENT")
        || upper.contains("INVALID_SIGNATURE")
        || upper.contains("KEY_NOT_FOUND")
        || upper.contains("MERCHANT_NOT_REGISTERED")
        || upper.contains("PRODUCT_NOT_QUALIFIED")
        || upper.contains("RISK_REJECT")
        || msg.contains("解析 Antom 商户私钥")
        || msg.contains("商户私钥未配置")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

/// 6. Stripe 专属异常识别
fn classify_stripe_error(msg: &str) -> FaultLevel {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("must convert to at least")
        || lower.contains("amount_too_small")
        || lower.contains("amount_too_large")
    {
        return FaultLevel::Ignore;
    }
    if lower.contains("invalid api key")
        || lower.contains("expired api key")
        || lower.contains("account_invalid")
        || lower.contains("charges_paused")
        || lower.contains("cannot currently make live charges")
        || lower.contains("account has been rejected")
        || lower.contains("http 401")
        || lower.contains("http 403")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

/// 7. Anyway 专属异常识别
fn classify_anyway_error(msg: &str) -> FaultLevel {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("amount") && (lower.contains("minimum") || lower.contains("maximum")) {
        return FaultLevel::Ignore;
    }
    if lower.contains("http 401")
        || lower.contains("http 403")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
        || lower.contains("suspended")
        || lower.contains("disabled")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

/// 8. HyperBC 专属异常识别
fn classify_hyperbc_error(msg: &str) -> FaultLevel {
    let lower = msg.to_ascii_lowercase();
    if msg.contains("解析商户私钥失败")
        || msg.contains("RSA 签名计算失败")
        || msg.contains("签名")
        || msg.contains("商户") && (msg.contains("禁用") || msg.contains("冻结") || msg.contains("不存在"))
        || lower.contains("invalid app_id")
        || lower.contains("unauthorized")
        || lower.contains("http 401")
        || lower.contains("http 403")
    {
        return FaultLevel::Fatal;
    }
    FaultLevel::Transient
}

fn classify_generic_error(msg: &str) -> FaultLevel {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("http 401")
        || lower.contains("http 403")
        || msg.contains("冻结")
        || msg.contains("封控")
        || msg.contains("无权限")
        || msg.contains("私钥")
    {
        FaultLevel::Fatal
    } else {
        FaultLevel::Transient
    }
}

/// 检查指定渠道的底层网关必填密钥是否已配置完整（防止把未填密钥的空白渠道当作可用备用渠道）
pub async fn is_gateway_credentials_ready(state: &AppState, channel_id: &str) -> bool {
    if channel_id == "artsapi_pay" {
        return crate::api::settings::artsapi_currencies(state).await.is_ok_and(|c| c.is_some());
    }
    let key = match channel_id {
        "wechat" => "payment_wechat",
        "alipay" => "payment_alipay",
        "allinpay" => "payment_allinpay",
        "lakala" => "payment_lakala",
        "antom" => "payment_antom",
        "stripe" => "payment_stripe",
        "anyway" => "payment_anyway",
        "infini" => "payment_infini",
        "hyperbc" => "payment_hyperbc",
        _ => return false,
    };
    let raw: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind(key)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    let Some(raw_str) = raw else {
        return false;
    };
    is_gateway_json_credentials_ready(channel_id, &raw_str)
}

pub fn is_gateway_json_credentials_ready(channel_id: &str, raw_json: &str) -> bool {
    let non_empty = |s: &str| !s.trim().is_empty();
    match channel_id {
        "wechat" => serde_json::from_str::<PaymentWechatSettings>(raw_json).is_ok_and(|c| {
            non_empty(&c.mchid)
                && non_empty(&c.appid)
                && non_empty(&c.api_v3_key)
                && non_empty(&c.cert_serial_no)
                && non_empty(&c.private_key)
        }),
        "alipay" => serde_json::from_str::<PaymentAlipaySettings>(raw_json).is_ok_and(|c| {
            non_empty(&c.app_id) && non_empty(&c.private_key) && non_empty(&c.alipay_public_key)
        }),
        "allinpay" => serde_json::from_str::<PaymentAllinpaySettings>(raw_json).is_ok_and(|c| {
            non_empty(&c.cusid)
                && non_empty(&c.appid)
                && non_empty(&c.merchant_private_key)
                && non_empty(&c.allinpay_public_key)
        }),
        "lakala" => serde_json::from_str::<PaymentLakalaSettings>(raw_json).is_ok_and(|c| {
            non_empty(&c.merchant_no)
                && non_empty(&c.term_no)
                && non_empty(&c.appid)
                && non_empty(&c.serial_no)
                && non_empty(&c.merchant_private_key)
                && non_empty(&c.lakala_public_key)
        }),
        "antom" => serde_json::from_str::<PaymentAntomSettings>(raw_json).is_ok_and(|c| {
            non_empty(&c.client_id)
                && non_empty(&c.merchant_private_key)
                && non_empty(&c.antom_public_key)
        }),
        "stripe" => serde_json::from_str::<PaymentStripeSettings>(raw_json)
            .is_ok_and(|c| non_empty(&c.secret_key) && non_empty(&c.publishable_key)),
        "infini" => serde_json::from_str::<crate::models::PaymentInfiniSettings>(raw_json)
            .is_ok_and(|c| c.credentials_configured()),
        "anyway" => serde_json::from_str::<PaymentAnywaySettings>(raw_json)
            .is_ok_and(|c| non_empty(&c.api_key)),
        "hyperbc" => serde_json::from_str::<PaymentHyperbcSettings>(raw_json).is_ok_and(|c| {
            non_empty(&c.app_id)
                && non_empty(&c.merchant_private_key)
                && non_empty(&c.hyperbc_public_key)
        }),
        _ => false,
    }
}

/// 将指定渠道的底层网关 `payment_<id>.enabled` 更新为指定布尔值（保留全部密钥字段）
async fn set_gateway_enabled_flag(state: &AppState, channel_id: &str, enabled: bool) {
    let key = match channel_id {
        "wechat" => "payment_wechat",
        "alipay" => "payment_alipay",
        "allinpay" => "payment_allinpay",
        "lakala" => "payment_lakala",
        "antom" => "payment_antom",
        "stripe" => "payment_stripe",
        "anyway" => "payment_anyway",
        "infini" => "payment_infini",
        "hyperbc" => "payment_hyperbc",
        _ => return,
    };
    let raw: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind(key)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    let Some(raw_str) = raw else {
        return;
    };
    let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&raw_str) else {
        return;
    };
    if let Some(obj) = val.as_object_mut() {
        if obj.get("enabled").and_then(|v| v.as_bool()) == Some(enabled) {
            return;
        }
        obj.insert("enabled".to_string(), serde_json::Value::Bool(enabled));
        if let Ok(new_raw) = serde_json::to_string(&val) {
            let _ = sqlx::query(
                &state.db.format_query(
                    "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
                ),
            )
            .bind(key)
            .bind(new_raw)
            .execute(&state.db.pool)
            .await;
        }
    }
}

/// 读取 `payment_channel_faults`
pub async fn load_channel_faults(state: &AppState) -> PaymentChannelFaultsSettings {
    let raw: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_channel_faults'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    raw.and_then(|s| serde_json::from_str::<PaymentChannelFaultsSettings>(&s).ok())
        .unwrap_or_default()
}

/// 保存 `payment_channel_faults`
async fn save_channel_faults(state: &AppState, faults: &PaymentChannelFaultsSettings) {
    let any_active = faults
        .channels
        .values()
        .any(|c| c.consecutive_failures > 0 || c.consecutive_fatal_failures > 0);
    HAS_ACTIVE_FAILURE_COUNTERS.store(any_active, Ordering::Relaxed);

    if let Ok(json_str) = serde_json::to_string(faults) {
        let _ = sqlx::query(
            &state.db.format_query(
                "INSERT INTO settings (key, value) VALUES ('payment_channel_faults', ?) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
            ),
        )
        .bind(json_str)
        .execute(&state.db.pool)
        .await;
    }
}

/// 下单成功时调用：若该主渠道此前有未清零的连续失败计数，立即归零自愈
pub async fn record_channel_success(state: &AppState, payment_method: &str) {
    if !HAS_ACTIVE_FAILURE_COUNTERS.load(Ordering::Relaxed) {
        return;
    }
    let channel_id = super::channel_ui_id(payment_method);
    let _guard = FAILOVER_LOCK.lock().await;
    let mut faults = load_channel_faults(state).await;
    if let Some(st) = faults.channels.get_mut(channel_id) {
        if st.consecutive_failures > 0 || st.consecutive_fatal_failures > 0 {
            st.consecutive_failures = 0;
            st.consecutive_fatal_failures = 0;
            save_channel_faults(state, &faults).await;
        }
    } else {
        let any_active = faults
            .channels
            .values()
            .any(|c| c.consecutive_failures > 0 || c.consecutive_fatal_failures > 0);
        HAS_ACTIVE_FAILURE_COUNTERS.store(any_active, Ordering::Relaxed);
    }
}

/// 当管理员在后台手动保存 `payment_channels_ui` 时：
/// 若某渠道被管理员重新开启（`enabled == true`），自动解除其 `fault_offline` 熔断锁并清零连续失败计数
pub async fn sync_manual_channel_recovery(state: &AppState, ui: &PaymentChannelsUiSettings) {
    let _guard = FAILOVER_LOCK.lock().await;
    let mut faults = load_channel_faults(state).await;
    let mut changed = false;
    for ch in &ui.channels {
        if ch.enabled {
            if let Some(st) = faults.channels.get_mut(&ch.id) {
                if st.fault_offline || st.consecutive_failures > 0 || st.consecutive_fatal_failures > 0 {
                    st.fault_offline = false;
                    st.fault_offline_at = None;
                    st.fault_reason = None;
                    st.fault_rule = None;
                    st.alert_dismissed = false;
                    st.activated_backups.clear();
                    st.consecutive_failures = 0;
                    st.consecutive_fatal_failures = 0;
                    changed = true;
                }
            }
        }
    }
    if changed {
        save_channel_faults(state, &faults).await;
    }
}

/// 管理员清空指定渠道（或 `all` 全部渠道）的故障日志
pub async fn clear_channel_fault_logs(
    state: &AppState,
    channel_id: &str,
) -> PaymentChannelFaultsSettings {
    let _guard = FAILOVER_LOCK.lock().await;
    let mut faults = load_channel_faults(state).await;
    if channel_id.trim().eq_ignore_ascii_case("all") {
        let mut changed = false;
        for st in faults.channels.values_mut() {
            if !st.logs.is_empty() || st.consecutive_failures > 0 || st.consecutive_fatal_failures > 0 {
                st.logs.clear();
                st.consecutive_failures = 0;
                st.consecutive_fatal_failures = 0;
                changed = true;
            }
        }
        if changed {
            save_channel_faults(state, &faults).await;
        }
    } else if let Some(st) = faults.channels.get_mut(channel_id) {
        st.logs.clear();
        st.consecutive_failures = 0;
        st.consecutive_fatal_failures = 0;
        save_channel_faults(state, &faults).await;
    }
    faults
}

/// 管理员点击「我知道了」关闭指定渠道的顶部熔断告警横幅（仅隐藏顶部告警，保持该渠道继续下线）
pub async fn dismiss_channel_fault_alert(
    state: &AppState,
    channel_id: &str,
) -> PaymentChannelFaultsSettings {
    let _guard = FAILOVER_LOCK.lock().await;
    let mut faults = load_channel_faults(state).await;
    let st = faults.channels.entry(channel_id.to_string()).or_default();
    st.alert_dismissed = true;
    save_channel_faults(state, &faults).await;
    faults
}

/// 记录支付渠道上游下单异常，并在满足阈值且存在健康备用渠道时自动执行「故障下线 + 启用备用渠道」
pub async fn record_channel_failure(
    state: &AppState,
    user_id: &str,
    payment_method: &str,
    out_trade_no: &str,
    amount_display: &str,
    err_msg: &str,
) {
    let channel_id = super::channel_ui_id(payment_method);
    let level = classify_channel_error(channel_id, err_msg);
    if level == FaultLevel::Ignore {
        return;
    }

    let _guard = FAILOVER_LOCK.lock().await;
    let now_utc = chrono::Utc::now();
    let now_ts = now_utc.timestamp();
    let east8 = chrono::FixedOffset::east_opt(8 * 3600).unwrap();
    let now_str = now_utc
        .with_timezone(&east8)
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();

    let mut faults = load_channel_faults(state).await;
    let raw_ui: Option<PaymentChannelsUiSettings> = sqlx::query_scalar::<_, String>(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_channels_ui'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten()
    .and_then(|v| serde_json::from_str(&v).ok());

    let mut channels_ui = merge_payment_channels_ui(
        raw_ui,
        &PaymentGatewayEnableFlags {
            wechat: true,
            alipay: true,
            stripe: true,
            hyperbc: true,
            allinpay: true,
            anyway: true,
            infini: true,
            lakala: true,
            antom: true,
            artsapi_pay: None,
        },
    );

    // 同步已有故障标记到内存 UI 列表
    for c in &mut channels_ui.channels {
        if let Some(fs) = faults.channels.get(&c.id) {
            if !c.enabled && fs.fault_offline {
                c.fault_offline = true;
            }
        }
    }

    let st = faults.channels.entry(channel_id.to_string()).or_default();

    // 超过 10 分钟滑动窗口则重置旧的计数
    if st.last_failure_ts > 0 && (now_ts - st.last_failure_ts) > FAILURE_WINDOW_SECS {
        st.consecutive_failures = 0;
        st.consecutive_fatal_failures = 0;
    }

    // 同一用户在 10 秒内的重复连点报错不重复累加次数（防单用户狂点误杀渠道）
    let is_same_user_burst = !user_id.is_empty()
        && st.last_failure_user_id == user_id
        && st.last_failure_ts > 0
        && (now_ts - st.last_failure_ts) < SAME_USER_DEDUP_SECS;

    if !is_same_user_burst {
        st.consecutive_failures += 1;
        if level == FaultLevel::Fatal {
            st.consecutive_fatal_failures += 1;
        }
        st.last_failure_ts = now_ts;
        st.last_failure_user_id = user_id.to_string();
    }

    let progress = if level == FaultLevel::Fatal {
        format!(
            "{}/{}",
            st.consecutive_fatal_failures.min(FATAL_FAILURE_THRESHOLD),
            FATAL_FAILURE_THRESHOLD
        )
    } else {
        format!(
            "{}/{}",
            st.consecutive_failures.min(TRANSIENT_FAILURE_THRESHOLD),
            TRANSIENT_FAILURE_THRESHOLD
        )
    };

    let threshold_reached = (level == FaultLevel::Fatal
        && st.consecutive_fatal_failures >= FATAL_FAILURE_THRESHOLD)
        || st.consecutive_failures >= TRANSIENT_FAILURE_THRESHOLD;

    let current_channel_cfg = channels_ui
        .channels
        .iter()
        .find(|c| c.id == channel_id)
        .cloned();
    let can_try_auto_offline = current_channel_cfg
        .as_ref()
        .is_some_and(|c| c.enabled && c.auto_offline_enabled);

    let clean_err: String = err_msg.trim().chars().take(300).collect();
    let mut action = if is_same_user_burst {
        "dedup_recorded".to_string()
    } else {
        "recorded".to_string()
    };
    let mut activated_backups: Vec<String> = Vec::new();
    let mut ui_modified = false;

    if threshold_reached && can_try_auto_offline {
        // 扫描所有健康的备用渠道：is_backup == true 且未处于 fault_offline 且网关密钥已配置完整
        let mut healthy_backup_ids: Vec<(String, String, bool)> = Vec::new();
        for c in &channels_ui.channels {
            if c.id == channel_id || !c.is_backup {
                continue;
            }
            let is_faulted = faults
                .channels
                .get(&c.id)
                .is_some_and(|f| f.fault_offline);
            if is_faulted {
                continue;
            }
            if !is_gateway_credentials_ready(state, &c.id).await {
                continue;
            }
            let name_zh = c
                .normalized_display()
                .unwrap_or_else(|| channel_default_name_zh(&c.id).to_string());
            healthy_backup_ids.push((c.id.clone(), name_zh, c.enabled));
        }

        if !healthy_backup_ids.is_empty() {
            // 方案 A：启用所有健康的备用渠道，并下线当前故障主渠道
            for (b_id, b_name, was_enabled) in &healthy_backup_ids {
                if !was_enabled {
                    if let Some(target) = channels_ui.channels.iter_mut().find(|c| &c.id == b_id) {
                        target.enabled = true;
                        target.fault_offline = false;
                        if b_id == "allinpay"
                            && !target.allinpay_wechat_enabled
                            && !target.allinpay_alipay_enabled
                        {
                            target.allinpay_wechat_enabled = true;
                            target.allinpay_alipay_enabled = true;
                        }
                    }
                    set_gateway_enabled_flag(state, b_id, true).await;
                    activated_backups.push(format!("{b_name}(自动启用)"));
                } else {
                    activated_backups.push(format!("{b_name}(已在线接管)"));
                }
            }

            // 下线当前故障渠道（仅关闭 payment_channels_ui.enabled 以立即阻断新单与公开展示，保留底层配置供切换前在途订单查单）
            if let Some(faulty_ch) = channels_ui.channels.iter_mut().find(|c| c.id == channel_id) {
                faulty_ch.enabled = false;
                faulty_ch.fault_offline = true;
            }
            ui_modified = true;
            action = "auto_offline".to_string();

            let st_mut = faults.channels.entry(channel_id.to_string()).or_default();
            let rule_desc = if level == FaultLevel::Fatal
                && st_mut.consecutive_fatal_failures >= FATAL_FAILURE_THRESHOLD
            {
                format!(
                    "10 分钟内累计 {} 次致命封控/鉴权异常 ({progress})",
                    FATAL_FAILURE_THRESHOLD
                )
            } else {
                format!(
                    "10 分钟内累计 {} 次网关通信/超时异常 ({progress})",
                    TRANSIENT_FAILURE_THRESHOLD
                )
            };
            st_mut.fault_offline = true;
            st_mut.fault_offline_at = Some(now_str.clone());
            st_mut.fault_reason = Some(clean_err.clone());
            st_mut.fault_rule = Some(rule_desc);
            st_mut.alert_dismissed = false;
            st_mut.activated_backups = activated_backups.clone();

            tracing::warn!(
                "[支付容灾] ⚠️ 渠道 [{}] 触发异常自动下线 (级别={}, 进度={})，已启用/接管备用渠道: {:?}，错误: {}",
                channel_id,
                level.as_str(),
                progress,
                activated_backups,
                clean_err
            );
        } else {
            // 最后幸存者保护：无任何健康备用渠道可接管，拒绝自杀式下线
            action = "retained_no_backup".to_string();
            tracing::warn!(
                "[支付容灾] 🛡️ 渠道 [{}] 连续异常已达阈值 ({})，但当前无任何健康备用渠道可接管，触发保底留存不下线！错误: {}",
                channel_id,
                progress,
                clean_err
            );
        }
    }

    let log_user_uid = if user_id.contains('-') {
        sqlx::query_scalar::<_, Option<i64>>(
            &state.db.format_query("SELECT uid FROM users WHERE id = ?"),
        )
        .bind(user_id)
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten()
        .flatten()
        .map(|u| u.to_string())
        .unwrap_or_else(|| user_id.to_string())
    } else {
        user_id.to_string()
    };

    let channel_name = current_channel_cfg
        .as_ref()
        .and_then(|c| c.normalized_display())
        .unwrap_or_else(|| channel_default_name_zh(channel_id).to_string());

    let log_entry = PaymentChannelFaultLog {
        id: format!("flt_{}_{}", now_ts, &uuid::Uuid::new_v4().simple().to_string()[..6]),
        created_at: now_str,
        channel_id: channel_id.to_string(),
        channel_name,
        payment_method: payment_method.to_string(),
        out_trade_no: out_trade_no.to_string(),
        amount_display: amount_display.to_string(),
        user_id: log_user_uid,
        fault_level: level.as_str().to_string(),
        progress,
        action,
        activated_backups,
        error_message: clean_err,
    };

    let st_final = faults.channels.entry(channel_id.to_string()).or_default();
    st_final.logs.insert(0, log_entry);
    if st_final.logs.len() > MAX_FAULT_LOGS_PER_CHANNEL {
        st_final.logs.truncate(MAX_FAULT_LOGS_PER_CHANNEL);
    }

    // 全局总条数裁剪：所有渠道合计最多保留最近 100 条故障日志
    loop {
        let total_logs: usize = faults.channels.values().map(|s| s.logs.len()).sum();
        if total_logs <= MAX_TOTAL_FAULT_LOGS {
            break;
        }
        let oldest_ch = faults
            .channels
            .iter()
            .filter_map(|(cid, s)| s.logs.last().map(|l| (cid.clone(), l.created_at.clone())))
            .min_by(|a, b| a.1.cmp(&b.1))
            .map(|(cid, _)| cid);
        if let Some(cid) = oldest_ch {
            if let Some(s) = faults.channels.get_mut(&cid) {
                s.logs.pop();
            }
        } else {
            break;
        }
    }

    if ui_modified {
        if let Ok(ui_json) = serde_json::to_string(&channels_ui) {
            let _ = sqlx::query(
                &state.db.format_query(
                    "INSERT INTO settings (key, value) VALUES ('payment_channels_ui', ?) ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value",
                ),
            )
            .bind(ui_json)
            .execute(&state.db.pool)
            .await;
        }
    }
    save_channel_faults(state, &faults).await;
}

/// 针对本地签名跳转类渠道（支付宝官方 `alipay` 与通联移动端 H5 `allinpay`）的后台非阻塞网关探活
/// 60 秒冷却期内最多探活 1 次，不影响正常用户 0 毫秒跳转体验
pub fn spawn_redirect_channel_probe(
    state: Arc<AppState>,
    user_id: String,
    payment_method: String,
    out_trade_no: String,
    amount_display: String,
) {
    let channel_id = super::channel_ui_id(&payment_method).to_string();
    if let Some(last) = PROBE_LAST_RUN.get(&channel_id) {
        if last.elapsed() < Duration::from_secs(PROBE_COOLDOWN_SECS) {
            return;
        }
    }
    PROBE_LAST_RUN.insert(channel_id.clone(), Instant::now());

    tokio::spawn(async move {
        if channel_id == "alipay" {
            let raw: Option<String> = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT value FROM settings WHERE key = 'payment_alipay'"),
            )
            .fetch_optional(&state.db.pool)
            .await
            .ok()
            .flatten();
            let Some(cfg) = raw.and_then(|s| serde_json::from_str::<PaymentAlipaySettings>(&s).ok())
            else {
                return;
            };
            let client = super::payment::alipay::AlipayClient::new(cfg);
            match client.query_order(&out_trade_no).await {
                Ok(res) => {
                    // 10000 或 40004(ACQ.TRADE_NOT_EXIST) 代表网关签名、AppID 与卖家权限均正常
                    if res.code == "10000"
                        || (res.code == "40004"
                            && res.sub_code.as_deref() == Some("ACQ.TRADE_NOT_EXIST"))
                    {
                        record_channel_success(&state, &payment_method).await;
                    } else {
                        let err_str = format!(
                            "支付宝网关探活异常: code={}, msg={:?}, sub_code={:?}, sub_msg={:?}",
                            res.code, res.msg, res.sub_code, res.sub_msg
                        );
                        record_channel_failure(
                            &state,
                            &user_id,
                            &payment_method,
                            &out_trade_no,
                            &amount_display,
                            &err_str,
                        )
                        .await;
                    }
                }
                Err(e) => {
                    record_channel_failure(
                        &state,
                        &user_id,
                        &payment_method,
                        &out_trade_no,
                        &amount_display,
                        &format!("支付宝网关探活请求失败: {e}"),
                    )
                    .await;
                }
            }
        } else if channel_id == "allinpay" {
            let raw: Option<String> = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT value FROM settings WHERE key = 'payment_allinpay'"),
            )
            .fetch_optional(&state.db.pool)
            .await
            .ok()
            .flatten();
            let Some(cfg) =
                raw.and_then(|s| serde_json::from_str::<PaymentAllinpaySettings>(&s).ok())
            else {
                return;
            };
            let client = super::payment::allinpay::AllinpayClient::new(cfg);
            match client.query_order(&out_trade_no).await {
                Ok(res) => {
                    let msg = res.retmsg.as_deref().unwrap_or("");
                    // H5 刚跳走时尚未建立流水（1001 / 不存在）或 SUCCESS 均属商户网关正常
                    if res.retcode == "SUCCESS"
                        || msg.contains("不存在")
                        || msg.contains("无此交易")
                        || res.trxstatus.as_deref() == Some("1001")
                    {
                        record_channel_success(&state, &payment_method).await;
                    } else {
                        let err_str = format!(
                            "通联H5网关探活异常: retcode={}, retmsg={}",
                            res.retcode, msg
                        );
                        record_channel_failure(
                            &state,
                            &user_id,
                            &payment_method,
                            &out_trade_no,
                            &amount_display,
                            &err_str,
                        )
                        .await;
                    }
                }
                Err(e) => {
                    record_channel_failure(
                        &state,
                        &user_id,
                        &payment_method,
                        &out_trade_no,
                        &amount_display,
                        &format!("通联H5网关探活请求失败: {e}"),
                    )
                    .await;
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_wechat_errors() {
        assert_eq!(
            classify_channel_error("wechat", "Wechat pay error: [403 Forbidden] {\"code\":\"NO_AUTH\",\"message\":\"商户号该产品权限已被关闭\"}"),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error("wechat", "Wechat pay error: [403] {\"code\":\"ACCOUNT_FROZEN\",\"message\":\"账户已冻结\"}"),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error("wechat", "Wechat pay error: [400] {\"code\":\"RULELIMIT\",\"message\":\"交易金额或笔数超限\"}"),
            FaultLevel::Ignore
        );
        assert_eq!(
            classify_channel_error("wechat", "Wechat pay error: [500] {\"code\":\"SYSTEMERROR\",\"message\":\"系统繁忙\"}"),
            FaultLevel::Transient
        );
    }

    #[test]
    fn test_classify_alipay_errors() {
        assert_eq!(
            classify_channel_error(
                "alipay",
                "code=40004, sub_code=Some(\"ACQ.TRADE_NOT_EXIST\")"
            ),
            FaultLevel::Ignore
        );
        assert_eq!(
            classify_channel_error(
                "alipay",
                "支付宝网关探活异常: code=40004, sub_code=Some(\"ACQ.SELLER_BEEN_BLOCKED\"), sub_msg=Some(\"卖家账户存在风险\")"
            ),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error(
                "alipay",
                "支付宝网关探活异常: code=40006, sub_code=Some(\"isv.insufficient-isv-permissions\")"
            ),
            FaultLevel::Fatal
        );
    }

    #[test]
    fn test_classify_lakala_and_allinpay_errors() {
        assert_eq!(
            classify_channel_error(
                "lakala",
                "拉卡拉下单失败 [OP90001]: 请求服务失败【无访问权限(API无访问权限,请联系相关人员开通)】"
            ),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error("lakala", "拉卡拉下单失败 [BBS10001]: 商户已冻结"),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error("lakala", "请求拉卡拉收银台下单网关失败: operation timed out"),
            FaultLevel::Transient
        );
        assert_eq!(
            classify_channel_error("allinpay", "通联支付下单失败: 商户状态异常，暂停交易"),
            FaultLevel::Fatal
        );
    }

    #[test]
    fn test_classify_international_channels() {
        assert_eq!(
            classify_channel_error("stripe", "Stripe: Invalid API Key provided: sk_live_***"),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error("stripe", "Stripe: Amount must convert to at least 50 cents."),
            FaultLevel::Ignore
        );
        assert_eq!(
            classify_channel_error(
                "antom",
                "Antom 下单失败 [ACCESS_DENIED]: Merchant is not qualified"
            ),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error("anyway", "Anyway: Forbidden (HTTP 403)"),
            FaultLevel::Fatal
        );
        assert_eq!(
            classify_channel_error("hyperbc", "解析商户私钥失败: invalid PEM"),
            FaultLevel::Fatal
        );
    }
}
