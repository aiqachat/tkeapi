/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::complete_recharge_payment_common;
use super::payment::alipay::AlipayClient;
use super::payment::allinpay::AllinpayClient;
use super::payment::antom::AntomClient;
use super::payment::anyway::AnywayClient;
use super::payment::hyperbc::HyperbcClient;
use super::payment::lakala::LakalaClient;
use super::payment::stripe::StripeClient;
use super::payment::wechat::WechatClient;
use crate::error::{AppError, AppResult};
use crate::models::order::Order;
use crate::time_system::{parse_flexible_ts, DbTs};
use crate::AppState;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

#[derive(Debug, Clone)]
pub enum RemotePaymentCheck {
    Paid {
        trade_no: Option<String>,
        paid_at: Option<DbTs>,
        settle_amount: Option<f64>,
        audit_remark: Option<String>,
    },
    Pending,
    Closed,
    Error(String),
}

impl RemotePaymentCheck {
    fn paid(trade_no: Option<String>, paid_at: Option<DbTs>) -> Self {
        Self::Paid {
            trade_no,
            paid_at,
            settle_amount: None,
            audit_remark: None,
        }
    }

    pub fn to_status_and_message(&self) -> (&'static str, String) {
        match self {
            Self::Paid { trade_no, .. } => (
                "third_party_paid",
                format!(
                    "支付机构已扣款成功 (流水号: {})，订单已更新为待确认入账",
                    trade_no.as_deref().unwrap_or("-")
                ),
            ),
            Self::Closed => ("closed", "支付机构显示该交易已关闭或撤销".to_string()),
            Self::Pending => ("pending", "支付机构显示该订单仍未支付或未创建".to_string()),
            Self::Error(err) => ("error", format!("向支付机构查单失败: {}", err)),
        }
    }
}

/// 通用快捷读取并反序列化支付网关配置，已内置 enabled 校验
async fn load_payment_config<T: serde::de::DeserializeOwned>(
    state: &AppState,
    key: &str,
    name: &str,
    is_enabled: impl FnOnce(&T) -> bool,
) -> Result<T, RemotePaymentCheck> {
    let sql = state.db.format_query("SELECT value FROM settings WHERE key = ?");
    let raw: Option<String> = sqlx::query_scalar(&sql)
        .bind(key)
        .fetch_optional(&state.db.pool)
        .await
        .map_err(|e| RemotePaymentCheck::Error(format!("读取{}配置失败: {:?}", name, e)))?;

    let config: T = serde_json::from_str(&raw.unwrap_or_default())
        .map_err(|_| RemotePaymentCheck::Error(format!("{}未配置", name)))?;

    if !is_enabled(&config) {
        return Err(RemotePaymentCheck::Error(format!("{}未开启", name)));
    }
    Ok(config)
}

/// 向支付机构查询单笔订单在第三方平台的实际支付状态
pub async fn query_remote_payment(state: &AppState, order: &Order) -> RemotePaymentCheck {
    match order.payment_method.as_str() {
        #[cfg(feature = "commercial_plugins")]
        "artsapi_pay" => crate::api::plugins::merchant_pay::merchant::remote(state, order).await,
        "alipay" => {
            let config = match load_payment_config(state, "payment_alipay", "支付宝", |c: &crate::models::PaymentAlipaySettings| c.enabled).await {
                Ok(c) => c,
                Err(e) => return e,
            };
            let client = AlipayClient::new(config);
            match client.query_order(&order.out_trade_no).await {
                Ok(res) => {
                    if res.code == "10000" {
                        let status_str = res.trade_status.unwrap_or_default();
                        if status_str == "TRADE_SUCCESS" || status_str == "TRADE_FINISHED" {
                            if let Some(ref raw) = res.raw_json {
                                if let Ok(s) = serde_json::to_string(raw) {
                                    super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                                }
                            }
                            let paid_fen = res
                                .total_amount
                                .as_deref()
                                .and_then(super::parse_yuan_to_fen);
                            if paid_fen != Some(super::amount_to_fen(order.expected_pay_amount())) {
                                return RemotePaymentCheck::Error(
                                    "支付宝实收金额与订单应收金额不符".to_string(),
                                );
                            }
                            let paid_at = res.send_pay_date.and_then(|s| parse_flexible_ts(&s).map(DbTs::from_utc));
                            RemotePaymentCheck::paid(res.trade_no, paid_at)
                        } else if status_str == "TRADE_CLOSED" {
                            if let Some(ref raw) = res.raw_json {
                                if let Ok(s) = serde_json::to_string(raw) {
                                    super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                                }
                            }
                            RemotePaymentCheck::Closed
                        } else {
                            RemotePaymentCheck::Pending
                        }
                    } else if res.code == "40004"
                        && res.sub_code.as_deref() == Some("ACQ.TRADE_NOT_EXIST")
                    {
                        RemotePaymentCheck::Pending
                    } else {
                        RemotePaymentCheck::Error(format!(
                            "支付宝返回 code={}, msg={:?}",
                            res.code, res.sub_msg
                        ))
                    }
                }
                Err(e) => RemotePaymentCheck::Error(format!("支付宝查单请求异常: {:?}", e)),
            }
        }
        "wechat" => {
            let config = match load_payment_config(state, "payment_wechat", "微信支付", |c: &crate::models::PaymentWechatSettings| c.enabled).await {
                Ok(c) => c,
                Err(e) => return e,
            };
            let client = WechatClient::new(config);
            match client.query_order(&order.out_trade_no).await {
                Ok(res) => match res.trade_state.as_str() {
                    "SUCCESS" => {
                        if let Some(ref raw) = res.raw_json {
                            if let Ok(s) = serde_json::to_string(raw) {
                                super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                            }
                        }
                        let Some(paid_fen) = res
                            .raw_json
                            .as_ref()
                            .and_then(|v| v["amount"]["total"].as_i64())
                        else {
                            return RemotePaymentCheck::Error(
                                "微信支付查单响应缺少实收金额，已拒绝自动入账".to_string(),
                            );
                        };
                        if paid_fen != super::amount_to_fen(order.expected_pay_amount()) {
                            return RemotePaymentCheck::Error(
                                "微信支付实收金额与订单应收金额不符".to_string(),
                            );
                        }
                        let paid_at = res.success_time.and_then(|s| parse_flexible_ts(&s).map(DbTs::from_utc));
                        RemotePaymentCheck::paid(res.transaction_id, paid_at)
                    }
                    "CLOSED" | "REVOKED" => {
                        if let Some(ref raw) = res.raw_json {
                            if let Ok(s) = serde_json::to_string(raw) {
                                super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                            }
                        }
                        RemotePaymentCheck::Closed
                    }
                    _ => RemotePaymentCheck::Pending,
                },
                Err(e) => RemotePaymentCheck::Error(format!("微信查单请求异常: {:?}", e)),
            }
        }
        "stripe" => {
            let config = match load_payment_config(state, "payment_stripe", "Stripe", |c: &crate::models::PaymentStripeSettings| c.enabled).await {
                Ok(c) => c,
                Err(e) => return e,
            };
            let Some(ref session_id) = order.trade_no else {
                return RemotePaymentCheck::Pending;
            };
            let client = StripeClient::new(config);
            match client.query_checkout_session(session_id).await {
                Ok(res) => {
                    if res.payment_status == "paid" {
                        let (Some(expected_cur), Some(actual_cur)) =
                            (order.pay_currency.as_deref(), res.currency.as_deref())
                        else {
                            return RemotePaymentCheck::Error(
                                "Stripe 查单缺少币种信息，已拒绝自动入账".to_string(),
                            );
                        };
                        let expected_minor = client
                            .to_minor_units(order.expected_pay_amount(), expected_cur);
                        if !actual_cur.eq_ignore_ascii_case(expected_cur)
                            || res.amount_total != Some(expected_minor)
                        {
                            return RemotePaymentCheck::Error(
                                "Stripe 实收金额或币种与订单应收不符".to_string(),
                            );
                        }
                        RemotePaymentCheck::paid(Some(session_id.clone()), None)
                    } else {
                        RemotePaymentCheck::Pending
                    }
                }
                Err(e) => RemotePaymentCheck::Error(format!("Stripe查单请求异常: {:?}", e)),
            }
        }
        "infini" => {
            // 已关闭的新单入口不影响在途订单查单。
            let config: crate::models::PaymentInfiniSettings = match crate::api::settings::get_setting(
                state, "payment_infini", Default::default(),
            ).await {
                Ok(config) => config,
                Err(e) => return RemotePaymentCheck::Error(e.to_string()),
            };
            let Some(id) = order.trade_no.as_deref().filter(|id| !id.is_empty()) else {
                return RemotePaymentCheck::Error("缺少 Infini 订单号".into());
            };
            match config.query_order(id).await {
                Err(e) => RemotePaymentCheck::Error(format!("Infini 查单失败: {e}")),
                Ok(remote) if !remote.matches_order(order) => RemotePaymentCheck::Error("Infini 订单核验未通过".into()),
                Ok(remote) if remote.fully_paid() => RemotePaymentCheck::paid(order.trade_no.clone(), None),
                Ok(remote) if remote.expired_unpaid() => RemotePaymentCheck::Closed,
                Ok(remote) if matches!(remote.status.as_str(), "pending" | "processing") => RemotePaymentCheck::Pending,
                Ok(remote) => RemotePaymentCheck::Error(format!("Infini 订单状态 {}，请核对实收金额", remote.status)),
            }
        }
        "anyway" => {
            let config = match load_payment_config(state, "payment_anyway", "Anyway", |c: &crate::models::PaymentAnywaySettings| c.enabled).await {
                Ok(c) => c,
                Err(e) => return e,
            };
            let Some(ref session_id) = order.trade_no else {
                return RemotePaymentCheck::Pending;
            };
            let client = AnywayClient::new(config);
            let session = match client.get_checkout_session(session_id).await {
                Ok(s) => s,
                Err(e) => return RemotePaymentCheck::Error(format!("Anyway查单请求异常: {:?}", e)),
            };
            // Session 的 COMPLETE 不代表已到账，支付状态以订单为准
            let Some(anyway_order_id) = session.order_id.as_deref() else {
                return match session.status.as_str() {
                    "EXPIRED" | "FAILED" => RemotePaymentCheck::Closed,
                    _ => RemotePaymentCheck::Pending,
                };
            };
            match client.get_order(anyway_order_id).await {
                Ok(remote) if !remote.is_paid() => RemotePaymentCheck::Pending,
                Ok(remote) if super::anyway_settlement_verified(order, &remote) => {
                    RemotePaymentCheck::paid(Some(session_id.clone()), None)
                }
                Ok(_) => RemotePaymentCheck::Error("Anyway 订单入账核验未通过".to_string()),
                Err(e) => RemotePaymentCheck::Error(format!("Anyway查单请求异常: {:?}", e)),
            }
        }
        m if m.starts_with("allinpay") => {
            let config = match load_payment_config(state, "payment_allinpay", "通联支付", |c: &crate::models::PaymentAllinpaySettings| c.enabled).await {
                Ok(c) => c,
                Err(e) => return e,
            };
            let client = AllinpayClient::new(config);
            match client.query_order(&order.out_trade_no).await {
                Ok(res) => match res.trxstatus.as_deref() {
                    Some("0000") => {
                        let paid_fen = res
                            .trxamt
                            .as_deref()
                            .and_then(|s| s.trim().parse::<i64>().ok());
                        if paid_fen != Some(super::amount_to_fen(order.expected_pay_amount())) {
                            return RemotePaymentCheck::Error(
                                "通联支付实收金额与订单应收金额不符".to_string(),
                            );
                        }
                        RemotePaymentCheck::paid(res.trxid, None)
                    }
                    // 通联明确的关闭/撤销/失败终态：2008(冲正撤销)、3044(已撤销)、3008(交易关闭)及 3xxx 失败类终态
                    Some(s) if s == "2008" || s == "3044" || s.starts_with('3') => {
                        RemotePaymentCheck::Closed
                    }
                    // 2000(交易处理中/待付款)、1001(未建立流水)及其他在途状态，保持 Pending 继续等待
                    _ => RemotePaymentCheck::Pending,
                },
                Err(e) => RemotePaymentCheck::Error(format!("通联查单请求异常: {:?}", e)),
            }
        }
        m if m.starts_with("lakala") => {
            let config = match load_payment_config(state, "payment_lakala", "拉卡拉支付", |c: &crate::models::PaymentLakalaSettings| c.enabled).await {
                Ok(c) => c,
                Err(e) => return e,
            };
            let client = LakalaClient::new(config);
            match client.query_order(&order.out_trade_no).await {
                Ok(res) => {
                    let is_success = res.code.as_deref() == Some("BBS00000")
                        || res.code.as_deref() == Some("000000")
                        || res.code.as_deref() == Some("SUCCESS");
                    if !is_success {
                        return RemotePaymentCheck::Pending;
                    }
                    let state_str = res.resp_data.as_ref().and_then(|d| d.trade_state.as_deref()).unwrap_or("");
                    if state_str == "SUCCESS" {
                        if let Some(ref raw) = res.raw_json {
                            if let Ok(s) = serde_json::to_string(raw) {
                                super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                            }
                        }
                        let paid_fen = res
                            .resp_data
                            .as_ref()
                            .and_then(|d| d.total_amount.as_ref())
                            .and_then(super::parse_flexible_fen);
                        if paid_fen != Some(super::amount_to_fen(order.expected_pay_amount())) {
                            return RemotePaymentCheck::Error(
                                "拉卡拉实收金额与订单应收金额不符".to_string(),
                            );
                        }
                        let trade_no = res.resp_data.as_ref().and_then(|d| d.trade_no.clone());
                        let paid_at = res
                            .resp_data
                            .as_ref()
                            .and_then(|d| d.pay_time.as_deref())
                            .and_then(|s| parse_flexible_ts(s).map(DbTs::from_utc));
                        RemotePaymentCheck::paid(trade_no, paid_at)
                    } else if state_str == "CLOSED" || state_str == "REVOKED" {
                        if let Some(ref raw) = res.raw_json {
                            if let Ok(s) = serde_json::to_string(raw) {
                                super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                            }
                        }
                        RemotePaymentCheck::Closed
                    } else {
                        RemotePaymentCheck::Pending
                    }
                }
                Err(e) => RemotePaymentCheck::Error(format!("拉卡拉查单请求异常: {:?}", e)),
            }
        }
        "hyperbc" => {
            let config = match load_payment_config(state, "payment_hyperbc", "HyperBC", |c: &crate::models::PaymentHyperbcSettings| c.enabled).await {
                Ok(c) => c,
                Err(e) => return e,
            };
            let Some(ref hyperbc_order_no) = order.trade_no else {
                return RemotePaymentCheck::Pending;
            };
            let rate = config.crypto_exchange_rate;
            let client = HyperbcClient::new(config);
            match client.query_order(hyperbc_order_no).await {
                Ok(res) => {
                    if let Some((settle, remark)) =
                        super::resolve_hyperbc_settlement(order, &res, rate)
                    {
                        RemotePaymentCheck::Paid {
                            trade_no: Some(res.order_no),
                            paid_at: None,
                            settle_amount: Some(settle),
                            audit_remark: remark,
                        }
                    } else if res.status == 10 {
                        RemotePaymentCheck::Closed
                    } else {
                        RemotePaymentCheck::Pending
                    }
                }
                Err(e) => RemotePaymentCheck::Error(format!("HyperBC查单请求异常: {:?}", e)),
            }
        }
        "antom" => {
            let config = match load_payment_config(
                state,
                "payment_antom",
                "Antom全球支付",
                |c: &crate::models::PaymentAntomSettings| c.enabled,
            )
            .await
            {
                Ok(c) => c,
                Err(e) => return e,
            };
            let client = AntomClient::new(config);
            match client.query_payment(&order.out_trade_no).await {
                Ok(res) => {
                    let st = res.payment_status.as_deref().unwrap_or_default();
                    if st.eq_ignore_ascii_case("SUCCESS") {
                        if let Ok(s) = serde_json::to_string(&res) {
                            super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                        }
                        if let (Some(existing_trade_no), Some(remote_payment_id)) = (
                            order.trade_no.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                            res.payment_id.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                        ) {
                            if !super::merchant_id_matches(existing_trade_no, Some(remote_payment_id)) {
                                return RemotePaymentCheck::Error(
                                    "Antom返回交易单号与订单已绑定单号不符".to_string(),
                                );
                            }
                        }
                        let Some(ref amt) = res.payment_amount else {
                            return RemotePaymentCheck::Error(
                                "Antom查单返回缺少 paymentAmount".to_string(),
                            );
                        };
                        let Some(val_str) = amt.value.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                            return RemotePaymentCheck::Error(
                                "Antom查单返回缺少 paymentAmount.value".to_string(),
                            );
                        };
                        let Some(remote_currency) = amt.currency.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
                            return RemotePaymentCheck::Error(
                                "Antom查单返回缺少 paymentAmount.currency".to_string(),
                            );
                        };
                        let expected_currency = order
                            .pay_currency
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .unwrap_or("USD");
                        if !remote_currency.eq_ignore_ascii_case(expected_currency) {
                            return RemotePaymentCheck::Error(format!(
                                "Antom实收币种({})与订单应收币种({})不符",
                                remote_currency, expected_currency
                            ));
                        }
                        let expected_val =
                            AntomClient::to_minor_units_str(order.expected_pay_amount(), expected_currency);
                        if val_str != expected_val {
                            return RemotePaymentCheck::Error(
                                "Antom实收金额与订单应收金额不符".to_string(),
                            );
                        }
                        RemotePaymentCheck::paid(res.payment_id, None)
                    } else if st.eq_ignore_ascii_case("FAIL") || st.eq_ignore_ascii_case("CANCELLED") {
                        if let Ok(s) = serde_json::to_string(&res) {
                            super::save_order_channel_detail(state, &order.out_trade_no, &s).await;
                        }
                        RemotePaymentCheck::Closed
                    } else {
                        RemotePaymentCheck::Pending
                    }
                }
                Err(e) => RemotePaymentCheck::Error(format!("Antom查单请求异常: {:?}", e)),
            }
        }
        _ => RemotePaymentCheck::Pending,
    }
}

/// 执行单笔待支付订单的主动对账核查
/// 核心防资损红线：若机构已支付，仅置为 third_party_paid，绝对不无脑加余额！
pub async fn poll_and_reconcile_order(state: &AppState, order: &Order) -> RemotePaymentCheck {
    let check = query_remote_payment(state, order).await;
    let now = DbTs::now();
    match &check {
        RemotePaymentCheck::Paid {
            trade_no,
            paid_at,
            settle_amount,
            audit_remark,
        } => {
            let final_amount = settle_amount.unwrap_or(order.amount);
            let _ = sqlx::query(&state.db.format_query(
                "UPDATE orders SET status = 'third_party_paid', amount = ?, trade_no = COALESCE(?, trade_no), paid_at = COALESCE(?, paid_at), audit_remark = COALESCE(?, NULLIF(audit_remark, ''), ''), last_polled_at = ? WHERE out_trade_no = ? AND status = 'pending'",
            ))
            .bind(final_amount)
            .bind(trade_no.as_deref())
            .bind(paid_at)
            .bind(audit_remark.as_deref())
            .bind(&now)
            .bind(&order.out_trade_no)
            .execute(&state.db.pool)
            .await;

            tracing::warn!(
                "[支付对账] ⚠️ 发现上游已支付未同步订单: out_trade_no={}, method={}, amount={:.2}, 已置为 third_party_paid 待人工审核",
                order.out_trade_no,
                order.payment_method,
                final_amount
            );
        }
        RemotePaymentCheck::Closed => {
            // 扫码单记 expired，不计入闭单冷却
            let _ = sqlx::query(&state.db.format_query(
                "UPDATE orders SET status = CASE WHEN qr_expires_at IS NOT NULL THEN 'expired' ELSE 'closed' END, last_polled_at = ? WHERE out_trade_no = ? AND status = 'pending'",
            ))
            .bind(&now)
            .bind(&order.out_trade_no)
            .execute(&state.db.pool)
            .await;
            tracing::info!("[支付对账] 订单在支付机构已关闭: {}", order.out_trade_no);
        }
        RemotePaymentCheck::Pending | RemotePaymentCheck::Error(_) => {
            let _ = sqlx::query(&state.db.format_query(
                "UPDATE orders SET last_polled_at = ? WHERE out_trade_no = ? AND status = 'pending'",
            ))
            .bind(&now)
            .bind(&order.out_trade_no)
            .execute(&state.db.pool)
            .await;
        }
    }
    check
}

/// 启动未支付订单的阶梯退避主动查单 Leader 任务
pub fn start_order_reconcile_worker(
    state: Arc<AppState>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        tracing::info!("🔄 [支付对账] 阶梯退避查单 Worker 已启动");
        let mut interval = tokio::time::interval(Duration::from_secs(15));
        loop {
            tokio::select! {
                _ = interval.tick() => {}
                _ = shutdown_rx.changed() => {
                    tracing::info!("🛑 [支付对账] 收到退出信号，阶梯退避查单 Worker 已停止");
                    return;
                }
            }

            if *shutdown_rx.borrow() {
                return;
            }

            // 1. 先将超过 4 小时的未支付订单批量超时关闭（扫码单记 expired；全渠道下单有效期已统一为 2 小时，预留 2 小时缓冲）
            let _ = sqlx::query(
                "UPDATE orders SET status = CASE WHEN qr_expires_at IS NOT NULL THEN 'expired' ELSE 'closed' END WHERE status = 'pending' AND created_at < NOW() - INTERVAL '4 hours'",
            )
            .execute(&state.db.pool)
            .await;

            // 2. 按退避窗口直接筛选到期该查的待支付订单（走 idx_orders_pending_poll 部分索引轮转有序扫描）
            let pending_orders: Vec<Order> = match sqlx::query_as(
                "SELECT * FROM orders \
                 WHERE status = 'pending' \
                   AND created_at >= NOW() - INTERVAL '4 hours' \
                   AND created_at <= NOW() - INTERVAL '3 minutes' \
                   AND (last_polled_at IS NULL \
                        OR last_polled_at <= NOW() - CASE \
                             WHEN created_at >= NOW() - INTERVAL '10 minutes' THEN INTERVAL '1 minute' \
                             WHEN created_at >= NOW() - INTERVAL '30 minutes' THEN INTERVAL '2 minutes' \
                             WHEN created_at >= NOW() - INTERVAL '2 hours' THEN INTERVAL '15 minutes' \
                             ELSE INTERVAL '1 hour' \
                           END) \
                 ORDER BY last_polled_at ASC NULLS FIRST, created_at ASC LIMIT 30",
            )
            .fetch_all(&state.db.pool)
            .await
            {
                Ok(list) => list,
                Err(e) => {
                    tracing::warn!("[支付对账] 扫描待对账订单失败: {:?}", e);
                    continue;
                }
            };

            for order in pending_orders {
                poll_and_reconcile_order(&state, &order).await;
            }
        }
    })
}

/// 快捷校验并获取处于 third_party_paid 状态的目标订单
async fn fetch_third_party_paid_order(state: &AppState, out_trade_no: &str) -> AppResult<Order> {
    let order: Option<Order> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM orders WHERE out_trade_no = ?"),
    )
    .bind(out_trade_no)
    .fetch_optional(&state.db.pool)
    .await?;

    let order = order.ok_or_else(|| AppError::NotFound("订单不存在".to_string()))?;
    if order.status != "third_party_paid" {
        return Err(AppError::BadRequest(format!(
            "仅支持机构已支付(未入账)状态的订单进行操作，当前状态: {}",
            order.status
        )));
    }
    Ok(order)
}

/// 管理员人工确认充值入账（加余额 + 变 paid）
pub async fn admin_confirm_credit(
    state: &Arc<AppState>,
    out_trade_no: &str,
    operator: &str,
    remark: Option<&str>,
) -> AppResult<()> {
    let order = fetch_third_party_paid_order(state, out_trade_no).await?;
    let default_remark = format!("管理员 [{}] 确认补发入账", operator);
    let audit_remark = remark.unwrap_or(&default_remark);

    let success = complete_recharge_payment_common(
        state,
        out_trade_no,
        order.amount,
        &order.user_id,
        &order.payment_method,
        "人工确认入账",
        order.trade_no.as_deref(),
        Some(operator),
        Some(audit_remark),
    )
    .await?;

    if !success {
        return Err(AppError::BadRequest(
            "订单已被其他管理员处理或已入账".to_string(),
        ));
    }

    Ok(())
}

/// 管理员仅标记已平账（防重复加款：不加余额 + 变 paid）
pub async fn admin_mark_settled(
    state: &Arc<AppState>,
    out_trade_no: &str,
    operator: &str,
    remark: Option<&str>,
) -> AppResult<()> {
    let order = fetch_third_party_paid_order(state, out_trade_no).await?;
    let default_remark = format!("管理员 [{}] 线下已补发，仅平账", operator);
    let audit_remark = remark.unwrap_or(&default_remark);
    let now = DbTs::now();

    let result = sqlx::query(&state.db.format_query(
        "UPDATE orders SET status = 'paid', paid_at = COALESCE(paid_at, ?), audited_by = ?, audit_remark = ? WHERE out_trade_no = ? AND status = 'third_party_paid'",
    ))
    .bind(&now)
    .bind(operator)
    .bind(audit_remark)
    .bind(out_trade_no)
    .execute(&state.db.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::BadRequest(
            "订单已被其他管理员处理或已入账".to_string(),
        ));
    }

    tracing::warn!(
        "[支付平账] ⚠️ 管理员 [{}] 仅标记已平账(未加余额): out_trade_no={}, amount={:.2}, 备注: {}",
        operator,
        out_trade_no,
        order.amount,
        audit_remark
    );

    Ok(())
}

/// 批量补拉订单在第三方渠道（支付宝、微信、拉卡拉）的原始详情 JSON 并落库缓存
pub async fn batch_fetch_channel_details(
    state: &Arc<AppState>,
    orders: Vec<Order>,
    force_refresh: bool,
) -> std::collections::HashMap<String, String> {
    use futures::StreamExt;
    let mut results = std::collections::HashMap::new();
    let mut to_fetch = Vec::new();

    for order in orders {
        if !force_refresh && !order.channel_detail_json.trim().is_empty() {
            results.insert(order.out_trade_no, order.channel_detail_json);
            continue;
        }
        let m = order.payment_method.as_str();
        if m == "alipay" || m == "wechat" || m == "lakala" || m.starts_with("lakala") || m == "antom" {
            to_fetch.push(order);
        }
    }

    if to_fetch.is_empty() {
        return results;
    }

    // 一次性预加载所需的支付渠道配置（历史订单查单只要求密钥完整，不强求当前 enabled 开关）
    let need_alipay = to_fetch.iter().any(|o| o.payment_method == "alipay");
    let need_wechat = to_fetch.iter().any(|o| o.payment_method == "wechat");
    let need_lakala = to_fetch
        .iter()
        .any(|o| o.payment_method == "lakala" || o.payment_method.starts_with("lakala"));
    let need_antom = to_fetch.iter().any(|o| o.payment_method == "antom");

    let alipay_cfg = if need_alipay {
        let raw: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_alipay'"),
        )
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten();
        raw.and_then(|s| serde_json::from_str::<crate::models::PaymentAlipaySettings>(&s).ok())
            .filter(|c| !c.app_id.trim().is_empty() && !c.private_key.trim().is_empty())
    } else {
        None
    };

    let wechat_cfg = if need_wechat {
        let raw: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_wechat'"),
        )
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten();
        raw.and_then(|s| serde_json::from_str::<crate::models::PaymentWechatSettings>(&s).ok())
            .filter(|c| !c.mchid.trim().is_empty() && !c.private_key.trim().is_empty())
    } else {
        None
    };

    let lakala_cfg = if need_lakala {
        let raw: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_lakala'"),
        )
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten();
        raw.and_then(|s| serde_json::from_str::<crate::models::PaymentLakalaSettings>(&s).ok())
            .filter(|c| !c.merchant_no.trim().is_empty() && !c.merchant_private_key.trim().is_empty())
    } else {
        None
    };

    let antom_cfg = if need_antom {
        let raw: Option<String> = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT value FROM settings WHERE key = 'payment_antom'"),
        )
        .fetch_optional(&state.db.pool)
        .await
        .ok()
        .flatten();
        raw.and_then(|s| serde_json::from_str::<crate::models::PaymentAntomSettings>(&s).ok())
            .filter(|c| !c.client_id.trim().is_empty() && !c.merchant_private_key.trim().is_empty())
    } else {
        None
    };

    let fetched: Vec<(String, String)> = futures::stream::iter(to_fetch)
        .map(|order| {
            let state = state.clone();
            let alipay_cfg = alipay_cfg.clone();
            let wechat_cfg = wechat_cfg.clone();
            let lakala_cfg = lakala_cfg.clone();
            let antom_cfg = antom_cfg.clone();
            async move {
                let is_final_order = order.status != "pending";
                let m = order.payment_method.as_str();

                if m == "alipay" {
                    let Some(cfg) = alipay_cfg else {
                        return None;
                    };
                    let client = AlipayClient::new(cfg);
                    match tokio::time::timeout(
                        Duration::from_secs(6),
                        client.query_order(&order.out_trade_no),
                    )
                    .await
                    {
                        Ok(Ok(res)) => {
                            if res.code == "10000" {
                                if let Some(raw) = res.raw_json {
                                    if let Ok(json_str) = serde_json::to_string(&raw) {
                                        let ts = res.trade_status.as_deref().unwrap_or("");
                                        if is_final_order
                                            || ts == "TRADE_SUCCESS"
                                            || ts == "TRADE_FINISHED"
                                            || ts == "TRADE_CLOSED"
                                        {
                                            super::save_order_channel_detail(
                                                &state,
                                                &order.out_trade_no,
                                                &json_str,
                                            )
                                            .await;
                                        }
                                        return Some((order.out_trade_no, json_str));
                                    }
                                }
                            } else if res.code == "40004"
                                && res.sub_code.as_deref() == Some("ACQ.TRADE_NOT_EXIST")
                            {
                                let empty_json = serde_json::json!({
                                    "_synced": true,
                                    "_empty": true,
                                    "code": res.code,
                                    "sub_code": "ACQ.TRADE_NOT_EXIST",
                                    "sub_msg": "用户在支付宝侧未扫码或未产生交易记录"
                                })
                                .to_string();
                                if is_final_order {
                                    super::save_order_channel_detail(
                                        &state,
                                        &order.out_trade_no,
                                        &empty_json,
                                    )
                                    .await;
                                }
                                return Some((order.out_trade_no, empty_json));
                            }
                        }
                        _ => {}
                    }
                    None
                } else if m == "wechat" {
                    let Some(cfg) = wechat_cfg else {
                        return None;
                    };
                    let client = WechatClient::new(cfg);
                    match tokio::time::timeout(
                        Duration::from_secs(6),
                        client.query_order(&order.out_trade_no),
                    )
                    .await
                    {
                        Ok(Ok(res)) => {
                            if let Some(raw) = res.raw_json {
                                if let Ok(json_str) = serde_json::to_string(&raw) {
                                    if is_final_order || res.trade_state != "NOTPAY" {
                                        super::save_order_channel_detail(
                                            &state,
                                            &order.out_trade_no,
                                            &json_str,
                                        )
                                        .await;
                                    }
                                    return Some((order.out_trade_no, json_str));
                                }
                            }
                        }
                        _ => {}
                    }
                    None
                } else if m == "lakala" || m.starts_with("lakala") {
                    let Some(cfg) = lakala_cfg else {
                        return None;
                    };
                    let client = LakalaClient::new(cfg);
                    match tokio::time::timeout(
                        Duration::from_secs(6),
                        client.query_order(&order.out_trade_no),
                    )
                    .await
                    {
                        Ok(Ok(res)) => {
                            let code = res.code.as_deref().unwrap_or("");
                            let is_ok =
                                code == "BBS00000" || code == "000000" || code == "SUCCESS";
                            if is_ok {
                                if let Some(raw) = res.raw_json {
                                    if let Ok(json_str) = serde_json::to_string(&raw) {
                                        let ts = res
                                            .resp_data
                                            .as_ref()
                                            .and_then(|d| d.trade_state.as_deref())
                                            .unwrap_or("");
                                        if is_final_order || ts == "SUCCESS" || ts == "CLOSED" {
                                            super::save_order_channel_detail(
                                                &state,
                                                &order.out_trade_no,
                                                &json_str,
                                            )
                                            .await;
                                        }
                                        return Some((order.out_trade_no, json_str));
                                    }
                                }
                            } else {
                                let empty_json = serde_json::json!({
                                    "_synced": true,
                                    "_empty": true,
                                    "code": res.code,
                                    "msg": res.msg.unwrap_or_else(|| "渠道未返回该订单记录".to_string())
                                })
                                .to_string();
                                if is_final_order {
                                    super::save_order_channel_detail(
                                        &state,
                                        &order.out_trade_no,
                                        &empty_json,
                                    )
                                    .await;
                                }
                                return Some((order.out_trade_no, empty_json));
                            }
                        }
                        _ => {}
                    }
                    None
                } else if m == "antom" {
                    let Some(cfg) = antom_cfg else {
                        return None;
                    };
                    let client = AntomClient::new(cfg);
                    match tokio::time::timeout(
                        Duration::from_secs(6),
                        client.query_payment(&order.out_trade_no),
                    )
                    .await
                    {
                        Ok(Ok(res)) => {
                            let json_str = res
                                .raw_json
                                .as_ref()
                                .and_then(|v| serde_json::to_string(v).ok())
                                .or_else(|| serde_json::to_string(&res).ok());
                            if let Some(json_str) = json_str {
                                let st = res.payment_status.as_deref().unwrap_or("");
                                if is_final_order || st == "SUCCESS" {
                                    super::save_order_channel_detail(
                                        &state,
                                        &order.out_trade_no,
                                        &json_str,
                                    )
                                    .await;
                                }
                                return Some((order.out_trade_no, json_str));
                            }
                        }
                        _ => {}
                    }
                    None
                } else {
                    None
                }
            }
        })
        .buffer_unordered(5)
        .filter_map(|item| async move { item })
        .collect()
        .await;

    for (no, detail) in fetched {
        results.insert(no, detail);
    }

    results
}
