/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::{AppError, AppResult};
use crate::models::order::Order;
use crate::models::{CurrencySettings, PaymentChannelsUiSettings, PublicPaymentChannel};
use crate::services::fx_rates::{self, FxSnapshot};
use crate::time_system::DbTs;
use crate::AppState;
use axum::{
    extract::{Path, State},
    response::IntoResponse,
    Json,
};
use std::sync::Arc;

pub mod failover;
pub(super) mod payment;
pub mod reconcile;

use payment::alipay::AlipayClient;
use payment::allinpay::AllinpayClient;
use payment::antom::AntomClient;
use payment::anyway::{verify_webhook_signature, AnywayClient, AnywayOrder};
use payment::hyperbc::HyperbcClient;
use payment::lakala::LakalaClient;
use payment::stripe::StripeClient;
use payment::wechat::WechatClient;

use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Debug, Deserialize)]
pub struct CreateOrderReq {
    pub amount: f64,
    pub request_id: Option<String>,
    pub payment_method: String,
    /// 是否为移动端支付请求 (用于部分聚合支付通道多端跳转或扫码的自适应)
    #[serde(default)]
    pub is_mobile: Option<bool>,
    /// 卡券订单号。有值时渠道款先入钱包，再按关联订单的待付金额扣款发卡。
    #[serde(default)]
    pub coupon_order_no: Option<String>,
    /// 用户期望参与的充值营销活动 ID（用于提交支付时校验活动状态）
    #[serde(default)]
    pub promo_campaign_id: Option<String>,
    /// 用户选定的 Antom 支付方式，如 ALIPAY_CN。仅 payment_method=antom 时使用。
    #[serde(default)]
    pub antom_method: Option<String>,
    /// ArtsAPI 商户授权的收款渠道。旧客户端省略时沿用商户默认值。
    pub arts_channel: Option<String>,
    /// web / ios / android。决定 Antom 的终端，iPhone 传 ios。
    #[serde(default)]
    pub client_os: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreateOrderResp {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merchant_order_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform_order_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub antom_payment_id: Option<String>,
    pub out_trade_no: String,
    pub payment_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hyperbc_data: Option<serde_json::Value>,
    /// 渠道收款币种与应收金额；跨币种时与入账金额（默认货币）不同
    pub pay_currency: String,
    pub pay_amount: f64,
    /// 支付渠道手续费（默认货币），已计入 pay_amount
    pub fee_amount: f64,
    /// 预估可获得的营销活动赠金（若命中）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub promo_gift_amount: Option<f64>,
    /// 命中的活动名称
    #[serde(skip_serializing_if = "Option::is_none")]
    pub promo_campaign_name: Option<String>,
    /// 留在当前窗口展示的支付码内容
    #[serde(skip_serializing_if = "Option::is_none")]
    pub antom_qr: Option<String>,
    /// 留在当前窗口展示的支付码图片地址
    #[serde(skip_serializing_if = "Option::is_none")]
    pub antom_qr_image: Option<String>,
    /// 屏幕二维码剩余有效秒数。无此字段表示本次不是留在页面上的扫码单。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qr_expires_in: Option<i64>,
}

/// 留在充值页上的支付二维码有效期。到期后渠道码与本地订单都不再接受自动入账。
const QR_PAY_TTL_SECS: i64 = 60;
/// 二维码到期后的回调缓冲，判过期与自动入账共用
const QR_PAY_GRACE_SECS: i64 = 15;

/// 渠道收款币种最小单位的小数位：Stripe / Antom 零小数币种为 0，其余为 2
fn pay_minor_decimals(payment_method: &str, currency: &str) -> u32 {
    if matches!(payment_method, "stripe" | "antom" | "artsapi_pay") {
        payment::stripe::currency_minor_decimals(currency)
    } else {
        2
    }
}

/// 将下单金额规整到渠道实际收款的最小货币单位（Stripe 零小数币种为整数，其余为分）。
/// 渠道侧按最小单位四舍五入收款，订单必须以同一值入账，杜绝「实收 10.00 / 入账 10.004」。
fn normalize_order_amount(amount: f64, payment_method: &str, currency: &str) -> f64 {
    if !amount.is_finite() {
        return 0.0;
    }
    let scale = 10f64.powi(pay_minor_decimals(payment_method, currency) as i32);
    let rounded = (amount * scale).round() / scale;
    if rounded.is_finite() { rounded } else { 0.0 }
}

/// 下单报价：入账金额（默认货币）对应的渠道应收金额（收款币种）
#[derive(Debug, Clone, PartialEq)]
struct PayQuote {
    currency: String,
    amount: f64,
    /// 跨币种时 1 默认货币 = fx_rate 收款币种（含加价）
    fx_rate: Option<f64>,
}

fn channel_ui_id(payment_method: &str) -> &str {
    if payment_method.starts_with("allinpay_") {
        "allinpay"
    } else if payment_method.starts_with("lakala_") {
        "lakala"
    } else {
        payment_method
    }
}

/// 钱包充值手续费（默认货币）：入账金额 × 渠道百分比，向上取整到渠道最小单位，平台不少收
fn channel_fee(
    channels_ui: &PaymentChannelsUiSettings,
    payment_method: &str,
    amount: f64,
    currency: &str,
) -> f64 {
    let ui_id = channel_ui_id(payment_method);
    channels_ui
        .channels
        .iter()
        .find(|c| c.id == ui_id)
        .and_then(|c| c.effective_fee_percent())
        .and_then(|percent| {
            fx_rates::convert_ceil(
                amount,
                percent / 100.0,
                pay_minor_decimals(payment_method, currency),
            )
        })
        .unwrap_or(0.0)
}

/// 收款币种取渠道支持的默认货币，否则按渠道首选币种换算；换算向上取整到最小单位，平台不少收
fn quote_order(
    payment_method: &str,
    amount: f64,
    currency: &CurrencySettings,
    channels_ui: &PaymentChannelsUiSettings,
    snap: Option<&FxSnapshot>,
    now: i64,
) -> Result<PayQuote, String> {
    let ui_id = channel_ui_id(payment_method);
    let configured = channels_ui
        .channels
        .iter()
        .find(|c| c.id == ui_id)
        .and_then(|c| c.currencies.as_deref());
    let default = currency.default_currency.trim().to_ascii_uppercase();
    let effective = fx_rates::channel_effective_currencies(payment_method, configured, &default);
    let pay_currency =
        fx_rates::resolve_pay_currency(&default, &effective).ok_or("不支持的支付方式")?;
    if pay_currency == default {
        return Ok(PayQuote {
            currency: pay_currency,
            amount,
            fx_rate: None,
        });
    }
    let rate = fx_rates::payment_rate(&currency.fx, snap, &default, &pay_currency, now)
        .ok_or_else(|| {
            format!("暂无可用的 {default} → {pay_currency} 汇率，请稍后再试或联系管理员")
        })?;
    let decimals = pay_minor_decimals(payment_method, &pay_currency);
    let pay_amount = fx_rates::convert_ceil(amount, rate, decimals)
        .ok_or("充值金额过小，换算后不足渠道最小收款单位")?;
    Ok(PayQuote {
        currency: pay_currency,
        amount: pay_amount,
        fx_rate: Some(rate),
    })
}

/// 用户端渠道列表补充收款币种与换算汇率；跨币种但暂无可用汇率的渠道置为不可用
pub fn annotate_public_channels(
    mut channels: Vec<PublicPaymentChannel>,
    ui: &PaymentChannelsUiSettings,
    currency: &CurrencySettings,
    snap: Option<&FxSnapshot>,
    now: i64,
) -> Vec<PublicPaymentChannel> {
    let default = currency.default_currency.trim().to_ascii_uppercase();
    for ch in &mut channels {
        let configured = ui
            .channels
            .iter()
            .find(|c| c.id == ch.id)
            .and_then(|c| c.currencies.as_deref());
        let currencies = fx_rates::channel_effective_currencies(&ch.id, configured, &default);
        if let Some(pay_currency) = fx_rates::resolve_pay_currency(&default, &currencies) {
            let rate = fx_rates::payment_rate(&currency.fx, snap, &default, &pay_currency, now);
            if rate.is_none() {
                ch.enabled = false;
                ch.allinpay_methods.clear();
            }
            ch.pay_currency_symbol =
                fx_rates::currency_meta(&pay_currency).map(|m| m.symbol.to_string());
            ch.pay_decimals = Some(pay_minor_decimals(&ch.id, &pay_currency));
            ch.pay_rate = rate;
            ch.pay_currency = Some(pay_currency);
        }
        ch.currencies = currencies;
    }
    channels
}

const ANTOM_METHODS_KEY: &str = "payment_antom_methods";
const ANTOM_SYNC_AMOUNT: f64 = 100.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AntomMethodCatalog {
    pub currency: String,
    pub amount: f64,
    pub synced_at: i64,
    pub web: Vec<payment::antom::AntomMethodOption>,
    pub ios: Vec<payment::antom::AntomMethodOption>,
    pub android: Vec<payment::antom::AntomMethodOption>,
}

#[derive(Debug, Deserialize)]
pub struct AntomMethodsQuery {
    #[serde(default)]
    pub client_os: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AntomMethodsResp {
    pub methods: Vec<payment::antom::AntomMethodOption>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub synced_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AntomSyncResp {
    pub currency: String,
    pub amount: f64,
    pub synced_at: i64,
    pub web_count: i64,
    pub ios_count: i64,
    pub android_count: i64,
    pub methods: Vec<payment::antom::AntomMethodOption>,
}

#[derive(Debug, Deserialize)]
pub struct AntomSelectionReq {
    pub methods: Vec<String>,
}

fn normalize_client_os(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or("").trim().to_ascii_lowercase().as_str() {
        "ios" => "ios",
        "android" => "android",
        _ => "web",
    }
}

async fn load_antom_catalog(state: &Arc<AppState>) -> AppResult<Option<AntomMethodCatalog>> {
    let raw: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = ?"),
    )
    .bind(ANTOM_METHODS_KEY)
    .fetch_optional(&state.db.pool)
    .await?;
    Ok(raw.and_then(|v| serde_json::from_str(&v).ok()))
}

async fn save_antom_catalog(state: &Arc<AppState>, catalog: &AntomMethodCatalog) -> AppResult<()> {
    let val = serde_json::to_string(catalog).unwrap_or_default();
    sqlx::query(&state.db.format_query(
        "INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = EXCLUDED.value",
    ))
    .bind(ANTOM_METHODS_KEY)
    .bind(val)
    .execute(&state.db.pool)
    .await?;
    Ok(())
}

/// 用户读取已同步的支付方式。不访问 Antom。
pub async fn list_antom_methods(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(_claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Query(query): axum::extract::Query<AntomMethodsQuery>,
) -> AppResult<Json<AntomMethodsResp>> {
    let Some(catalog) = load_antom_catalog(&state).await? else {
        return Ok(Json(AntomMethodsResp {
            methods: Vec::new(),
            synced_at: None,
            currency: None,
        }));
    };
    let methods = match normalize_client_os(query.client_os.as_deref()) {
        "ios" => catalog.ios,
        "android" => catalog.android,
        _ => catalog.web,
    }
    .into_iter()
    .filter(|m| m.enabled)
    .collect();
    Ok(Json(AntomMethodsResp {
        methods,
        synced_at: Some(catalog.synced_at),
        currency: Some(catalog.currency),
    }))
}

/// 管理员按当前收款币种、参考金额 100，同步电脑、iPhone、安卓三份已开通方式。任一咨询失败则不覆盖旧名单。
pub async fn sync_antom_methods(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
) -> AppResult<Json<AntomSyncResp>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    crate::admin_permission::require_edit(&ctx, "settings.payment")?;
    let s = crate::api::settings::get_currency_settings(&state).await;
    let raw_channels_ui: Option<crate::models::PaymentChannelsUiSettings> =
        sqlx::query_scalar::<_, String>(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_channels_ui'"),
        )
        .fetch_optional(&state.db.pool)
        .await?
        .and_then(|v| serde_json::from_str(&v).ok());
    let channels_ui = crate::models::merge_payment_channels_ui(
        raw_channels_ui,
        &crate::models::PaymentGatewayEnableFlags {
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
    let fx_snapshot = fx_rates::load_snapshot(&state).await;
    let quote = quote_order(
        "antom",
        ANTOM_SYNC_AMOUNT,
        &s,
        &channels_ui,
        fx_snapshot.as_ref(),
        chrono::Utc::now().timestamp(),
    )
    .map_err(AppError::BadRequest)?;
    let antom_setting: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_antom'"),
    )
    .fetch_optional(&state.db.pool)
    .await?;
    let antom_config: crate::models::PaymentAntomSettings =
        serde_json::from_str(&antom_setting.unwrap_or_default())
            .map_err(|_| AppError::BadRequest("Antom 支付未配置".to_string()))?;
    if !antom_config.enabled {
        return Err(AppError::BadRequest("Antom 支付暂未开启".to_string()));
    }
    let previous = load_antom_catalog(&state).await?;
    let client = AntomClient::new(antom_config);
    let (web, ios, android) = tokio::try_join!(
        client.consult_methods(quote.amount, &quote.currency, "web"),
        client.consult_methods(quote.amount, &quote.currency, "ios"),
        client.consult_methods(quote.amount, &quote.currency, "android"),
    )
    .map_err(|e| AppError::UpstreamError(e.to_string()))?;
    let synced_at = chrono::Utc::now().timestamp();
    let web = keep_antom_disabled(previous.as_ref().map(|c| c.web.as_slice()).unwrap_or(&[]), web);
    let ios = keep_antom_disabled(previous.as_ref().map(|c| c.ios.as_slice()).unwrap_or(&[]), ios);
    let android = keep_antom_disabled(
        previous.as_ref().map(|c| c.android.as_slice()).unwrap_or(&[]),
        android,
    );
    let catalog = AntomMethodCatalog {
        currency: quote.currency.clone(),
        amount: quote.amount,
        synced_at,
        web: web.clone(),
        ios: ios.clone(),
        android: android.clone(),
    };
    let methods = union_antom_methods(&catalog);
    save_antom_catalog(&state, &catalog).await?;
    Ok(Json(AntomSyncResp {
        currency: quote.currency,
        amount: quote.amount,
        synced_at,
        web_count: web.len() as i64,
        ios_count: ios.len() as i64,
        android_count: android.len() as i64,
        methods,
    }))
}

fn keep_antom_disabled(
    previous: &[payment::antom::AntomMethodOption],
    mut next: Vec<payment::antom::AntomMethodOption>,
) -> Vec<payment::antom::AntomMethodOption> {
    let disabled: std::collections::HashSet<&str> = previous
        .iter()
        .filter(|m| !m.enabled)
        .map(|m| m.payment_method_type.as_str())
        .collect();
    for item in &mut next {
        if disabled.contains(item.payment_method_type.as_str()) {
            item.enabled = false;
        }
    }
    next
}

fn union_antom_methods(catalog: &AntomMethodCatalog) -> Vec<payment::antom::AntomMethodOption> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in catalog.web.iter().chain(catalog.ios.iter()).chain(catalog.android.iter()) {
        if seen.insert(item.payment_method_type.clone()) {
            out.push(item.clone());
        }
    }
    out
}

/// 管理端读取已同步名单，含未勾选的方式。
pub async fn get_antom_catalog(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
) -> AppResult<Json<AntomMethodsResp>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    crate::admin_permission::require_edit(&ctx, "settings.payment")?;
    let Some(catalog) = load_antom_catalog(&state).await? else {
        return Ok(Json(AntomMethodsResp {
            methods: Vec::new(),
            synced_at: None,
            currency: None,
        }));
    };
    Ok(Json(AntomMethodsResp {
        methods: union_antom_methods(&catalog),
        synced_at: Some(catalog.synced_at),
        currency: Some(catalog.currency),
    }))
}

/// 保存管理员勾选。未出现在名单里的代码忽略。
pub async fn save_antom_selection(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    Json(payload): Json<AntomSelectionReq>,
) -> AppResult<Json<AntomMethodsResp>> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    crate::admin_permission::require_edit(&ctx, "settings.payment")?;
    let Some(mut catalog) = load_antom_catalog(&state).await? else {
        return Err(AppError::BadRequest("请先同步支付方式".to_string()));
    };
    let picked: std::collections::HashSet<&str> =
        payload.methods.iter().map(String::as_str).collect();
    for list in [&mut catalog.web, &mut catalog.ios, &mut catalog.android] {
        for item in list.iter_mut() {
            item.enabled = picked.contains(item.payment_method_type.as_str());
        }
    }
    let methods = union_antom_methods(&catalog);
    save_antom_catalog(&state, &catalog).await?;
    Ok(Json(AntomMethodsResp {
        methods,
        synced_at: Some(catalog.synced_at),
        currency: Some(catalog.currency),
    }))
}

/// 在线支付反欺诈与防刷风控阈值（后端强校验，不可绕过）
const PAY_ORDER_USER_MAX_PER_10M: i64 = 5;
const PAY_ORDER_USER_MAX_PER_DAY: i64 = 15;
const PAY_ORDER_USER_MAX_UNPAID_CLOSED_PER_DAY: i64 = 5;
/// 零消费（used_quota <= 0）状态下在线充值累计已支付笔数硬上限
const ZERO_CONSUMPTION_MAX_PAID_ORDERS: i64 = 5;

#[derive(Debug, Default, Clone, Copy)]
struct UserPayRiskStats {
    recent_10m: i64,
    recent_24h: i64,
    unpaid_closed_24h: i64,
    total_paid: i64,
}

/// 关闭「允许自定义充值金额」时，强制要求钱包充值入账金额严格命中后台预设档位（按分精确比对），
/// 从源头阻断外部按任意零散标价借壳拉码。
fn validate_preset_recharge_amount(
    amount: f64,
    s: &crate::models::CurrencySettings,
) -> AppResult<()> {
    if s.allow_custom_recharge_amount {
        return Ok(());
    }
    let valid_presets: Vec<i64> = s
        .quick_amounts
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.01)
        .map(amount_to_fen)
        .collect();
    if valid_presets.is_empty() {
        return Ok(());
    }
    let target = amount_to_fen(amount);
    if !valid_presets.contains(&target) {
        return Err(AppError::BadRequest(
            "当前仅支持选择预设充值档位，暂不支持自定义金额".to_string(),
        ));
    }
    Ok(())
}

/// 统一评估支付下单风控：
/// 1. 零消费资金沉淀硬拦截（仅普通钱包充值）：`used_quota <= 0` 时历史已支付充值单不得超过 5 笔；
/// 2. 未支付闭单防刷冷却：24 小时内未支付关闭/取消单达 5 笔触发冷却，防拉低商户支付转化率；
/// 3. 单用户拉单频控：10 分钟内最多 5 笔、24 小时内最多 15 笔。
fn evaluate_pay_order_risk(
    is_wallet_recharge: bool,
    used_quota: f64,
    stats: &UserPayRiskStats,
) -> AppResult<()> {
    if is_wallet_recharge
        && (!used_quota.is_finite() || used_quota <= 1e-9)
        && stats.total_paid >= ZERO_CONSUMPTION_MAX_PAID_ORDERS
    {
        return Err(AppError::Forbidden(format!(
            "当前账户尚无消费记录，零消费状态下在线充值不得超过 {} 笔，请先正常消费后再充值或联系客服处理",
            ZERO_CONSUMPTION_MAX_PAID_ORDERS
        )));
    }
    if stats.unpaid_closed_24h >= PAY_ORDER_USER_MAX_UNPAID_CLOSED_PER_DAY {
        return Err(AppError::TooManyRequests(
            "操作频繁请联系客服充值"
                .to_string(),
        ));
    }
    if stats.recent_10m >= PAY_ORDER_USER_MAX_PER_10M {
        return Err(AppError::TooManyRequests(
            "创建支付订单过于频繁，请 10 分钟后再试".to_string(),
        ));
    }
    if stats.recent_24h >= PAY_ORDER_USER_MAX_PER_DAY {
        return Err(AppError::TooManyRequests(
            "今日创建支付订单次数已达上限，请明日再试或联系客服".to_string(),
        ));
    }
    Ok(())
}

pub async fn create_order(
    State(state): State<Arc<AppState>>,
    axum::extract::ConnectInfo(addr): axum::extract::ConnectInfo<std::net::SocketAddr>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    headers: axum::http::HeaderMap,
    Json(mut payload): Json<CreateOrderReq>,
) -> AppResult<Json<CreateOrderResp>> {
    if claims.role != "admin"
        && crate::api::settings::load_site_settings(&state)
            .await?
            .is_maintenance_mode()
    {
        return Err(AppError::Forbidden(
            "站点当前处于关站维护模式，暂不支持在线充值".to_string(),
        ));
    }
    let s = crate::api::settings::get_currency_settings(&state).await;

    let coupon_order_no = payload
        .coupon_order_no
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let mut pay_subject = "钱包充值".to_string();
    let mut coupon_price: Option<f64> = None;
    let mut return_path = "/wallet".to_string();
    if let Some(order_no) = &coupon_order_no {
        return_path = format!("/orders/{order_no}");
        let row: Option<(String, f64, String, Option<chrono::DateTime<chrono::Utc>>, f64)> = sqlx::query_as(
            &state.db.format_query(
                "SELECT pay_status, price_paid, plan_name, pay_expires_at, balance_hold FROM mkt_member_orders WHERE order_no = ? AND user_id = ?",
            ),
        )
        .bind(order_no)
        .bind(&claims.sub)
        .fetch_optional(&state.db.pool)
        .await?;
        let Some((pay_status, price, plan_name, pay_expires_at, hold)) = row else {
            return Err(AppError::NotFound("卡券订单不存在".into()));
        };
        if pay_status != "unpaid" {
            return Err(AppError::BadRequest("订单不是待支付".into()));
        }
        if pay_expires_at.is_some_and(|at| at <= chrono::Utc::now()) {
            #[cfg(feature = "commercial_plugins")]
            let _ = crate::api::plugins::marketing_membership::close_expired_unpaid(&state).await;
            return Err(AppError::BadRequest("订单已超过 24 小时未支付，已取消".into()));
        }
        let due = crate::money::round_money((price - hold).max(0.0));
        if due < 0.01 {
            return Err(AppError::BadRequest("该订单无需在线支付".into()));
        }
        payload.amount = due;
        coupon_price = Some(due);
        pay_subject = format!("卡券 {plan_name}");
    }

    // 后续校验、渠道下单、订单入账统一使用规整后的金额
    payload.amount =
        normalize_order_amount(payload.amount, &payload.payment_method, &s.default_currency);
    if let Some(price) = coupon_price {
        if crate::money::round_money(payload.amount) != crate::money::round_money(price) {
            return Err(AppError::BadRequest(
                "该金额无法通过此渠道按原价支付，请使用余额".into(),
            ));
        }
    }
    // 钱包充值限额：渠道单独开启时用渠道最小/最大，否则用全局通用充值设置。卡券订单不走这条。
    let raw_channels_ui: Option<crate::models::PaymentChannelsUiSettings> =
        sqlx::query_scalar::<_, String>(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_channels_ui'"),
        )
        .fetch_optional(&state.db.pool)
        .await?
        .and_then(|v| serde_json::from_str(&v).ok());
    let channels_ui = crate::models::merge_payment_channels_ui(
        raw_channels_ui,
        &crate::models::PaymentGatewayEnableFlags {
            wechat: true,
            alipay: true,
            stripe: true,
            hyperbc: true,
            allinpay: true,
            anyway: true,
            infini: true,
            lakala: true,
            antom: true,
            artsapi_pay: if payload.payment_method == "artsapi_pay" { crate::api::settings::artsapi_currencies(&state).await? } else { None },
        },
    );
    if coupon_order_no.is_none() {
        let (min_amount, max_amount) = crate::models::effective_recharge_amount_limits(
            &channels_ui,
            &payload.payment_method,
            s.min_recharge_amount,
            s.max_recharge_amount,
        );
        if min_amount > 0.0 && payload.amount < min_amount {
            return Err(AppError::BadRequest(format!(
                "充值金额不能小于 {}",
                min_amount
            )));
        }
        if max_amount > 0.0 && payload.amount > max_amount {
            return Err(AppError::BadRequest(format!(
                "充值金额不能大于 {}",
                max_amount
            )));
        }
        validate_preset_recharge_amount(payload.amount, &s)?;
    }
    if payload.amount < 0.01 {
        return Err(AppError::BadRequest("金额必须大于或等于 0.01".to_string()));
    }

    // 营销活动前置门禁：在用户提交支付时检查活动状态（是否删除、禁用、过期或未达门槛）
    let mut matched_promo_gift: Option<f64> = None;
    let mut matched_promo_name: Option<String> = None;
    if coupon_order_no.is_none() && payload.amount > 0.0 {
        let raw_promo: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'recharge_promotions'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        if let Some(raw) = raw_promo {
            if let Ok(promo_settings) =
                serde_json::from_str::<crate::models::RechargePromotionSettings>(&raw)
            {
                let now_utc = chrono::Utc::now();
                if let Some(target_id) = payload
                    .promo_campaign_id
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let found = promo_settings
                        .campaigns
                        .iter()
                        .find(|c| c.id.trim() == target_id);
                    let Some(campaign) = found else {
                        return Err(AppError::BadRequest(
                            "您选择的充值优惠活动已被管理员下线或删除，请刷新后重试"
                                .to_string(),
                        ));
                    };
                    if !campaign.enabled {
                        return Err(AppError::BadRequest(format!(
                            "充值优惠活动「{}」已被管理员停用",
                            campaign.name
                        )));
                    }
                    if !campaign.is_active_at(now_utc) {
                        return Err(AppError::BadRequest(format!(
                            "充值优惠活动「{}」尚未开始或已结束",
                            campaign.name
                        )));
                    }
                    if !campaign.channel_matches(&payload.payment_method) {
                        return Err(AppError::BadRequest(format!(
                            "当前支付方式不适用于「{}」活动",
                            campaign.name
                        )));
                    }
                    let gift = campaign.match_tier_gift(payload.amount);
                    if gift.is_none() || gift.unwrap_or(0.0) <= 0.0 {
                        return Err(AppError::BadRequest(format!(
                            "充值金额未达到「{}」的优惠赠送门槛",
                            campaign.name
                        )));
                    }
                    matched_promo_gift = gift;
                    matched_promo_name = Some(campaign.name.clone());
                } else {
                    let mut candidates: Vec<(&crate::models::RechargePromoCampaign, f64)> =
                        promo_settings
                            .campaigns
                            .iter()
                            .filter(|c| {
                                c.enabled
                                    && c.is_active_at(now_utc)
                                    && c.channel_matches(&payload.payment_method)
                            })
                            .filter_map(|c| {
                                let g = c.match_tier_gift(payload.amount)?;
                                if g > 0.0 {
                                    Some((c, g))
                                } else {
                                    None
                                }
                            })
                            .collect();
                    if !candidates.is_empty() {
                        candidates.sort_by(|a, b| {
                            b.1.partial_cmp(&a.1)
                                .unwrap_or(std::cmp::Ordering::Equal)
                        });
                        let best = candidates[0];
                        matched_promo_gift = Some(best.1);
                        matched_promo_name = Some(best.0.name.clone());
                    }
                }
            }
        }
    }

    // 检查用户是否被禁止在线支付（pay_enabled 为 0 表示禁止支付，1 表示允许支付），并顺带读取现金消费额 used_quota 用于零消费风控
    // 卡券订单走「先充值到用户系统钱包再由余额扣款」流程：若用户系统钱包当前欠费为负，先提示去钱包结清欠款
    let user_pay_row: Option<(Option<i64>, f64, f64)> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT pay_enabled, COALESCE(balance, 0.0)::float8, COALESCE(used_quota, 0.0)::float8 FROM users WHERE id = ?"),
    )
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?;
    let (pay_enabled, user_balance, user_used_quota) = user_pay_row.unwrap_or((Some(1), 0.0, 0.0));
    if pay_enabled.unwrap_or(1) == 0 {
        return Err(AppError::Forbidden(
            "您的在线支付功能已被管理员关闭".to_string(),
        ));
    }
    if coupon_order_no.is_some() && crate::money::round_money(user_balance) < 0.0 {
        return Err(AppError::PaymentRequired(
            "当前系统钱包余额为负（欠费状态），请先在钱包充值结清欠款后再购买".to_string(),
        ));
    }

    // 后台「支付渠道」开关对所有渠道生效（与用户端公开列表同口径：渠道开 ∧ 网关开）。
    // 网关 enabled 由下方各分支校验；channels_ui 已在金额限额处合并，未存 UI 配置的渠道默认放行给网关判定。
    if !crate::models::is_payment_channel_ui_enabled(&channels_ui, &payload.payment_method) {
        let msg = if payload.payment_method.starts_with("allinpay_") {
            "该通联支付渠道暂未开启"
        } else if payload.payment_method.starts_with("lakala_") || payload.payment_method == "lakala" {
            "该拉卡拉支付渠道暂未开启"
        } else {
            "该支付渠道暂未开启"
        };
        return Err(AppError::BadRequest(msg.to_string()));
    }

    // 支付反欺诈与防刷前置门禁（位于调用上游支付网关之前，避免异常流量穿透到微信/支付宝商户侧）：
    // 1. 单条走 idx_orders_user_created 索引的聚合查询核验零消费笔数上限、24h 未支付闭单冷却及 10m/24h 拉单频次；
    // 2. 内存原子频控拦住同用户短时并发突发与同 IP 轮换多小号批量拉码。
    let risk_row: (i64, i64, i64, i64) = sqlx::query_as(&state.db.format_query(
        "SELECT \
            COUNT(*) FILTER (WHERE created_at >= NOW() - INTERVAL '10 minutes')::bigint, \
            COUNT(*) FILTER (WHERE created_at >= NOW() - INTERVAL '24 hours')::bigint, \
            COUNT(*) FILTER (WHERE created_at >= NOW() - INTERVAL '24 hours' AND status IN ('cancelled', 'closed'))::bigint, \
            COUNT(*) FILTER (WHERE status IN ('paid', 'third_party_paid'))::bigint \
         FROM orders WHERE user_id = ?",
    ))
    .bind(&claims.sub)
    .fetch_one(&state.db.pool)
    .await?;
    let risk_stats = UserPayRiskStats {
        recent_10m: risk_row.0,
        recent_24h: risk_row.1,
        unpaid_closed_24h: risk_row.2,
        total_paid: risk_row.3,
    };
    evaluate_pay_order_risk(coupon_order_no.is_none(), user_used_quota, &risk_stats)?;

    let client_ip = crate::api::auth::extract_client_ip(&headers, &addr);
    state
        .rate_limiter
        .check_pay_create(&claims.sub, &client_ip)
        .map_err(AppError::TooManyRequests)?;

    // 手续费只加在渠道应收上，入账 payload.amount 不变；所有在线支付均先充值入系统钱包，统一按渠道费率规则计收
    let fee_amount = channel_fee(
        &channels_ui,
        &payload.payment_method,
        payload.amount,
        &s.default_currency,
    );
    let payable = normalize_order_amount(
        payload.amount + fee_amount,
        &payload.payment_method,
        &s.default_currency,
    );

    // 入账始终为默认货币 payload.amount；渠道不收默认货币时按汇率换算应收金额（汇率快照随订单落库）
    let fx_snapshot = fx_rates::load_snapshot(&state).await;
    let quote = quote_order(
        &payload.payment_method,
        payable,
        &s,
        &channels_ui,
        fx_snapshot.as_ref(),
        chrono::Utc::now().timestamp(),
    )
    .map_err(AppError::BadRequest)?;

    let request_id = Uuid::new_v4();
    let out_trade_no = format!(
        "T{}R{}",
        Local::now().format("%Y%m%d%H%M%S"),
        &request_id.simple().to_string()[..8]
    );

    // 回调基地址推断：优先级 PUBLIC_API_URL env > Origin header > Host header
    let base_notify_url = crate::relay::vendor_callback::infer_base_url(&headers);

    // 前端跳转基地址：优先 PUBLIC_FRONTEND_URL env，否则仅放行与回调基地址同 Host 且未降级协议的 Origin，兜底 base_notify_url
    let frontend_base_url = resolve_frontend_base_url(&headers, &base_notify_url);

    tracing::info!(
        "[支付] 用户 {} 发起充值 {:.2} {}, 手续费 {:.2}, 应收 {} {}, 方式: {}, 订单号: {}, 回调基地址: {}, 前端基地址: {}",
        claims.sub,
        payload.amount,
        s.default_currency,
        fee_amount,
        quote.amount,
        quote.currency,
        payload.payment_method,
        out_trade_no,
        base_notify_url,
        frontend_base_url
    );

    #[cfg(feature = "commercial_plugins")]
    if payload.payment_method == "artsapi_pay" {
        let remote = super::merchant_pay::merchant::checkout(&state, super::merchant_pay::merchant::Checkout {
            user: &claims.sub, local_no: &out_trade_no,
            request_id: payload.request_id.as_deref().unwrap_or(&out_trade_no),
            principal: payload.amount, fee: fee_amount, currency: &quote.currency,
            payable: quote.amount, rate: quote.fx_rate, coupon_no: coupon_order_no.as_deref(), channel: payload.arts_channel.as_deref(),
        }).await?;
        let no = remote["merchant_order_no"].as_str().ok_or_else(|| AppError::BadRequest("缺少商户订单号".into()))?;
        let (currency, payable, fee): (String, f64, f64) = sqlx::query_as("SELECT pay_currency,pay_amount,fee_amount FROM orders WHERE out_trade_no=$1")
            .bind(no).fetch_one(&state.db.pool).await?;
        return Ok(Json(CreateOrderResp {
            out_trade_no: no.to_owned(), merchant_order_no: Some(no.to_owned()),
            platform_order_no: remote["platform_order_no"].as_str().map(str::to_owned),
            antom_payment_id: remote["antom_payment_id"].as_str().map(str::to_owned),
            payment_url: remote["checkout_url"].as_str().unwrap_or_default().to_owned(),
            pay_currency: currency, pay_amount: payable, fee_amount: fee, qr_expires_in: None,
            promo_gift_amount: matched_promo_gift, promo_campaign_name: matched_promo_name,
            antom_qr: None, antom_qr_image: None, hyperbc_data: None,
        }));
    }
    let amount_display = format!("{:.2} {}", quote.amount, quote.currency);
    let payment_url: String;
    let mut hyperbc_data: Option<serde_json::Value> = None;
    let mut antom_qr: Option<String> = None;
    let mut antom_qr_image: Option<String> = None;
    let mut trade_no: Option<String> = None;
    let mut allinpay_is_mobile = false;

    if payload.payment_method == "wechat" {
        let wechat_setting: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_wechat'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let wechat_config: crate::models::PaymentWechatSettings =
            serde_json::from_str(&wechat_setting.unwrap_or_default())
                .map_err(|_| AppError::BadRequest("微信支付未配置".to_string()))?;

        if !wechat_config.enabled {
            return Err(AppError::BadRequest("微信支付暂未开启".to_string()));
        }

        let wechat_client = WechatClient::new(wechat_config);
        let notify_url = format!("{}/api/v1/finance/pay/notify/wechat", base_notify_url);
        tracing::info!("[支付] 微信回调地址: {}", notify_url);
        match wechat_client
            .create_native_order(&out_trade_no, quote.amount, &pay_subject, &notify_url)
            .await
        {
            Ok(url) => {
                payment_url = url;
                failover::record_channel_success(&state, &payload.payment_method).await;
            }
            Err(e) => {
                failover::record_channel_failure(
                    &state,
                    &claims.sub,
                    &payload.payment_method,
                    &out_trade_no,
                    &amount_display,
                    &e.to_string(),
                )
                .await;
                return Err(e.into());
            }
        }
    } else if payload.payment_method == "alipay" {
        let alipay_setting: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_alipay'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let alipay_config: crate::models::PaymentAlipaySettings =
            serde_json::from_str(&alipay_setting.unwrap_or_default())
                .map_err(|_| AppError::BadRequest("支付宝未配置".to_string()))?;

        if !alipay_config.enabled {
            return Err(AppError::BadRequest("支付宝暂未开启".to_string()));
        }

        let alipay_client = AlipayClient::new(alipay_config);
        let notify_url = format!("{}/api/v1/finance/pay/notify/alipay", base_notify_url);
        let return_url = format!("{frontend_base_url}{return_path}");
        tracing::info!("[支付] 支付宝回调地址: {}", notify_url);
        match alipay_client.generate_page_pay_url(
            &out_trade_no,
            quote.amount,
            &pay_subject,
            &notify_url,
            &return_url,
        ) {
            Ok(url) => {
                payment_url = url;
                failover::spawn_redirect_channel_probe(
                    Arc::clone(&state),
                    claims.sub.clone(),
                    payload.payment_method.clone(),
                    out_trade_no.clone(),
                    amount_display.clone(),
                );
            }
            Err(e) => {
                failover::record_channel_failure(
                    &state,
                    &claims.sub,
                    &payload.payment_method,
                    &out_trade_no,
                    &amount_display,
                    &e.to_string(),
                )
                .await;
                return Err(e.into());
            }
        }
    } else if payload.payment_method == "stripe" {
        let stripe_setting: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_stripe'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let stripe_config: crate::models::PaymentStripeSettings =
            serde_json::from_str(&stripe_setting.unwrap_or_default())
                .map_err(|_| AppError::BadRequest("Stripe 未配置".to_string()))?;

        if !stripe_config.enabled {
            return Err(AppError::BadRequest("Stripe 支付暂未开启".to_string()));
        }

        let success_url = format!("{frontend_base_url}{return_path}?payment=success");
        let cancel_url = format!("{frontend_base_url}{return_path}?payment=cancelled");

        let currency = quote.currency.to_lowercase();

        let stripe_client = StripeClient::new(stripe_config);
        tracing::info!("[支付] Stripe Checkout Session 创建中, 货币: {}", currency);
        let (session_url, session_id) = match stripe_client
            .create_checkout_session(
                &out_trade_no,
                quote.amount,
                &currency,
                &pay_subject,
                &success_url,
                &cancel_url,
            )
            .await
        {
            Ok(res) => {
                failover::record_channel_success(&state, &payload.payment_method).await;
                res
            }
            Err(e) => {
                let err_msg = e.to_string();
                failover::record_channel_failure(
                    &state,
                    &claims.sub,
                    &payload.payment_method,
                    &out_trade_no,
                    &amount_display,
                    &err_msg,
                )
                .await;
                return Err(AppError::UpstreamError(err_msg));
            }
        };
        tracing::info!("[支付] Stripe session_id: {}", session_id);
        payment_url = session_url;
        trade_no = Some(session_id);
    } else if matches!(payload.payment_method.as_str(), "anyway" | "infini") {
        let return_url = format!("{frontend_base_url}{return_path}");
        // 两个托管渠道均只接受 HTTPS 回跳，否则买家停留在渠道收据页。
        let https = return_url.starts_with("https://");
        let success_url = https.then(|| format!("{return_url}?payment=success"));
        let cancel_url = https.then(|| format!("{return_url}?payment=cancelled"));
        let checkout = if payload.payment_method == "infini" {
            let config: crate::models::PaymentInfiniSettings =
                crate::api::settings::get_setting(&state, "payment_infini", Default::default()).await?;
            if !config.enabled {
                return Err(AppError::BadRequest("Infini 支付暂未开启".to_string()));
            }
            config.create_checkout(
                request_id, &out_trade_no, &format!("{:.2}", quote.amount), &quote.currency, &pay_subject,
                success_url.as_deref().zip(cancel_url.as_deref()),
            )
            .await
            .map(|checkout| (checkout.order_id, checkout.checkout_url))
        } else {
            let config: Option<crate::models::PaymentAnywaySettings> =
                crate::api::settings::get_setting(&state, "payment_anyway", None).await?;
            let config = config.ok_or_else(|| AppError::BadRequest("Anyway 支付未配置".to_string()))?;
            if !config.enabled {
                return Err(AppError::BadRequest("Anyway 支付暂未开启".to_string()));
            }
            AnywayClient::new(config)
                .create_checkout_session(
                    &out_trade_no, amount_to_fen(quote.amount), &quote.currency, &pay_subject,
                    success_url.as_deref(), cancel_url.as_deref(),
                )
                .await.map(|session| (session.id, session.url.unwrap_or_default()))
        };
        match checkout {
            Ok((id, url)) => {
                failover::record_channel_success(&state, &payload.payment_method).await;
                tracing::info!("[支付] {} checkout: {}", payload.payment_method, id);
                trade_no = Some(id);
                payment_url = url;
            }
            Err(e) => {
                let err_msg = e.to_string();
                failover::record_channel_failure(
                    &state, &claims.sub, &payload.payment_method, &out_trade_no, &amount_display, &err_msg,
                ).await;
                return Err(AppError::UpstreamError(err_msg));
            }
        }
    } else if payload.payment_method == "antom" {
        let antom_setting: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_antom'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let antom_config: crate::models::PaymentAntomSettings =
            serde_json::from_str(&antom_setting.unwrap_or_default())
                .map_err(|_| AppError::BadRequest("Antom 支付未配置".to_string()))?;

        if !antom_config.enabled {
            return Err(AppError::BadRequest("Antom 支付暂未开启".to_string()));
        }

        let antom_method = payload
            .antom_method
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::BadRequest("请选择 Antom 支付方式".to_string()))?;
        if !antom_method
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || antom_method.len() > 64
        {
            return Err(AppError::BadRequest("Antom 支付方式无效".to_string()));
        }
        let client_os = normalize_client_os(payload.client_os.as_deref().or(if payload.is_mobile.unwrap_or(false) {
            Some("android")
        } else {
            Some("web")
        }));
        let catalog = load_antom_catalog(&state).await?;
        let allowed = catalog.as_ref().map(|c| match client_os {
            "ios" => c.ios.as_slice(),
            "android" => c.android.as_slice(),
            _ => c.web.as_slice(),
        });
        let Some(picked) = allowed.and_then(|list| {
            list.iter()
                .find(|m| m.enabled && m.payment_method_type == antom_method)
        }) else {
            return Err(AppError::BadRequest("该支付方式未启用".to_string()));
        };
        // 桌面端钱包出页内码：渠道同步 60 秒失效（consult 常不返 category，缺省按钱包）
        let expiry_secs = (client_os == "web"
            && picked.category.as_deref().is_none_or(|c| matches!(c, "WALLET" | "ALIPAY_PLUS")))
        .then_some(QR_PAY_TTL_SECS);

        let notify_url = format!("{}/api/v1/finance/pay/notify/antom", base_notify_url);
        let redirect_url = format!("{frontend_base_url}{return_path}?order_no={out_trade_no}");

        let antom_client = AntomClient::new(antom_config);
        let launch = match antom_client
            .create_cashier_payment(
                &out_trade_no,
                quote.amount,
                &quote.currency,
                &pay_subject,
                &notify_url,
                &redirect_url,
                payload.is_mobile.unwrap_or(false),
                antom_method,
                payload.client_os.as_deref(),
                expiry_secs,
            )
            .await
        {
            Ok(res) => {
                failover::record_channel_success(&state, &payload.payment_method).await;
                res
            }
            Err(e) => {
                let err_msg = e.to_string();
                failover::record_channel_failure(
                    &state,
                    &claims.sub,
                    &payload.payment_method,
                    &out_trade_no,
                    &amount_display,
                    &err_msg,
                )
                .await;
                return Err(AppError::UpstreamError(err_msg));
            }
        };
        tracing::info!("[支付] Antom 下单成功: out_trade_no={}", out_trade_no);
        payment_url = launch.payment_url;
        antom_qr = launch.qr_value;
        antom_qr_image = launch.qr_image;
    } else if payload.payment_method == "hyperbc" {
        let hyperbc_setting: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_hyperbc'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let hyperbc_config: crate::models::PaymentHyperbcSettings =
            serde_json::from_str(&hyperbc_setting.unwrap_or_default())
                .map_err(|_| AppError::BadRequest("HyperBC 支付未配置".to_string()))?;

        if !hyperbc_config.enabled {
            return Err(AppError::BadRequest("HyperBC 支付暂未开启".to_string()));
        }

        let hyperbc_client = HyperbcClient::new(hyperbc_config);
        let return_url = format!("{frontend_base_url}{return_path}");

        let lang = headers
            .get("accept-language")
            .and_then(|v| v.to_str().ok())
            .map(|s| if s.starts_with("en") { "en" } else { "zh" })
            .unwrap_or("zh");

        // HyperBC 只按默认货币下单（代币按后台加密货币汇率折算），见 fx_rates::channel_capable_currencies
        let currency = quote.currency.to_lowercase();

        tracing::info!(
            "[支付] HyperBC H5 Hosted Cashier 创建中: return_url={}, currency={}, lang={}",
            return_url,
            currency,
            lang
        );

        let h5_order = match hyperbc_client
            .create_h5_order(&out_trade_no, quote.amount, &currency, &return_url, lang)
            .await
        {
            Ok(res) => {
                failover::record_channel_success(&state, &payload.payment_method).await;
                res
            }
            Err(e) => {
                let err_msg = e.to_string();
                failover::record_channel_failure(
                    &state,
                    &claims.sub,
                    &payload.payment_method,
                    &out_trade_no,
                    &amount_display,
                    &err_msg,
                )
                .await;
                return Err(AppError::UpstreamError(err_msg));
            }
        };

        payment_url = h5_order.checkout_url.clone();
        trade_no = Some(h5_order.order_no.clone());
        hyperbc_data = Some(serde_json::to_value(&h5_order).unwrap_or_default());
    } else if payload.payment_method == "allinpay_wechat"
        || payload.payment_method == "allinpay_alipay"
    {
        let allinpay_setting: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_allinpay'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let allinpay_config: crate::models::PaymentAllinpaySettings =
            serde_json::from_str(&allinpay_setting.unwrap_or_default())
                .map_err(|_| AppError::BadRequest("通联支付未配置".to_string()))?;

        if !allinpay_config.enabled {
            return Err(AppError::BadRequest("通联支付暂未开启".to_string()));
        }

        let allinpay_client = AllinpayClient::new(allinpay_config);
        let notify_url = format!("{}/api/v1/finance/pay/notify/allinpay", base_notify_url);

        allinpay_is_mobile = payload.is_mobile.unwrap_or_else(|| {
            if let Some(ua) = headers.get("user-agent").and_then(|v| v.to_str().ok()) {
                let ua_lower = ua.to_lowercase();
                ua_lower.contains("mobile")
                    || ua_lower.contains("android")
                    || ua_lower.contains("iphone")
                    || ua_lower.contains("ipad")
            } else {
                false
            }
        });

        if allinpay_is_mobile {
            // 手机H5收银台模式
            let return_url = format!("{frontend_base_url}{return_path}");
            tracing::info!("[支付] 通联 H5 收银台支付创建中, return_url={}", return_url);
            match allinpay_client
                .generate_h5_pay_url(&out_trade_no, quote.amount, &notify_url, &return_url)
            {
                Ok(url) => {
                    payment_url = url;
                    failover::spawn_redirect_channel_probe(
                        Arc::clone(&state),
                        claims.sub.clone(),
                        payload.payment_method.clone(),
                        out_trade_no.clone(),
                        amount_display.clone(),
                    );
                }
                Err(e) => {
                    let err_msg = e.to_string();
                    failover::record_channel_failure(
                        &state,
                        &claims.sub,
                        &payload.payment_method,
                        &out_trade_no,
                        &amount_display,
                        &err_msg,
                    )
                    .await;
                    return Err(AppError::UpstreamError(err_msg));
                }
            }
        } else {
            // PC端扫码支付模式 (微信/支付宝二维码)
            let paytype = if payload.payment_method == "allinpay_wechat" {
                "W01"
            } else {
                "A01"
            };
            tracing::info!(
                "[支付] 通联 PC 扫码支付创建中, 方式: {}, paytype: {}",
                payload.payment_method,
                paytype
            );
            match allinpay_client
                .create_scan_pay(
                    &out_trade_no,
                    quote.amount,
                    &pay_subject,
                    &notify_url,
                    paytype,
                )
                .await
            {
                Ok(url) => {
                    payment_url = url;
                    failover::record_channel_success(&state, &payload.payment_method).await;
                }
                Err(e) => {
                    let err_msg = e.to_string();
                    failover::record_channel_failure(
                        &state,
                        &claims.sub,
                        &payload.payment_method,
                        &out_trade_no,
                        &amount_display,
                        &err_msg,
                    )
                    .await;
                    return Err(AppError::UpstreamError(err_msg));
                }
            }
        }
    } else if payload.payment_method == "lakala"
        || payload.payment_method.starts_with("lakala_")
    {
        let lakala_setting: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_lakala'"),
        )
        .fetch_optional(&state.db.pool)
        .await?;
        let lakala_config: crate::models::PaymentLakalaSettings =
            serde_json::from_str(&lakala_setting.unwrap_or_default())
                .map_err(|_| AppError::BadRequest("拉卡拉支付未配置".to_string()))?;

        if !lakala_config.enabled {
            return Err(AppError::BadRequest("拉卡拉支付暂未开启".to_string()));
        }

        let lakala_client = LakalaClient::new(lakala_config);
        let notify_url = format!("{}/api/v1/finance/pay/notify/lakala", base_notify_url);

        tracing::info!(
            "[支付] 拉卡拉 PC 扫码支付预下单创建中, 方式: {}, out_trade_no: {}",
            payload.payment_method,
            out_trade_no
        );
        let lakala_expire_secs = if payload.is_mobile.unwrap_or(false) {
            7_200
        } else {
            QR_PAY_TTL_SECS
        };
        match lakala_client
            .create_preorder(
                &out_trade_no,
                quote.amount,
                &pay_subject,
                &notify_url,
                Some(payload.payment_method.as_str()),
                lakala_expire_secs,
            )
            .await
        {
            Ok(url) => {
                payment_url = url;
                failover::record_channel_success(&state, &payload.payment_method).await;
            }
            Err(e) => {
                let err_msg = e.to_string();
                failover::record_channel_failure(
                    &state,
                    &claims.sub,
                    &payload.payment_method,
                    &out_trade_no,
                    &amount_display,
                    &err_msg,
                )
                .await;
                return Err(AppError::UpstreamError(err_msg));
            }
        }
    } else {
        return Err(AppError::BadRequest("不支持的支付方式".to_string()));
    }

    // 保存待支付订单记录 (仅用于微信/支付宝/Stripe/HyperBC 等传统支付方式)
    // 数据库写入操作字段说明：
    // - out_trade_no: 系统内唯一交易流水号，格式 T年月日时分秒R随机字符串
    // - user_id: 关联充值发起者的用户主键ID
    // - payment_method: 支付通道类型 (可选值: wechat, alipay, stripe, anyway, hyperbc, allinpay_wechat, allinpay_alipay)
    // - amount: 充值金额，对应本系统的法币余额数量
    // - status: 订单处理进度状态，初始化设定为 'pending'
    // - created_at: 订单的创建时间（TIMESTAMPTZ，由数据库 CURRENT_TIMESTAMP 写入）
    // - pay_currency / pay_amount / fx_rate: 渠道收款币种、应收金额与下单汇率，回调按此核验实收
    // - fee_amount: 渠道手续费（默认货币），已计入 pay_amount，不入余额；财务列表按订单单列展示
    let on_screen_qr = match payload.payment_method.as_str() {
        "wechat" => true,
        "lakala" => !payload.is_mobile.unwrap_or(false),
        method if method.starts_with("lakala_") => !payload.is_mobile.unwrap_or(false),
        "allinpay_wechat" | "allinpay_alipay" => !allinpay_is_mobile,
        "antom" => antom_qr.is_some() || antom_qr_image.is_some(),
        _ => false,
    };
    let qr_expires_in = on_screen_qr.then_some(QR_PAY_TTL_SECS);
    let qr_expires_at = qr_expires_in
        .map(|_| DbTs::from_utc(chrono::Utc::now() + chrono::Duration::seconds(QR_PAY_TTL_SECS)));
    sqlx::query(&state.db.format_query("INSERT INTO orders (out_trade_no, user_id, payment_method, amount, status, created_at, trade_no, pay_currency, pay_amount, fx_rate, fee_amount, qr_expires_at) VALUES (?, ?, ?, ?, 'pending', CURRENT_TIMESTAMP, ?, ?, ?, ?, ?, ?)"))
        .bind(&out_trade_no)
        .bind(&claims.sub)
        .bind(&payload.payment_method)
        .bind(payload.amount)
        .bind(trade_no)
        .bind(&quote.currency)
        .bind(quote.amount)
        .bind(quote.fx_rate)
        .bind(fee_amount)
        .bind(&qr_expires_at)
        .execute(&state.db.pool)
        .await?;

    if let Some(order_no) = &coupon_order_no {
        let mut tx = state.db.pool.begin().await?;
        if let Err(err) = bind_coupon_payment(&mut tx, &claims.sub, order_no, &out_trade_no, &payload.payment_method, payload.amount).await {
            tx.rollback().await?;
            sqlx::query("UPDATE orders SET status='cancelled' WHERE out_trade_no=$1 AND status='pending'")
                .bind(&out_trade_no).execute(&state.db.pool).await?;
            return Err(err)
        }
        tx.commit().await?;
    } else {
        // 普通钱包充值未支付单防刷：同一用户同一时刻仅保留最新 1 笔待支付钱包二维码，
        // 自动关闭该用户此前未支付的旧钱包订单（排除仍在待支付期的卡券关联单）；
        // 若旧单已被扫码晚到回调，complete_recharge_payment_common 会自动转为 third_party_paid 待人工核验，既防跑分自动入账又不丢单。
        sqlx::query(&state.db.format_query(
            "UPDATE orders SET \
                status = CASE WHEN qr_expires_at IS NOT NULL THEN 'expired' ELSE 'cancelled' END, \
                audit_remark = CASE WHEN qr_expires_at IS NOT NULL THEN '支付二维码已更换，旧码失效' ELSE '发起新充值订单自动关闭旧待支付单' END \
             WHERE user_id = ? AND status = 'pending' AND out_trade_no <> ? \
               AND NOT EXISTS (SELECT 1 FROM mkt_member_orders m WHERE m.payment_no = orders.out_trade_no AND m.pay_status = 'unpaid')",
        ))
        .bind(&claims.sub)
        .bind(&out_trade_no)
        .execute(&state.db.pool)
        .await?;
    }

    tracing::info!("[支付] 订单创建成功: {}, payment_url 已生成", out_trade_no);

    Ok(Json(CreateOrderResp {
        merchant_order_no: None, platform_order_no: None, antom_payment_id: None,
        out_trade_no,
        payment_url,
        hyperbc_data,
        pay_currency: quote.currency,
        pay_amount: quote.amount,
        fee_amount,
        promo_gift_amount: matched_promo_gift,
        promo_campaign_name: matched_promo_name,
        antom_qr,
        antom_qr_image,
        qr_expires_in,
    }))
}

/// 解析前端支付回跳基地址：优先 `PUBLIC_FRONTEND_URL` 环境变量；未设置时仅接受与 `base_notify_url` 同源主机、
/// 无账号密码且未发生 HTTPS->HTTP 降级的 `Origin`（兼容本地 Vite 跨端口开发，同时阻断跨站钓鱼重定向）。
fn resolve_frontend_base_url(headers: &axum::http::HeaderMap, base_notify_url: &str) -> String {
    if let Ok(env_url) = std::env::var("PUBLIC_FRONTEND_URL") {
        let trimmed = env_url.trim().trim_end_matches('/');
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    resolve_frontend_base_url_from_origin(
        headers.get("origin").and_then(|v| v.to_str().ok()),
        base_notify_url,
    )
}

fn resolve_frontend_base_url_from_origin(raw_origin: Option<&str>, base_notify_url: &str) -> String {
    let notify_host = reqwest::Url::parse(base_notify_url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()));
    if let (Some(nh), Some(origin_str)) = (notify_host.as_deref(), raw_origin) {
        if let Ok(parsed) = reqwest::Url::parse(origin_str.trim()) {
            let scheme = parsed.scheme();
            let valid_scheme = (scheme == "https" || scheme == "http")
                && !(base_notify_url.starts_with("https://") && scheme == "http");
            if valid_scheme
                && parsed.username().is_empty()
                && parsed.password().is_none()
                && parsed.host_str().is_some_and(|oh| oh.eq_ignore_ascii_case(nh))
            {
                return parsed.origin().ascii_serialization();
            }
        }
    }
    base_notify_url.trim_end_matches('/').to_string()
}

/// 订单金额转最小货币单位（分），与下单时各渠道 `round(amount * 100)` 口径一致
pub(super) fn amount_to_fen(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
}

/// 解析渠道回传的「元」字符串金额（如支付宝 total_amount = "10.00"）为分
pub(super) fn parse_yuan_to_fen(raw: &str) -> Option<i64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(amount_to_fen)
}

/// 解析渠道回传的「分」字段（支持 JSON 整数、字符串分、字符串元或浮点数）
pub(super) fn parse_flexible_fen(val: &serde_json::Value) -> Option<i64> {
    if let Some(n) = val.as_i64() {
        Some(n)
    } else if let Some(s) = val.as_str() {
        s.trim().parse::<i64>().ok().or_else(|| parse_yuan_to_fen(s))
    } else {
        val.as_f64().map(|f| f.round() as i64)
    }
}

/// 回调中的商户标识是否等于本站配置；配置为空一律视为不匹配
fn merchant_id_matches(expected: &str, actual: Option<&str>) -> bool {
    let expected = expected.trim();
    !expected.is_empty() && actual.map(str::trim) == Some(expected)
}

/// 入账前业务核验。验签只证明报文来自支付平台，不证明这笔钱付给本商户、金额相符：
/// 必须同时满足 订单渠道一致 ∧ 商户标识一致 ∧ 渠道实收（分）== 订单金额（分），否则拒绝入账。
/// 防御场景：攻击者用自有商户号对本站待支付订单号发起小额真实支付，平台回调签名合法。
fn settlement_verified(
    tag: &str,
    out_trade_no: &str,
    order_amount: f64,
    channel_matches: bool,
    merchant_matches: bool,
    paid_fen: Option<i64>,
) -> bool {
    let expected_fen = amount_to_fen(order_amount);
    let ok = channel_matches && merchant_matches && paid_fen == Some(expected_fen);
    if !ok {
        tracing::warn!(
            "[{}] 入账核验未通过，拒绝入账: out_trade_no={}, 渠道一致={}, 商户一致={}, 实收(分)={:?}, 应收(分)={}",
            tag,
            out_trade_no,
            channel_matches,
            merchant_matches,
            paid_fen,
            expected_fen
        );
    }
    ok
}

/// Anyway 入账核验，入参必须是用本站 API Key 回查到的订单。
/// 回调签名用的是全平台共用的公钥，其它商户也能签出指向本站单号的合法报文，签名本身不能作为入账依据。
fn anyway_settlement_verified(order: &Order, remote: &AnywayOrder) -> bool {
    let settled = remote.is_paid()
        && remote.refunded != Some(true)
        && remote.disputed != Some(true)
        && order
            .pay_currency
            .as_deref()
            .is_some_and(|c| c.eq_ignore_ascii_case(remote.currency.trim()));
    if !settled {
        tracing::warn!(
            "[Anyway] 入账核验未通过，拒绝入账: out_trade_no={}, 状态={}, 退款={:?}, 拒付={:?}, 币种={}(需{:?})",
            order.out_trade_no,
            remote.status,
            remote.refunded,
            remote.disputed,
            remote.currency,
            order.pay_currency
        );
        return false;
    }
    let bound = order
        .trade_no
        .as_deref()
        .is_some_and(|session| merchant_id_matches(session, remote.checkout_session_id.as_deref()))
        && merchant_id_matches(&order.out_trade_no, remote.merchant_reference.as_deref());
    settlement_verified(
        "Anyway",
        &order.out_trade_no,
        order.expected_pay_amount(),
        order.payment_method == "anyway",
        bound,
        remote.amount_cents,
    )
}

/// 在线支付入账流水，并在邀请人等级为「按充值发放」时记佣。与订单 pending→paid 同事务。
async fn insert_paid_recharge_record(
    db: &crate::db::Database,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    amount: f64,
    recharge_type: &str,
    order_no: &str,
    remark: &str,
) -> Result<(), sqlx::Error> {
    let recharge_id: i64 = sqlx::query_scalar(&db.format_query(
        "INSERT INTO recharge_records (user_id, amount, recharge_type, remark, wallet_type, order_no) VALUES (?, ?, ?, ?, 'system', ?) RETURNING id",
    ))
    .bind(user_id)
    .bind(amount)
    .bind(recharge_type)
    .bind(remark)
    .bind(order_no)
    .fetch_one(&mut **tx)
    .await?;
    crate::services::affiliate::award_recharge_commission(db, tx, user_id, recharge_id, amount)
        .await
        .map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
    Ok(())
}

/// 根据单笔充值金额、累计充值金额、当前永久用户等级、系统默认等级、允许升级的原等级列表与有效阶梯规则，
/// 解析本次充值应直升到的目标阶梯规则（支持「一次性充值 single」与「充值满 cumulative」混合配置；
/// 优先按目标等级折扣优劣排序，同折扣按门槛排序，严格防降级）。
#[allow(clippy::too_many_arguments)]
fn resolve_recharge_upgrade_target<'a>(
    single_amount: f64,
    cumulative_amount: f64,
    fallback_basis: &str,
    current_group: &str,
    default_group_key: &str,
    allowed_groups: &[String],
    valid_rules: &'a [crate::models::RechargeUpgradeRule],
    level_discounts: &std::collections::HashMap<String, f64>,
) -> Option<&'a crate::models::RechargeUpgradeRule> {
    if !single_amount.is_finite() || single_amount <= 0.0 || valid_rules.is_empty() {
        return None;
    }
    let cum_amt = if cumulative_amount.is_finite() {
        cumulative_amount.max(single_amount)
    } else {
        single_amount
    };
    let discount_of = |key: &str| -> f64 {
        level_discounts
            .get(key.trim())
            .copied()
            .filter(|d| d.is_finite() && *d > 0.0)
            .unwrap_or(1.0)
    };

    // 匹配达到门槛的最高等级规则：先比等级折扣（越小越优），同折扣比门槛金额（越高越优，同额取后者）
    let mut matched: Option<&crate::models::RechargeUpgradeRule> = None;
    for rule in valid_rules {
        if !rule.min_amount.is_finite()
            || rule.min_amount <= 0.0
            || rule.target_group_key.trim().is_empty()
        {
            continue;
        }
        let r_type = crate::models::effective_recharge_rule_type(rule, fallback_basis);
        let compare_amt = if r_type == "cumulative" {
            cum_amt
        } else {
            single_amount
        };
        if compare_amt + 1e-9 >= rule.min_amount {
            match matched {
                None => matched = Some(rule),
                Some(prev) => {
                    let d_new = discount_of(&rule.target_group_key);
                    let d_prev = discount_of(&prev.target_group_key);
                    if d_new + 1e-9 < d_prev
                        || ((d_new - d_prev).abs() <= 1e-9
                            && rule.min_amount + 1e-9 >= prev.min_amount)
                    {
                        matched = Some(rule);
                    }
                }
            }
        }
    }
    let matched = matched?;
    let target_key = matched.target_group_key.trim();
    let cur = current_group.trim();
    if cur == target_key {
        return None;
    }

    // 若用户当前等级本身已在充值直升阶梯目标中：
    // - 禁止从低折扣（更优）反向降级至高折扣（更差）等级
    // - 同折扣时，当前阶梯门槛 >= 本次命中门槛则禁止降级或同档横跳
    let current_ladder_max: Option<f64> = valid_rules
        .iter()
        .filter(|r| {
            r.target_group_key.trim() == cur && r.min_amount.is_finite() && r.min_amount > 0.0
        })
        .map(|r| r.min_amount)
        .fold(None, |acc, x| Some(acc.map_or(x, |a: f64| a.max(x))));

    if let Some(cur_min) = current_ladder_max {
        let d_cur = discount_of(cur);
        let d_target = discount_of(target_key);
        if d_target > d_cur + 1e-9 {
            return None;
        }
        if (d_target - d_cur).abs() <= 1e-9 && cur_min + 1e-9 >= matched.min_amount {
            return None;
        }
        return Some(matched);
    }

    // 检查当前等级是否在允许被升级的范围内（默认注册等级、已失效孤儿等级、或显式勾选的原等级）
    let is_default_or_orphan = cur.is_empty()
        || cur == "default"
        || cur == default_group_key.trim()
        || !level_discounts.contains_key(cur);
    let is_explicitly_allowed = allowed_groups.iter().any(|g| g.trim() == cur);

    if is_default_or_orphan || is_explicitly_allowed {
        Some(matched)
    } else {
        None
    }
}

/// 在线支付充值入账后，按营销管理「充值直升用户等级」配置自动判定并执行等级直升与日志记录。
async fn try_apply_recharge_level_upgrade(
    state: &AppState,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    amount: f64,
    out_trade_no: &str,
) -> Result<(), sqlx::Error> {
    if amount <= 0.0 {
        return Ok(());
    }
    let raw_marketing: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'marketing_settings'"),
    )
    .fetch_optional(&mut **tx)
    .await?;
    let Some(raw) = raw_marketing else {
        return Ok(());
    };
    let Ok(marketing) = serde_json::from_str::<crate::models::MarketingSettings>(&raw) else {
        return Ok(());
    };
    if !marketing.enable_recharge_level_upgrade || marketing.recharge_upgrade_rules.is_empty() {
        return Ok(());
    }

    let level_rows: Vec<(String, i64, f64)> = sqlx::query_as(&state.db.format_query(
        "SELECT group_key, is_default, COALESCE(discount, 1.0)::float8 FROM user_levels",
    ))
    .fetch_all(&mut **tx)
    .await?;
    if level_rows.is_empty() {
        return Ok(());
    }

    let default_group_key = level_rows
        .iter()
        .find(|(_, is_def, _)| *is_def == 1)
        .map(|(gk, _, _)| gk.clone())
        .unwrap_or_else(|| "default".to_string());
    let level_discounts: std::collections::HashMap<String, f64> = level_rows
        .into_iter()
        .map(|(gk, _, disc)| (gk, disc))
        .collect();

    let valid_rules: Vec<crate::models::RechargeUpgradeRule> = marketing
        .recharge_upgrade_rules
        .iter()
        .filter(|r| {
            r.min_amount.is_finite()
                && r.min_amount > 0.0
                && level_discounts.contains_key(r.target_group_key.trim())
        })
        .cloned()
        .collect();
    if valid_rules.is_empty() {
        return Ok(());
    }

    let has_cumulative_rule = valid_rules.iter().any(|r| {
        crate::models::effective_recharge_rule_type(r, &marketing.recharge_upgrade_basis)
            == "cumulative"
    });
    let cumulative_amount = if has_cumulative_rule {
        let total: f64 =
            sqlx::query_scalar(&state.db.format_query(crate::models::ONLINE_RECHARGE_CUMULATIVE_SQL))
                .bind(user_id)
                .fetch_one(&mut **tx)
                .await?;
        total.max(amount)
    } else {
        amount
    };

    let current_group: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT user_group FROM users WHERE id = ? FOR UPDATE"),
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    let Some(current_group) = current_group else {
        return Ok(());
    };

    // 若用户当前正处于「卡券会员临时等级」有效期内，其真实永久底仓等级记录在 mkt_member_orders.tier_from；
    // 须以永久底仓等级参与充值直升判定，避免永久升级被吞或低阶充值误顶掉高阶付费卡券。
    let active_coupon_from: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT tier_from FROM mkt_member_orders \
         WHERE user_id = ? AND tier_applied = 1 AND tier_reverted = 0 AND tier_to = ? \
           AND (tier_starts_at IS NULL OR tier_starts_at <= CURRENT_TIMESTAMP) \
           AND (tier_expires_at IS NULL OR tier_expires_at > CURRENT_TIMESTAMP) \
         ORDER BY id DESC LIMIT 1 FOR UPDATE",
    ))
    .bind(user_id)
    .bind(&current_group)
    .fetch_optional(&mut **tx)
    .await
    .unwrap_or(None);
    let perm_group = active_coupon_from
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&current_group);

    let Some(matched) = resolve_recharge_upgrade_target(
        amount,
        cumulative_amount,
        &marketing.recharge_upgrade_basis,
        perm_group,
        &default_group_key,
        &marketing.recharge_upgrade_allowed_groups,
        &valid_rules,
        &level_discounts,
    ) else {
        return Ok(());
    };

    let target_key = matched.target_group_key.trim();
    let cur_discount = level_discounts
        .get(current_group.trim())
        .copied()
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or(1.0);
    let target_discount = level_discounts
        .get(target_key)
        .copied()
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or(1.0);
    // 正在享受等效或更优折扣的临时卡券时，保留当前卡券等级至到期，只将永久回退锚点升级为 target_key
    let keep_active_coupon_tier = active_coupon_from.is_some()
        && current_group.trim() != target_key
        && target_discount + 1e-9 >= cur_discount;

    if !keep_active_coupon_tier && current_group.trim() != target_key {
        sqlx::query(
            &state
                .db
                .format_query("UPDATE users SET user_group = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"),
        )
        .bind(target_key)
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    }

    // 同步更新未到期的临时/待生效卡券回退锚点为新永久等级，防止卡券到期把充值永久等级误回退回旧等级
    let _ = sqlx::query(&state.db.format_query(
        "UPDATE mkt_member_orders SET tier_from = ? \
         WHERE user_id = ? AND tier_applied = 1 AND tier_reverted = 0 AND tier_from = ?",
    ))
    .bind(target_key)
    .bind(user_id)
    .bind(perm_group)
    .execute(&mut **tx)
    .await;

    let is_matched_cumulative =
        crate::models::effective_recharge_rule_type(matched, &marketing.recharge_upgrade_basis)
            == "cumulative";
    let mut remark = if is_matched_cumulative {
        format!(
            "充值满 {:.2}（累计充值 {:.2}，本次充值 {:.2}）直升，单号 {}",
            matched.min_amount, cumulative_amount, amount, out_trade_no
        )
    } else {
        format!(
            "一次性充值 {:.2}（达标门槛 {:.2}）直升，单号 {}",
            amount, matched.min_amount, out_trade_no
        )
    };
    if keep_active_coupon_tier {
        remark.push_str("（当前卡券临时等级保留，到期后自动衔接新等级）");
    }

    crate::api::users::record_user_level_log_tx(
        &state.db,
        tx,
        user_id,
        perm_group,
        target_key,
        "系统自动",
        "",
        "recharge",
        &remark,
    )
    .await?;

    Ok(())
}

/// 在线支付充值入账后，按「支付设置 -> 营销活动」配置自动判定并核发赠送金至用户 `gift_balance`。
async fn try_apply_recharge_promotion_gift(
    state: &AppState,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    amount: f64,
    payment_method: &str,
    out_trade_no: &str,
) -> Result<(), sqlx::Error> {
    if !amount.is_finite() || amount <= 0.0 {
        return Ok(());
    }
    let raw_promo: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'recharge_promotions'"),
    )
    .fetch_optional(&mut **tx)
    .await?;
    let Some(raw) = raw_promo else {
        return Ok(());
    };
    let Ok(promo_settings) =
        serde_json::from_str::<crate::models::RechargePromotionSettings>(&raw)
    else {
        return Ok(());
    };
    if promo_settings.campaigns.is_empty() {
        return Ok(());
    }

    // 以订单创建时间为准判定活动有效期，避免用户在活动结束前下单付款、因回调延迟或次日核单而漏发
    let order_created_at: Option<DbTs> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT created_at FROM orders WHERE out_trade_no = ?"),
    )
    .bind(out_trade_no)
    .fetch_optional(&mut **tx)
    .await?;
    let order_time = order_created_at
        .as_ref()
        .and_then(DbTs::to_utc)
        .unwrap_or_else(chrono::Utc::now);

    let mut candidates: Vec<(&crate::models::RechargePromoCampaign, f64)> = promo_settings
        .campaigns
        .iter()
        .filter(|c| c.enabled && c.is_active_at(order_time) && c.channel_matches(payment_method))
        .filter_map(|c| {
            let gift = c.match_tier_gift(amount)?;
            if gift > 0.0 {
                Some((c, gift))
            } else {
                None
            }
        })
        .collect();

    if candidates.is_empty() {
        return Ok(());
    }

    // 多活动同时满足时，按可获赠送金从高到低唯一最优命中，严禁叠加重复发放
    candidates.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // 锁定用户行，串行化同一用户的并发支付回调，防止高并发击穿每人限次
    let _ = sqlx::query_scalar::<_, String>(
        &state
            .db
            .format_query("SELECT id FROM users WHERE id = ? FOR UPDATE"),
    )
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;

    // 单笔充值订单幂等防重校验
    let order_marker = format!("%(关联充值: {}, 活动ID: %", out_trade_no);
    let already_granted: i64 = sqlx::query_scalar(
        &state.db.format_query(
            "SELECT COUNT(*)::bigint FROM recharge_records \
             WHERE user_id = ? AND wallet_type = 'gift' AND remark LIKE ?",
        ),
    )
    .bind(user_id)
    .bind(&order_marker)
    .fetch_one(&mut **tx)
    .await?;
    if already_granted > 0 {
        return Ok(());
    }

    let mut chosen: Option<(&crate::models::RechargePromoCampaign, f64)> = None;
    for (campaign, gift_amount) in candidates {
        let limit_type = campaign.limit_type.trim();
        let max_times = campaign.max_times_per_user.max(1);
        let campaign_marker = format!("%, 活动ID: {})", campaign.id.trim());

        if limit_type == "per_user_total" {
            let used: i64 = sqlx::query_scalar(
                &state.db.format_query(
                    "SELECT COUNT(*)::bigint FROM recharge_records \
                     WHERE user_id = ? AND wallet_type = 'gift' AND remark LIKE ?",
                ),
            )
            .bind(user_id)
            .bind(&campaign_marker)
            .fetch_one(&mut **tx)
            .await?;
            if used >= max_times {
                continue;
            }
        } else if limit_type == "per_user_daily" {
            use chrono::{FixedOffset, TimeZone, Utc};
            let tz = FixedOffset::east_opt(8 * 3600)
                .unwrap_or_else(|| FixedOffset::east_opt(0).unwrap());
            let now_local = Utc::now().with_timezone(&tz);
            let day_start_utc = now_local
                .date_naive()
                .and_hms_opt(0, 0, 0)
                .and_then(|naive| tz.from_local_datetime(&naive).single())
                .map(|dt| dt.with_timezone(&Utc))
                .unwrap_or_else(Utc::now);
            let day_start_ts = DbTs::from_utc(day_start_utc);

            let used_today: i64 = sqlx::query_scalar(
                &state.db.format_query(
                    "SELECT COUNT(*)::bigint FROM recharge_records \
                     WHERE user_id = ? AND wallet_type = 'gift' AND remark LIKE ? AND created_at >= ?",
                ),
            )
            .bind(user_id)
            .bind(&campaign_marker)
            .bind(&day_start_ts)
            .fetch_one(&mut **tx)
            .await?;
            if used_today >= max_times {
                continue;
            }
        }

        chosen = Some((campaign, gift_amount));
        break;
    }

    let Some((campaign, gift_amount)) = chosen else {
        return Ok(());
    };

    let now = DbTs::now();
    sqlx::query(
        &state
            .db
            .format_query("UPDATE users SET gift_balance = gift_balance + ?, updated_at = ? WHERE id = ?"),
    )
    .bind(gift_amount)
    .bind(&now)
    .bind(user_id)
    .execute(&mut **tx)
    .await?;

    let gift_order_no = crate::api::plugins::finance::generate_gift_order_no();
    if payment_method == "artsapi_pay" {
        sqlx::query("UPDATE orders SET arts_gift=$2,arts_gift_order_no=$3 WHERE out_trade_no=$1")
            .bind(out_trade_no).bind(gift_amount).bind(&gift_order_no).execute(&mut **tx).await?;
    }
    let remark = format!(
        "充值活动赠送: {} (关联充值: {}, 活动ID: {})",
        campaign.name.trim(),
        out_trade_no,
        campaign.id.trim()
    );
    sqlx::query(
        &state.db.format_query(
            "INSERT INTO recharge_records (user_id, amount, recharge_type, remark, operator, wallet_type, order_no) \
             VALUES (?, ?, 'gift', ?, '系统活动', 'gift', ?)",
        ),
    )
    .bind(user_id)
    .bind(gift_amount)
    .bind(&remark)
    .bind(&gift_order_no)
    .execute(&mut **tx)
    .await?;

    tracing::info!(
        "[充值营销活动] 🎁 订单 {} 命中活动「{}」({})，赠送 {:.2} 入赠送金钱包 (赠送单号: {})",
        out_trade_no,
        campaign.name,
        campaign.id,
        gift_amount,
        gift_order_no
    );

    Ok(())
}

/// 先锁旧渠道单，再更新卡券，与支付回调使用相同的锁顺序。换单、原价和余额预留在同一事务核对。
pub(super) async fn bind_coupon_payment(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>, user: &str, coupon: &str, payment: &str,
    method: &str, due: f64,
) -> AppResult<()> {
    let previous: String = sqlx::query_scalar("SELECT COALESCE(payment_no,'') FROM mkt_member_orders WHERE order_no=$1 AND user_id=$2 AND pay_status='unpaid'")
        .bind(coupon).bind(user).fetch_optional(&mut **tx).await?
        .ok_or_else(|| AppError::Conflict("卡券订单已结束".into()))?;
    if !previous.is_empty() && previous != payment {
        sqlx::query("UPDATE orders SET status='cancelled',audit_remark='卡券订单切换支付单自动关闭' WHERE out_trade_no=$1 AND status='pending'")
            .bind(&previous).execute(&mut **tx).await?;
    }
    let bound = sqlx::query("UPDATE mkt_member_orders SET payment_no=$3,pay_method=$4 WHERE order_no=$1 AND user_id=$2
        AND pay_status='unpaid' AND COALESCE(payment_no,'')=$5 AND (pay_expires_at IS NULL OR pay_expires_at>now())
        AND round((price_paid-balance_hold)::numeric,6)=round($6::float8::numeric,6)")
        .bind(coupon).bind(user).bind(payment).bind(method).bind(previous).bind(due).execute(&mut **tx).await?;
    if bound.rows_affected() != 1 { return Err(AppError::Conflict("卡券订单或待付金额已变更，请刷新后重试".into())) }
    Ok(())
}

/// 渠道款入账：统一先充值到用户系统钱包并写入正向充值记录（用户端与管理端充值记录均可见）；
/// 若该渠道单关联了未付款的营销卡券订单且金额匹配，再在同一事务内统一按余额支付扣款发卡；
/// 若卡券订单已取消/已支付/售罄/限购或余额不足，则充值款安全保留在用户系统钱包中。
async fn credit_paid_order(
    state: &Arc<AppState>,
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: &str,
    amount: f64,
    payment_method: &str,
    out_trade_no: &str,
    coupon_origin: bool,
) -> Result<(), sqlx::Error> {
    // 1. 先行锁定用户行并充值到用户系统钱包，保证先入账后扣款的锁序一致（orders -> users -> mkt_member_orders）
    let now = DbTs::now();
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_variables))]
    let user_rows = sqlx::query(
        &state
            .db
            .format_query("UPDATE users SET balance = balance + ?, updated_at = ? WHERE id = ?"),
    )
    .bind(amount)
    .bind(&now)
    .bind(user_id)
    .execute(&mut **tx)
    .await?
    .rows_affected();

    #[cfg(feature = "commercial_plugins")]
    let locked_coupon = crate::api::plugins::marketing_membership::lock_coupon_order_for_payment(
        state.as_ref(),
        tx,
        user_id,
        out_trade_no,
    )
    .await?;
    #[cfg(feature = "commercial_plugins")]
    let coupon_remark = locked_coupon.as_ref().map(|c| c.recharge_remark.as_str());
    #[cfg(not(feature = "commercial_plugins"))]
    let coupon_remark: Option<&str> = None;

    let is_coupon_order = coupon_origin || coupon_remark.is_some();

    // 2. 写入系统钱包正向充值记录并按需发放充值返佣（在用户端与管理端充值记录中均可清晰展示）
    insert_paid_recharge_record(
        &state.db,
        tx,
        user_id,
        amount,
        payment_method,
        out_trade_no,
        coupon_remark.unwrap_or(""),
    )
    .await?;

    // 3. 若关联未付款的营销卡券订单，在同一事务内以余额支付完成全额扣款并发卡
    #[cfg(feature = "commercial_plugins")]
    if user_rows > 0 {
        if let Some(coupon) = locked_coupon {
            if crate::api::plugins::marketing_membership::fulfill_locked_coupon_payment(
                state.as_ref(),
                tx,
                user_id,
                amount,
                coupon,
            )
            .await?
            {
                tracing::info!(
                    "[支付] 订单 {} 已先充值入系统钱包并完成营销卡券余额扣款发卡",
                    out_trade_no
                );
            }
        }
    }

    // 4. 在线充值阶梯直升用户等级（置于卡券发卡之后，兼容临时卡券等级回退锚点 tier_from 的联动抬升）
    try_apply_recharge_level_upgrade(state.as_ref(), tx, user_id, amount, out_trade_no).await?;

    // 5. 仅纯钱包充值参与充值满赠活动，避免营销卡券购买叠加套取充值赠金
    if !is_coupon_order {
        try_apply_recharge_promotion_gift(
            state.as_ref(),
            tx,
            user_id,
            amount,
            payment_method,
            out_trade_no,
        )
        .await?;
    }
    Ok(())
}

/// 异步或同步查单/回调后写入订单渠道原始详情 JSON 缓存
pub(crate) async fn save_order_channel_detail(
    state: &AppState,
    out_trade_no: &str,
    detail_json: &str,
) {
    let trimmed = detail_json.trim();
    if trimmed.is_empty() {
        return;
    }
    let _ = sqlx::query(
        &state
            .db
            .format_query("UPDATE orders SET channel_detail_json = ? WHERE out_trade_no = ?"),
    )
    .bind(trimmed)
    .bind(out_trade_no)
    .execute(&state.db.pool)
    .await;
}

/// 入账更新订单时的手续费赋值片段，2 个占位符均绑定入账金额
const SETTLED_FEE_SQL: &str = "fee_amount = CASE WHEN ? < amount THEN ROUND((fee_amount * ? / amount)::numeric, 2)::float8 ELSE fee_amount END";

/// 通用的充值入账核心逻辑，集成更新订单状态、加用户余额、记录明细三合一事务。
/// 利用数据库行锁提供强幂等防护：自动回调允许 `status = 'pending'` 以及未经人工审计且非关单晚到的 `third_party_paid` 自动入账；
/// 管理员人工确认入账（`audited_by.is_some()`）允许从 `pending` 或 `third_party_paid` 入账。
pub(crate) async fn complete_recharge_payment_common(
    state: &Arc<AppState>,
    out_trade_no: &str,
    amount: f64,
    user_id: &str,
    payment_method: &str,
    channel_name_zh: &str,
    trade_no: Option<&str>,
    audited_by: Option<&str>,
    audit_remark: Option<&str>,
) -> AppResult<bool> {
    // 开启数据库事务进行余额入账与记录插入
    let mut tx = state
        .db
        .pool
        .begin()
        .await
        .map_err(|e| AppError::Internal(format!("启动事务失败: {:?}", e)))?;
    let now = DbTs::now();
    let clean_trade_no = trade_no.map(str::trim).filter(|s| !s.is_empty());
    let clean_remark = audit_remark.map(str::trim).filter(|s| !s.is_empty());

    // 1. 更新订单表 orders，状态变更为 paid
    // 管理员人工确认入账（audited_by 非空）允许从 pending 或 third_party_paid 入账；
    // 渠道自动官方回调（audited_by 为 None）允许 pending，或未经人工审计且非关单晚到的 third_party_paid（如对账任务先行标记后官方补投回调，自动闭环入账加款，杜绝人工卡单；关单后晚到单仍锁定待人工复核）；
    // 少付折算（入账 < 原单金额，如 HyperBC）时手续费按 入账/原单 同比例缩减，财务看到的是实收手续费；
    // SET 右侧的 amount 是更新前的原单金额
    let qr_cutoff = DbTs::from_utc(chrono::Utc::now() - chrono::Duration::seconds(QR_PAY_GRACE_SECS));
    let status_cond = if audited_by.is_some() {
        "status IN ('pending', 'third_party_paid')"
    } else {
        "((status = 'pending' AND (qr_expires_at IS NULL OR qr_expires_at >= ?)) OR (status = 'third_party_paid' AND COALESCE(audited_by, '') = '' AND COALESCE(audit_remark, '') NOT LIKE '%关单后收到渠道付款回调%'))"
    };
    let settle_sql = state.db.format_query(&format!(
        "UPDATE orders SET status = 'paid', amount = ?, {SETTLED_FEE_SQL}, \
         trade_no = COALESCE(?, trade_no), paid_at = COALESCE(paid_at, ?), \
         audited_by = COALESCE(?, audited_by), \
         audit_remark = CASE WHEN audit_remark LIKE '卡券订单%' AND ?::text IS NOT NULL THEN audit_remark || ' | ' || ?::text ELSE COALESCE(?::text, NULLIF(audit_remark, ''), '') END \
         WHERE out_trade_no = ? AND {status_cond} \
         RETURNING (arts_coupon_order_no IS NOT NULL OR COALESCE(audit_remark, '') LIKE '卡券订单%')"
    ));
    let mut settle_q = sqlx::query_scalar::<_, bool>(&settle_sql)
        .bind(amount)
        .bind(amount)
        .bind(amount)
        .bind(clean_trade_no)
        .bind(&now)
        .bind(audited_by)
        .bind(clean_remark)
        .bind(clean_remark)
        .bind(clean_remark)
        .bind(out_trade_no);
    if audited_by.is_none() {
        settle_q = settle_q.bind(&qr_cutoff);
    }
    let settled_coupon_origin: Option<bool> = settle_q
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(format!("更新订单状态失败: {:?}", e)))?;

    let Some(coupon_origin) = settled_coupon_origin else {
        if audited_by.is_none() {
            let late_note = clean_remark.map_or_else(
                || "关单后收到渠道付款回调，请核实后入账或平账".to_string(),
                |r| format!("关单后收到渠道付款回调，请核实后入账或平账（{}）", r),
            );
            let late = sqlx::query(&state.db.format_query(
                &format!(
                    "UPDATE orders SET status = 'third_party_paid', amount = ?, {SETTLED_FEE_SQL}, \
                     trade_no = COALESCE(?, trade_no), paid_at = COALESCE(paid_at, ?), \
                     audit_remark = CASE WHEN COALESCE(audit_remark, '') = '' THEN ? ELSE audit_remark || ' | ' || ? END \
                     WHERE out_trade_no = ? AND (status IN ('closed', 'cancelled', 'expired') OR (status = 'pending' AND qr_expires_at IS NOT NULL AND qr_expires_at < ?))"
                )
            ))
            .bind(amount)
            .bind(amount)
            .bind(amount)
            .bind(clean_trade_no)
            .bind(&now)
            .bind(&late_note)
            .bind(&late_note)
            .bind(out_trade_no)
            .bind(&qr_cutoff)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Internal(format!("更新晚到回调订单状态失败: {:?}", e)))?;
            if late.rows_affected() > 0 {
                tx.commit()
                    .await
                    .map_err(|e| AppError::Internal(format!("提交事务失败: {:?}", e)))?;
                tracing::warn!(
                    "[{}] ⚠️ 订单 {} 已关单但收到渠道有效付款回调(amount={:.2})，已转为 third_party_paid 待人工核实",
                    channel_name_zh,
                    out_trade_no,
                    amount
                );
                return Ok(false);
            }
        }
        tracing::info!(
            "[{}] 订单已是支付状态或已被并发处理，跳过: {}",
            channel_name_zh,
            out_trade_no
        );
        let _ = tx.rollback().await;
        return Ok(false); // 已处理，返回 false
    };

    // 2. 先充值入用户系统钱包并写充值流水；若关联营销卡券订单则同事务自动按余额扣款发卡
    credit_paid_order(
        state,
        &mut tx,
        user_id,
        amount,
        payment_method,
        out_trade_no,
        coupon_origin,
    )
    .await
    .map_err(|e| AppError::Internal(format!("入账失败: {:?}", e)))?;

    tx.commit()
        .await
        .map_err(|e| AppError::Internal(format!("提交事务失败: {:?}", e)))?;

    tracing::info!(
        "[{}] ✅ 订单 {} 充值成功，入账 {:.2} 元",
        channel_name_zh,
        out_trade_no,
        amount
    );
    // 余额回升时清除低余额提醒周期标记
    crate::services::notification::spawn_low_balance_check(Arc::clone(state), user_id.to_string());
    Ok(true) // 处理成功，返回 true
}

/// HyperBC 结算金额：只按链上实收代币 × 汇率折算，且不超过订单金额（零亏损红线）。
/// 应收含手续费（`pay_amount` > 入账金额）时按 入账/应收 比例折算，少付时手续费同比扣减，不能只付本金就全额到账。
/// 拿不到实收（payments 为空或金额无法解析）时返回 None：不自动入账，留待人工复核，
/// 杜绝「状态成功但无实收明细」的报文按订单全额入账。
fn hyperbc_settle_amount(
    actual_crypto: f64,
    exchange_rate: f64,
    order_amount: f64,
    pay_amount: f64,
) -> Option<f64> {
    if !actual_crypto.is_finite()
        || actual_crypto <= 0.0
        || !order_amount.is_finite()
        || order_amount <= 0.0
        || !pay_amount.is_finite()
    {
        return None;
    }
    let rate = if exchange_rate.is_finite() && exchange_rate > 0.0 {
        exchange_rate
    } else {
        1.0
    };
    let received = actual_crypto * rate;
    let credit = if pay_amount > order_amount {
        crate::money::round_money(received * order_amount / pay_amount)
    } else {
        received
    };
    let settled = credit.min(order_amount);
    (settled.is_finite() && settled > 0.0).then_some(settled)
}

/// 统一判定 HyperBC 订单绑定与结算资格（status=1/check_code=0 或 status=2/check_code=1001）、
/// 计算实收折算入账金额，并在少付/多付时生成审计备注。
pub(super) fn resolve_hyperbc_settlement(
    order: &Order,
    data: &crate::api::plugins::pay::payment::hyperbc::QueryOrderData,
    exchange_rate: f64,
) -> Option<(f64, Option<String>)> {
    let check_code = data.get_check_code();
    if !((data.status == 1 && check_code == 0) || (data.status == 2 && check_code == 1001)) {
        return None;
    }
    if !merchant_id_matches(&order.out_trade_no, Some(data.merchant_order_id.as_str()))
        || !merchant_id_matches(
            order.trade_no.as_deref().unwrap_or(""),
            Some(data.order_no.as_str()),
        )
    {
        tracing::warn!(
            "[HyperBC] 订单号或流水号不匹配，拒绝入账: out_trade_no={}, expected_trade_no={:?}, remote_order_no={}",
            order.out_trade_no,
            order.trade_no,
            data.order_no
        );
        return None;
    }
    let actual_crypto = data.get_actual_crypto_amount();
    let settle = crate::money::round_money(hyperbc_settle_amount(
        actual_crypto,
        exchange_rate,
        order.amount,
        order.expected_pay_amount(),
    )?);
    if data.status != 2 {
        return Some((settle, None));
    }
    let rate = if exchange_rate > 0.0 {
        exchange_rate
    } else {
        1.0
    };
    let raw_fiat = crate::money::round_money(actual_crypto * rate);
    let remark = if settle + 0.005 < order.amount {
        Some(format!(
            "HyperBC 少付折算: 原单 {:.2}, 实收 {} USDT, 入账 {:.2}",
            order.amount, actual_crypto, settle
        ))
    } else if raw_fiat > order.expected_pay_amount() + 0.005 {
        Some(format!(
            "HyperBC 多付: 原单 {:.2}, 实收 {} USDT (折算 {:.2}), 请核实差额",
            order.amount, actual_crypto, raw_fiat
        ))
    } else {
        None
    };
    Some((settle, remark))
}

/// 封装通联支付成功逻辑：更新订单、加用户余额并记录明细（利用数据库行锁与 status IN ('pending', 'third_party_paid') 确保严格的全局幂等性）
async fn complete_allinpay_payment(
    state: &Arc<AppState>,
    out_trade_no: &str,
    amount: f64,
    user_id: &str,
    payment_method: &str,
    trade_no: Option<&str>,
) -> AppResult<bool> {
    let channel_name = if payment_method == "allinpay_wechat" {
        "通联微信"
    } else {
        "通联支付宝"
    };
    complete_recharge_payment_common(
        state,
        out_trade_no,
        amount,
        user_id,
        payment_method,
        channel_name,
        trade_no,
        None,
        None,
    )
    .await
}

/// 封装拉卡拉支付成功逻辑：更新订单、加用户余额并记录明细（利用数据库行锁与 status IN ('pending', 'third_party_paid') 确保严格的全局幂等性）
async fn complete_lakala_payment(
    state: &Arc<AppState>,
    out_trade_no: &str,
    amount: f64,
    user_id: &str,
    payment_method: &str,
    trade_no: Option<&str>,
) -> AppResult<bool> {
    let channel_name = match payment_method {
        "lakala_wechat" => "拉卡拉微信",
        "lakala_alipay" => "拉卡拉支付宝",
        "lakala_unionpay" => "拉卡拉云闪付",
        "lakala_dcpay" => "拉卡拉数字人民币",
        "lakala_bestpay" => "拉卡拉翼支付",
        "lakala_unioncard" => "拉卡拉银联刷卡",
        _ => "拉卡拉支付",
    };
    complete_recharge_payment_common(
        state,
        out_trade_no,
        amount,
        user_id,
        payment_method,
        channel_name,
        trade_no,
        None,
        None,
    )
    .await
}

async fn complete_antom_payment(
    state: &Arc<AppState>,
    out_trade_no: &str,
    amount: f64,
    user_id: &str,
    payment_method: &str,
    trade_no: Option<&str>,
) -> AppResult<bool> {
    complete_recharge_payment_common(
        state,
        out_trade_no,
        amount,
        user_id,
        payment_method,
        "Antom全球支付",
        trade_no,
        None,
        None,
    )
    .await
}

#[derive(Debug, Serialize)]
pub struct OrderStatusResp {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merchant_order_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub platform_order_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub antom_payment_id: Option<String>,
    pub status: String,
    /// Antom 查单为处理中时返回，订单仍是待支付。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
}

/// 充值窗轮询时向 Antom 查单。成功且金额币种一致才入账，与回调同一条入账函数。
async fn refresh_antom_pending(state: &Arc<AppState>, order: &mut Order) -> Option<String> {
    if order.status != "pending" || order.payment_method != "antom" {
        return None;
    }
    let setting: String = sqlx::query_scalar::<_, String>(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_antom'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten()?;
    let config: crate::models::PaymentAntomSettings = serde_json::from_str(&setting).ok()?;
    if !config.enabled {
        return None;
    }
    let res = AntomClient::new(config)
        .query_payment(&order.out_trade_no)
        .await
        .ok()?;
    let st = res.payment_status.as_deref().unwrap_or("");
    if st.eq_ignore_ascii_case("PROCESSING") {
        return Some("processing".to_string());
    }
    if !st.eq_ignore_ascii_case("SUCCESS") {
        return None;
    }
    let amt = res.payment_amount.as_ref()?;
    let val_str = amt.value.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
    let remote_currency = amt.currency.as_deref().map(str::trim).filter(|s| !s.is_empty())?;
    let expected_currency = order
        .pay_currency
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("USD");
    if !remote_currency.eq_ignore_ascii_case(expected_currency) {
        return None;
    }
    let expected_val = AntomClient::to_minor_units_str(order.expected_pay_amount(), expected_currency);
    if val_str != expected_val {
        return None;
    }
    if let (Some(existing), Some(remote_id)) = (
        order.trade_no.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        res.payment_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        if !merchant_id_matches(existing, Some(remote_id)) {
            return None;
        }
    }
    if let Some(raw) = res.raw_json.as_ref() {
        if let Ok(raw_str) = serde_json::to_string(raw) {
            save_order_channel_detail(state, &order.out_trade_no, &raw_str).await;
        }
    }
    match complete_antom_payment(
        state,
        &order.out_trade_no,
        order.amount,
        &order.user_id,
        &order.payment_method,
        res.payment_id.as_deref(),
    )
    .await
    {
        Ok(true) => {
            order.status = "paid".to_string();
            None
        }
        Ok(false) => None,
        Err(e) => {
            tracing::warn!("[支付状态查询] Antom 入账失败: {:?}", e);
            None
        }
    }
}

/// 按订单号对主动向第三方支付网关查单做 3 秒原子冷却，防止高并发轮询造成出站请求放大
static PAY_STATUS_UPSTREAM_COOLDOWN: std::sync::LazyLock<
    dashmap::DashMap<String, std::time::Instant>,
> = std::sync::LazyLock::new(dashmap::DashMap::new);

fn allow_upstream_status_poll(out_trade_no: &str) -> bool {
    let now = std::time::Instant::now();
    if PAY_STATUS_UPSTREAM_COOLDOWN.len() > 8_192 {
        PAY_STATUS_UPSTREAM_COOLDOWN.retain(|_, until| *until > now);
    }
    let next_until = now + std::time::Duration::from_secs(3);
    match PAY_STATUS_UPSTREAM_COOLDOWN.entry(out_trade_no.to_string()) {
        dashmap::mapref::entry::Entry::Occupied(mut occ) => {
            if *occ.get() > now {
                false
            } else {
                occ.insert(next_until);
                true
            }
        }
        dashmap::mapref::entry::Entry::Vacant(vac) => {
            vac.insert(next_until);
            true
        }
    }
}

/// 二维码到期至宽限结束前向微信回查；已支付则入账，避免边界支付被标成失效。
async fn credit_wechat_if_paid(state: &Arc<AppState>, order: &Order) -> bool {
    let setting: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_wechat'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    let Some(setting) = setting else {
        return false;
    };
    let Ok(config) = serde_json::from_str::<crate::models::PaymentWechatSettings>(&setting) else {
        return false;
    };
    if !config.enabled {
        return false;
    }
    let mchid = config.mchid.clone();
    let appid = config.appid.clone();
    let queried = match WechatClient::new(config).query_order(&order.out_trade_no).await {
        Ok(res) => res,
        Err(e) => {
            tracing::warn!(
                "[支付状态查询] 微信二维码到期回查失败: out_trade_no={}, err={:?}",
                order.out_trade_no,
                e
            );
            return false;
        }
    };
    if queried.trade_state != "SUCCESS" {
        return false;
    }
    let paid_fen = queried
        .raw_json
        .as_ref()
        .and_then(|v| v["amount"]["total"].as_i64());
    if !settlement_verified(
        "微信二维码到期回查",
        &order.out_trade_no,
        order.expected_pay_amount(),
        true,
        merchant_id_matches(&mchid, queried.raw_json.as_ref().and_then(|v| v["mchid"].as_str()))
            && merchant_id_matches(&appid, queried.raw_json.as_ref().and_then(|v| v["appid"].as_str())),
        paid_fen,
    ) {
        return false;
    }
    match complete_recharge_payment_common(
        state,
        &order.out_trade_no,
        order.amount,
        &order.user_id,
        "wechat",
        "微信支付",
        queried.transaction_id.as_deref(),
        None,
        None,
    )
    .await
    {
        Ok(done) => done,
        Err(e) => {
            tracing::warn!(
                "[支付状态查询] 微信二维码到期回查入账失败: {:?}",
                e
            );
            false
        }
    }
}

pub async fn check_status(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    Path(out_trade_no): Path<String>,
) -> AppResult<Json<OrderStatusResp>> {
    // 轮询频控：单用户每分钟最多 30 次（前端正常 3s 一次 = 20 次/分，完全无感），防刷单态接口
    if !state
        .rate_limiter
        .check_heavy_query(&format!("pay_status:{}", claims.sub), 30)
    {
        return Err(AppError::TooManyRequests(
            "查询订单状态过于频繁，请稍后再试".to_string(),
        ));
    }

    let order: Option<Order> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ? AND user_id = ?"),
    )
    .bind(&out_trade_no)
    .bind(&claims.sub)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some(mut order) = order {
        let should_poll_upstream = order.status == "pending"
            && matches!(
                order.payment_method.as_str(),
                "antom" | "hyperbc" | "allinpay_wechat" | "allinpay_alipay" | "lakala"
            )
            || (order.status == "pending" && order.payment_method.starts_with("lakala_"));
        let allow_upstream = should_poll_upstream && allow_upstream_status_poll(&out_trade_no);
        let phase = if allow_upstream {
            refresh_antom_pending(&state, &mut order).await
        } else {
            None
        };
        // 如果订单是待支付，且支付方式是 HyperBC，我们尝试主动查询最新的支付状态以防回调延迟或在本地开发环境中丢失
        if allow_upstream && order.status == "pending" && order.payment_method == "hyperbc" {
            if let Some(ref hyperbc_order_no) = order.trade_no {
                // 读取 HyperBC 配置
                let hyperbc_setting: Option<String> = sqlx::query_scalar(
                    &state
                        .db
                        .format_query("SELECT value FROM settings WHERE key = 'payment_hyperbc'"),
                )
                .fetch_optional(&state.db.pool)
                .await?;
                if let Some(setting_str) = hyperbc_setting {
                    if let Ok(config) =
                        serde_json::from_str::<crate::models::PaymentHyperbcSettings>(&setting_str)
                    {
                        if config.enabled {
                            let hyperbc_client = HyperbcClient::new(config.clone());
                            // 事务外调用第三方 API，确保不长期锁定数据库连接与行锁
                            match hyperbc_client.query_order(hyperbc_order_no).await {
                                Ok(query_data) => {
                                    let check_code = query_data.get_check_code();
                                    let actual_crypto = query_data.get_actual_crypto_amount();
                                    tracing::debug!(
                                        "[支付状态查询] HyperBC 订单 {} 查询状态为: status={}, check_code={}, 实际到账代币={}",
                                        out_trade_no,
                                        query_data.status,
                                        check_code,
                                        actual_crypto
                                    );

                                    if let Some((settle_amount, remark)) =
                                        resolve_hyperbc_settlement(
                                            &order,
                                            &query_data,
                                            config.crypto_exchange_rate,
                                        )
                                    {
                                        match complete_recharge_payment_common(
                                            &state,
                                            &out_trade_no,
                                            settle_amount,
                                            &order.user_id,
                                            "hyperbc",
                                            "HyperBC",
                                            order.trade_no.as_deref(),
                                            None,
                                            remark.as_deref(),
                                        )
                                        .await
                                        {
                                            Ok(true) => {
                                                order.status = "paid".to_string();
                                            }
                                            Ok(false) => {}
                                            Err(e) => {
                                                tracing::warn!(
                                                    "[支付状态查询] 自动入账失败: {:?}",
                                                    e
                                                );
                                            }
                                        }
                                    } else if query_data.status == 10 {
                                        // 订单已取消
                                        let _ = sqlx::query(&state.db.format_query("UPDATE orders SET status = 'cancelled' WHERE out_trade_no = ? AND status = 'pending'"))
                                            .bind(&out_trade_no)
                                            .execute(&state.db.pool)
                                            .await;
                                        order.status = "cancelled".to_string();
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        "[支付状态查询] 主动查询 HyperBC 订单 {} 失败: {:?}",
                                        out_trade_no,
                                        e
                                    );
                                }
                            }
                        }
                    }
                }
            }
        } else if allow_upstream
            && order.status == "pending"
            && (order.payment_method == "allinpay_wechat"
                || order.payment_method == "allinpay_alipay")
        {
            // 读取通联配置并进行主动查询，防止前台关闭或回调延迟导致状态不同步
            let allinpay_setting: Option<String> = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT value FROM settings WHERE key = 'payment_allinpay'"),
            )
            .fetch_optional(&state.db.pool)
            .await?;
            if let Some(setting_str) = allinpay_setting {
                if let Ok(config) =
                    serde_json::from_str::<crate::models::PaymentAllinpaySettings>(&setting_str)
                {
                    if config.enabled {
                        let (cfg_cusid, cfg_appid) = (config.cusid.clone(), config.appid.clone());
                        let allinpay_client = AllinpayClient::new(config);
                        match allinpay_client.query_order(&order.out_trade_no).await {
                            Ok(query_data) => {
                                tracing::debug!("[支付状态查询] 通联订单 {} 查询状态为: retcode={}, trxstatus={:?}", out_trade_no, query_data.retcode, query_data.trxstatus);
                                // trxstatus 0000 交易成功，此时利用 complete_allinpay_payment 悲观锁事务安全入账
                                if query_data.retcode == "SUCCESS"
                                    && query_data.trxstatus.as_deref() == Some("0000")
                                    && settlement_verified(
                                        "支付状态查询-通联",
                                        &out_trade_no,
                                        order.expected_pay_amount(),
                                        true,
                                        merchant_id_matches(
                                            &cfg_cusid,
                                            query_data.cusid.as_deref(),
                                        ) && merchant_id_matches(
                                            &cfg_appid,
                                            query_data.appid.as_deref(),
                                        ),
                                        query_data
                                            .trxamt
                                            .as_deref()
                                            .and_then(|v| v.trim().parse::<i64>().ok()),
                                    )
                                {
                                    match complete_allinpay_payment(
                                        &state,
                                        &out_trade_no,
                                        order.amount,
                                        &order.user_id,
                                        &order.payment_method,
                                        query_data.trxid.as_deref(),
                                    )
                                    .await
                                    {
                                        Ok(true) => {
                                            order.status = "paid".to_string();
                                        }
                                        Ok(false) => {}
                                        Err(e) => {
                                            tracing::warn!(
                                                "[支付状态查询] 通联自动入账失败: {:?}",
                                                e
                                            );
                                        }
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::warn!(
                                    "[支付状态查询] 主动查询通联订单 {} 失败: {:?}",
                                    out_trade_no,
                                    e
                                );
                            }
                        }
                    }
                }
            }
        } else if allow_upstream
            && order.status == "pending"
            && (order.payment_method == "lakala"
                || order.payment_method.starts_with("lakala_"))
        {
            // 读取拉卡拉配置并进行主动查询，防止前台关闭或回调延迟导致状态不同步
            let lakala_setting: Option<String> = sqlx::query_scalar(
                &state
                    .db
                    .format_query("SELECT value FROM settings WHERE key = 'payment_lakala'"),
            )
            .fetch_optional(&state.db.pool)
            .await?;
            if let Some(setting_str) = lakala_setting {
                if let Ok(config) =
                    serde_json::from_str::<crate::models::PaymentLakalaSettings>(&setting_str)
                {
                    if config.enabled {
                        let cfg_merchant_no = config.merchant_no.clone();
                        let lakala_client = LakalaClient::new(config);
                        match lakala_client.query_order(&order.out_trade_no).await {
                            Ok(query_data) => {
                                let code = query_data.code.as_deref().unwrap_or("");
                                let is_ok_code = code == "BBS00000" || code == "000000" || code == "SUCCESS";
                                let trade_state = query_data
                                    .resp_data
                                    .as_ref()
                                    .and_then(|d| d.trade_state.as_deref())
                                    .unwrap_or("");

                                tracing::debug!(
                                    "[支付状态查询] 拉卡拉订单 {} 查询状态为: code={}, trade_state={}",
                                    out_trade_no,
                                    code,
                                    trade_state
                                );

                                if is_ok_code && trade_state == "SUCCESS" {
                                    let paid_fen = query_data
                                        .resp_data
                                        .as_ref()
                                        .and_then(|d| d.total_amount.as_ref())
                                        .and_then(parse_flexible_fen);
                                    let channel_matches = order.payment_method == "lakala"
                                        || order.payment_method.starts_with("lakala_");
                                    let merchant_matches = query_data
                                        .resp_data
                                        .as_ref()
                                        .and_then(|d| d.merchant_no.as_deref())
                                        .map_or(!cfg_merchant_no.trim().is_empty(), |m| {
                                            merchant_id_matches(&cfg_merchant_no, Some(m))
                                        });

                                    if settlement_verified(
                                        "支付状态查询-拉卡拉",
                                        &out_trade_no,
                                        order.expected_pay_amount(),
                                        channel_matches,
                                        merchant_matches,
                                        paid_fen,
                                    ) {
                                        match complete_lakala_payment(
                                            &state,
                                            &out_trade_no,
                                            order.amount,
                                            &order.user_id,
                                            &order.payment_method,
                                            query_data.resp_data.as_ref().and_then(|d| d.trade_no.as_deref()),
                                        )
                                        .await
                                        {
                                            Ok(done) => {
                                                if let Some(ref raw) = query_data.raw_json {
                                                    if let Ok(raw_str) = serde_json::to_string(raw) {
                                                        save_order_channel_detail(&state, &out_trade_no, &raw_str).await;
                                                    }
                                                }
                                                if done {
                                                    order.status = "paid".to_string();
                                                }
                                            }
                                            Err(e) => {
                                                tracing::warn!(
                                                    "[支付状态查询] 拉卡拉自动入账失败: {:?}",
                                                    e
                                                );
                                            }
                                        }
                                    }
                                } else if (trade_state == "CLOSED" || trade_state == "REVOKED")
                                    && order.qr_expires_at.is_none()
                                {
                                    if let Some(ref raw) = query_data.raw_json {
                                        if let Ok(raw_str) = serde_json::to_string(raw) {
                                            save_order_channel_detail(&state, &out_trade_no, &raw_str).await;
                                        }
                                    }
                                    let _ = sqlx::query(&state.db.format_query(
                                        "UPDATE orders SET status = 'cancelled' WHERE out_trade_no = ? AND status = 'pending'",
                                    ))
                                    .bind(&out_trade_no)
                                    .execute(&state.db.pool)
                                    .await;
                                    order.status = "cancelled".to_string();
                                }
                            }
                            Err(e) => {
                                tracing::warn!(
                                    "[支付状态查询] 主动查询拉卡拉订单 {} 失败: {:?}",
                                    out_trade_no,
                                    e
                                );
                            }
                        }
                    }
                }
            }
        }
        if order.status == "pending" {
            if let Some(deadline) = order.qr_expires_at.as_ref().and_then(DbTs::to_utc) {
                let now_utc = chrono::Utc::now();
                if now_utc >= deadline + chrono::Duration::seconds(QR_PAY_GRACE_SECS) {
                    let updated = sqlx::query(&state.db.format_query(
                        "UPDATE orders SET status = 'expired', audit_remark = '支付二维码超过60秒未支付，已失效' \
                         WHERE out_trade_no = ? AND status = 'pending'",
                    ))
                    .bind(&out_trade_no)
                    .execute(&state.db.pool)
                    .await;
                    if updated.as_ref().map(|r| r.rows_affected()).unwrap_or(0) > 0 {
                        order.status = "expired".to_string();
                    } else if let Ok(Some(status)) = sqlx::query_scalar::<_, String>(&state.db.format_query(
                        "SELECT status FROM orders WHERE out_trade_no = ?",
                    ))
                    .bind(&out_trade_no)
                    .fetch_optional(&state.db.pool)
                    .await
                    {
                        order.status = status;
                    }
                } else if now_utc >= deadline
                    && order.payment_method == "wechat"
                    && allow_upstream_status_poll(&out_trade_no)
                    && credit_wechat_if_paid(&state, &order).await
                {
                    order.status = "paid".to_string();
                }
            }
        }
        let is_arts = order.payment_method == "artsapi_pay";
        let platform_order_no = if is_arts {
            sqlx::query_scalar("SELECT platform_order_no FROM orders WHERE out_trade_no=$1")
                .bind(&order.out_trade_no).fetch_one(&state.db.pool).await?
        } else { None };
        Ok(Json(OrderStatusResp {
            merchant_order_no: is_arts.then_some(order.out_trade_no),
            platform_order_no,
            antom_payment_id: if is_arts { order.trade_no } else { None },
            status: order.status,
            phase,
        }))
    } else {
        Err(AppError::NotFound("订单不存在或无权访问".into()))
    }
}

// ================= Notifications =================

pub async fn wechat_notify(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: String,
) -> impl IntoResponse {
    use crate::models::PaymentWechatSettings;
    use axum::http::StatusCode;

    tracing::info!("[微信回调] 收到回调通知, body长度: {}", body.len());

    let resp_success = serde_json::json!({ "code": "SUCCESS", "message": "成功" });
    let resp_fail = serde_json::json!({ "code": "FAIL", "message": "失败" });

    // 1. 读取配置
    let wechat_setting: Option<String> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_wechat'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[微信回调] 读取配置失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail));
        }
    };

    let config =
        match serde_json::from_str::<PaymentWechatSettings>(&wechat_setting.unwrap_or_default()) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("[微信回调] 解析配置失败: {:?}", e);
                return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail));
            }
        };

    let (cfg_mchid, cfg_appid) = (config.mchid.clone(), config.appid.clone());
    let client = WechatClient::new(config);

    // 验证微信签名
    let signature = headers
        .get("wechatpay-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let timestamp = headers
        .get("wechatpay-timestamp")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let nonce_hdr = headers
        .get("wechatpay-nonce")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let serial = headers
        .get("wechatpay-serial")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if signature.is_empty() || timestamp.is_empty() || nonce_hdr.is_empty() || serial.is_empty() {
        tracing::warn!("[微信回调] 缺少必要的签名 Header");
        return (StatusCode::BAD_REQUEST, Json(resp_fail));
    }

    let verified = if serial.starts_with("PUB_KEY_ID_") {
        client.verify_public_key_callback(serial, timestamp, nonce_hdr, &body, signature)
    } else {
        client.fetch_platform_certs().await.and_then(|certs| {
            let Some(pub_key) = certs.get(serial) else {
                return Err(anyhow::anyhow!("找不到对应的平台证书 serial: {serial}"));
            };
            client.verify_signature(pub_key, timestamp, nonce_hdr, &body, signature)
        })
    };
    match verified {
        Ok(true) => tracing::info!("[微信回调] 签名验证成功"),
        Ok(false) => {
            tracing::warn!("[微信回调] 签名验证失败");
            return (StatusCode::BAD_REQUEST, Json(resp_fail));
        }
        Err(e) => {
            tracing::warn!("[微信回调] 签名验证失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail));
        }
    }

    // 2. 解析回调报文
    let payload: serde_json::Value = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("[微信回调] JSON解析失败: {:?}", e);
            return (StatusCode::BAD_REQUEST, Json(resp_fail));
        }
    };

    let event_type = payload["event_type"].as_str().unwrap_or("");
    tracing::info!("[微信回调] event_type: {}", event_type);

    if event_type != "TRANSACTION.SUCCESS" {
        tracing::info!("[微信回调] 非支付成功事件，忽略: {}", event_type);
        return (StatusCode::OK, Json(resp_success));
    }

    // 3. 解密资源
    let resource = &payload["resource"];
    let nonce = resource["nonce"].as_str().unwrap_or("");
    let associated_data = resource["associated_data"].as_str().unwrap_or("");
    let ciphertext = resource["ciphertext"].as_str().unwrap_or("");

    let decrypted = match client.decrypt_callback_resource(nonce, associated_data, ciphertext) {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("[微信回调] AES解密失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail));
        }
    };

    tracing::info!("[微信回调] 解密成功, 明文长度: {}", decrypted.len());

    let data: serde_json::Value = match serde_json::from_str(&decrypted) {
        Ok(d) => d,
        Err(e) => {
            tracing::warn!("[微信回调] 解密数据JSON解析失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail));
        }
    };

    let trade_state = data["trade_state"].as_str().unwrap_or("");
    let out_trade_no = data["out_trade_no"].as_str().unwrap_or("");
    let trade_no = data["transaction_id"].as_str().unwrap_or("");

    tracing::info!(
        "[微信回调] trade_state: {}, out_trade_no: {}, transaction_id: {}",
        trade_state,
        out_trade_no,
        trade_no
    );

    if trade_state != "SUCCESS" {
        tracing::info!("[微信回调] 交易状态非SUCCESS: {}", trade_state);
        return (StatusCode::OK, Json(resp_success));
    }

    // 4. 前置检查：事务外查询，避免不必要的事务开销
    let order: Option<Order> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(out_trade_no)
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or(None);

    if order.is_none() {
        tracing::warn!("[微信回调] 订单不存在: {}", out_trade_no);
        return (StatusCode::OK, Json(resp_success));
    }

    let order = order.unwrap();
    if order.status == "paid" {
        tracing::info!("[微信回调] 订单已是支付状态，幂等跳过: {}", out_trade_no);
        return (StatusCode::OK, Json(resp_success));
    }

    // 4.1 业务核验：渠道、商户号/appid、订单总额（分）必须与本站订单一致
    if !settlement_verified(
        "微信回调",
        out_trade_no,
        order.expected_pay_amount(),
        order.payment_method == "wechat",
        merchant_id_matches(&cfg_mchid, data["mchid"].as_str())
            && merchant_id_matches(&cfg_appid, data["appid"].as_str()),
        data["amount"]["total"].as_i64(),
    ) {
        return (StatusCode::BAD_REQUEST, Json(resp_fail));
    }

    // 5. 事务处理：调用公共入账逻辑（更新订单 + 充值余额 + 写充值记录，内置行锁防并发）
    match complete_recharge_payment_common(
        &state,
        out_trade_no,
        order.amount,
        &order.user_id,
        "wechat",
        "微信支付",
        Some(trade_no),
        None,
        None,
    )
    .await
    {
        Ok(_) => {
            save_order_channel_detail(&state, out_trade_no, &decrypted).await;
            (StatusCode::OK, Json(resp_success))
        }
        Err(e) => {
            tracing::warn!("[微信回调] 入账失败: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail))
        }
    }
}

pub async fn alipay_notify(State(state): State<Arc<AppState>>, body: String) -> impl IntoResponse {
    tracing::info!("[支付宝回调] 收到回调通知, body长度: {}", body.len());

    // 使用标准 form_urlencoded 解析，正确处理 %2B → + 等编码
    let params: BTreeMap<String, String> = form_urlencoded::parse(body.as_bytes())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    let sign = params.get("sign").cloned().unwrap_or_default();
    let out_trade_no = params.get("out_trade_no").cloned().unwrap_or_default();
    let trade_no = params.get("trade_no").cloned().unwrap_or_default();
    let trade_status = params.get("trade_status").cloned().unwrap_or_default();

    tracing::info!(
        "[支付宝回调] trade_status: {}, out_trade_no: {}, trade_no: {}",
        trade_status,
        out_trade_no,
        trade_no
    );

    if trade_status != "TRADE_SUCCESS" && trade_status != "TRADE_FINISHED" {
        tracing::info!("[支付宝回调] 非成功状态，忽略: {}", trade_status);
        return "success".to_string();
    }

    let alipay_setting: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_alipay'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or_default();

    let config = match serde_json::from_str::<crate::models::PaymentAlipaySettings>(
        &alipay_setting.unwrap_or_default(),
    ) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("[支付宝回调] 解析配置失败: {:?}", e);
            return "fail".to_string();
        }
    };

    let cfg_app_id = config.app_id.clone();
    let client = AlipayClient::new(config);
    match client.verify_signature(&params, &sign) {
        Ok(true) => tracing::info!("[支付宝回调] 签名验证通过"),
        Ok(false) => {
            tracing::warn!("[支付宝回调] 签名验证失败");
            return "fail".to_string();
        }
        Err(e) => {
            tracing::warn!("[支付宝回调] 签名验证异常: {:?}", e);
            return "fail".to_string();
        }
    }

    // 前置检查：事务外查询
    let order: Option<Order> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(&out_trade_no)
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or(None);

    if order.is_none() {
        tracing::warn!("[支付宝回调] 订单不存在: {}", out_trade_no);
        return "success".to_string();
    }

    let order = order.unwrap();
    if order.status == "paid" {
        tracing::info!("[支付宝回调] 订单已是支付状态，幂等跳过: {}", out_trade_no);
        return "success".to_string();
    }

    // 业务核验（支付宝官方要求验签后必做）：渠道、app_id、total_amount（分）必须与本站订单一致
    if !settlement_verified(
        "支付宝回调",
        &out_trade_no,
        order.expected_pay_amount(),
        order.payment_method == "alipay",
        merchant_id_matches(&cfg_app_id, params.get("app_id").map(String::as_str)),
        params
            .get("total_amount")
            .map(String::as_str)
            .and_then(parse_yuan_to_fen),
    ) {
        return "fail".to_string();
    }

    // 事务处理：调用公共入账逻辑（更新订单 + 充值余额 + 写充值记录，内置行锁防并发）
    match complete_recharge_payment_common(
        &state,
        &out_trade_no,
        order.amount,
        &order.user_id,
        "alipay",
        "支付宝",
        Some(&trade_no),
        None,
        None,
    )
    .await
    {
        Ok(_) => {
            let mut detail_map = params.clone();
            detail_map.remove("sign");
            detail_map.remove("sign_type");
            if let Ok(detail_str) = serde_json::to_string(&detail_map) {
                save_order_channel_detail(&state, &out_trade_no, &detail_str).await;
            }
            "success".to_string()
        }
        Err(e) => {
            tracing::warn!("[支付宝回调] 入账失败: {:?}", e);
            "fail".to_string()
        }
    }
}

pub async fn stripe_notify(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: String,
) -> impl IntoResponse {
    use axum::http::StatusCode;

    tracing::info!("[Stripe回调] 收到 Webhook 通知, body长度: {}", body.len());

    let resp_ok = (StatusCode::OK, "ok");
    let resp_fail = (StatusCode::BAD_REQUEST, "fail");

    // 1. 读取 Stripe 配置
    let stripe_setting: Option<String> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_stripe'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[Stripe回调] 读取配置失败: {:?}", e);
            return resp_fail;
        }
    };

    let config = match serde_json::from_str::<crate::models::PaymentStripeSettings>(
        &stripe_setting.unwrap_or_default(),
    ) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("[Stripe回调] 解析配置失败: {:?}", e);
            return resp_fail;
        }
    };

    // 2. 验证 Webhook 签名（必须携带签名头且校验通过，杜绝伪造）
    let sig_header = headers
        .get("stripe-signature")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let is_live_key = config.secret_key.starts_with("sk_live_");
    let client = StripeClient::new(config);

    if sig_header.is_empty()
        || !client
            .verify_webhook_signature(&body, sig_header)
            .unwrap_or(false)
    {
        tracing::warn!("[Stripe回调] 缺少签名或签名校验失败");
        return resp_fail;
    }

    // 3. 解析事件
    let event: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[Stripe回调] JSON 解析失败: {:?}", e);
            return resp_fail;
        }
    };

    let event_type = event["type"].as_str().unwrap_or("");
    tracing::info!("[Stripe回调] event type: {}", event_type);

    let session = &event["data"]["object"];
    #[cfg(feature = "commercial_plugins")]
    if matches!(event_type, "checkout.session.completed" | "checkout.session.expired" | "checkout.session.async_payment_succeeded") {
        let no = session["client_reference_id"].as_str().unwrap_or("");
        if super::merchant_pay::hosted::platform_number(no) {
            let reference = session["id"].as_str().unwrap_or("");
            return match super::merchant_pay::hosted::inquire(&state, no, Some(("stripe", reference))).await {
                Ok(()) => resp_ok,
                Err(_) => resp_fail,
            }
        }
    }
    if event_type != "checkout.session.completed" {
        tracing::info!("[Stripe回调] 非 checkout.session.completed 事件，忽略");
        return resp_ok;
    }

    let payment_status = session["payment_status"].as_str().unwrap_or("");
    let out_trade_no = session["client_reference_id"].as_str().unwrap_or("");
    let stripe_session_id = session["id"].as_str().unwrap_or("");

    tracing::info!(
        "[Stripe回调] payment_status: {}, out_trade_no: {}, session_id: {}",
        payment_status,
        out_trade_no,
        stripe_session_id
    );

    if payment_status != "paid" {
        tracing::info!("[Stripe回调] payment_status 非 paid: {}", payment_status);
        return resp_ok;
    }

    // 4. 前置检查
    let order: Option<Order> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(out_trade_no)
    .fetch_optional(&state.db.pool)
    .await
    .unwrap_or(None);

    if order.is_none() {
        tracing::warn!("[Stripe回调] 订单不存在: {}", out_trade_no);
        return resp_ok;
    }

    let order = order.unwrap();
    if order.status == "paid" {
        tracing::info!("[Stripe回调] 订单已是支付状态，幂等跳过: {}", out_trade_no);
        return resp_ok;
    }
    if order.payment_method != "stripe" {
        tracing::warn!(
            "[Stripe回调] 订单渠道不符，拒绝入账: out_trade_no={}, 订单渠道={}",
            out_trade_no,
            order.payment_method
        );
        return resp_fail;
    }

    // 5. 向 Stripe 官方 API 主动二次验单（双重安全防御：官方必须确认 paid 且订单号一致）
    if stripe_session_id.is_empty() {
        tracing::warn!("[Stripe回调] 回调中缺少 session_id");
        return resp_fail;
    }
    if let Some(ref bound_trade_no) = order.trade_no {
        if bound_trade_no != stripe_session_id {
            tracing::warn!(
                "[Stripe回调] 订单绑定的 session_id 不匹配: 原绑定={}, 当前回调={}",
                bound_trade_no,
                stripe_session_id
            );
            return resp_fail;
        }
    }
    let official = match client.get_session(stripe_session_id).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(
                "[Stripe回调] 官方 API 验单请求失败: id={}, err={:?}",
                stripe_session_id,
                e
            );
            return resp_fail;
        }
    };
    let official_status = official["payment_status"].as_str().unwrap_or("");
    let official_ref = official["client_reference_id"].as_str().unwrap_or("");
    let official_currency = official["currency"].as_str().unwrap_or("").to_lowercase();
    let official_amount = official["amount_total"].as_i64().unwrap_or(0);
    let session_livemode = official["livemode"].as_bool().unwrap_or(false);

    // 新订单按下单时落库的收款币种核验；旧订单（pay_currency 为空）沿用当前默认货币
    let expected_currency = match order.pay_currency.as_deref().map(str::trim) {
        Some(c) if !c.is_empty() => c.to_lowercase(),
        _ => crate::api::settings::get_currency_settings(&state)
            .await
            .default_currency
            .to_lowercase(),
    };
    let expected_minor = client.to_minor_units(order.expected_pay_amount(), &expected_currency);

    if official_status != "paid"
        || official_ref != out_trade_no
        || (is_live_key && !session_livemode)
        || official_currency != expected_currency
        || official_amount != expected_minor
    {
        tracing::warn!(
            "[Stripe回调] 官方验单未通过: id={}, 状态={}, 单号={}, 币种={}(需{}), 金额={}(需{}), livemode={}",
            stripe_session_id,
            official_status,
            official_ref,
            official_currency,
            expected_currency,
            official_amount,
            expected_minor,
            session_livemode
        );
        return resp_fail;
    }

    // 6. 事务处理：调用公共入账逻辑（更新订单 + 充值余额 + 写充值记录，内置行锁防并发）
    match complete_recharge_payment_common(
        &state,
        out_trade_no,
        order.amount,
        &order.user_id,
        "stripe",
        "Stripe",
        Some(stripe_session_id),
        None,
        None,
    )
    .await
    {
        Ok(_) => resp_ok,
        Err(e) => {
            tracing::warn!("[Stripe回调] 入账失败: {:?}", e);
            resp_fail
        }
    }
}

/// 商户专属 HMAC 验证原始事件，再用下单时保存的平台单号和应收快照核验。
/// 停用渠道只阻止新下单，已经付款的在途订单仍可完成结算。
pub async fn infini_notify(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> AppResult<axum::http::StatusCode> {
    use axum::http::StatusCode;
    use payment::infini::{signed_webhook, Notification};

    let config: crate::models::PaymentInfiniSettings =
        crate::api::settings::get_setting(&state, "payment_infini", Default::default()).await?;
    if !signed_webhook(&headers, &body, &config.webhook_secret) {
        return Err(AppError::AuthFailed("Infini 回调签名无效".into()));
    }
    let event = serde_json::from_slice(&body)
        .map_err(|_| AppError::BadRequest("Infini 回调格式无效".into()))?;
    let Notification::Completed(remote) = event else { return Ok(StatusCode::OK) };
    #[cfg(feature = "commercial_plugins")]
    if super::merchant_pay::hosted::platform_number(&remote.client_reference) {
        super::merchant_pay::hosted::inquire(&state, &remote.client_reference, Some(("infini", &remote.order_id))).await?;
        return Ok(StatusCode::OK)
    }
    let order: Order = sqlx::query_as(
        &state.db.format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(&remote.client_reference)
    .fetch_one(&state.db.pool)
    .await?;
    if !remote.matches_order(&order) || !remote.fully_paid() {
        return Err(AppError::BadRequest("Infini 订单或实收金额不符".into()));
    }
    complete_recharge_payment_common(
        &state, &order.out_trade_no, order.amount, &order.user_id,
        "infini", "Infini", order.trade_no.as_deref(), None, None,
    ).await?;
    Ok(StatusCode::OK)
}

/// Anyway Webhook。入账以本站 API Key 回查的订单为准（见 `anyway_settlement_verified`）。
/// Anyway 不重试 4xx（408/429 除外），可重试的失败一律返回 503，配置改正后平台重投仍能自动入账。
pub async fn anyway_notify(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    use axum::http::StatusCode;

    let done = StatusCode::NO_CONTENT;
    let retry = StatusCode::SERVICE_UNAVAILABLE;

    tracing::info!("[Anyway回调] 收到 Webhook, body长度: {}", body.len());

    let setting: Option<String> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_anyway'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[Anyway回调] 读取配置失败: {:?}", e);
            return retry;
        }
    };
    let config = match serde_json::from_str::<crate::models::PaymentAnywaySettings>(
        &setting.unwrap_or_default(),
    ) {
        Ok(c) if !c.api_key.trim().is_empty() => c,
        _ => {
            tracing::warn!("[Anyway回调] Anyway 未配置 API Key");
            return retry;
        }
    };
    let client = AnywayClient::new(config);

    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    let (webhook_id, timestamp, signature) = (
        header("webhook-id"),
        header("webhook-timestamp"),
        header("webhook-signature"),
    );
    let now = chrono::Utc::now().timestamp();
    let verify = |keys: &[[u8; 32]]| {
        verify_webhook_signature(keys, webhook_id, timestamp, signature, &body, now)
    };
    let keys = client.signing_keys(false).await;
    if keys.is_empty() {
        return retry;
    }
    // 验不过时刷新一次公钥，覆盖平台轮换密钥的情况
    if !verify(&keys) {
        let fresh = client.signing_keys(true).await;
        if fresh == keys || !verify(&fresh) {
            tracing::warn!("[Anyway回调] 签名校验失败: webhook-id={}", webhook_id);
            return StatusCode::UNAUTHORIZED;
        }
    }

    let event: serde_json::Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[Anyway回调] JSON 解析失败: {:?}", e);
            return StatusCode::BAD_REQUEST;
        }
    };
    let event_type = event["type"].as_str().unwrap_or("");
    if event_type != "order.paid" {
        tracing::info!("[Anyway回调] 忽略事件: {}", event_type);
        return done;
    }
    let event_order = &event["data"]["order"];
    let anyway_order_id = event_order["orderId"].as_str().unwrap_or("");
    let out_trade_no = event_order["merchantReference"].as_str().unwrap_or("");

    let order: Option<Order> = match sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(out_trade_no)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[Anyway回调] 查询订单失败: {:?}", e);
            return retry;
        }
    };
    let Some(order) = order else {
        tracing::info!("[Anyway回调] 非本站订单，忽略: merchantReference={}", out_trade_no);
        return done;
    };
    if order.status == "paid" {
        tracing::info!("[Anyway回调] 订单已是支付状态，幂等跳过: {}", out_trade_no);
        return done;
    }

    let remote = match client.get_order(anyway_order_id).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(
                "[Anyway回调] 回查订单失败: anyway_order_id={}, err={:?}",
                anyway_order_id,
                e
            );
            return retry;
        }
    };
    if !anyway_settlement_verified(&order, &remote) {
        return retry;
    }

    match complete_recharge_payment_common(
        &state,
        out_trade_no,
        order.amount,
        &order.user_id,
        "anyway",
        "Anyway",
        order.trade_no.as_deref(),
        None,
        None,
    )
    .await
    {
        Ok(_) => done,
        Err(e) => {
            tracing::warn!("[Anyway回调] 入账失败: {:?}", e);
            retry
        }
    }
}

/// HyperBC 支付异步回调通知处理函数
/// 收到来自 HyperBC 的 POST 请求，对 body 签名进行平台公钥验签，然后对对应订单状态进行更新，并入账用户余额
pub async fn hyperbc_notify(State(state): State<Arc<AppState>>, body: String) -> impl IntoResponse {
    tracing::info!("[HyperBC回调] 收到回调通知, body长度: {}", body.len());

    // 1. 解析回调 JSON 报文
    let body_val: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[HyperBC回调] JSON 解析失败: {:?}", e);
            return "fail".into_response();
        }
    };

    // 2. 提取并移出 sign 签名参数，供后续验签
    let sign = match body_val.get("sign").and_then(|v| v.as_str()) {
        Some(s) => s.to_string(),
        None => {
            tracing::warn!("[HyperBC回调] 验签失败 [缺少签名字段]: 回调报文中缺少 sign 参数");
            return "fail".into_response();
        }
    };

    // 构造平铺的待签名数据：若包含 data 节点且为 Object，则直接将 data 节点的属性拉平到最外层进行验签
    let flat_body_val = if let Some(data_obj) = body_val.get("data").and_then(|d| d.as_object()) {
        serde_json::Value::Object(data_obj.clone())
    } else {
        body_val.clone()
    };

    // 3. 加载数据库配置进行验签
    let hyperbc_setting: Option<String> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_hyperbc'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("[HyperBC回调] 查询数据库配置失败: {:?}", e);
            return "fail".into_response();
        }
    };

    let config: crate::models::PaymentHyperbcSettings =
        match serde_json::from_str(&hyperbc_setting.unwrap_or_default()) {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("[HyperBC回调] 解析 HyperBC 配置失败: {:?}", e);
                return "fail".into_response();
            }
        };

    if config.hyperbc_public_key.trim().is_empty() {
        tracing::warn!(
            "[HyperBC回调] 验签失败 [未配置平台公钥]: 系统未配置 HyperBC 平台公钥，拒绝处理"
        );
        return "fail".into_response();
    }

    let client = HyperbcClient::new(config.clone());
    let sign_content = HyperbcClient::get_sign_content_from_raw(&body)
        .unwrap_or_else(|_| HyperbcClient::get_sign_content(&flat_body_val));

    match client.verify_signature_str(&sign_content, &sign) {
        Ok(true) => {
            tracing::info!("[HyperBC回调] RSA 签名验证通过");
        }
        Ok(false) => {
            tracing::warn!(
                "[HyperBC回调] 验签失败 [签名不匹配]: RSA 签名校验未通过 (sign_len={}, content_len={})",
                sign.len(),
                sign_content.len()
            );
            return "fail".into_response();
        }
        Err(e) => {
            tracing::warn!(
                "[HyperBC回调] 验签失败 [执行异常]: RSA 验签执行异常: {:?}",
                e
            );
            return "fail".into_response();
        }
    }

    // 4. 解析业务 data 节点为强类型 QueryOrderData
    let data_val = match body_val.get("data") {
        Some(d) => d,
        None => {
            tracing::warn!("[HyperBC回调] 报文错误 [缺少业务数据]: 回调报文中缺少 data 节点");
            return "fail".into_response();
        }
    };

    let notify_data: crate::api::plugins::pay::payment::hyperbc::QueryOrderData =
        match serde_json::from_value(data_val.clone()) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(
                    "[HyperBC回调] 报文错误 [结构解析失败]: 解析 data 节点失败: {:?}",
                    e
                );
                return "fail".into_response();
            }
        };

    let merchant_order_id = &notify_data.merchant_order_id;
    if merchant_order_id.is_empty() {
        tracing::warn!(
            "[HyperBC回调] 报文错误 [缺少订单号]: data 节点中缺少有效 merchant_order_id"
        );
        return "fail".into_response();
    }

    let status = notify_data.status;
    let check_code = notify_data.get_check_code();
    let actual_crypto = notify_data.get_actual_crypto_amount();

    tracing::info!(
        "[HyperBC回调] 订单号: {}, status: {}, check_code: {}, 实际到账代币: {}",
        merchant_order_id,
        status,
        check_code,
        actual_crypto
    );

    let ok_resp = || {
        (
            [(
                axum::http::header::CONTENT_TYPE,
                "application/json; charset=utf-8",
            )],
            client.success_response(),
        )
            .into_response()
    };

    #[cfg(feature = "commercial_plugins")]
    if super::merchant_pay::hosted::platform_number(merchant_order_id) {
        return match super::merchant_pay::hosted::inquire(&state, merchant_order_id, Some(("hyperbc", &notify_data.order_no))).await {
            Ok(()) => ok_resp(),
            Err(_) => "fail".into_response(),
        }
    }

    // status = 10 表示已取消
    if status == 10 {
        let _ = sqlx::query(&state.db.format_query(
            "UPDATE orders SET status = 'cancelled' WHERE out_trade_no = ? AND status = 'pending'",
        ))
        .bind(merchant_order_id)
        .execute(&state.db.pool)
        .await;
        return ok_resp();
    }

    // 判断结算资格：
    // 1: 正常支付 (status=1 且 check_code=0)
    // 2: 异常支付差额入账 (status=2 且 check_code=1001 且链上确有代币到账 actual_crypto > 0)
    let should_settle = (status == 1 && check_code == 0)
        || (status == 2 && check_code == 1001 && actual_crypto > 0.0);

    if !should_settle {
        tracing::info!(
            "[HyperBC回调] 订单 {} status={} check_code={} 不满足自动入账条件，忽略或需人工复核",
            merchant_order_id,
            status,
            check_code
        );
        return ok_resp();
    }

    // 查询订单信息以提取期望金额和用户ID
    let order: Option<Order> = match sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(merchant_order_id)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("[HyperBC回调] 查询订单失败: {:?}", e);
            return "fail".into_response();
        }
    };

    let order = match order {
        Some(o) => o,
        None => {
            tracing::warn!("[HyperBC回调] 订单不存在: {}", merchant_order_id);
            return "fail".into_response();
        }
    };

    // 幂等防护：如果订单状态已经是 paid (已支付)，直接返回 success 避免重复入账
    if order.status == "paid" {
        tracing::info!(
            "[HyperBC回调] 订单已是支付状态，幂等跳过, out_trade_no: {}",
            merchant_order_id
        );
        return ok_resp();
    }

    if order.payment_method != "hyperbc" {
        tracing::warn!(
            "[HyperBC回调] 订单渠道不符，拒绝入账: out_trade_no={}, 订单渠道={}",
            merchant_order_id,
            order.payment_method
        );
        return "fail".into_response();
    }

    // 核对单号绑定并计算实际结算金额与少付/多付备注（零亏损红线）
    let Some((settle_amount, settle_remark)) =
        resolve_hyperbc_settlement(&order, &notify_data, config.crypto_exchange_rate)
    else {
        return "fail".into_response();
    };

    // 调用公用入账函数进行状态更新与余额充值，保证业务逻辑的高内聚和 100% 严格防并发防重入
    match complete_recharge_payment_common(
        &state,
        merchant_order_id,
        settle_amount,
        &order.user_id,
        "hyperbc",
        "HyperBC",
        Some(&notify_data.order_no),
        None,
        settle_remark.as_deref(),
    )
    .await {
        Ok(_) => ok_resp(),
        Err(e) => {
            tracing::warn!("[HyperBC回调] 处理订单支付更新失败: {:?}", e);
            "fail".into_response()
        }
    }
}

/// 通联支付异步回调通知接口
pub async fn allinpay_notify(
    State(state): State<Arc<AppState>>,
    body: String,
) -> impl IntoResponse {
    tracing::info!("[通联回调] 收到回调通知, body长度: {}", body.len());

    // 通联发送回调是标准的 form-urlencoded 格式
    let params: BTreeMap<String, String> = form_urlencoded::parse(body.as_bytes())
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();

    let sign = params.get("sign").cloned().unwrap_or_default();
    // 统一下单回传：优先 reqsn，兼容 cusorderid（文档定义为对应 reqsn）
    let out_trade_no = params
        .get("reqsn")
        .filter(|s| !s.is_empty())
        .or_else(|| params.get("cusorderid"))
        .cloned()
        .unwrap_or_default();
    let trxstatus = params.get("trxstatus").cloned().unwrap_or_default();

    tracing::info!(
        "[通联回调] trxstatus: {}, reqsn: {}",
        trxstatus,
        out_trade_no
    );

    // 通联定义 "0000" 代表支付成功
    if trxstatus != "0000" {
        tracing::info!("[通联回调] 交易状态未成功，忽略");
        return "success".into_response();
    }

    // 获取配置
    let allinpay_setting: Option<String> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_allinpay'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[通联回调] 读取配置失败: {:?}", e);
            return "fail".into_response();
        }
    };

    let config = match serde_json::from_str::<crate::models::PaymentAllinpaySettings>(
        &allinpay_setting.unwrap_or_default(),
    ) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("[通联回调] 解析配置失败: {:?}", e);
            return "fail".into_response();
        }
    };

    let (cfg_cusid, cfg_appid) = (config.cusid.clone(), config.appid.clone());
    let client = AllinpayClient::new(config);
    // 利用平台公钥校验回调签名，防止伪造攻击
    match client.verify_signature(&params, &sign) {
        Ok(true) => tracing::info!("[通联回调] 签名验证通过"),
        Ok(false) => {
            tracing::warn!("[通联回调] 签名验证失败");
            return "fail".into_response();
        }
        Err(e) => {
            tracing::warn!("[通联回调] 签名验证过程中出现异常: {:?}", e);
            return "fail".into_response();
        }
    }

    // 获取原订单以确认支付金额和充值人
    let order: Option<Order> = match sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(&out_trade_no)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("[通联回调] 查询订单失败: {:?}", e);
            return "fail".into_response();
        }
    };

    let order = match order {
        Some(o) => o,
        None => {
            tracing::warn!("[通联回调] 订单不存在: {}", out_trade_no);
            return "fail".into_response();
        }
    };

    // 幂等防护：订单已支付直接返回成功，防重复充值
    if order.status == "paid" {
        tracing::info!(
            "[通联回调] 订单已是支付状态，幂等跳过, out_trade_no: {}",
            out_trade_no
        );
        return "success".into_response();
    }

    // 业务核验：渠道、cusid/appid、trxamt（分）必须与本站订单一致。
    // 验签只证明报文来自通联，跨商户号的真实小额交易同样签名合法，必须靠此处拦截。
    if !settlement_verified(
        "通联回调",
        &out_trade_no,
        order.expected_pay_amount(),
        order.payment_method.starts_with("allinpay_"),
        merchant_id_matches(&cfg_cusid, params.get("cusid").map(String::as_str))
            && merchant_id_matches(&cfg_appid, params.get("appid").map(String::as_str)),
        params
            .get("trxamt")
            .and_then(|v| v.trim().parse::<i64>().ok()),
    ) {
        return "fail".into_response();
    }

    // 事务处理入账
    match complete_allinpay_payment(
        &state,
        &out_trade_no,
        order.amount,
        &order.user_id,
        &order.payment_method,
        params.get("trxid").map(String::as_str),
    )
    .await
    {
        Ok(_) => "success".into_response(),
        Err(e) => {
            tracing::warn!("[通联回调] 处理加额更新失败: {:?}", e);
            "fail".into_response()
        }
    }
}

/// 拉卡拉支付异步回调通知接口
pub async fn lakala_notify(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: String,
) -> impl IntoResponse {
    use axum::http::StatusCode;

    tracing::info!("[拉卡拉回调] 收到回调通知, body长度: {}", body.len());

    let resp_ok = serde_json::json!({ "code": "SUCCESS", "msg": "成功" });
    let resp_fail = serde_json::json!({ "code": "FAIL", "msg": "失败" });

    // 1. 读取配置
    let lakala_setting: Option<String> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_lakala'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[拉卡拉回调] 读取配置失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response();
        }
    };

    let config = match serde_json::from_str::<crate::models::PaymentLakalaSettings>(
        &lakala_setting.unwrap_or_default(),
    ) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("[拉卡拉回调] 解析配置失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response();
        }
    };

    let cfg_merchant_no = config.merchant_no.clone();
    let client = LakalaClient::new(config);

    // 2. 验签：兼容独立 Header (Lklapi-*) 与复合 Header (Authorization)
    match client.verify_headers(&headers, &body) {
        Ok(true) => tracing::info!("[拉卡拉回调] 签名验证通过"),
        Ok(false) => {
            tracing::warn!("[拉卡拉回调] 签名验证未通过");
            return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
        }
        Err(e) => {
            tracing::warn!("[拉卡拉回调] 验签异常: {:?}", e);
            return (StatusCode::UNAUTHORIZED, Json(resp_fail)).into_response();
        }
    }

    // 3. 解析通知内容（兼容顶层平铺与 resp_data 嵌套）
    let v: serde_json::Value = match serde_json::from_str(&body) {
        Ok(val) => val,
        Err(e) => {
            tracing::warn!("[拉卡拉回调] 解析 Body JSON 失败: {:?}", e);
            return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
        }
    };

    let resp_data = v.get("resp_data").unwrap_or(&v);
    let out_trade_no = match resp_data
        .get("out_trade_no")
        .or_else(|| resp_data.get("out_order_no"))
        .or_else(|| v.get("out_trade_no"))
        .or_else(|| v.get("out_order_no"))
        .and_then(|s| s.as_str())
    {
        Some(s) if !s.is_empty() => s,
        _ => {
            tracing::warn!("[拉卡拉回调] 缺少 out_trade_no / out_order_no");
            return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
        }
    };

    let trade_state_val = resp_data
        .get("trade_state")
        .or_else(|| resp_data.get("order_status"))
        .or_else(|| resp_data.get("status"))
        .or_else(|| v.get("trade_state"))
        .or_else(|| v.get("order_status"))
        .or_else(|| v.get("status"));

    let trade_state = trade_state_val
        .and_then(|val| {
            val.as_str()
                .map(|s| s.trim().to_string())
                .or_else(|| val.as_i64().map(|n| n.to_string()))
        })
        .unwrap_or_default();

    let mut remote_queried: Option<payment::lakala::LakalaQueryResponse> = None;
    let is_paid = if trade_state.is_empty() {
        match client.query_order(out_trade_no).await {
            Ok(q) => {
                let code = q.code.as_deref().unwrap_or("");
                let ok_code = code == "BBS00000" || code == "000000" || code == "SUCCESS";
                let ok_state = q
                    .resp_data
                    .as_ref()
                    .and_then(|d| d.trade_state.as_deref())
                    == Some("SUCCESS");
                let ok_merchant = q
                    .resp_data
                    .as_ref()
                    .and_then(|d| d.merchant_no.as_deref())
                    .map_or(!cfg_merchant_no.trim().is_empty(), |m| {
                        merchant_id_matches(&cfg_merchant_no, Some(m))
                    });
                let verified = ok_code && ok_state && ok_merchant;
                if verified {
                    remote_queried = Some(q);
                }
                verified
            }
            Err(e) => {
                tracing::warn!(
                    "[拉卡拉回调] 通知缺少交易状态字段，主动回查失败: out_trade_no={}, err={:?}",
                    out_trade_no,
                    e
                );
                false
            }
        }
    } else {
        trade_state == "SUCCESS" || trade_state == "2"
    };

    if !is_paid {
        tracing::info!("[拉卡拉回调] 交易状态未成功 ({}), 忽略", trade_state);
        return (StatusCode::OK, Json(resp_ok)).into_response();
    }

    let trade_no = resp_data
        .get("trade_no")
        .or_else(|| resp_data.get("pay_order_no"))
        .or_else(|| v.get("trade_no"))
        .or_else(|| v.get("pay_order_no"))
        .and_then(|s| s.as_str())
        .or_else(|| {
            remote_queried
                .as_ref()
                .and_then(|q| q.resp_data.as_ref())
                .and_then(|d| d.trade_no.as_deref().or(d.pay_order_no.as_deref()))
        });

    // 4. 查询订单
    let order: Option<Order> = match sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(out_trade_no)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("[拉卡拉回调] 查询订单失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response();
        }
    };

    let order = match order {
        Some(o) => o,
        None => {
            tracing::warn!("[拉卡拉回调] 订单不存在: {}", out_trade_no);
            return (StatusCode::NOT_FOUND, Json(resp_fail)).into_response();
        }
    };

    if order.status == "paid" {
        tracing::info!("[拉卡拉回调] 订单已是支付状态，幂等跳过: {}", out_trade_no);
        return (StatusCode::OK, Json(resp_ok)).into_response();
    }

    let mut paid_fen = resp_data
        .get("total_amount")
        .or_else(|| resp_data.get("order_amount"))
        .or_else(|| resp_data.get("amount"))
        .or_else(|| v.get("total_amount"))
        .or_else(|| v.get("order_amount"))
        .or_else(|| v.get("amount"))
        .and_then(parse_flexible_fen);
    if paid_fen.is_none() {
        paid_fen = remote_queried
            .as_ref()
            .and_then(|q| q.resp_data.as_ref())
            .and_then(|d| d.total_amount.as_ref())
            .and_then(parse_flexible_fen);
    }

    let channel_matches = order.payment_method == "lakala" || order.payment_method.starts_with("lakala_");
    let notify_merchant_no = resp_data
        .get("merchant_no")
        .or_else(|| v.get("merchant_no"))
        .and_then(|s| s.as_str());
    let merchant_matches = match notify_merchant_no {
        Some(m) => merchant_id_matches(&cfg_merchant_no, Some(m)),
        None => if remote_queried.is_some() {
            true
        } else {
            match client.query_order(out_trade_no).await {
                Ok(q) => {
                    let code = q.code.as_deref().unwrap_or("");
                    let ok_code = code == "BBS00000" || code == "000000" || code == "SUCCESS";
                    let ok_state = q
                        .resp_data
                        .as_ref()
                        .and_then(|d| d.trade_state.as_deref())
                        == Some("SUCCESS");
                    let ok_merchant = q
                        .resp_data
                        .as_ref()
                        .and_then(|d| d.merchant_no.as_deref())
                        .map_or(!cfg_merchant_no.trim().is_empty(), |m| {
                            merchant_id_matches(&cfg_merchant_no, Some(m))
                        });
                    if paid_fen.is_none() {
                        paid_fen = q
                            .resp_data
                            .as_ref()
                            .and_then(|d| d.total_amount.as_ref())
                            .and_then(parse_flexible_fen);
                    }
                    ok_code && ok_state && ok_merchant
                }
                Err(e) => {
                    tracing::warn!(
                        "[拉卡拉回调] 回调缺失 merchant_no，主动回查失败: out_trade_no={}, err={:?}",
                        out_trade_no,
                        e
                    );
                    false
                }
            }
        },
    };

    if !settlement_verified(
        "拉卡拉回调",
        out_trade_no,
        order.expected_pay_amount(),
        channel_matches,
        merchant_matches,
        paid_fen,
    ) {
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    }

    match complete_lakala_payment(
        &state,
        out_trade_no,
        order.amount,
        &order.user_id,
        &order.payment_method,
        trade_no,
    )
    .await
    {
        Ok(_) => {
            if let Ok(detail_str) = serde_json::to_string(resp_data) {
                save_order_channel_detail(&state, out_trade_no, &detail_str).await;
            }
            (StatusCode::OK, Json(resp_ok)).into_response()
        }
        Err(e) => {
            tracing::warn!("[拉卡拉回调] 入账处理失败: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response()
        }
    }
}

pub async fn antom_notify(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    body: String,
) -> impl IntoResponse {
    use axum::http::StatusCode;

    tracing::info!("[Antom回调] 收到通知, body长度: {}", body.len());

    let resp_ok = serde_json::json!({
        "result": {
            "resultCode": "SUCCESS",
            "resultStatus": "S",
            "resultMessage": "Success"
        }
    });
    let resp_fail = serde_json::json!({
        "result": {
            "resultCode": "FAIL",
            "resultStatus": "F",
            "resultMessage": "Process failed"
        }
    });

    // 1. 读取并解析配置
    let antom_setting: Option<String> = match sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT value FROM settings WHERE key = 'payment_antom'"),
    )
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("[Antom回调] 读取配置失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response();
        }
    };

    let config = match serde_json::from_str::<crate::models::PaymentAntomSettings>(
        &antom_setting.unwrap_or_default(),
    ) {
        Ok(c) => c,
        Err(e) => {
            tracing::warn!("[Antom回调] 解析配置失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response();
        }
    };

    let cfg_client_id = config.client_id.clone();
    let client = AntomClient::new(config);

    // 2. 提取报头、核验商户号并验签
    let sig_header = headers
        .get("Signature")
        .or_else(|| headers.get("signature"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    let client_id = headers
        .get("Client-Id")
        .or_else(|| headers.get("client-id"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    let time_str = headers
        .get("Request-Time")
        .or_else(|| headers.get("request-time"))
        .or_else(|| headers.get("Response-Time"))
        .or_else(|| headers.get("response-time"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();

    if sig_header.is_empty() || client_id.is_empty() {
        tracing::warn!("[Antom回调] 缺少必要报头 Signature 或 Client-Id");
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    }

    if cfg_client_id.trim().is_empty() || !merchant_id_matches(&cfg_client_id, Some(client_id)) {
        tracing::warn!(
            "[Antom回调] 商户号 Client-Id 不匹配或未配置: 收到={}",
            client_id
        );
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    }

    let uri = "/api/v1/finance/pay/notify/antom";
    if let Err(e) = client.verify_signature("POST", uri, client_id, time_str, &body, sig_header) {
        tracing::warn!("[Antom回调] 签名验证失败: {:?}", e);
        return (StatusCode::UNAUTHORIZED, Json(resp_fail)).into_response();
    }
    tracing::info!("[Antom回调] 签名验证通过");

    // 3. 解析通知 JSON
    let parsed: payment::antom::AntomNotifyPayload = match serde_json::from_str(&body) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!("[Antom回调] 解析 JSON 失败: {:?}", e);
            return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
        }
    };

    let out_trade_no = match parsed.payment_request_id.as_deref() {
        Some(s) if !s.trim().is_empty() => s.trim(),
        _ => {
            tracing::warn!("[Antom回调] 缺少 paymentRequestId");
            return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
        }
    };

    if !parsed.is_payment_success() {
        tracing::info!(
            "[Antom回调] 交易未完成 (notifyType: {:?}, resultStatus: {:?}, paymentStatus: {:?}), 暂不入账",
            parsed.notify_type,
            parsed.result.as_ref().and_then(|r| r.result_status.as_deref()),
            parsed.payment_status
        );
        return (StatusCode::OK, Json(resp_ok)).into_response();
    }

    // 4. 查询订单
    let order: Option<Order> = match sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(out_trade_no)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(o) => o,
        Err(e) => {
            tracing::warn!("[Antom回调] 查询订单失败: {:?}", e);
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response();
        }
    };

    let order = match order {
        Some(o) => o,
        None => {
            tracing::warn!("[Antom回调] 订单不存在: {}", out_trade_no);
            return (StatusCode::NOT_FOUND, Json(resp_fail)).into_response();
        }
    };

    if order.status == "paid" {
        tracing::info!("[Antom回调] 订单已是支付状态，幂等跳过: {}", out_trade_no);
        return (StatusCode::OK, Json(resp_ok)).into_response();
    }

    if order.payment_method != "antom" {
        tracing::warn!(
            "[Antom回调] 订单渠道不匹配: 期待 antom, 实际 {}",
            order.payment_method
        );
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    }

    if let (Some(existing_trade_no), Some(notify_payment_id)) = (
        order.trade_no.as_deref().map(str::trim).filter(|s| !s.is_empty()),
        parsed.payment_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
    ) {
        if !merchant_id_matches(existing_trade_no, Some(notify_payment_id)) {
            tracing::warn!(
                "[Antom回调] 渠道交易单号不匹配: 订单已绑定 {}, 回调传入 {}, out_trade_no={}",
                existing_trade_no,
                notify_payment_id,
                out_trade_no
            );
            return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
        }
    }

    // 5. 强制必选核额与币种校验
    let Some(ref amt) = parsed.payment_amount else {
        tracing::warn!("[Antom回调] 缺少 paymentAmount 字段: {}", out_trade_no);
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    };
    let Some(val_str) = amt.value.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        tracing::warn!("[Antom回调] 缺少 paymentAmount.value 字段: {}", out_trade_no);
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    };
    let Some(notify_currency) = amt.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        tracing::warn!("[Antom回调] 缺少 paymentAmount.currency 字段: {}", out_trade_no);
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    };
    let expected_currency = order
        .pay_currency
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("USD");
    if !notify_currency.eq_ignore_ascii_case(expected_currency) {
        tracing::warn!(
            "[Antom回调] 币种不符: 实收 {}, 期待 {}, out_trade_no={}",
            notify_currency,
            expected_currency,
            out_trade_no
        );
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    }
    let expected_val = AntomClient::to_minor_units_str(order.expected_pay_amount(), expected_currency);
    if val_str != expected_val {
        tracing::warn!(
            "[Antom回调] 金额不符: 实收 {}, 期待 {}, out_trade_no={}",
            val_str,
            expected_val,
            out_trade_no
        );
        return (StatusCode::BAD_REQUEST, Json(resp_fail)).into_response();
    }

    // 6. 执行入账
    let trade_no = parsed.payment_id.as_deref();
    match complete_antom_payment(
        &state,
        out_trade_no,
        order.amount,
        &order.user_id,
        &order.payment_method,
        trade_no,
    )
    .await
    {
        Ok(done) => {
            save_order_channel_detail(&state, out_trade_no, &body).await;
            if done {
                tracing::info!("[Antom回调] 充值成功入账完成: {}", out_trade_no);
            }
            (StatusCode::OK, Json(resp_ok)).into_response()
        }
        Err(e) => {
            tracing::warn!("[Antom回调] 入账处理失败: {:?}", e);
            (StatusCode::INTERNAL_SERVER_ERROR, Json(resp_fail)).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        build_public_payment_channels, effective_recharge_amount_limits,
        is_payment_channel_ui_enabled, merge_payment_channels_ui, PaymentChannelUiItem,
        PaymentChannelsUiSettings, PaymentGatewayEnableFlags,
    };

    #[cfg(feature = "commercial_plugins")]
    #[tokio::test]
    #[ignore = "requires empty disposable MERCHANT_RECHARGE_TEST_URL"]
    async fn merchant_paid_recharge_is_idempotent_and_excludes_commissions() {
        let url = std::env::var("MERCHANT_RECHARGE_TEST_URL").unwrap();
        let parsed = reqwest::Url::parse(&url).unwrap();
        assert_eq!(parsed.host_str(), Some("127.0.0.1"));
        assert!(parsed.path().starts_with("/merchant_goal_recharge_"));
        assert!(parsed.query().is_none());
        let pool = sqlx::postgres::PgPoolOptions::new().max_connections(8).connect(&url).await.unwrap();
        let tables: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'public'").fetch_one(&pool).await.unwrap();
        assert_eq!(tables, 0);
        crate::db::migrations::run_pg(&pool).await.unwrap();
        sqlx::query("INSERT INTO user_levels (name,group_key,commission_ratio,commission_basis,marketing_enabled) VALUES ('Recharge affiliate','recharge-affiliate',0.1,'recharge',1)").execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO users (id,uid,username,email,password_hash,user_group,referred_by) VALUES ('recharge-owner','980001','recharge_owner','owner@recharge.invalid','unused','default',NULL), ('recharge-inviter','980002','recharge_inviter','inviter@recharge.invalid','unused','recharge-affiliate',NULL), ('recharge-merchant','980003','recharge_merchant','merchant@recharge.invalid','unused','default','recharge-inviter'), ('recharge-direct','980004','recharge_direct','direct@recharge.invalid','unused','default','recharge-inviter'), ('recharge-merchant-inviter','980005','recharge_merchant_inviter','merchant-inviter@recharge.invalid','unused','recharge-affiliate',NULL), ('recharge-other','980006','recharge_other','other@recharge.invalid','unused','default','recharge-merchant-inviter'), ('recharge-switch','980007','recharge_switch','switch@recharge.invalid','unused','default','recharge-inviter')").execute(&pool).await.unwrap();
        let merchant: i64 = sqlx::query_scalar("INSERT INTO mc_merchants (owner_user_id,code,name,status,cost_discount) VALUES ('recharge-owner','RECHARGE','Recharge',1,1) RETURNING id").fetch_one(&pool).await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id IN ('recharge-merchant','recharge-merchant-inviter')").bind(merchant).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO orders (out_trade_no,user_id,payment_method,amount,status) VALUES ('merchant-order','recharge-merchant','alipay',10,'pending'), ('direct-order','recharge-direct','alipay',10,'pending'), ('other-order','recharge-other','alipay',10,'pending'), ('switch-order','recharge-switch','alipay',10,'pending'), ('retry-order','recharge-merchant','alipay',10,'pending')").execute(&pool).await.unwrap();
        let state = Arc::new(crate::AppState { admin_api_prefix: std::sync::RwLock::new(std::sync::Arc::from("/api/_testadmin/v1")), download_signer: crate::services::download_signer::MediaDownloadSigner::for_tests().into(), http_shutdown_rx: tokio::sync::watch::channel(false).1, s2_wake: Default::default(),
            db: crate::db::Database { pool: pool.clone() },
            config: crate::config::AppConfig { admin_api_prefix_locked: false, admin_api_prefix: "/api/_testadmin/v1".into(), host: String::new(), port: 0, database_url: String::new(), jwt_secret: String::new(), encryption_key: String::new(), default_user_quota: 0.0, register_enabled: false, base_url: String::new(), data_dir: String::new(), portal_dir: String::new(), portal_pro_dir: String::new(), assets_dir: String::new() },
            http_client: reqwest::Client::builder().no_proxy().build().unwrap(), rate_limiter: crate::middleware::rate_limit::GlobalRateLimiter::new(), login_codes: Default::default(),
            #[cfg(feature = "plugin_site_icons")]
            icon_sync_progress: crate::api::plugins::site_icons::SyncProgress::new(),
            dashboard_cache: Default::default(), model_trend_cache: Default::default(), failed_channels: Default::default(), sub_rpm_windows: Default::default(), cascade_s2_inflight: Default::default(),
            quota_memory: crate::relay::quota_memory::MemoryQuotaGuard::new(), billing_ingress: crate::relay::billing_pipeline::BillingIngress::test_disabled(),
            relay_drain: crate::relay::DrainCounter::new(), in_flight_logs: Default::default(),
        });
        let pay = |order, user| complete_recharge_payment_common(&state, order, 10.0, user, "alipay", "test", None, None, None);
        let (first, duplicate) = tokio::join!(pay("merchant-order", "recharge-merchant"), pay("merchant-order", "recharge-merchant"));
        assert_ne!(first.unwrap(), duplicate.unwrap());
        assert!(pay("direct-order", "recharge-direct").await.unwrap());
        assert!(pay("other-order", "recharge-other").await.unwrap());
        let commissions: Vec<(String, f64)> = sqlx::query_as("SELECT from_user_id, amount FROM commissions ORDER BY from_user_id").fetch_all(&pool).await.unwrap();
        assert_eq!(commissions, vec![("recharge-direct".into(), 1.0)]);
        let merchant_state: (f64, i64) = sqlx::query_as("SELECT balance, (SELECT COUNT(*) FROM recharge_records WHERE user_id = 'recharge-merchant') FROM users WHERE id = 'recharge-merchant'").fetch_one(&pool).await.unwrap();
        assert_eq!(merchant_state, (10.0, 1));
        let mut change = pool.begin().await.unwrap();
        sqlx::query("UPDATE users SET merchant_id = $1 WHERE id = 'recharge-inviter'").bind(merchant).execute(&mut *change).await.unwrap();
        let worker_state = state.clone();
        let pending = tokio::spawn(async move { complete_recharge_payment_common(&worker_state, "switch-order", 10.0, "recharge-switch", "alipay", "test", None, None, None).await });
        tokio::time::timeout(std::time::Duration::from_secs(5), async { loop {
            let waiting: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND query LIKE 'SELECT merchant_id FROM users WHERE id = $1 FOR UPDATE%')").fetch_one(&pool).await.unwrap();
            if waiting { break; } tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }}).await.unwrap();
        change.commit().await.unwrap();
        assert!(pending.await.unwrap().unwrap());
        let switched: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM commissions WHERE from_user_id = 'recharge-switch'").fetch_one(&pool).await.unwrap(); assert_eq!(switched, 0);
        sqlx::raw_sql("CREATE FUNCTION reject_paid_recharge() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'injected recharge failure'; END $$; CREATE TRIGGER reject_paid_recharge BEFORE INSERT ON recharge_records FOR EACH ROW EXECUTE FUNCTION reject_paid_recharge()").execute(&pool).await.unwrap();
        assert!(pay("retry-order", "recharge-merchant").await.is_err());
        let unchanged: (String, f64, i64) = sqlx::query_as("SELECT (SELECT status FROM orders WHERE out_trade_no = 'retry-order'), balance, (SELECT COUNT(*) FROM recharge_records WHERE user_id = 'recharge-merchant') FROM users WHERE id = 'recharge-merchant'").fetch_one(&pool).await.unwrap();
        assert_eq!(unchanged, ("pending".into(), 10.0, 1));
        sqlx::raw_sql("DROP TRIGGER reject_paid_recharge ON recharge_records; DROP FUNCTION reject_paid_recharge()").execute(&pool).await.unwrap();
        assert!(pay("retry-order", "recharge-merchant").await.unwrap());
        let recovered: (String, f64, i64, i64) = sqlx::query_as("SELECT (SELECT status FROM orders WHERE out_trade_no = 'retry-order'), balance, (SELECT COUNT(*) FROM recharge_records WHERE user_id = 'recharge-merchant'), (SELECT COUNT(*) FROM commissions WHERE from_user_id = 'recharge-merchant') FROM users WHERE id = 'recharge-merchant'").fetch_one(&pool).await.unwrap();
        assert_eq!(recovered, ("paid".into(), 20.0, 2, 0));
    }

    #[test]
    fn normalize_amount_matches_channel_minor_unit() {
        // 分币种：多余小数四舍五入到分，渠道实收与入账一致
        assert_eq!(normalize_order_amount(10.004, "alipay", "usd"), 10.0);
        assert_eq!(normalize_order_amount(10.006, "wechat", "cny"), 10.01);
        assert_eq!(normalize_order_amount(0.004, "allinpay_wechat", "cny"), 0.0);
        assert_eq!(normalize_order_amount(10.004, "stripe", "usd"), 10.0);
        // Stripe 零小数币种：规整到整数
        assert_eq!(normalize_order_amount(100.4, "stripe", "jpy"), 100.0);
        assert_eq!(normalize_order_amount(0.4, "stripe", "JPY"), 0.0);
        // 非 Stripe 渠道不受零小数币种影响
        assert_eq!(normalize_order_amount(100.45, "hyperbc", "jpy"), 100.45);
        assert_eq!(normalize_order_amount(f64::INFINITY, "alipay", "cny"), 0.0);
    }

    fn all_gateways_on() -> PaymentGatewayEnableFlags {
        PaymentGatewayEnableFlags {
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
        }
    }

    #[test]
    fn channel_ui_switch_applies_to_every_channel() {
        let saved = PaymentChannelsUiSettings {
            channels: vec![PaymentChannelUiItem {
                id: "alipay".to_string(),
                enabled: false,
                ..Default::default()
            }],
            ..Default::default()
        };
        let ui = merge_payment_channels_ui(Some(saved), &all_gateways_on());
        assert!(!is_payment_channel_ui_enabled(&ui, "alipay"));
        // 未存 UI 配置的渠道交给网关 enabled 判定
        assert!(is_payment_channel_ui_enabled(&ui, "wechat"));
        assert!(is_payment_channel_ui_enabled(&ui, "stripe"));
    }

    #[test]
    fn lakala_sub_channels_ui_merge_and_public() {
        let saved = PaymentChannelsUiSettings {
            channels: vec![PaymentChannelUiItem {
                id: "lakala".to_string(),
                enabled: true,
                lakala_wechat_enabled: true,
                lakala_alipay_enabled: true,
                lakala_show_sub_channels: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let ui = merge_payment_channels_ui(Some(saved), &all_gateways_on());
        assert!(is_payment_channel_ui_enabled(&ui, "lakala"));
        assert!(is_payment_channel_ui_enabled(&ui, "lakala_wechat"));
        assert!(is_payment_channel_ui_enabled(&ui, "lakala_alipay"));
        let cur = currency_with_manual("CNY", &[]);
        for sub in ["lakala", "lakala_wechat", "lakala_alipay", "lakala_unionpay", "lakala_dcpay", "lakala_bestpay", "lakala_unioncard", "lakala_future_pay"] {
            let q = quote_order(sub, 50.0, &cur, &ui, None, 1_700_000_000).expect(sub);
            assert_eq!(q.currency, "CNY");
            assert_eq!(q.amount, 50.0);
        }

        let public_channels = build_public_payment_channels(&ui, &all_gateways_on());
        let lakala_pub = public_channels.iter().find(|c| c.id == "lakala").unwrap();
        assert!(lakala_pub.enabled);
        assert!(lakala_pub.lakala_show_sub_channels);
        assert_eq!(lakala_pub.lakala_methods, vec!["lakala_wechat", "lakala_alipay"]);
    }

    #[test]
    fn lakala_old_switch_off_drops_checked_logo() {
        let saved = PaymentChannelsUiSettings {
            channels: vec![PaymentChannelUiItem {
                id: "lakala".to_string(),
                enabled: true,
                lakala_wechat_enabled: false,
                lakala_alipay_enabled: true,
                lakala_supported_logos: Some(vec![
                    "wechat".to_string(),
                    "alipay".to_string(),
                    "unionpay".to_string(),
                ]),
                ..Default::default()
            }],
            ..Default::default()
        };
        let ui = merge_payment_channels_ui(Some(saved), &all_gateways_on());
        let lakala = ui.channels.iter().find(|c| c.id == "lakala").unwrap();
        assert_eq!(
            lakala.lakala_supported_logos.as_deref(),
            Some(["alipay".to_string(), "unionpay".to_string()].as_slice())
        );
        assert!(!is_payment_channel_ui_enabled(&ui, "lakala_wechat"));
        assert!(is_payment_channel_ui_enabled(&ui, "lakala_alipay"));
        assert!(is_payment_channel_ui_enabled(&ui, "lakala_unionpay"));
    }

    #[test]
    fn antom_show_sub_channels_stays_off_until_saved() {
        let ui = merge_payment_channels_ui(None, &all_gateways_on());
        let antom = ui.channels.iter().find(|c| c.id == "antom").unwrap();
        assert!(!antom.antom_show_sub_channels);
        let public_channels = build_public_payment_channels(&ui, &all_gateways_on());
        let antom_pub = public_channels.iter().find(|c| c.id == "antom").unwrap();
        assert!(!antom_pub.antom_show_sub_channels);

        let saved = PaymentChannelsUiSettings {
            channels: vec![PaymentChannelUiItem {
                id: "antom".to_string(),
                enabled: true,
                antom_show_sub_channels: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let ui = merge_payment_channels_ui(Some(saved), &all_gateways_on());
        let public_channels = build_public_payment_channels(&ui, &all_gateways_on());
        let antom_pub = public_channels.iter().find(|c| c.id == "antom").unwrap();
        assert!(antom_pub.antom_show_sub_channels);
        assert!(public_channels.iter().all(|c| c.id == "antom" || !c.antom_show_sub_channels));
    }

    #[test]
    fn recharge_limit_uses_channel_when_enabled_else_global() {
        let saved = PaymentChannelsUiSettings {
            channels: vec![
                PaymentChannelUiItem {
                    id: "alipay".to_string(),
                    recharge_limit_enabled: true,
                    min_recharge_amount: 20.0,
                    max_recharge_amount: 200.0,
                    ..Default::default()
                },
                PaymentChannelUiItem {
                    id: "wechat".to_string(),
                    recharge_limit_enabled: false,
                    min_recharge_amount: 1.0,
                    max_recharge_amount: 2.0,
                    ..Default::default()
                },
                PaymentChannelUiItem {
                    id: "allinpay".to_string(),
                    recharge_limit_enabled: true,
                    min_recharge_amount: 0.0,
                    max_recharge_amount: 50.0,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let ui = merge_payment_channels_ui(Some(saved), &all_gateways_on());
        assert_eq!(
            effective_recharge_amount_limits(&ui, "alipay", 5.0, 10000.0),
            (20.0, 200.0)
        );
        // 开关关闭时忽略渠道上填写的数字，回落到全局
        assert_eq!(
            effective_recharge_amount_limits(&ui, "wechat", 5.0, 10000.0),
            (5.0, 10000.0)
        );
        assert_eq!(
            effective_recharge_amount_limits(&ui, "stripe", 5.0, 10000.0),
            (5.0, 10000.0)
        );
        assert_eq!(
            effective_recharge_amount_limits(&ui, "allinpay_wechat", 5.0, 10000.0),
            (0.0, 50.0)
        );
        assert_eq!(
            effective_recharge_amount_limits(&ui, "allinpay_alipay", 5.0, 10000.0),
            (0.0, 50.0)
        );
    }

    #[test]
    fn settlement_rejects_cross_merchant_amount_and_channel_mismatch() {
        // 正常：渠道一致、商户一致、实收分 == 订单分
        assert!(settlement_verified(
            "t",
            "o",
            10000.0,
            true,
            true,
            Some(1_000_000)
        ));
        // 跨商户号的真实小额交易（签名合法）：商户不符 + 金额不符
        assert!(!settlement_verified(
            "t",
            "o",
            10000.0,
            true,
            false,
            Some(1)
        ));
        // 本商户但金额不符
        assert!(!settlement_verified("t", "o", 10000.0, true, true, Some(1)));
        // 渠道不符
        assert!(!settlement_verified(
            "t",
            "o",
            10.0,
            false,
            true,
            Some(1000)
        ));
        // 回调缺失金额字段
        assert!(!settlement_verified("t", "o", 10.0, true, true, None));
        // 历史订单金额 > 2 位小数：与下单时 round(amount*100) 口径一致
        assert!(settlement_verified(
            "t",
            "o",
            10.004,
            true,
            true,
            Some(1000)
        ));
    }

    #[test]
    fn merchant_id_and_yuan_parsing() {
        assert!(merchant_id_matches("5501234", Some(" 5501234 ")));
        assert!(!merchant_id_matches("5501234", Some("5509999")));
        assert!(!merchant_id_matches("5501234", None));
        // 本站未配置商户号时一律不匹配
        assert!(!merchant_id_matches("", Some("")));
        assert_eq!(parse_yuan_to_fen("10.00"), Some(1000));
        assert_eq!(parse_yuan_to_fen("0.01"), Some(1));
        assert_eq!(parse_yuan_to_fen("abc"), None);
    }

    fn anyway_pending_order() -> Order {
        Order {
            id: 1,
            out_trade_no: "T1R1".to_string(),
            user_id: "u1".to_string(),
            payment_method: "anyway".to_string(),
            amount: 70.0,
            status: "pending".to_string(),
            trade_no: Some("CS_1".to_string()),
            created_at: DbTs::now(),
            paid_at: None,
            pay_currency: Some("USD".to_string()),
            pay_amount: Some(10.01),
            fx_rate: Some(0.143),
            audit_remark: None,
            audited_by: None,
            last_polled_at: None,
            fee_amount: 0.0,
            channel_detail_json: String::new(),
            qr_expires_at: None,
        }
    }

    #[test]
    fn infini_paid_requires_bound_order_currency_and_confirmed_amount() {
        use payment::infini::InfiniOrder;
        let mut order = anyway_pending_order();
        order.payment_method = "infini".into();
        let receipt = serde_json::json!({
            "order_id": "CS_1", "client_reference": "T1R1", "status": "paid",
            "currency": "USD", "amount": "10.01", "amount_confirmed": "10.010000",
        });
        let verified = |value| {
            let remote: InfiniOrder = serde_json::from_value(value).unwrap();
            remote.matches_order(&order) && remote.fully_paid()
        };
        assert!(verified(receipt.clone()));
        for (field, mismatch) in [
            ("order_id", "another"), ("client_reference", "another"), ("currency", "EUR"),
            ("amount", "10.010001"), ("amount_confirmed", "10.009999"), ("amount_confirmed", "NaN"),
            ("status", "expired"), ("status", "partial_paid"), ("status", "processing"),
        ] {
            let mut changed = receipt.clone();
            changed[field] = serde_json::json!(mismatch);
            assert!(!verified(changed), "{field} = {mismatch}");
        }
        let mut query = receipt;
        query["order_amount"] = query.as_object_mut().unwrap().remove("amount").unwrap();
        query["order_currency"] = query.as_object_mut().unwrap().remove("currency").unwrap();
        query["amount_confirmed"] = serde_json::json!("10.010001");
        assert!(verified(query));
    }

    fn anyway_paid_remote() -> AnywayOrder {
        AnywayOrder {
            status: "PAID".to_string(),
            amount_cents: Some(1001),
            currency: "usd".to_string(),
            checkout_session_id: Some("CS_1".to_string()),
            merchant_reference: Some("T1R1".to_string()),
            refunded: Some(false),
            disputed: None,
        }
    }

    #[test]
    fn anyway_settlement_requires_bound_session_reference_and_exact_cents() {
        let order = anyway_pending_order();
        assert!(anyway_settlement_verified(&order, &anyway_paid_remote()));

        let rejected: &[fn(&mut AnywayOrder)] = &[
            |r: &mut AnywayOrder| r.status = "PENDING".to_string(),
            |r: &mut AnywayOrder| r.refunded = Some(true),
            |r: &mut AnywayOrder| r.disputed = Some(true),
            |r: &mut AnywayOrder| r.currency = "eur".to_string(),
            |r: &mut AnywayOrder| r.amount_cents = Some(1000),
            |r: &mut AnywayOrder| r.amount_cents = None,
            // 其它商户的订单：签名合法但 Session / 单号对不上
            |r: &mut AnywayOrder| r.checkout_session_id = Some("CS_OTHER".to_string()),
            |r: &mut AnywayOrder| r.checkout_session_id = None,
            |r: &mut AnywayOrder| r.merchant_reference = Some("T1R1X".to_string()),
        ];
        for mutate in rejected {
            let mut remote = anyway_paid_remote();
            mutate(&mut remote);
            assert!(!anyway_settlement_verified(&order, &remote));
        }

        let mut other_channel = anyway_pending_order();
        other_channel.payment_method = "stripe".to_string();
        assert!(!anyway_settlement_verified(&other_channel, &anyway_paid_remote()));
        let mut unbound = anyway_pending_order();
        unbound.trade_no = None;
        assert!(!anyway_settlement_verified(&unbound, &anyway_paid_remote()));
    }

    #[test]
    fn quote_anyway_converts_to_usd_cents() {
        let cur = currency_with_manual("CNY", &[("USD", 0.14281)]);
        let ui = merge_payment_channels_ui(None, &all_gateways_on());
        let q = quote_order("anyway", 70.0, &cur, &ui, None, 0).unwrap();
        assert_eq!(q.currency, "USD");
        assert_eq!(q.amount, 10.0);
        assert_eq!(amount_to_fen(q.amount), 1000);
        let no_rate = currency_with_manual("CNY", &[]);
        assert!(quote_order("anyway", 70.0, &no_rate, &ui, None, 0).is_err());
    }

    #[test]
    fn hyperbc_settle_requires_actual_crypto_and_caps_order_amount() {
        // 无实收明细：不再按订单全额入账
        assert_eq!(hyperbc_settle_amount(0.0, 7.0, 700.0, 700.0), None);
        assert_eq!(hyperbc_settle_amount(f64::NAN, 7.0, 700.0, 700.0), None);
        // 按实收 × 汇率，封顶订单金额
        assert_eq!(hyperbc_settle_amount(10.0, 7.0, 700.0, 700.0), Some(70.0));
        assert_eq!(hyperbc_settle_amount(200.0, 7.0, 700.0, 700.0), Some(700.0));
        // 汇率未配置沿用 1.0
        assert_eq!(hyperbc_settle_amount(5.0, 0.0, 700.0, 700.0), Some(5.0));
    }

    #[test]
    fn hyperbc_settle_deducts_fee_proportionally() {
        // 应收 103（含手续费 3）：付足到账 100，只付本金 100 不能全额到账
        assert_eq!(hyperbc_settle_amount(103.0, 1.0, 100.0, 103.0), Some(100.0));
        assert_eq!(
            hyperbc_settle_amount(14.715, 7.0, 100.0, 103.0),
            Some(100.0)
        );
        let short = hyperbc_settle_amount(100.0, 1.0, 100.0, 103.0).unwrap();
        assert_eq!(short, 97.087379);
        // 多付仍封顶入账金额
        assert_eq!(hyperbc_settle_amount(200.0, 1.0, 100.0, 103.0), Some(100.0));
    }

    fn ui_with_fee(id: &str, enabled: bool, percent: f64) -> PaymentChannelsUiSettings {
        let saved = PaymentChannelsUiSettings {
            channels: vec![PaymentChannelUiItem {
                id: id.to_string(),
                enabled: true,
                fee_enabled: enabled,
                fee_percent: percent,
                ..Default::default()
            }],
            ..Default::default()
        };
        merge_payment_channels_ui(Some(saved), &all_gateways_on())
    }

    #[test]
    fn channel_fee_rounds_up_to_minor_unit_and_respects_switch() {
        let ui = ui_with_fee("alipay", true, 3.0);
        // 3% × 100 不得因浮点误差进位成 3.01
        assert_eq!(channel_fee(&ui, "alipay", 100.0, "CNY"), 3.0);
        assert_eq!(channel_fee(&ui, "alipay", 10.01, "CNY"), 0.31);
        assert_eq!(channel_fee(&ui, "alipay", 0.01, "CNY"), 0.01);
        // 未配置手续费的渠道、开关关闭、百分比非正 → 0
        assert_eq!(channel_fee(&ui, "wechat", 100.0, "CNY"), 0.0);
        assert_eq!(
            channel_fee(&ui_with_fee("alipay", false, 3.0), "alipay", 100.0, "CNY"),
            0.0
        );
        assert_eq!(
            channel_fee(&ui_with_fee("alipay", true, 0.0), "alipay", 100.0, "CNY"),
            0.0
        );
        // Stripe 零小数默认货币：取整到整数
        let stripe = ui_with_fee("stripe", true, 2.5);
        assert_eq!(channel_fee(&stripe, "stripe", 1000.0, "JPY"), 25.0);
        assert_eq!(channel_fee(&stripe, "stripe", 1010.0, "JPY"), 26.0);
        // 通联两个子渠道共用 allinpay 的配置
        let allinpay = ui_with_fee("allinpay", true, 1.0);
        assert_eq!(channel_fee(&allinpay, "allinpay_wechat", 100.0, "CNY"), 1.0);
        assert_eq!(channel_fee(&allinpay, "allinpay_alipay", 100.0, "CNY"), 1.0);
    }

    #[test]
    fn quote_includes_fee_in_pay_amount_across_currency() {
        let cur = currency_with_manual("USD", &[("CNY", 7.0)]);
        let ui = ui_with_fee("wechat", true, 3.0);
        let fee = channel_fee(&ui, "wechat", 10.0, &cur.default_currency);
        assert_eq!(fee, 0.3);
        let q = quote_order("wechat", 10.0 + fee, &cur, &ui, None, 0).unwrap();
        assert_eq!(q.currency, "CNY");
        assert_eq!(q.amount, 72.1);
    }

    #[test]
    fn public_channels_expose_fee_only_when_enabled() {
        let fee_of = |ui: &PaymentChannelsUiSettings, id: &str| {
            crate::models::build_public_payment_channels(ui, &all_gateways_on())
                .into_iter()
                .find(|c| c.id == id)
                .and_then(|c| c.fee_percent)
        };
        let ui = ui_with_fee("alipay", true, 3.0);
        assert_eq!(fee_of(&ui, "alipay"), Some(3.0));
        assert_eq!(fee_of(&ui, "wechat"), None);
        assert_eq!(fee_of(&ui_with_fee("alipay", false, 3.0), "alipay"), None);
    }

    #[test]
    fn channel_fee_percent_validated_on_save() {
        let item = |enabled: bool, percent: f64| PaymentChannelUiItem {
            id: "alipay".to_string(),
            fee_enabled: enabled,
            fee_percent: percent,
            ..Default::default()
        };
        assert!(crate::models::validate_channel_recharge_limits(&[item(true, 3.0)]).is_ok());
        assert!(crate::models::validate_channel_recharge_limits(&[item(true, 50.0)]).is_ok());
        assert!(crate::models::validate_channel_recharge_limits(&[item(false, 0.0)]).is_ok());
        for bad in [0.0, -1.0, 50.01, f64::NAN] {
            assert!(crate::models::validate_channel_recharge_limits(&[item(true, bad)]).is_err());
        }
    }

    #[test]
    fn hyperbc_settlement_records_payment_differences() {
        use crate::api::plugins::pay::payment::hyperbc::{HyperbcPaymentItem, QueryOrderData};

        let mut order = anyway_pending_order();
        order.payment_method = "hyperbc".to_string();
        order.amount = 1000.0;
        order.pay_amount = None;
        let mk_data = |status: i32, code: i32, crypto: &str, order_no: &str| QueryOrderData {
            order_no: order_no.to_string(),
            merchant_order_id: "T1R1".to_string(),
            amount: None,
            currency: None,
            status,
            check_status: Some(code),
            pay_amount: None,
            pay_currency: None,
            payments: Some(vec![HyperbcPaymentItem {
                coin: Some("USDT".to_string()),
                address: None,
                txid: None,
                amount: Some(crypto.to_string()),
                confirm_time: None,
                status: Some(1),
                check_status: Some(code),
                check_code: Some(code),
            }]),
        };
        // 正常支付(1/0)、少付(2/1001)、多付(2/1001)、单号不匹配拦截
        assert_eq!(
            resolve_hyperbc_settlement(&order, &mk_data(1, 0, "150", "CS_1"), 7.0),
            Some((1000.0, None))
        );
        let (under_amt, under_rmk) =
            resolve_hyperbc_settlement(&order, &mk_data(2, 1001, "1", "CS_1"), 7.2).unwrap();
        assert_eq!(under_amt, 7.2);
        assert!(under_rmk.unwrap().contains("少付折算"));
        let (over_amt, over_rmk) =
            resolve_hyperbc_settlement(&order, &mk_data(2, 1001, "200", "CS_1"), 7.0).unwrap();
        assert_eq!(over_amt, 1000.0);
        assert!(over_rmk.unwrap().contains("多付"));
        assert_eq!(
            resolve_hyperbc_settlement(&order, &mk_data(1, 0, "150", "WRONG_NO"), 7.0),
            None
        );
        order.amount = 100.0;
        order.pay_amount = Some(103.0);
        let (amount, remark) = resolve_hyperbc_settlement(&order, &mk_data(2, 1001, "100", "CS_1"), 1.0).unwrap();
        assert_eq!(amount, 97.087379);
        assert!(remark.unwrap().contains("少付折算"));
        let (amount, remark) = resolve_hyperbc_settlement(&order, &mk_data(2, 1001, "103", "CS_1"), 1.0).unwrap();
        assert_eq!(amount, 100.0);
        assert_eq!(remark, None);
        let (amount, remark) = resolve_hyperbc_settlement(&order, &mk_data(2, 1001, "104", "CS_1"), 1.0).unwrap();
        assert_eq!(amount, 100.0);
        assert!(remark.unwrap().contains("多付"));
    }

    fn currency_with_manual(default: &str, rates: &[(&str, f64)]) -> CurrencySettings {
        let mut cur = CurrencySettings {
            default_currency: default.to_string(),
            ..Default::default()
        };
        cur.fx.live_enabled = true;
        cur.fx.currencies = rates
            .iter()
            .map(|(code, rate)| crate::models::FxCurrencyConfig {
                code: code.to_string(),
                manual: true,
                manual_rate: *rate,
                adjust: String::new(),
                adjust_value: 0.0,
                display: true,
            })
            .collect();
        cur
    }

    fn ui_with_currencies(id: &str, currencies: &[&str]) -> PaymentChannelsUiSettings {
        let saved = PaymentChannelsUiSettings {
            channels: vec![PaymentChannelUiItem {
                id: id.to_string(),
                enabled: true,
                currencies: Some(currencies.iter().map(|c| c.to_string()).collect()),
                ..Default::default()
            }],
            ..Default::default()
        };
        merge_payment_channels_ui(Some(saved), &all_gateways_on())
    }

    #[test]
    fn quote_same_currency_keeps_amount() {
        let cur = currency_with_manual("CNY", &[]);
        let ui = merge_payment_channels_ui(None, &all_gateways_on());
        let q = quote_order("wechat", 100.0, &cur, &ui, None, 0).unwrap();
        assert_eq!(q.currency, "CNY");
        assert_eq!(q.amount, 100.0);
        assert_eq!(q.fx_rate, None);
    }

    #[test]
    fn quote_converts_cny_only_channels_and_rounds_up() {
        let cur = currency_with_manual("USD", &[("CNY", 7.123)]);
        let ui = merge_payment_channels_ui(None, &all_gateways_on());
        let q = quote_order("allinpay_wechat", 10.0, &cur, &ui, None, 0).unwrap();
        assert_eq!(q.currency, "CNY");
        assert_eq!(q.amount, 71.23);
        assert_eq!(q.fx_rate, Some(7.123));
        let q = quote_order("alipay", 0.333, &cur, &ui, None, 0).unwrap();
        assert_eq!(q.amount, 2.38);
    }

    #[test]
    fn quote_rejects_cross_currency_without_rate() {
        let cur = currency_with_manual("USD", &[]);
        let ui = merge_payment_channels_ui(None, &all_gateways_on());
        assert!(quote_order("wechat", 10.0, &cur, &ui, None, 0).is_err());
        assert!(quote_order("unknown", 10.0, &cur, &ui, None, 0).is_err());
    }

    #[test]
    fn quote_stripe_uses_configured_currency_minor_unit() {
        let cur = currency_with_manual("CNY", &[("JPY", 20.01)]);
        let ui = ui_with_currencies("stripe", &["JPY"]);
        let q = quote_order("stripe", 10.0, &cur, &ui, None, 0).unwrap();
        assert_eq!(q.currency, "JPY");
        assert_eq!(q.amount, 201.0);

        let ui_antom = ui_with_currencies("antom", &["JPY"]);
        let q_antom = quote_order("antom", 10.0, &cur, &ui_antom, None, 0).unwrap();
        assert_eq!(q_antom.currency, "JPY");
        assert_eq!(q_antom.amount, 201.0);
        assert_eq!(pay_minor_decimals("antom", "JPY"), 0);
        assert_eq!(pay_minor_decimals("antom", "KRW"), 0);
        assert_eq!(pay_minor_decimals("antom", "VND"), 0);
        assert_eq!(pay_minor_decimals("antom", "USD"), 2);
    }

    #[test]
    fn quote_hyperbc_always_uses_default_currency() {
        let cur = currency_with_manual("JPY", &[("USD", 0.007)]);
        let ui = ui_with_currencies("hyperbc", &["USD"]);
        let q = quote_order("hyperbc", 1000.0, &cur, &ui, None, 0).unwrap();
        assert_eq!(q.currency, "JPY");
        assert_eq!(q.amount, 1000.0);
    }

    #[test]
    fn public_channels_disable_cross_currency_without_rate() {
        let cur = currency_with_manual("USD", &[]);
        let ui = merge_payment_channels_ui(None, &all_gateways_on());
        let channels = crate::models::build_public_payment_channels(&ui, &all_gateways_on());
        let channels = annotate_public_channels(channels, &ui, &cur, None, 0);
        let wechat = channels.iter().find(|c| c.id == "wechat").unwrap();
        assert!(!wechat.enabled);
        assert_eq!(wechat.pay_currency.as_deref(), Some("CNY"));
        let stripe = channels.iter().find(|c| c.id == "stripe").unwrap();
        assert!(stripe.enabled);
        assert_eq!(stripe.pay_rate, Some(1.0));
        assert_eq!(stripe.pay_currency.as_deref(), Some("USD"));
    }

    #[test]
    fn recharge_upgrade_ladder_matches_highest_tier_and_prevents_downgrade() {
        use super::resolve_recharge_upgrade_target;
        use crate::models::RechargeUpgradeRule;
        use std::collections::HashMap;

        let rules = vec![
            RechargeUpgradeRule {
                rule_type: "single".to_string(),
                min_amount: 100.0,
                target_group_key: "vip_arts".to_string(),
            },
            RechargeUpgradeRule {
                rule_type: "cumulative".to_string(),
                min_amount: 300.0,
                target_group_key: "vip_plus".to_string(),
            },
            RechargeUpgradeRule {
                rule_type: "single".to_string(),
                min_amount: 500.0,
                target_group_key: "svip_pro".to_string(),
            },
        ];
        let discounts: HashMap<String, f64> = [
            ("default", 1.0),
            ("vip_arts", 0.9),
            ("vip_plus", 0.8),
            ("svip_pro", 0.7),
            ("enterprise", 0.6),
            ("silver", 0.95),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();

        // 1. 默认等级一次性充值 100（累计 100）命中 vip_arts
        let m = resolve_recharge_upgrade_target(
            100.0,
            100.0,
            "single",
            "default",
            "default",
            &[],
            &rules,
            &discounts,
        )
        .unwrap();
        assert_eq!(m.target_group_key, "vip_arts");

        // 2. 已在 vip_arts (100)，本次单笔充值 80 但累计达到 300 -> 命中 cumulative 规则 vip_plus (300)
        let m = resolve_recharge_upgrade_target(
            80.0,
            300.0,
            "single",
            "vip_arts",
            "default",
            &[],
            &rules,
            &discounts,
        )
        .unwrap();
        assert_eq!(m.target_group_key, "vip_plus");

        // 3. 默认等级一次性充值 600（累计 600）命中最高档 svip_pro (500)
        let m = resolve_recharge_upgrade_target(
            600.0,
            600.0,
            "single",
            "default",
            "default",
            &[],
            &rules,
            &discounts,
        )
        .unwrap();
        assert_eq!(m.target_group_key, "svip_pro");

        // 4. 已处于高档阶梯 svip_pro (500)，再次单笔充值 100（累计 700）绝不降级回 vip_plus 或 vip_arts
        assert!(resolve_recharge_upgrade_target(
            100.0,
            700.0,
            "single",
            "svip_pro",
            "default",
            &[],
            &rules,
            &discounts,
        )
        .is_none());

        // 5. 未勾选的其他非默认等级 enterprise 受保护不覆盖；勾选 silver 后允许升级
        assert!(resolve_recharge_upgrade_target(
            100.0,
            100.0,
            "single",
            "enterprise",
            "default",
            &[],
            &rules,
            &discounts,
        )
        .is_none());
        let allowed = vec!["silver".to_string()];
        let m = resolve_recharge_upgrade_target(
            100.0,
            100.0,
            "single",
            "silver",
            "default",
            &allowed,
            &rules,
            &discounts,
        )
        .unwrap();
        assert_eq!(m.target_group_key, "vip_arts");

        // 6. 混合规则中累计门槛数值高于单笔高档门槛（如 cumulative 500 -> vip_arts 0.9折 vs single 200 -> vip_plus 0.8折）
        // 优先按更优折扣命中 vip_plus，且已在 vip_plus 时绝不会被累计 500 反向降级回 vip_arts
        let mixed_rules = vec![
            RechargeUpgradeRule {
                rule_type: "cumulative".to_string(),
                min_amount: 500.0,
                target_group_key: "vip_arts".to_string(),
            },
            RechargeUpgradeRule {
                rule_type: "single".to_string(),
                min_amount: 200.0,
                target_group_key: "vip_plus".to_string(),
            },
        ];
        let m = resolve_recharge_upgrade_target(
            200.0,
            600.0,
            "single",
            "default",
            "default",
            &[],
            &mixed_rules,
            &discounts,
        )
        .unwrap();
        assert_eq!(m.target_group_key, "vip_plus");
        assert!(resolve_recharge_upgrade_target(
            100.0,
            700.0,
            "single",
            "vip_plus",
            "default",
            &[],
            &mixed_rules,
            &discounts,
        )
        .is_none());
    }

    #[test]
    fn recharge_promotion_channel_time_and_tier_matching() {
        use crate::models::{
            parse_promo_timestamp, validate_recharge_promotions, RechargePromoCampaign,
            RechargePromoTier, RechargePromotionSettings,
        };

        let campaign_exact = RechargePromoCampaign {
            id: "promo_1".to_string(),
            name: "拉卡拉双十一活动".to_string(),
            enabled: true,
            start_time: "2026-11-01T00:00:00Z".to_string(),
            end_time: "2026-11-15T23:59:59Z".to_string(),
            is_permanent: false,
            channels: vec!["lakala_alipay".to_string(), "wechat".to_string()],
            match_mode: "exact".to_string(),
            max_gift_cap: None,
            limit_type: "per_user_total".to_string(),
            max_times_per_user: 1,
            tiers: vec![
                RechargePromoTier {
                    recharge_amount: 100.0,
                    gift_amount: 10.0,
                },
                RechargePromoTier {
                    recharge_amount: 500.0,
                    gift_amount: 60.0,
                },
            ],
            granted_count: 0,
            granted_amount: 0.0,
        };

        let active_ts = parse_promo_timestamp("2026-11-04T08:00:00Z").unwrap();
        let expired_ts = parse_promo_timestamp("2026-11-20T00:00:00Z").unwrap();
        assert!(campaign_exact.is_active_at(active_ts));
        assert!(!campaign_exact.is_active_at(expired_ts));

        // 渠道细粒度匹配：lakala_alipay 命中，lakala_wechat 不命中
        assert!(campaign_exact.channel_matches("lakala_alipay"));
        assert!(campaign_exact.channel_matches("wechat"));
        assert!(!campaign_exact.channel_matches("lakala_wechat"));
        assert!(!campaign_exact.channel_matches("alipay"));

        // exact 精确额度匹配：正好 100 送 10，正好 500 送 60，150 不送
        assert_eq!(campaign_exact.match_tier_gift(100.0), Some(10.0));
        assert_eq!(campaign_exact.match_tier_gift(500.0), Some(60.0));
        assert_eq!(campaign_exact.match_tier_gift(150.0), None);
        assert_eq!(campaign_exact.match_tier_gift(50.0), None);

        // tier 阶梯满额匹配：150 命中满 100 档位送 10，600 命中满 500 档位送 60
        let mut campaign_tier = campaign_exact.clone();
        campaign_tier.match_mode = "tier".to_string();
        assert_eq!(campaign_tier.match_tier_gift(150.0), Some(10.0));
        assert_eq!(campaign_tier.match_tier_gift(600.0), Some(60.0));
        assert_eq!(campaign_tier.match_tier_gift(99.99), None);

        // loop 每满循环加赠模式测试（例如每满 100 送 2，充 310 零头不跨档送 6）
        let campaign_loop = RechargePromoCampaign {
            id: "promo_loop".to_string(),
            name: "每满100送2活动".to_string(),
            enabled: true,
            start_time: "2026-11-01T00:00:00Z".to_string(),
            end_time: "2026-11-15T23:59:59Z".to_string(),
            is_permanent: false,
            channels: vec!["alipay".to_string(), "wechat".to_string()],
            match_mode: "loop".to_string(),
            max_gift_cap: None,
            limit_type: "unlimited".to_string(),
            max_times_per_user: 1,
            tiers: vec![RechargePromoTier {
                recharge_amount: 100.0,
                gift_amount: 2.0,
            }],
            granted_count: 0,
            granted_amount: 0.0,
        };
        assert_eq!(campaign_loop.match_tier_gift(50.0), None);
        assert_eq!(campaign_loop.match_tier_gift(100.0), Some(2.0));
        assert_eq!(campaign_loop.match_tier_gift(200.0), Some(4.0));
        assert_eq!(campaign_loop.match_tier_gift(300.0), Some(6.0));
        assert_eq!(campaign_loop.match_tier_gift(310.0), Some(6.0)); // 310 元严格送 6 元
        assert_eq!(campaign_loop.match_tier_gift(399.99), Some(6.0));
        assert_eq!(campaign_loop.match_tier_gift(400.0), Some(8.0));

        // 带有封顶上限测试
        let mut campaign_loop_capped = campaign_loop.clone();
        campaign_loop_capped.max_gift_cap = Some(7.0);
        assert_eq!(campaign_loop_capped.match_tier_gift(300.0), Some(6.0));
        assert_eq!(campaign_loop_capped.match_tier_gift(400.0), Some(7.0)); // 理论送 8，受限于封顶 7 元

        // 校验器验证合法与非法配置
        let valid_settings = RechargePromotionSettings {
            campaigns: vec![campaign_exact.clone()],
        };
        assert!(validate_recharge_promotions(&valid_settings).is_ok());

        // 长期有效活动（无截止时间，仅需起始时间）
        let mut campaign_permanent = campaign_exact.clone();
        campaign_permanent.is_permanent = true;
        campaign_permanent.end_time = "".to_string();
        assert!(campaign_permanent.is_active_at(active_ts));
        assert!(campaign_permanent.is_active_at(expired_ts));
        assert!(validate_recharge_promotions(&RechargePromotionSettings {
            campaigns: vec![campaign_permanent],
        })
        .is_ok());

        let mut dup_tiers = campaign_exact.clone();
        dup_tiers.tiers.push(RechargePromoTier {
            recharge_amount: 100.0,
            gift_amount: 20.0,
        });
        assert!(validate_recharge_promotions(&RechargePromotionSettings {
            campaigns: vec![dup_tiers],
        })
        .is_err());
    }

    #[test]
    fn resolve_frontend_base_url_blocks_cross_origin_and_downgrade() {
        let base = "https://pay.example.invalid";
        // 同源 HTTPS 放行
        assert_eq!(
            resolve_frontend_base_url_from_origin(Some("https://pay.example.invalid"), base),
            "https://pay.example.invalid"
        );
        // 本地开发同主机不同端口放行
        assert_eq!(
            resolve_frontend_base_url_from_origin(
                Some("http://localhost:5173"),
                "http://localhost:3000"
            ),
            "http://localhost:5173"
        );
        // 跨站钓鱼 Origin、userinfo 伪造、协议降级一律拦截并回落至 base_notify_url
        for forged in [
            Some("https://evil-phishing.com"),
            Some("https://pay.example.invalid@evil.com"),
            Some("http://pay.example.invalid"),
            Some("javascript:alert(1)"),
            Some("null"),
            None,
        ] {
            assert_eq!(resolve_frontend_base_url_from_origin(forged, base), base);
        }
    }

    #[test]
    fn parse_flexible_fen_handles_int_str_and_yuan() {
        assert_eq!(parse_flexible_fen(&serde_json::json!(1000)), Some(1000));
        assert_eq!(parse_flexible_fen(&serde_json::json!("1000")), Some(1000));
        assert_eq!(parse_flexible_fen(&serde_json::json!("10.50")), Some(1050));
        assert_eq!(parse_flexible_fen(&serde_json::json!(250.0)), Some(250));
    }

    #[test]
    fn validate_preset_recharge_amount_enforces_toggle() {
        let mut s = CurrencySettings {
            quick_amounts: vec![20.0, 50.0, 100.0],
            allow_custom_recharge_amount: true,
            ..Default::default()
        };
        assert!(validate_preset_recharge_amount(59.0, &s).is_ok());

        s.allow_custom_recharge_amount = false;
        assert!(validate_preset_recharge_amount(50.0, &s).is_ok());
        assert!(validate_preset_recharge_amount(59.0, &s).is_err());
        assert!(validate_preset_recharge_amount(167.0, &s).is_err());

        // 未配置有效预设档位时不误锁死充值
        s.quick_amounts.clear();
        assert!(validate_preset_recharge_amount(59.0, &s).is_ok());
    }

    #[test]
    fn evaluate_pay_order_risk_enforces_zero_consumption_and_rate_caps() {
        // 零消费：前 5 笔（已付 0..=4）放行，达到 5 笔硬拦截
        let under_cap = UserPayRiskStats {
            total_paid: ZERO_CONSUMPTION_MAX_PAID_ORDERS - 1,
            ..Default::default()
        };
        assert!(evaluate_pay_order_risk(true, 0.0, &under_cap).is_ok());

        let at_cap = UserPayRiskStats {
            total_paid: ZERO_CONSUMPTION_MAX_PAID_ORDERS,
            ..Default::default()
        };
        assert!(matches!(
            evaluate_pay_order_risk(true, 0.0, &at_cap),
            Err(AppError::Forbidden(_))
        ));
        // 有真实消费后解除零消费拦截；卡券订单亦不受零消费沉淀限制
        assert!(evaluate_pay_order_risk(true, 0.01, &at_cap).is_ok());
        assert!(evaluate_pay_order_risk(false, 0.0, &at_cap).is_ok());

        // 未支付闭单防刷冷却
        let unpaid_spam = UserPayRiskStats {
            unpaid_closed_24h: PAY_ORDER_USER_MAX_UNPAID_CLOSED_PER_DAY,
            ..Default::default()
        };
        assert!(matches!(
            evaluate_pay_order_risk(true, 10.0, &unpaid_spam),
            Err(AppError::TooManyRequests(_))
        ));

        // 10 分钟 / 24 小时拉单频控
        let burst_10m = UserPayRiskStats {
            recent_10m: PAY_ORDER_USER_MAX_PER_10M,
            ..Default::default()
        };
        assert!(matches!(
            evaluate_pay_order_risk(true, 10.0, &burst_10m),
            Err(AppError::TooManyRequests(_))
        ));

        let burst_24h = UserPayRiskStats {
            recent_24h: PAY_ORDER_USER_MAX_PER_DAY,
            ..Default::default()
        };
        assert!(matches!(
            evaluate_pay_order_risk(true, 10.0, &burst_24h),
            Err(AppError::TooManyRequests(_))
        ));
    }
}
