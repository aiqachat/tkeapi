/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#[cfg(feature = "commercial_plugins")]
pub mod asset_convert;
pub mod billing_pipeline;
pub mod cache_control;
pub mod cascade;
pub mod channel_quota;
pub mod domain_pool;
pub mod forward;
pub mod ha;
pub use ha::rule as ha_rule;
pub mod image;
#[cfg(feature = "commercial_plugins")]
pub(crate) mod merchant_reservation;
#[cfg(feature = "commercial_plugins")]
pub(crate) mod ark_task_ownership;
pub mod model_last_used;
pub mod native;
pub mod pricing;
pub mod proxy;
pub mod quota_memory;
pub mod relay_settings;
pub mod router;
pub mod stream;
pub mod task;
pub mod token_quota;
pub mod upstream_headers;
pub mod url_utils;
pub mod usage_extractor;
pub mod usage_stats;
pub mod voucher;
pub mod vendor_callback;
pub mod video;

#[cfg(not(feature = "commercial_plugins"))]
pub mod asset_convert {
    use crate::AppState;
    pub async fn convert_content_urls(
        _state: &AppState,
        _user_id: &str,
        _plugin_ns: &str,
        _body: &mut serde_json::Value,
        _moderation: bool,
    ) -> (Vec<String>, Vec<String>) {
        (Vec::new(), Vec::new())
    }

    pub async fn convert_content_urls_via_upstream(
        _state: &AppState,
        _user_id: &str,
        _binding_id: i64,
        _body: &mut serde_json::Value,
    ) -> (Vec<String>, Vec<String>) {
        (Vec::new(), Vec::new())
    }
}
pub mod audio;
pub mod balance;
pub mod chat;
pub mod generic;
pub mod model_list;
pub mod response_formatter;
pub mod simulation;
pub mod threed;
pub mod tos_persist;

#[allow(unused_imports)]
pub use pricing::{
    compute_cost, compute_cost_raw, compute_cost_raw_split, default_tier_enabled,
    translate_billing_key,
};

/// 挂载在 Request Extensions 上的原始纯净请求体文本与预解析 JSON（用于日志防污染，并消除 Native 入口二次序列化与反序列化）
#[derive(Clone, Debug)]
pub struct RawRequestContent(pub String, pub serde_json::Value);

use std::future::Future;
use std::sync::Arc;

/// 脱离 HTTP 连接的中继后台落账计数（连接保护、流式结算、视频受理提交）。生产关闭等到这些任务落账，不随 HTTP 连接取消。
pub struct DrainCounter {
    tx: tokio::sync::watch::Sender<usize>,
}

pub struct DrainGuard {
    tx: tokio::sync::watch::Sender<usize>,
}

impl DrainCounter {
    pub fn new() -> Arc<Self> {
        let (tx, _rx) = tokio::sync::watch::channel(0);
        Arc::new(Self { tx })
    }

    pub fn enter(self: &Arc<Self>) -> DrainGuard {
        self.tx.send_modify(|n| *n += 1);
        DrainGuard {
            tx: self.tx.clone(),
        }
    }

    pub async fn wait_idle(&self) {
        let mut rx = self.tx.subscribe();
        while *rx.borrow() > 0 {
            if rx.changed().await.is_err() {
                return;
            }
        }
    }
}

impl Drop for DrainGuard {
    fn drop(&mut self) {
        self.tx.send_modify(|n| *n = n.saturating_sub(1));
    }
}

/// 连接保护任务产出：上游原文 + 头（格式转换 / 拼 Response 在 task 外）
pub struct UpstreamRaw {
    pub headers: axum::http::HeaderMap,
    pub body: String,
    /// 提交响应里提取的任务 id，供外层 `apply_format` 兜底；其它入口空
    pub task_id: String,
}

impl UpstreamRaw {
    #[inline]
    pub fn new(headers: axum::http::HeaderMap, body: String) -> Self {
        Self {
            headers,
            body,
            task_id: String::new(),
        }
    }
}

/// 同步原文，或流式已启动泵的 Response
pub enum ProtectOut {
    Raw(UpstreamRaw),
    Live(axum::response::Response),
    Review(axum::response::Response),
}

fn merchant_settlement_review_response() -> axum::response::Response {
    use axum::response::IntoResponse;
    crate::error::AppError::Conflict("交易待核对".into()).into_response()
}

async fn mark_merchant_submission_uncertain(state: &crate::AppState, log_id: Option<i64>, merchant_id: i64, reason: &str) {
    let Some(id) = log_id else { return; };
    let update = sqlx::query("UPDATE logs SET error_message = $1 WHERE id = $2 AND merchant_id = $3 AND status_code = 0 AND is_completed = 0 AND COALESCE(error_message, '') = ''")
        .bind(reason).bind(id).bind(merchant_id).execute(&state.db.pool);
    match tokio::time::timeout(std::time::Duration::from_secs(1), update).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => tracing::warn!("[Relay] 商户待核对原因写入失败 log_id={}: {}", id, error),
        Err(_) => tracing::warn!("[Relay] 商户待核对原因写入超时 log_id={}", id),
    }
}

async fn save_merchant_upstream_request_id(
    state: &crate::AppState,
    log_id: Option<i64>,
    merchant_id: i64,
    upstream_request_id: Option<&str>,
) {
    let (Some(log_id), Some(upstream_request_id)) = (log_id, upstream_request_id) else { return; };
    if merchant_id == 0 || upstream_request_id.is_empty() { return; }
    let update = sqlx::query(
        "UPDATE logs SET upstream_request_id = $1 WHERE id = $2 AND merchant_id = $3 \
         AND status_code = 0 AND is_completed = 0 AND COALESCE(upstream_request_id, '') = ''",
    )
    .bind(upstream_request_id).bind(log_id).bind(merchant_id).execute(&state.db.pool);
    match tokio::time::timeout(std::time::Duration::from_secs(1), update).await {
        Ok(Ok(_)) => {}
        Ok(Err(error)) => tracing::warn!("[RelaySettlement] 上游请求 ID 写入失败 log_id={}: {}", log_id, error),
        Err(_) => tracing::warn!("[RelaySettlement] 上游请求 ID 写入超时 log_id={}", log_id),
    }
}

fn merchant_usage_review_response(state: &crate::AppState, merchant_id: i64, body: &str, log_id: Option<i64>) -> Option<axum::response::Response> {
    if merchant_id == 0 || usage_extractor::observe_merchant_usage(&mut usage_extractor::MerchantUsageGuard::default(), body) {
        return None;
    }
    tracing::warn!("[RelaySettlement] 商户原始用量不可安全计价，保留预扣待核对 log_id={:?}", log_id);
    if let Some(id) = log_id { state.in_flight_logs.remove(&id); }
    Some(merchant_settlement_review_response())
}

/// 连接保护 oneshot 收口：成功 / HA 续试 / 停切
pub enum ProtectJoin<T> {
    Ok(T),
    Retry,
    Stop,
    Terminated,
}

/// 连接保护：独立 task 执行 `fut`，结果经 oneshot 回传；客户端断开不影响 fut 跑完。
/// 若客户端已提前断开（`rx` 被 Drop）且 `fut` 最终返回 `Err`，外层 `ha.finish()` 已无法执行，
/// 此处关闭直属处理中日志；商户只在已证明未发包时关单退款。
#[inline]
pub fn spawn_protected<T: Send + 'static>(
    state: &Arc<crate::AppState>,
    ha: &ha::HaAttempt,
    fut: impl Future<Output = Result<T, crate::error::AppError>> + Send + 'static,
) -> tokio::sync::oneshot::Receiver<Result<T, crate::error::AppError>> {
    ha.set_in_protected(true);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let (state, id) = (Arc::clone(state), ha.pending_log_id);
    let fail_buf = ha.buf();
    let drain_guard = state.relay_drain.enter();
    tokio::spawn(async move {
        let _drain_guard = drain_guard;
        if let (Err(Err(e)), Some(id)) = (tx.send(fut.await), id) {
            let evidence = fail_buf.lock().ok().and_then(|mut slot| slot.0.take())
                .map_or(ha::DispatchEvidence::Unknown, |bill| bill.dispatch_evidence);
            proxy::close_disconnected_protected(&state, id, e.http_status() as i32, &e.message(), evidence).await;
        }
    });
    rx
}

/// 收连接保护结果；拼响应体由调用方在 Ok 分支做
pub async fn join_protected<T>(
    ha: &mut ha::HaAttempt,
    rx: tokio::sync::oneshot::Receiver<Result<T, crate::error::AppError>>,
    ctx: &ha::HaBillCtx<'_>,
    channel: &crate::models::Channel,
    url: Option<&str>,
) -> ProtectJoin<T> {
    let out = rx.await;
    // Ok 已交给记账、流泵或待核对流程；此时 handler 正常返回也会 Drop，不能抢先写 499 退款。
    // worker 报错或异常退出时才把关单责任交还 HA。
    ha.set_in_protected(matches!(&out, Ok(Ok(_))));
    match out {
        Ok(Ok(v)) => ProtectJoin::Ok(v),
        Ok(Err(e)) => {
            if ha.fail(ctx, channel, e, url).await {
                ProtectJoin::Retry
            } else {
                ProtectJoin::Stop
            }
        }
        Err(_) => {
            ha.set_last_err(crate::error::AppError::Internal(
                "请求处理任务异常终止".into(),
            ));
            ProtectJoin::Terminated
        }
    }
}

/// 底座费用 × res_mul；倍率为 1 时原样返回（无 token 时的时长等计费兜底）
pub fn scale_cost_by_res_mul(
    cost: f64,
    detail: String,
    map: &std::collections::HashMap<String, f64>,
    resolution: &str,
) -> (f64, String) {
    let mult = forward::lookup_res_mul(map, resolution);
    if (mult - 1.0).abs() <= 1e-9 {
        return (crate::money::round_money(cost), detail);
    }
    let factor = format!(" * {}倍(级联res_mul:{})", fmt_discount_rate(mult), resolution);
    let detail = match detail.find(" | ") {
        Some(idx) => format!("{}{}{}", &detail[..idx], factor, &detail[idx..]),
        None => format!("{}{}", detail, factor),
    };
    (crate::money::round_money(cost * mult), detail)
}

const VOUCHER_DISCOUNT_LABEL: &str = "卡券模型折扣";

/// 解析卡券模型折扣与常规模型折扣的优先候选（优先采用卡券折扣；若卡券折扣为 1.0 不额外打折或高于常规模型折扣，则按站点常规模型折扣）。
pub fn resolve_coupon_or_base_discount(
    base_src_d: f64,
    base_src_name: &'static str,
    coupon_discount: Option<f64>,
) -> (f64, &'static str) {
    if let Some(cd) = coupon_discount {
        if cd.is_finite() && cd > 0.0 && cd < 1.0 - 1e-6 && cd < base_src_d - 1e-6 {
            return (cd, VOUCHER_DISCOUNT_LABEL);
        }
    }
    (base_src_d, base_src_name)
}

/// 解析带独立倍率开关的会员卡券模型折扣：
/// - `None`（未开启卡券折扣倍率开关）：跟随站点模型/常规折扣 `(base_src_d, base_src_name)`；
/// - `Some(cd)`（已开启卡券折扣倍率开关，含 `cd = 1.0` 原价倍率）：固定采用卡券设定的倍率 `(cd, "卡券模型折扣")`，不跟随站点模型折扣（后续仍受模型最低限价兜底）。
pub fn resolve_locked_coupon_or_base_discount(
    base_src_d: f64,
    base_src_name: &'static str,
    coupon_discount: Option<f64>,
) -> (f64, &'static str) {
    if let Some(cd) = coupon_discount {
        if cd.is_finite() && cd > 0.0 && cd <= 1.0 {
            return (cd, VOUCHER_DISCOUNT_LABEL);
        }
    }
    (base_src_d, base_src_name)
}

/// 是否适用聊天模型缓存读取独立折扣：
/// 先判断模型为聊天类型（未设分类按聊天处理），再核验计费规则是否包含显式缓存读取计费项（`billing_rule_has_cache_read`）。
pub fn is_chat_cache_discount_applicable(
    db_model: Option<&crate::models::Model>,
    db_rule: Option<&crate::models::BillingRule>,
) -> bool {
    db_model.is_some_and(|m| m.type_name.as_deref().is_none_or(|t| t.contains("聊天")))
        && db_rule.is_some_and(pricing::billing_rule_has_cache_read)
}

/// 当单次请求按卡券折扣计费的金额超出首张卡券剩余面值时，按各张有效卡券剩余面值分段折算
/// （常规项与聊天缓存读取项各自独立倍率与限价），超出部分回到常规 API 折扣，确保平台零亏损。
/// `credits` 元素为 `(remaining, regular_cand_d, cache_cand_d)`。
pub fn blend_coupon_partial_cost_split(
    reg_undiscounted: f64,
    cache_undiscounted: f64,
    base_src_d: f64,
    cache_base_src_d: f64,
    db_model: Option<&crate::models::Model>,
    credits: &[(f64, f64, f64)],
) -> f64 {
    if reg_undiscounted <= 0.0 && cache_undiscounted <= 0.0 {
        return 0.0;
    }
    let mut uncovered_share = 1.0_f64;
    let mut total_cost = 0.0_f64;
    for &(remaining, reg_d, cache_d) in credits {
        if uncovered_share <= 1e-9 || remaining <= 0.0 {
            continue;
        }
        let valid = |d: f64, fb: f64| if d.is_finite() && d > 0.0 { d } else { fb };
        let reg_cand = valid(reg_d, base_src_d);
        let eff_reg_d =
            crate::relay::proxy::clamp_voucher_discount_floor(reg_cand, db_model).unwrap_or(reg_cand);
        let eff_cache_d = if cache_undiscounted > 0.0 {
            let cache_cand = valid(cache_d, cache_base_src_d);
            crate::relay::proxy::clamp_cache_read_voucher_discount_floor(cache_cand, db_model)
                .unwrap_or(cache_cand)
        } else {
            eff_reg_d
        };
        let full_cost_at_eff = reg_undiscounted * eff_reg_d + cache_undiscounted * eff_cache_d;
        if full_cost_at_eff <= 1e-9 {
            uncovered_share = 0.0;
            break;
        }
        let needed_cost = uncovered_share * full_cost_at_eff;
        if remaining + 1e-9 >= needed_cost {
            total_cost += needed_cost;
            uncovered_share = 0.0;
            break;
        } else {
            total_cost += remaining;
            let covered_share = (remaining / full_cost_at_eff).clamp(0.0, uncovered_share);
            uncovered_share -= covered_share;
        }
    }
    if uncovered_share > 1e-9 {
        let normal_reg_d =
            crate::relay::proxy::clamp_discount_floor(base_src_d, db_model).unwrap_or(base_src_d);
        let normal_cache_d = if cache_undiscounted > 0.0 {
            crate::relay::proxy::clamp_cache_read_discount_floor(cache_base_src_d, db_model)
                .unwrap_or(cache_base_src_d)
        } else {
            normal_reg_d
        };
        total_cost +=
            uncovered_share * (reg_undiscounted * normal_reg_d + cache_undiscounted * normal_cache_d);
    }
    crate::money::round_money(total_cost)
}

/// 当单次请求按卡券折扣计费的金额超出首张卡券剩余面值时，按各张有效卡券剩余面值分段折算，超出部分回到常规折扣，确保平台零亏损。
#[cfg(test)]
pub fn blend_coupon_partial_cost(
    undiscounted_cost: f64,
    base_src_d: f64,
    db_model: Option<&crate::models::Model>,
    credits: &[(f64, f64)],
) -> f64 {
    let split_credits: Vec<(f64, f64, f64)> = credits.iter().map(|&(r, d)| (r, d, d)).collect();
    blend_coupon_partial_cost_split(
        undiscounted_cost,
        0.0,
        base_src_d,
        base_src_d,
        db_model,
        &split_credits,
    )
}

/// 单笔请求的常规项与聊天缓存读取项统一折扣决议（生产 `calculate_relay_cost` 与沙盘 `simulation.rs` 同源收口）
pub(crate) struct ResolvedBillingDiscounts {
    pub base_src_d: f64,
    pub normal_bill_d: f64,
    pub src_d: f64,
    pub src_name: &'static str,
    pub floor: Option<f64>,
    pub bill_d: f64,
    pub cache_applicable: bool,
    pub cache_base_src_d: f64,
    pub cache_normal_bill_d: f64,
    pub cache_src_d: f64,
    pub cache_src_name: &'static str,
    pub cache_floor: Option<f64>,
    pub cache_bill_d: f64,
    /// `(remaining, reg_cand_d, cache_cand_d)` 已按常规候选折扣升序排列
    pub blend_credits: Vec<(f64, f64, f64)>,
}

impl ResolvedBillingDiscounts {
    #[inline]
    pub fn cache_read_discount_arg(&self) -> Option<f64> {
        self.cache_applicable.then_some(self.cache_bill_d)
    }

    /// 将明细中的 `{bill_d:.2}倍率` 替换为带来源/限价标注及缓存读取独立倍率标签的完整文本
    pub fn replace_discount_label(&self, detail: &mut String, cache_read_raw: f64, floor_label: &str) {
        use std::fmt::Write as _;
        let (rate, label) = self.floor.map_or((self.src_d, self.src_name), |f| (f, floor_label));
        let mut rep = format!("{}倍率({})", fmt_discount_rate(rate), label);
        if self.cache_applicable && cache_read_raw > 0.0 && (self.cache_bill_d - self.bill_d).abs() > 1e-6 {
            let (cr, cl) = self
                .cache_floor
                .map_or((self.cache_src_d, self.cache_src_name), |f| (f, floor_label));
            let _ = write!(rep, " [缓存读取独立{}倍率({})]", fmt_discount_rate(cr), cl);
        }
        *detail = detail.replacen(&format!("{:.2}倍率", self.bill_d), &rep, 1);
    }

    /// 在时段倍率之后追加常规与缓存读取触碰限价的说明备注
    pub fn append_floor_notes(&self, detail: &mut String, cache_read_raw: f64, below_label: &str) {
        use std::fmt::Write as _;
        if self.floor.is_some() {
            let _ = write!(detail, " | 原{}({}){}", fmt_discount_rate(self.src_d), self.src_name, below_label);
        }
        if self.cache_applicable
            && cache_read_raw > 0.0
            && self.cache_floor.is_some()
            && (self.floor.is_none() || (self.cache_bill_d - self.bill_d).abs() > 1e-6)
        {
            let _ = write!(
                detail,
                " | 缓存读取原{}({}){}",
                fmt_discount_rate(self.cache_src_d),
                self.cache_src_name,
                below_label
            );
        }
    }

    /// 存在差异倍率卡券且本笔消费超出首张卡券剩余面值时，按常规项与缓存读取项各自独立倍率分段折算
    pub fn maybe_blend_partial_cost(
        &self,
        current_cost: f64,
        reg_undiscounted: f64,
        cache_undiscounted: f64,
        db_model: Option<&crate::models::Model>,
    ) -> Option<f64> {
        let &(first_rem, _, _) = self.blend_credits.first()?;
        if current_cost <= first_rem + 1e-6 {
            return None;
        }
        let has_cache_split = self.cache_applicable && cache_undiscounted > 0.0;
        let has_diff_rate = (self.bill_d - self.normal_bill_d).abs() > 1e-6
            || (has_cache_split && (self.cache_bill_d - self.cache_normal_bill_d).abs() > 1e-6)
            || self.blend_credits.iter().any(|&(_, reg_d, cache_d)| {
                let eff_reg =
                    crate::relay::proxy::clamp_voucher_discount_floor(reg_d, db_model)
                        .unwrap_or(reg_d);
                let eff_cache = if has_cache_split {
                    crate::relay::proxy::clamp_cache_read_voucher_discount_floor(cache_d, db_model)
                        .unwrap_or(cache_d)
                } else {
                    self.cache_bill_d
                };
                (eff_reg - self.bill_d).abs() > 1e-6 || (eff_cache - self.cache_bill_d).abs() > 1e-6
            });
        if !has_diff_rate {
            return None;
        }
        let (reg_raw, cache_raw) = if has_cache_split {
            (reg_undiscounted, cache_undiscounted)
        } else {
            (reg_undiscounted + cache_undiscounted, 0.0)
        };
        Some(blend_coupon_partial_cost_split(
            reg_raw,
            cache_raw,
            self.base_src_d,
            self.cache_base_src_d,
            db_model,
            &self.blend_credits,
        ))
    }
}

/// 常规轨与缓存读取轨共用限价终裁（有券折按卡券限价，有券无券折取 API/卡券双限价，无券按 API 限价）
#[inline]
fn finalize_discount_floor(
    first_voucher: Option<f64>,
    has_credits: bool,
    base: (f64, &'static str),
    db_model: Option<&crate::models::Model>,
    clamp_api: fn(f64, Option<&crate::models::Model>) -> Option<f64>,
    clamp_voucher: fn(f64, Option<&crate::models::Model>) -> Option<f64>,
) -> (f64, &'static str, Option<f64>, f64) {
    let (src_d, src_name, is_voucher) =
        first_voucher.map_or((base.0, base.1, false), |cd| (cd, VOUCHER_DISCOUNT_LABEL, true));
    let floor = if is_voucher {
        clamp_voucher(src_d, db_model)
    } else if has_credits {
        let api_floor = clamp_api(src_d, db_model);
        clamp_voucher(api_floor.unwrap_or(src_d), db_model).or(api_floor)
    } else {
        clamp_api(src_d, db_model)
    };
    (src_d, src_name, floor, floor.unwrap_or(src_d))
}

pub(crate) async fn resolve_billing_discounts(
    state: &crate::AppState,
    (db_model, db_rule): (Option<&crate::models::Model>, Option<&crate::models::BillingRule>),
    ctx: &crate::relay::proxy::UserContext,
    (umd, cache_umd): (Option<f64>, Option<f64>),
    channel_rate: f64,
    (model_name, resolved_model): (&str, &str),
    log_id: Option<i64>,
) -> ResolvedBillingDiscounts {
    let cache_applicable = is_chat_cache_discount_applicable(db_model, db_rule);
    let (base_src_d, base_src_name) = crate::relay::proxy::resolve_discount(
        db_model, ctx.discount, umd, channel_rate, ctx.discount_type,
    );
    let normal_bill_d =
        crate::relay::proxy::clamp_discount_floor(base_src_d, db_model).unwrap_or(base_src_d);
    let coupon_base_d = if db_model.is_some_and(|m| {
        m.voucher_site_discount_enabled == 1
            && m.voucher_site_discount.is_finite()
            && m.voucher_site_discount > 0.0
    }) {
        normal_bill_d
    } else {
        base_src_d
    };

    let (cache_base_src_d, cache_base_src_name, cache_normal_bill_d, cache_coupon_base_d) =
        if cache_applicable {
            let (d, name) = crate::relay::proxy::resolve_cache_read_discount(
                db_model, ctx.discount, cache_umd, channel_rate, ctx.discount_type,
            );
            let norm = crate::relay::proxy::clamp_cache_read_discount_floor(d, db_model).unwrap_or(d);
            let c_base = if db_model.is_some_and(|m| {
                m.voucher_site_discount_enabled == 1
                    && (m.cache_read_voucher_site_discount_enabled == 1
                        || (m.voucher_site_discount.is_finite() && m.voucher_site_discount > 0.0))
            }) {
                norm
            } else {
                d
            };
            (d, name, norm, c_base)
        } else {
            (base_src_d, base_src_name, normal_bill_d, base_src_d)
        };

    let build_credit = |remaining: f64,
                        discount: Option<f64>,
                        resolver: fn(f64, &'static str, Option<f64>) -> (f64, &'static str)| {
        let (reg_d, reg_src) = resolver(coupon_base_d, base_src_name, discount);
        let (cache_d, cache_src) = if cache_applicable {
            resolver(cache_coupon_base_d, cache_base_src_name, discount)
        } else {
            (reg_d, reg_src)
        };
        (
            remaining,
            reg_d,
            reg_src == VOUCHER_DISCOUNT_LABEL,
            cache_d,
            cache_src == VOUCHER_DISCOUNT_LABEL,
        )
    };

    // (remaining, reg_cand_d, reg_is_voucher, cache_cand_d, cache_is_voucher)
    let mut credits = if ctx.has_active_voucher && !ctx.user_id.is_empty() {
        crate::relay::voucher::active_vouchers_for_model(
            &state.db, &ctx.user_id, db_model, model_name, resolved_model, log_id,
        )
        .await
        .into_iter()
        .map(|v| build_credit(v.remaining, Some(v.discount), resolve_coupon_or_base_discount))
        .collect()
    } else {
        Vec::new()
    };
    #[cfg(feature = "commercial_plugins")]
    if ctx.has_active_coupon && !ctx.user_id.is_empty() {
        credits.extend(
            crate::api::plugins::marketing_membership::billing::active_coupon_credits_for_model(
                state, &ctx.user_id, db_model, model_name, resolved_model, log_id,
            )
            .await
            .into_iter()
            .map(|c| build_credit(c.remaining, c.discount, resolve_locked_coupon_or_base_discount)),
        );
    }

    // 统一按生效常规折扣升序排列（确保首项即为优先抵扣卡券）
    credits.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));

    let has_credits = !credits.is_empty();
    let (src_d, src_name, floor, bill_d) = finalize_discount_floor(
        credits.first().filter(|c| c.2).map(|c| c.1),
        has_credits,
        (base_src_d, base_src_name),
        db_model,
        crate::relay::proxy::clamp_discount_floor,
        crate::relay::proxy::clamp_voucher_discount_floor,
    );
    let (cache_src_d, cache_src_name, cache_floor, cache_bill_d) = if cache_applicable {
        finalize_discount_floor(
            credits.first().filter(|c| c.4).map(|c| c.3),
            has_credits,
            (cache_base_src_d, cache_base_src_name),
            db_model,
            crate::relay::proxy::clamp_cache_read_discount_floor,
            crate::relay::proxy::clamp_cache_read_voucher_discount_floor,
        )
    } else {
        (src_d, src_name, floor, bill_d)
    };

    ResolvedBillingDiscounts {
        base_src_d,
        normal_bill_d,
        src_d,
        src_name,
        floor,
        bill_d,
        cache_applicable,
        cache_base_src_d,
        cache_normal_bill_d,
        cache_src_d,
        cache_src_name,
        cache_floor,
        cache_bill_d,
        blend_credits: credits.into_iter().map(|(r, rd, _, cd, _)| (r, rd, cd)).collect(),
    }
}

/// 计费折扣分辨率口径：Seedance 2 返回单价实际命中档位（限时折扣按同档位取值）；其它规则返回 None（只认单值限时折扣）
fn billing_discount_tier(
    rule: Option<&crate::models::BillingRule>,
    features: &usage_extractor::ExtractedFeatures,
) -> Option<String> {
    rule.and_then(|r| {
        pricing::tokens::seedance2_rate_tier(
            r,
            features.resolution.as_deref(),
            features.size.as_deref(),
            features.has_video,
        )
    })
}

/// 格式化折扣倍率展示：默认保留 2 位小数；当第 3 位小数非 0 时保留 3 位小数（如 0.655 -> "0.655"，0.65 -> "0.65"）
pub(crate) fn fmt_discount_rate(v: f64) -> String {
    let r3 = (v * 1000.0).round() / 1000.0;
    if ((r3 * 100.0) - (r3 * 100.0).round()).abs() > 1e-6 {
        format!("{:.3}", r3)
    } else {
        format!("{:.2}", r3)
    }
}

/// 构造渠道出站请求：接口托管渠道（自用/供站）强制走严格公网 SSRF 隔离客户端并注入防递归回环头；
/// TKEAPI 模型源运营插件托管渠道自动注入插件专用中继头，配合上游专用密钥实现仅插件可用隔离。
#[inline]
pub fn outbound_request(
    channel: &crate::models::Channel,
    method: reqwest::Method,
    url: &str,
) -> reqwest::RequestBuilder {
    let is_hosting = channel.is_any_hosting();
    let mut builder =
        crate::services::http_client::relay_outbound_client(is_hosting).request(method, url);
    if is_hosting {
        builder = builder.header(
            crate::models::channel::HOSTING_HOP_HEADER,
            "1",
        );
    }
    if channel.is_tkeapi_model_source_managed() {
        builder.header(crate::api::tokens::MODEL_SOURCE_RELAY_HEADER, "1")
    } else {
        builder
    }
}

/// 计算最终的消费金额和计费详情文本（包含后置时间段倍率折算，解耦高可用插件并提炼冗余逻辑）
/// `log_id`：本笔日志主键；预扣已占用的卡券额度按这笔日志计回剩余，再参与卡券折扣与分段折算。
pub async fn calculate_relay_cost(
    state: &crate::AppState,
    db_model: Option<&crate::models::Model>,
    db_rule: Option<&mut crate::models::BillingRule>,
    channel: &crate::models::Channel,
    ctx: &crate::relay::proxy::UserContext,
    usage: &usage_extractor::UsageTokens,
    features: &mut usage_extractor::ExtractedFeatures,
    mapping_source: Option<&str>,
    model_name: &str,
    resolved_model: &str,
    log_id: Option<i64>,
) -> (f64, String) {
    calculate_relay_cost_with_cascade(state, db_model, db_rule, channel, ctx, usage, features, mapping_source, model_name, resolved_model, log_id, None).await
}

pub(crate) async fn calculate_relay_cost_with_cascade(
    state: &crate::AppState,
    db_model: Option<&crate::models::Model>,
    db_rule: Option<&mut crate::models::BillingRule>,
    channel: &crate::models::Channel,
    ctx: &crate::relay::proxy::UserContext,
    usage: &usage_extractor::UsageTokens,
    features: &mut usage_extractor::ExtractedFeatures,
    mapping_source: Option<&str>,
    model_name: &str,
    resolved_model: &str,
    log_id: Option<i64>,
    cascade_cost: Option<(f64, &str)>,
) -> (f64, String) {
    #[cfg(feature = "commercial_plugins")]
    if ctx.merchant_id != 0 {
        features.merchant_settlement_price = None;
        let stored: Option<(String, String)> = if let Some(id) = log_id {
            sqlx::query_as("SELECT COALESCE(billing_features, ''), COALESCE(model_mid, '') FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3")
                .bind(id).bind(&ctx.user_id).bind(ctx.merchant_id).fetch_optional(&state.db.pool).await.ok().flatten()
        } else { None };
        let Some((stored, model_mid)) = stored else { return (0.0, "商户定价快照不可用".into()) };
        if db_model.is_some_and(|model| model.mid != model_mid) { return (0.0, "商户模型快照不一致".into()); }
        let Ok(stored) = serde_json::from_str::<serde_json::Value>(&stored) else { return (0.0, "商户定价快照不可用".into()) };
        let Some(snapshot) = crate::relay::proxy::frozen_merchant_snapshot(&stored, ctx.merchant_id).ok().flatten() else { return (0.0, "商户定价快照不可用".into()) };
        let Ok(rule) = crate::relay::proxy::frozen_merchant_rule(&stored, &model_mid) else { return (0.0, "商户计费规则快照不可用".into()) };
        if rule.rule.billing_type == "tokens" && usage_extractor::merchant_total_exceeds_parts(usage) {
            return (0.0, "商户定价结果无效".into());
        }
        features.time_multiplier = Some(rule.rule.applied_multiplier);
        let price = match cascade_cost {
            Some((multiplier, _)) => snapshot.compute_with_multiplier(db_model, Some(&rule.rule), usage, features, multiplier),
            None => snapshot.compute(db_model, Some(&rule.rule), usage, features),
        };
        let Ok((charge, base_cost, mut detail)) = price else {
            return (0.0, "商户定价结果无效".into());
        };
        if !charge.is_finite() || !base_cost.is_finite() || charge < 0.0 || base_cost < 0.0 || base_cost > charge {
            return (0.0, "商户定价结果无效".into());
        }
        detail = detail.replace('¤', &crate::api::settings::get_currency_settings(state).await.currency_unit);
        if let Some((multiplier, resolution)) = cascade_cost.filter(|(multiplier, _)| *multiplier != 1.0) {
            detail.push_str(&format!(" | 级联倍率 {multiplier} ({resolution})"));
        }
        if let Some(src) = mapping_source {
            detail.push_str(&format!(" | {}: {} ➞ {}", src, model_name, resolved_model));
        }
        features.locked_merchant = Some(snapshot);
        features.merchant_settlement_price = Some(usage_extractor::MerchantSettlementPrice { charge, base_cost, rule_snapshot: stored.get("locked_merchant_rule").cloned() });
        return (charge, detail);
    }

    // 接口托管自用模式（BYOK）：按官方基准价 × 平台可配自用路由服务费率计费（默认 0% 完全免费）
    if channel.is_self_hosting() {
        let unit = crate::api::settings::get_currency_settings(state)
            .await
            .currency_unit;
        let (official_base, _) = pricing::compute_cost(
            db_model,
            db_rule.as_deref(),
            usage,
            1.0,
            features,
        );
        let rate = channel.hosting_self_fee_rate.max(0.0);
        if rate <= 0.0 {
            return (
                0.0,
                format!(
                    "接口托管自用（免站点费，参考官方基准价: {}{}）",
                    crate::money::format_clean_money(official_base),
                    unit
                ),
            );
        }
        let fee = crate::money::round_money(official_base * rate);
        return (
            fee,
            format!(
                "接口托管自用服务费 ({:.2}%): 官方基准价 {}{} * {:.4} = {}{}",
                rate * 100.0,
                crate::money::format_clean_money(official_base),
                unit,
                rate,
                crate::money::format_clean_money(fee),
                unit
            ),
        );
    }
    let tier = billing_discount_tier(db_rule.as_deref(), features);
    let mut cached_site_tz: Option<std::sync::Arc<str>> = None;
    let mut priced = None;
    let mut site_changed = false;
    let mut global_changed = false;
    let mut is_limited_discount = false;
    if let Some(orig) = db_model {
        is_limited_discount = crate::models::limited_discount_enabled(&orig.discount_schedule);
        let has_sched = crate::models::discount_schedule_enabled(&orig.discount_schedule);
        if let (Some(snap), Some(t)) = (features.locked_resolution_discounts.as_ref(), tier.as_deref()) {
            let (site, global) = snap.pick(t);
            features.locked_site_discount = Some(site);
            features.locked_global_discount = Some(global);
        }
        if features.locked_site_discount.is_some() || has_sched {
            let mut model = orig.clone();
            let before_site = model.site_discount;
            let before_global = model.global_discount;
            if let (Some(site), Some(global)) = (features.locked_site_discount, features.locked_global_discount) {
                model.site_discount = site;
                model.global_discount = global;
            } else if has_sched {
                let tz = relay_settings::get_cached_site_timezone(&state.db).await;
                let ((site, global), snap) = model.billing_discounts_now(tz.as_ref(), tier.as_deref());
                cached_site_tz = Some(tz);
                model.site_discount = site;
                model.global_discount = global;
                features.locked_site_discount = Some(site);
                features.locked_global_discount = Some(global);
                features.locked_resolution_discounts = Some(snap);
            }
            let mask = crate::relay::proxy::normalize_discount_mask(ctx.discount_type);
            if (mask & (crate::relay::proxy::DISC_GLOBAL | crate::relay::proxy::DISC_SITE_FLOOR)) == 0 {
                if let Some(floor) = features
                    .locked_resolution_discounts
                    .as_ref()
                    .and_then(|s| s.strict_floor(tier.as_deref()))
                    .filter(|f| f.is_finite())
                {
                    model.site_discount = model.site_discount.max(floor);
                }
            }
            site_changed = (model.site_discount - before_site).abs() > 1e-6;
            global_changed = (model.global_discount - before_global).abs() > 1e-6;
            priced = Some(model);
        }
    }
    let db_model = priced.as_ref().or(db_model);

    let (umd, cache_umd) = if let Some(m) = db_model
        .filter(|m| !m.mid.is_empty() && ctx.model_discounts.as_deref().is_some_and(|s| s.contains(&m.mid)))
    {
        let tz = match cached_site_tz {
            Some(tz) => tz,
            None => relay_settings::get_cached_site_timezone(&state.db).await,
        };
        let current_dt = crate::models::utc_to_site_naive(features.discount_at.unwrap_or_else(chrono::Utc::now), tz.as_ref());
        crate::relay::proxy::parse_user_model_discount_pair_at(
            &ctx.model_discounts,
            &m.mid,
            tier.is_some(),
            tier.as_deref(),
            current_dt,
        )
    } else {
        (None, None)
    };
    let discounts = resolve_billing_discounts(
        state,
        (db_model, db_rule.as_deref()),
        ctx,
        (umd, cache_umd),
        channel.rate,
        (model_name, resolved_model),
        log_id,
    )
    .await;
    let schedule_label = ((discounts.floor.is_some() || discounts.src_name == "站点折扣限价") && site_changed)
        || (discounts.src_name == "全站折扣" && global_changed);

    // 时段倍率 = 模型当前价（只取一档，不与折扣 MIN）；限价只约束候选折扣，不含时段。
    let split = compute_cost_raw_split(
        db_model,
        db_rule.as_deref(),
        usage,
        discounts.bill_d,
        discounts.cache_read_discount_arg(),
        features,
    );
    let mut cost = split.cost;
    let mut detail = split.detail.replace(
        '¤',
        &crate::api::settings::get_currency_settings(state)
            .await
            .currency_unit,
    );
    discounts.replace_discount_label(&mut detail, split.cache_read_raw, "折扣限价");

    let mut applied_tm = 1.0_f64;
    if let Some(rule) = db_rule {
        let was_applied = rule.is_multiplier_applied;
        let (c, d) = apply_locked_time_multiplier(cost, detail, rule, features);
        cost = c;
        detail = d;
        if !was_applied && rule.is_multiplier_applied {
            applied_tm = rule.applied_multiplier;
        }
    }

    // 固定费率的级联倍率须先于有限面值卡券的分段折算，最终统一舍入。
    if let Some((multiplier, resolution)) = cascade_cost.filter(|(multiplier, _)| (*multiplier - 1.0).abs() > 1e-9) {
        cost *= multiplier;
        applied_tm *= multiplier;
        let factor = format!(" * {}倍(级联res_mul:{})", fmt_discount_rate(multiplier), resolution);
        detail = match detail.find(" | ") {
            Some(idx) => format!("{}{}{}", &detail[..idx], factor, &detail[idx..]),
            None => format!("{}{}", detail, factor),
        };
    }

    discounts.append_floor_notes(&mut detail, split.cache_read_raw, "低于限价");

    if let Some(blended) = discounts.maybe_blend_partial_cost(
        cost,
        split.regular_raw * applied_tm,
        split.cache_read_raw * applied_tm,
        db_model,
    ) {
        cost = blended;
        detail.push_str(" | 卡券面值部分抵扣折算");
    }

    if let Some(src) = mapping_source {
        detail.push_str(&format!(" | {}: {} ➞ {}", src, model_name, resolved_model));
    }
    if schedule_label {
        if is_limited_discount {
            detail.push_str(" | 限时折扣");
        } else {
            detail.push_str(" | 时段折扣");
        }
    }

    (crate::money::round_money(cost), detail)
}

/// 应用已锁定的峰谷时段倍率（请求开始 / billing_features 快照），防重复乘价与重复明细
pub fn apply_locked_time_multiplier(
    mut cost: f64,
    mut detail: String,
    rule: &mut crate::models::BillingRule,
    features: &usage_extractor::ExtractedFeatures,
) -> (f64, String) {
    // 快照优先（异步任务结算），否则用请求开始时写入的 applied_multiplier
    let time_multiplier = features.time_multiplier.unwrap_or(rule.applied_multiplier);
    rule.applied_multiplier = time_multiplier;

    if (time_multiplier - 1.0).abs() <= 0.00001 {
        return (cost, detail);
    }
    if rule.is_multiplier_applied {
        // 已乘过价：不再改金额，也不再追加明细文案
        return (cost, detail);
    }
    cost *= time_multiplier;
    rule.is_multiplier_applied = true;
    detail = format!("{} * {}倍(时段倍率)", detail, fmt_discount_rate(time_multiplier));
    (cost, detail)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_coupon_discount_priority_floor_and_partial_blend() {
        // 1. 卡券折扣低于常规模型折扣时优先用卡券折扣；高于常规模型折扣时仍按常规模型折扣
        assert_eq!(
            resolve_coupon_or_base_discount(0.8, "全站折扣", Some(0.6)),
            (0.6, "卡券模型折扣")
        );
        assert_eq!(
            resolve_coupon_or_base_discount(0.7, "用户等级", Some(0.85)),
            (0.7, "用户等级")
        );
        assert_eq!(
            resolve_coupon_or_base_discount(0.8, "全站折扣", None),
            (0.8, "全站折扣")
        );
        // 卡券折扣设为 1.0（默认只给额度面值、不额外打折）时，始终跟随站点模型/常规倍率（即便常规倍率 > 1.0 也不被 1.0 覆盖）
        assert_eq!(
            resolve_coupon_or_base_discount(0.8, "全站折扣", Some(1.0)),
            (0.8, "全站折扣")
        );
        assert_eq!(
            resolve_coupon_or_base_discount(1.2, "渠道倍率", Some(1.0)),
            (1.2, "渠道倍率")
        );

        let model_with_floor = crate::models::Model {
            id: 1,
            mid: "000001".into(),
            name: "gpt-4o".into(),
            model_id: "gpt-4o".into(),
            original_id: String::new(),
            model_id_alias: String::new(),
            provider_id: None,
            type_id: None,
            api_provider_id: None,
            billing_rule_id: None,
            pre_deduction: 1.0,
            is_active: 1,
            forward_rule_ids: None,
            enable_log_content: 0,
            site_discount: 0.6,
            site_discount_enabled: 1,
            voucher_site_discount: 1.0,
            voucher_site_discount_enabled: 0,
            global_discount: 0.9,
            global_discount_enabled: 1,
            cache_read_site_discount: 1.0,
            cache_read_site_discount_enabled: 0,
            cache_read_voucher_site_discount: 1.0,
            cache_read_voucher_site_discount_enabled: 0,
            cache_read_global_discount: 1.0,
            cache_read_global_discount_enabled: 0,
            discount_schedule: String::new(),
            cache_hit_policy: String::new(),
            logo: None,
            remark: None,
            description: None,
            feature_attributes: None,
            library_mid: None,
            is_listed: 1,
            listed_count: 0,
            library_kind: None,
            sort_order: 0,
            created_at: crate::time_system::DbTs::default(),
            updated_at: crate::time_system::DbTs::default(),
            last_used_at: None,
            type_name: None,
            tkeapi_sources: Vec::new(),
            plugin_source: None,
            has_channel: None,
        };

        // 2. 兜底始终不能超过模型最低限价 (未开启独立卡券折扣限价时，回退遵循 API 折扣限价 site_discount = 0.6)
        let (cand, _) = resolve_coupon_or_base_discount(0.9, "全站折扣", Some(0.4));
        assert_eq!(
            crate::relay::proxy::clamp_voucher_discount_floor(cand, Some(&model_with_floor)),
            Some(0.6)
        );
        assert_eq!(
            crate::models::resolve_voucher_discount_floor(
                model_with_floor.site_discount,
                model_with_floor.site_discount_enabled,
                model_with_floor.voucher_site_discount,
                model_with_floor.voucher_site_discount_enabled,
            ),
            Some(0.6)
        );

        // 2.1 开启独立卡券折扣限价 (API折扣限价 = 0.9，卡券折扣限价 = 0.5)：
        //     卡券部分按 0.5 限价保底，超出卡券面值的钱包部分仍按 API 折扣限价 0.9 计费
        let model_with_voucher_floor = crate::models::Model {
            site_discount: 0.9,
            site_discount_enabled: 1,
            voucher_site_discount: 0.5,
            voucher_site_discount_enabled: 1,
            ..model_with_floor.clone()
        };
        assert_eq!(
            crate::relay::proxy::clamp_voucher_discount_floor(0.4, Some(&model_with_voucher_floor)),
            Some(0.5)
        );
        assert_eq!(
            crate::relay::proxy::clamp_discount_floor(0.4, Some(&model_with_voucher_floor)),
            Some(0.9)
        );
        assert_eq!(
            crate::models::resolve_voucher_discount_floor(
                model_with_voucher_floor.site_discount,
                model_with_voucher_floor.site_discount_enabled,
                model_with_voucher_floor.voucher_site_discount,
                model_with_voucher_floor.voucher_site_discount_enabled,
            ),
            Some(0.5)
        );
        // 原价 10.0，卡券设 0.4 但受卡券限价 0.5 约束（满额需 5.0），卡券剩 2.5（覆盖 50% 请求），
        // 剩余 50% 按用户常规 0.8（受 API 限价 0.9 约束为 0.9）计费 -> 2.5 + 4.5 = 7.0
        let blended_dual_floor = blend_coupon_partial_cost(
            10.0,
            0.8,
            Some(&model_with_voucher_floor),
            &[(2.5, 0.4)],
        );
        assert!((blended_dual_floor - 7.0).abs() < 1e-6);

        // 3. 部分抵扣折算：原价 10.0，常规折扣 1.0，卡券折扣 0.5 但仅剩 2.0 面值（抵扣 40% 请求），剩余 60% 按 1.0 计费 -> 2.0 + 6.0 = 8.0
        let no_floor_model = crate::models::Model {
            site_discount_enabled: 0,
            ..model_with_floor.clone()
        };
        let blended = blend_coupon_partial_cost(10.0, 1.0, Some(&no_floor_model), &[(2.0, 0.5)]);
        assert!((blended - 8.0).abs() < 1e-6);

        // 4. 部分抵扣受最低限价约束：卡券设 0.4 但模型最低限价 0.6（满额需 6.0），卡券剩 3.0（抵扣 50% 请求），剩余 50% 按常规 0.9 计费 -> 3.0 + 4.5 = 7.5
        let blended_floored =
            blend_coupon_partial_cost(10.0, 0.9, Some(&model_with_floor), &[(3.0, 0.4)]);
        assert!((blended_floored - 7.5).abs() < 1e-6);

        // 5. 多卡券排序与抵扣：碎券 (0.01, 0.9) 与主力券 (100.0, 0.5)，升序排序后首项为最优折扣 0.5，且优先消耗 0.5 折扣额度
        let mut credits = [(0.01, 0.9), (100.0, 0.5)];
        credits.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        assert_eq!(credits[0].1, 0.5);
        let (src_d, src_name) =
            resolve_coupon_or_base_discount(0.8, "用户等级", credits.first().map(|c| c.1));
        assert_eq!((src_d, src_name), (0.5, "卡券模型折扣"));

        // 6. 独立倍率开关测试：
        // - 未开启开关 (None)：跟随站点模型折扣 (0.8)
        assert_eq!(
            resolve_locked_coupon_or_base_discount(0.8, "全站折扣", None),
            (0.8, "全站折扣")
        );
        // - 开启开关并填 1 (Some(1.0))：所有模型固定按 1.0 倍率计费，不跟随站点折扣 (0.8) 或用户等级折扣 (0.7)
        assert_eq!(
            resolve_locked_coupon_or_base_discount(0.8, "全站折扣", Some(1.0)),
            (1.0, "卡券模型折扣")
        );
        assert_eq!(
            resolve_locked_coupon_or_base_discount(0.7, "用户等级", Some(1.0)),
            (1.0, "卡券模型折扣")
        );
        // - 开启开关并填 1.0 且卡券余额仅剩 2.0（原价 10.0，站点常规折扣 0.8）：2.0 覆盖 20% 请求，剩余 80% 回到站点 0.8 折扣 -> 2.0 + 6.4 = 8.4
        let blended_locked_one =
            blend_coupon_partial_cost(10.0, 0.8, Some(&no_floor_model), &[(2.0, 1.0)]);
        assert!((blended_locked_one - 8.4).abs() < 1e-6);

        // 7. 聊天模型缓存读取独立折扣 + 卡券部分抵扣折算：
        //    常规原价 10.0（API限价 0.6，卡券限价 0.5），缓存读取原价 4.0（API限价 1.0，卡券限价 0.8），
        //    卡券折扣 0.4（常规按 0.5 限价得 5.0，缓存读取按 0.8 限价得 3.2，满额 8.2），卡券仅剩 4.1（覆盖 50% 请求），
        //    剩余 50% 按常规 API 0.8（> 0.6）与缓存读取 1.0（API 限价 1.0）计费 -> 4.1 + 0.5 * (10.0 * 0.8 + 4.0 * 1.0) = 4.1 + 6.0 = 10.1
        let model_with_cache_floors = crate::models::Model {
            site_discount: 0.6,
            site_discount_enabled: 1,
            voucher_site_discount: 0.5,
            voucher_site_discount_enabled: 1,
            cache_read_site_discount: 1.0,
            cache_read_site_discount_enabled: 1,
            cache_read_voucher_site_discount: 0.8,
            cache_read_voucher_site_discount_enabled: 1,
            cache_read_global_discount: 1.0,
            cache_read_global_discount_enabled: 1,
            type_name: Some("聊天".into()),
            ..model_with_floor.clone()
        };
        let blended_cache_split = blend_coupon_partial_cost_split(
            10.0,
            4.0,
            0.8,
            0.9,
            Some(&model_with_cache_floors),
            &[(4.1, 0.4, 0.4)],
        );
        assert!((blended_cache_split - 10.1).abs() < 1e-6);
    }
}
