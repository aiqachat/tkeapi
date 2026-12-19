/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! HA 外环状态编排器（`HaAttempt`）、墙钟超时上下文（`HaTimeoutCtx`）与插件过程日志落库。

use super::bill::{
    err_of, extract_err_code, fail_status_msg, is_access_side_err, match_err_keywords, status_msg,
    FailBill, HaBillCtx,
};
use super::health::{
    channel_is_ha_flag, group_key, is_ha_aid, record_node_success_in, trigger_ha_meltdown,
    yid_label, HaNodeKind, SubKeyBuf, ASSET_DOMAIN_DISABLE_CODE,
};
use super::rpm::{sub_rpm_remaining_in, MIN_RETRY_BUDGET};
use super::rule::{default_rule_arc, parse_rule_id, HaRule, HaRulesBundle};
use crate::error::AppError;
use crate::models::Channel;
use crate::AppState;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// send 时剩余预算不足仍给极短超时，便于快速失败
const MIN_REQ_TIMEOUT: Duration = Duration::from_secs(1);

/// HA 整次墙钟预算秒数。`0`=自动 `min(900, 上游超时-60)`（留足多模态慢任务与重试回写裕量）。
pub fn resolve_budget_secs(configured: u64) -> u64 {
    if configured > 0 {
        configured
    } else {
        let upstream = crate::services::http_client::upstream_timeout_duration().as_secs();
        upstream.saturating_sub(60).clamp(60, 900)
    }
}

/// Preserve typed pre-dispatch evidence through the timeout wrapper.
/// Connection errors may follow an automatic redirect, so only a builder
/// failure proves no upstream request was sent.
#[derive(Clone, Debug)]
pub struct DispatchError {
    pub(crate) message: String,
    pub(crate) can_retry_post: bool,
    pub not_sent: bool,
}
impl From<reqwest::Error> for DispatchError {
    fn from(error: reqwest::Error) -> Self {
        use std::fmt::Write;
        let mut message = error.to_string();
        let mut source = std::error::Error::source(&error);
        while let Some(cause) = source {
            let _ = write!(message, ": {cause}");
            source = cause.source();
        }
        Self { can_retry_post: error.is_connect() || !error.is_timeout(), not_sent: error.is_builder(), message }
    }
}
impl From<String> for DispatchError {
    fn from(message: String) -> Self { Self { message, can_retry_post: false, not_sent: false } }
}
impl From<&str> for DispatchError {
    fn from(message: &str) -> Self { Self::from(message.to_string()) }
}
impl From<&String> for DispatchError {
    fn from(message: &String) -> Self { Self::from(message.as_str()) }
}
impl From<DispatchError> for String {
    fn from(error: DispatchError) -> Self { error.message }
}
impl std::fmt::Display for DispatchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { std::fmt::Display::fmt(&self.message, formatter) }
}

/// spawn 内在真正 send 前重算超时（避免 transform 空耗导致超时过宽）
#[derive(Clone, Copy)]
pub struct HaTimeoutCtx {
    pub(super) started_at: Instant,
    pub(super) budget: Option<Duration>,
    pub(super) ttfb: Option<Duration>,
}

impl HaTimeoutCtx {
    #[inline]
    fn remaining(self) -> Option<Duration> {
        self.budget
            .map(|b| b.saturating_sub(self.started_at.elapsed()))
    }

    /// 单次尝试超时（由规则 ttfb 配置，0 代表关闭）：
    /// 仅在 HA 模式且 ttfb > 0 时生效，同时受剩余总预算严格收敛
    #[inline]
    pub fn single_attempt_timeout(self) -> Option<Duration> {
        self.ttfb.map(|t| {
            self.remaining()
                .map(|rem| rem.min(t).max(MIN_REQ_TIMEOUT))
                .unwrap_or(t)
        })
    }

    /// 按当前墙钟解析本轮上游整请求兜底超时（针对非流式，无论首选或备选均受剩余预算约束）
    #[inline]
    pub fn resolve(self) -> Duration {
        let base = crate::services::http_client::upstream_timeout_duration();
        self.remaining()
            .filter(|&rem| rem < base)
            .map(|rem| rem.max(MIN_REQ_TIMEOUT))
            .unwrap_or(base)
    }

    /// 统一网络发送：
    /// - 流式请求显式带 `Accept-Encoding: identity`，防不规范上游/反代压缩缓冲 SSE（仍保留自动解压兜底）；
    /// - 若为 HA 组子渠且开启了单次超时（`ttfb > 0`）：
    ///   - 执行单次超时保护（超时切备渠防卡死）；
    ///   - 流式提示 TTFB 首包响应超时，非流式提示单次请求超时；
    /// - 若配置为 0（关闭）或普通单渠道：流式在等待响应头阶段受 `resolve()` 宏观兜底保护，非流式沿用 `with_timeout_if` 挂载的总超时。
    pub async fn send(
        self,
        mut builder: reqwest::RequestBuilder,
        is_stream: bool,
    ) -> Result<reqwest::Response, DispatchError> {
        if is_stream {
            builder = builder.header(
                reqwest::header::ACCEPT_ENCODING,
                reqwest::header::HeaderValue::from_static("identity"),
            );
        }
        if let Some(timeout) = self
            .single_attempt_timeout()
            .or_else(|| is_stream.then(|| self.resolve()))
        {
            match tokio::time::timeout(timeout, builder.send()).await {
                Ok(Ok(resp)) => Ok(resp),
                Ok(Err(e)) => Err(e.into()),
                Err(_) => Err(if is_stream {
                    format!(
                        "上游首包响应超时 (TTFB 超过 {}s 未返回响应头)",
                        timeout.as_secs()
                    )
                } else {
                    format!("上游单次请求超时 (超过 {}s 未返回响应)", timeout.as_secs())
                }.into()),
            }
        } else {
            builder.send().await.map_err(DispatchError::from)
        }
    }
}

fn u16_zero(v: &u16) -> bool {
    *v == 0
}

/// HA 子渠池快照（过滤项为 0 不落库）
#[derive(Debug, Clone, Default, Serialize)]
pub struct HaPoolSnap {
    pub bind: u16,
    pub live: u16,
    #[serde(skip_serializing_if = "u16_zero")]
    pub off: u16,
    #[serde(skip_serializing_if = "u16_zero")]
    pub melt: u16,
    #[serde(skip_serializing_if = "u16_zero")]
    pub demote: u16,
    #[serde(skip_serializing_if = "u16_zero")]
    pub quota: u16,
    #[serde(skip_serializing_if = "u16_zero")]
    pub rpm: u16,
    #[serde(skip_serializing_if = "u16_zero")]
    pub excl: u16,
    #[serde(skip_serializing_if = "u16_zero")]
    pub gone: u16,
    /// 本跳排队等待毫秒数（0 不落库）
    #[serde(skip_serializing_if = "u16_zero")]
    pub wait_ms: u16,
    /// 供选渠入口读取本请求已消耗的墙钟秒数（不序列化落库）
    #[serde(skip)]
    pub elapsed_secs: u64,
    /// 供选渠入口放大单次预扣额度的倍率（默认 0.0 按 1.0 处理，视频按秒预扣传入估算秒数；不序列化落库）
    #[serde(skip)]
    pub pre_cost_mul: f64,
}

/// 插件 attempts 精简字段（`n=0` 代表同组未调度子渠；末次可带 `end`=停切原因，无新表字段）
#[derive(Debug, Clone, Serialize)]
struct HaSnap {
    n: u16,
    #[serde(skip_serializing_if = "String::is_empty")]
    yid: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    name: String,
    status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    /// 上游返回的错误码（如 InvalidParameter）；`n=0` 时为未调度原因短标签
    #[serde(skip_serializing_if = "Option::is_none")]
    code: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    url: String,
    ms: u32,
    #[serde(skip_serializing_if = "u16_zero")]
    wait_ms: u16,
    ok: u8,
    /// 停切原因（仅写在收口那次；运营解释「为何未打满最大尝试」）
    #[serde(skip_serializing_if = "Option::is_none")]
    end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pool: Option<HaPoolSnap>,
}

/// 落库快照：`err=first` 只记首次；`err=last` 每次覆盖
struct FirstFail {
    channel: Channel,
    status: u16,
    message: String,
    headers: Option<axum::http::HeaderMap>,
    bill: Option<FailBill>,
    endpoint: String,
    upstream_model: Option<String>,
}

/// 跨连接保护边界共享暂存槽：`(首/末败账单, 实际命中的完整 URL)`
pub type HaFailBuf = Arc<Mutex<(Option<FailBill>, Option<String>)>>;

/// HA 外环状态：各端点共用。上游失败走 [`HaAttempt::fail`]；业务侧 [`HaAttempt::on_access_err`]。
pub struct HaAttempt {
    pub exclude_aids: Vec<String>,
    pub attempt: usize,
    pub max_attempts: usize,
    pub failover_on: bool,
    pub pending_log_id: Option<i64>,
    pub had_upstream: bool,
    /// 延迟构造终态错误（仅失败路径赋值，99% 成功请求省去 `"No available models"` 堆分配）
    last_err: Option<AppError>,
    started_at: Instant,
    budget: Option<Duration>,
    fail_buf: HaFailBuf,
    snaps: Vec<HaSnap>,
    first: Option<FirstFail>,
    group_aid: Option<String>,
    billed: bool,
    merchant_review: bool,
    saved: bool,
    bundle: Option<Arc<HaRulesBundle>>,
    pub(super) rule: Arc<HaRule>,
    pub(super) pool: Option<HaPoolSnap>,
    is_ha: bool,
    state: Option<Arc<AppState>>,
    in_protected: std::sync::atomic::AtomicBool,
}

impl HaAttempt {
    /// 开环：解析 HA 策略，初始化排除列表与计时锚点（`started_at` 为请求入口全局总计时起点）
    pub async fn begin(state: &Arc<AppState>, token_ha: i64, started_at: Instant) -> Self {
        let plugin_on = crate::relay::relay_settings::get_cached_ha_enabled(&state.db).await;
        let failover_on = plugin_on && token_ha != 0;
        let (bundle, rule, max_attempts, budget) = if failover_on {
            let bundle = crate::relay::relay_settings::get_cached_ha_rules(&state.db).await;
            let rule = bundle.resolve_arc(None);
            let max_attempts = rule.retries as usize;
            let budget_secs = resolve_budget_secs(rule.budget);
            (
                Some(bundle),
                rule,
                max_attempts,
                Some(Duration::from_secs(budget_secs)),
            )
        } else {
            (None, default_rule_arc(), 1, None)
        };
        Self {
            exclude_aids: Vec::new(),
            attempt: 0,
            max_attempts,
            failover_on,
            pending_log_id: None,
            had_upstream: false,
            last_err: None,
            started_at,
            budget,
            fail_buf: Arc::new(Mutex::new((None, None))),
            snaps: Vec::new(),
            first: None,
            group_aid: None,
            billed: false,
            merchant_review: false,
            saved: false,
            bundle,
            rule,
            pool: None,
            is_ha: false,
            state: Some(Arc::clone(state)),
            in_protected: std::sync::atomic::AtomicBool::new(false),
        }
    }

    #[cfg(test)]
    pub(super) fn test_stub(
        started_at: Instant,
        attempt: usize,
        max_attempts: usize,
        budget: Option<Duration>,
        rule: Arc<HaRule>,
    ) -> Self {
        Self {
            exclude_aids: Vec::new(),
            attempt,
            max_attempts,
            failover_on: max_attempts > 1,
            pending_log_id: None,
            had_upstream: attempt > 0,
            last_err: None,
            started_at,
            budget,
            fail_buf: Arc::new(Mutex::new((None, None))),
            snaps: Vec::new(),
            first: None,
            group_aid: None,
            billed: false,
            merchant_review: false,
            saved: false,
            bundle: None,
            rule,
            pool: None,
            is_ha: max_attempts > 1,
            state: None,
            in_protected: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// 记录最近一次错误（供 `join_protected` 任务异常终止等外部路径写入）
    #[inline]
    pub fn set_last_err(&mut self, err: AppError) {
        self.last_err = Some(err);
    }

    /// 全链路端到端总消耗时间（自方法入口 started_at 至今的毫秒数）
    #[inline]
    pub fn total_latency_ms(&self) -> u32 {
        self.started_at.elapsed().as_millis() as u32
    }

    /// 构造选渠前传入的子渠池快照槽位（携带当前请求已耗时秒数，供选渠计算 `W = min(queue_wait, 剩余预算 - min_hop)`）
    #[inline]
    pub fn init_pool(&self) -> Option<HaPoolSnap> {
        Some(HaPoolSnap {
            elapsed_secs: self.started_at.elapsed().as_secs(),
            ..Default::default()
        })
    }

    /// 选渠侧写入的子渠池快照（保留首跳全局池统计，后续跳数仅刷新本跳排队耗时 `wait_ms`）
    #[inline]
    pub fn note_pool(&mut self, pool: Option<HaPoolSnap>) {
        if let Some(p) = pool {
            if let Some(ref mut first) = self.pool {
                first.wait_ms = p.wait_ms;
            } else {
                self.pool = Some(p);
            }
        }
    }

    /// 选中 HA 组后绑定该组规则（未选 rule 则用默认）
    pub fn on_channel(&mut self, channel: &Channel) {
        // 自用托管智能路由（mode=1 多账号故障切换 / mode=2 失败回退站点公共池）：
        // 独立按路由组 max_retries 放开最大尝试次数，不强依赖站点高可用插件开关
        if channel.is_self_hosting() {
            let target = (channel.hosting_max_retries.max(0) as usize).saturating_add(1);
            if target > self.max_attempts {
                self.max_attempts = target;
            }
            self.is_ha = false;
            return;
        }
        let is_ha = self.failover_on && channel_is_ha_flag(channel) == 1;
        self.is_ha = is_ha;
        if !is_ha {
            return;
        }
        let Some(bundle) = &self.bundle else {
            return;
        };
        let Some(aid) = channel.group_aid.as_deref() else {
            return;
        };
        if !is_ha_aid(aid) {
            return;
        }
        let first_bind = self.group_aid.replace(group_key(channel)).is_none();
        let rid = parse_rule_id(&channel.config);
        self.apply_rule(bundle.resolve_arc(rid.as_deref()), first_bind);
        if first_bind {
            crate::relay_debug!(
                "[HA] 开始 组={} 规则={} 最大尝试={} 墙钟预算={}s",
                self.group_aid.as_deref().unwrap_or("-"),
                self.rule.id,
                self.max_attempts,
                self.budget_secs()
            );
        }
    }

    pub(super) fn apply_rule(&mut self, rule: Arc<HaRule>, first_bind: bool) {
        if !first_bind && self.rule.id == rule.id {
            return;
        }
        // 首次绑定站点 HA 组：以已耗跳数为起点叠加站点 retries，避免 mode=2 前序自用跳数侵占或放大站点预算
        self.max_attempts = if first_bind {
            self.attempt.saturating_add(rule.retries as usize)
        } else {
            rule.retries as usize
        };
        if self.rule.id != rule.id {
            self.budget = Some(Duration::from_secs(resolve_budget_secs(rule.budget)));
            self.rule = rule;
        }
    }

    /// 供 spawn 克隆，写入 [`FailBill`] 与切域命中基址
    #[inline]
    pub fn buf(&self) -> HaFailBuf {
        Arc::clone(&self.fail_buf)
    }

    /// spawn 内：暂存账单并构造对外错误（不写 logs；保留已记录的切域信息）
    #[inline]
    pub fn park(
        buf: &HaFailBuf,
        mut bill: FailBill,
        headers: Option<axum::http::HeaderMap>,
    ) -> AppError {
        if bill.upstream_request_id.is_none() {
            if let Some(ref h) = headers {
                bill.upstream_request_id =
                    crate::relay::upstream_headers::extract_upstream_request_id(h);
            }
        }
        let err = err_of(&bill, headers);
        if let Ok(mut g) = buf.lock() {
            g.0 = Some(bill);
        }
        err
    }

    /// 记录本跳多域名实际命中的完整 URL，供外层 HA 轨迹与终败主日志同步展示备域
    #[inline]
    pub fn note_hit_url(buf: &HaFailBuf, hit_url: String) {
        if let Ok(mut g) = buf.lock() {
            g.1 = Some(hit_url);
        }
    }

    #[inline]
    pub(super) fn take_slot(&self) -> (Option<FailBill>, Option<String>) {
        self.fail_buf
            .lock()
            .ok()
            .map(|mut g| (g.0.take(), g.1.take()))
            .unwrap_or((None, None))
    }

    #[inline]
    fn remaining_budget(&self) -> Option<Duration> {
        self.timeout_ctx().remaining()
    }

    #[inline]
    fn budget_secs(&self) -> u64 {
        self.budget.map(|d| d.as_secs()).unwrap_or(0)
    }

    #[inline]
    pub(super) fn has_budget_for_retry(&self) -> bool {
        let min_req = Duration::from_secs(self.rule.min_hop.max(MIN_RETRY_BUDGET.as_secs()));
        self.remaining_budget().is_none_or(|rem| rem >= min_req)
    }

    /// 快照供 spawn 在 send 前 [`HaTimeoutCtx::resolve`] 与 [`HaTimeoutCtx::send`]
    #[inline]
    pub fn timeout_ctx(&self) -> HaTimeoutCtx {
        HaTimeoutCtx {
            started_at: self.started_at,
            budget: self.budget,
            ttfb: if self.is_ha && self.rule.ttfb > 0 {
                Some(Duration::from_secs(self.rule.ttfb))
            } else {
                None
            },
        }
    }

    #[inline]
    pub fn cont(&self) -> bool {
        if self.attempt >= self.max_attempts {
            return false;
        }
        // 首次尝试不受墙钟预算限制；备渠需剩余预算
        if self.attempt > 0 && !self.has_budget_for_retry() {
            crate::relay_debug!(
                "[HA] 墙钟预算耗尽 已耗时={}s 预算={}s 尝试={}/{}，收口首败",
                self.started_at.elapsed().as_secs(),
                self.budget_secs(),
                self.attempt,
                self.max_attempts
            );
            return false;
        }
        true
    }

    /// 末次 snap 记停切原因（无新列）
    #[inline]
    fn mark_end(&mut self, reason: impl Into<String>) {
        if let Some(s) = self.snaps.last_mut() {
            s.end = Some(reason.into());
        }
    }

    /// 选渠失败：尚无上游交互时用选渠错误作为对外文案；中途换渠因排队拒绝时单独记明原因
    pub fn on_select_err(&mut self, e: AppError) {
        if !self.had_upstream {
            self.last_err = Some(e);
        } else if e.http_status() == 429 {
            self.mark_end("排队拒绝（预计等待超出可等待时间）");
        } else {
            self.mark_end("无可用子渠（已排除或熔断）");
        }
    }

    /// 权限/余额等不可 failover 错误
    pub fn on_access_err(&mut self, e: AppError) {
        self.mark_end("业务侧停止（权限/余额等）");
        self.last_err = Some(e);
    }

    /// HA 组在准入或预扣阶段因并发抢占命中渠道/预设额度耗尽：
    /// - 子渠上游预设满额（`当前渠道上游预设...`）：仅排除当前子渠道，切换同组其他健康子渠；
    /// - HA 渠道分组自身满额（`当前渠道...`）：直接按 router 协议排除整组 `ha_group_{id}`，1 跳切其他分组，零空转。
    pub fn retry_channel_quota(&mut self, channel: &Channel, err: &AppError) -> bool {
        if !self.failover_on || !channel.group_aid.as_deref().is_some_and(is_ha_aid) {
            return false;
        }
        let AppError::Forbidden(msg) = err else {
            return false;
        };
        if !msg.starts_with("当前渠道") {
            return false;
        }
        let exclude_key = if msg.starts_with("当前渠道上游预设") {
            let Some(aid) = channel.group_aid.as_deref().filter(|s| !s.is_empty()) else {
                return false;
            };
            aid.to_string()
        } else {
            format!("ha_group_{}", channel.id)
        };
        if self.exclude_aids.len() >= 32 || self.exclude_aids.iter().any(|a| a == &exclude_key) {
            return false;
        }
        crate::relay_debug!(
            "[HA] 并发满额自动换渠 排除={} 原因={}",
            exclude_key,
            msg
        );
        self.exclude_aids.push(exclude_key);
        true
    }

    /// 上游失败：push snap；HA 续试则不写 logs；停环则按终态快照一次记账并 [`save`]。
    /// 返回 true → `bump(); continue`。
    pub async fn fail(
        &mut self,
        ctx: &HaBillCtx<'_>,
        channel: &Channel,
        err: AppError,
        url: Option<&str>,
    ) -> bool {
        if self.retry_channel_quota(channel, &err) {
            // 本地额度 CAS 跳渠未发起上游请求，补足 1 次尝试额度避免挤占上游 failover 重试预算
            if self.max_attempts < 32 {
                self.max_attempts += 1;
            }
            let _ = self.take_slot();
            return true;
        }
        if is_access_side_err(&err) {
            let _ = self.take_slot();
            crate::relay_debug!(
                "[HA] 业务侧停止 状态码={} 上游YID={} 尝试={}/{}",
                err.http_status(),
                yid_label(channel.yid.as_deref()),
                self.attempt + 1,
                self.max_attempts
            );
            self.on_access_err(err);
            return false;
        }

        let (bill, hit_url) = self.take_slot();
        let confirmed_failure = bill.as_ref().is_some_and(|b| b.dispatch_evidence.proves_failure());
        let (fail_status, msg) = match &bill {
            Some(b) => fail_status_msg(b),
            None => status_msg(&err),
        };
        let latency_ms = bill.as_ref().map(|b| b.latency_ms).unwrap_or(0);
        let masked = hit_url
            .as_deref()
            .or(url)
            .map(|u| crate::relay::forward::mask_key_in_string(u, &channel.api_key));

        self.had_upstream = true;
        let upstream_headers = match &err {
            AppError::UpstreamHttpError(_, _, h) => h.clone(),
            _ => None,
        };
        #[cfg(feature = "commercial_plugins")]
        let failed_request_id = bill.as_ref().and_then(|b| b.upstream_request_id.clone())
            .or_else(|| upstream_headers.as_ref().and_then(crate::relay::upstream_headers::extract_upstream_request_id));
        self.last_err = Some(err);
        // err_code / skip_kw 在 bill 移入 FirstFail 之前提取
        let skip_kw = bill.as_ref().is_some_and(|b| b.skip_kw_match);
        let err_code = bill
            .as_ref()
            .and_then(|b| extract_err_code(&b.response_body));
        if self.first.is_none() || self.rule.err_last() {
            // 仅失败路径提取本跳实际发往上游的模型 ID：优先零解析取 upstream_req，无正文/URL 模型则复用 router 映射兜底
            let upstream_model = bill
                .as_ref()
                .and_then(|b| b.upstream_req.as_deref())
                .and_then(crate::relay::proxy::extract_upstream_model_from_req)
                .or_else(|| {
                    let req_val = channel.config.contains("res_model_mapping").then(|| {
                        bill.as_ref().and_then(|b| serde_json::from_str(&b.request_content).ok())
                    }).flatten();
                    Some(crate::relay::router::resolve_model_body(channel, ctx.model, ctx.db_model, req_val.as_ref()).0)
                });
            let endpoint = match (hit_url.is_some(), masked.as_deref()) {
                (true, Some(m)) => format!("{}|{m}", ctx.ep.split_once('|').map_or(ctx.ep, |(c, _)| c)),
                _ => ctx.ep.to_string(),
            };
            self.first = Some(FirstFail {
                channel: channel.clone(),
                status: fail_status,
                message: msg.clone(),
                headers: upstream_headers,
                bill,
                endpoint,
                upstream_model,
            });
        } else if let (Some(f), Some(b)) =
            (self.first.as_mut(), bill.filter(|b| b.pre_deducted > 0.0))
        {
            // mode=2 首跳免费自用失败(pre=0)后切站点池已真实冻结再失败：同步冻结额到首败快照，防终态关单漏退
            match f.bill.as_mut() {
                Some(fb) if b.pre_deducted > fb.pre_deducted => {
                    fb.pre_deducted = b.pre_deducted;
                    fb.pre_deduct_gift = b.pre_deduct_gift;
                }
                None => f.bill = Some(b),
                _ => {}
            }
        }

        self.push_snap(
            channel,
            fail_status,
            Some(crate::relay::proxy::extract_error_message(&msg)),
            err_code.clone(),
            masked.as_deref().unwrap_or(""),
            latency_ms,
            false,
        );

        crate::services::http_client::evict_relay_pool_on_edge_error(
            channel.is_any_hosting(),
            fail_status,
            &msg,
        );
        // HTTP/business failure or typed NotSent releases this attempt. Direct
        // transport keeps its established HA/refund policy; merchant ambiguity
        // retains funds. Inferred 502 alone is never evidence of rejection.
        if let Some(log_id) = self.pending_log_id {
            let retained = async {
                let mut tx = ctx.state.db.pool.begin().await?;
                sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
                #[cfg(feature = "commercial_plugins")]
                let merchant: i64 = sqlx::query_scalar("SELECT merchant_id FROM logs WHERE id=$1 AND status_code=0 AND is_completed=0 FOR UPDATE")
                    .bind(log_id).fetch_one(&mut *tx).await?;
                #[cfg(not(feature = "commercial_plugins"))]
                let merchant = 0i64;
                if confirmed_failure {
                    #[cfg(feature = "commercial_plugins")]
                    let released = crate::relay::proxy::release_durable_channel(&mut tx, log_id).await?;
                    #[cfg(not(feature = "commercial_plugins"))]
                    crate::relay::proxy::release_durable_channel(&mut tx, log_id).await?;
                    #[cfg(feature = "commercial_plugins")]
                    if merchant > 0 && released {
                        crate::relay::proxy::record_released_merchant_failure(&mut tx, log_id, fail_status).await?;
                    }
                    tx.commit().await?;
                    Ok::<Option<i64>, sqlx::Error>(None)
                } else {
                    let retained = crate::relay::proxy::retain_durable_channel(&mut tx, log_id).await?;
                    tx.commit().await?;
                    Ok((merchant > 0 || retained).then_some(merchant))
                }
            }.await;
            match retained {
                Ok(None) => {}
                result => {
                    match result {
                        #[cfg(feature = "commercial_plugins")]
                        Ok(Some(merchant)) if merchant > 0 => {
                            self.merchant_review = true;
                            crate::relay::save_merchant_upstream_request_id(
                                ctx.state, Some(log_id), merchant, failed_request_id.as_deref(),
                            ).await;
                            crate::relay::mark_merchant_submission_uncertain(
                                ctx.state, Some(log_id), merchant, "上游失败未能证明请求未受理，预扣保留待核对",
                            ).await;
                        }
                        Err(error) => tracing::warn!("[HA] durable acceptance check failed log_id={}: {:?}", log_id, error),
                        _ => {}
                    }
                    self.mark_end("受理结果待核对，保留预扣并停止切换");
                    self.billed = true;
                    self.retain_pending_for_review();
                    self.save(ctx.state).await;
                    return false;
                }
            }
        }

        if self.try_switch(ctx.state, channel, fail_status, &msg, err_code.as_deref(), skip_kw) {
            return true;
        }

        self.settle_first(ctx).await;
        self.save(ctx.state).await;
        false
    }

    /// 成功子渠：推进自愈恢复 + 记 snap + 写插件表（主站 logs 已由外部 record_and_bill）
    pub async fn ok(&mut self, state: &AppState, channel: &Channel, url: &str, ms: u32) {
        self.billed = true;
        if let Some(aid) = channel.group_aid.as_deref() {
            if record_node_success_in(&state.failed_channels, aid, Instant::now(), channel.ha_probe_generation, channel.ha_probe_owner) {
                crate::relay_debug!(
                    "[HA] 子渠连续2次探测成功，恢复正常优先级 上游YID={} 子渠标识={}",
                    yid_label(channel.yid.as_deref()),
                    aid
                );
            }
        }
        if self.snaps.is_empty() {
            return;
        }
        let hit_url = self.take_slot().1;
        let masked = crate::relay::forward::mask_key_in_string(
            hit_url.as_deref().unwrap_or(url),
            &channel.api_key,
        );
        self.push_snap(channel, 200, None, None, &masked, ms, true);
        self.save(state).await;
    }

    /// 写入 `ha_usage_logs`（仅有 HA 子渠 snap 时）
    pub async fn save(&mut self, state: &AppState) {
        if self.saved || self.snaps.is_empty() {
            return;
        }
        // 精简优化：只记录包含错误/失败子渠尝试的日志。
        // 如果全部尝试都成功（通常意味着一次调用即成功，无任何错误），则不重复记录
        if self.snaps.iter().all(|s| s.ok == 1) {
            return;
        }
        let Some(log_id) = self.pending_log_id else {
            return;
        };
        let (final_ok, final_status) = self
            .snaps
            .iter()
            .rev()
            .find(|s| s.ok == 1)
            .map(|s| (true, s.status as i32))
            .unwrap_or_else(|| {
                (
                    false,
                    self.first.as_ref().map(|f| f.status as i32).unwrap_or(0),
                )
            });
        let group_aid = self.group_aid.clone().unwrap_or_default();
        let n = self.snaps.len() as i64;
        if let Some(s) = self.snaps.last_mut() {
            s.pool = self.pool.clone();
        }
        // 仅当存在未尝试的绑定子渠道时才从内存缓存补齐说明（n=0），热路径与满额尝试均 0 开销
        if let Some(gid) = group_aid
            .strip_prefix("ha_group_")
            .and_then(|s| s.parse::<i64>().ok())
            .filter(|_| self.pool.as_ref().is_some_and(|p| (n as u16) < p.bind))
        {
            if let (Ok(chs), Ok(cfgs)) = (
                crate::relay::router::get_cached_active_channels(&state.db).await,
                crate::relay::router::get_cached_channel_configs(&state.db).await,
            ) {
                if let Some(ch) = chs.iter().find(|c| c.id == gid) {
                    let cfg_val: serde_json::Value =
                        serde_json::from_str(&ch.config).unwrap_or_default();
                    let sub_ids: Vec<i64> = cfg_val
                        .get("sub_channels")
                        .and_then(|v| serde_json::from_value(v.clone()).ok())
                        .unwrap_or_default();
                    let tz =
                        crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
                    let (_, wk, mo) = crate::models::quota_period_keys(&tz);
                    let now = Instant::now();
                    for sid in sub_ids {
                        let Some(raw) = cfgs.get(&sid) else {
                            continue;
                        };
                        let yid_trim = raw.yid.trim();
                        if self
                            .snaps
                            .iter()
                            .any(|s| s.yid == yid_trim && s.name == raw.name)
                        {
                            continue;
                        }
                        let sub =
                            crate::models::channel::resolve_upstream_config_with_val(&cfg_val, raw);
                        let key_buf = SubKeyBuf::new(gid, sub.id);
                        let (code, err) = if sub.status != 1 {
                            let reason = (raw.status == 1)
                                .then(|| {
                                    crate::models::channel::extract_upstream_override(&cfg_val, sub.id)
                                        .and_then(|ov| ov.disable_reason)
                                })
                                .flatten();
                            if crate::models::channel_quota::is_quota_exhausted_reason(
                                reason.as_deref(),
                            ) {
                                ("额度已满", "周期或总额度已耗尽，已自动关闭")
                            } else if reason
                                .as_deref()
                                .is_some_and(|r| r.starts_with("asset_domain"))
                            {
                                ("非白名单已关", "产物域名非白名单，已自动关闭")
                            } else {
                                ("子渠已禁用", "已关闭启用开关，不参与调度")
                            }
                        } else {
                            match state.failed_channels.get(key_buf.as_str()).map(|e| e.kind) {
                                Some(HaNodeKind::HardMelted) => {
                                    ("硬熔断隔离", "处于熔断冷却期，暂停调度")
                                }
                                Some(HaNodeKind::Demoted) => {
                                    ("软降级兜底", "连续故障降级冷却中，优先调度正常子渠")
                                }
                                _ if !sub.has_available_quota(&tz, &wk, &mo) => {
                                    ("额度已满", "周期或总额度已耗尽，暂停调度")
                                }
                                _ if sub.rpm_limit > 0
                                    && sub_rpm_remaining_in(
                                        &state.sub_rpm_windows,
                                        (gid, sub.id),
                                        sub.rpm_limit,
                                        now,
                                    ) == Some(0) =>
                                {
                                    ("RPM限流", "60s 窗口请求数已满，本轮跳过")
                                }
                                _ if final_ok => ("健康待命", "正常可用，前序子渠已成功无需再试"),
                                _ => ("健康待命", "正常可用，前序已停切未轮到调度"),
                            }
                        };
                        self.snaps.push(HaSnap {
                            n: 0,
                            yid: yid_trim.to_string(),
                            name: sub.name,
                            status: 0,
                            error: Some(err.into()),
                            code: Some(code.into()),
                            url: String::new(),
                            ms: 0,
                            wait_ms: 0,
                            ok: 0,
                            end: None,
                            pool: None,
                        });
                    }
                }
            }
        }
        let attempts = match serde_json::to_value(&self.snaps) {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("[HA] attempts 序列化失败: {}", e);
                return;
            }
        };
        // 冲突仅发生在同步切渠且同时命中域名白名单关渠时：1 条 SQL 原地将关渠说明贴到第 n 条(200)成功节点，其余冲突等价 DO NOTHING
        if let Err(e) = sqlx::query(&state.db.format_query(
            "INSERT INTO ha_usage_logs (log_id, group_aid, attempt_count, final_ok, final_status_code, attempts, action_type) \
             VALUES (?, ?, ?, ?, ?, ?, COALESCE((SELECT action_type FROM logs WHERE id = ?), '')) \
             ON CONFLICT (log_id) DO UPDATE \
             SET attempt_count = EXCLUDED.attempt_count, \
                 action_type = COALESCE(NULLIF(ha_usage_logs.action_type, ''), EXCLUDED.action_type), \
                 attempts = jsonb_set( \
                     EXCLUDED.attempts, \
                     ARRAY[(EXCLUDED.attempt_count - 1)::text], \
                     (EXCLUDED.attempts -> (EXCLUDED.attempt_count - 1)::int) \
                         || jsonb_build_object( \
                             'code', ha_usage_logs.attempts -> 0 -> 'code', \
                             'error', ha_usage_logs.attempts -> 0 -> 'error', \
                             'end', ha_usage_logs.attempts -> 0 -> 'end' \
                         ) \
                 ) \
             WHERE EXCLUDED.final_ok = 1 \
               AND EXCLUDED.attempt_count >= 1 \
               AND ha_usage_logs.attempts -> 0 ->> 'code' = ?",
        ))
        .bind(log_id)
        .bind(&group_aid)
        .bind(n)
        .bind(if final_ok { 1i64 } else { 0i64 })
        .bind(final_status as i64)
        .bind(sqlx::types::Json(attempts))
        .bind(log_id)
        .bind(ASSET_DOMAIN_DISABLE_CODE)
        .execute(&state.db.pool)
        .await
        {
            tracing::warn!("[HA] 写 ha_usage_logs 失败 日志id={}: {:?}", log_id, e);
            return;
        }
        self.saved = true;
    }

    #[inline]
    pub fn bump(&mut self) {
        let _ = self.take_slot();
        self.attempt += 1;
    }

    /// 写入 pending id；禁止用 None 覆盖已有 id（防 HA 重试丢 id → 双日志）
    #[inline]
    pub fn set_pending(&mut self, id: Option<i64>) {
        if id.is_some() {
            self.pending_log_id = id;
        }
    }

    /// 标记是否处于 `spawn_protected` 独立任务托管区间（托管期间外层 Drop 不触发重复关单）
    #[inline]
    pub fn set_in_protected(&self, val: bool) {
        self.in_protected
            .store(val, std::sync::atomic::Ordering::Release);
    }

    /// Preserve an uncertain pending charge instead of letting Drop refund it.
    pub(crate) fn retain_pending_for_review(&mut self) {
        self.state = None;
    }

    /// 环结束：补记仍为处理中的首败 → 写插件表 → 返回对外错误
    pub async fn finish(mut self, ctx: &HaBillCtx<'_>) -> AppError {
        if self.is_ha {
            crate::relay_debug!(
                "[HA] 结束 已尝试={} 最大={} 已耗时={}s 预算={}s 已排除={:?}",
                self.snaps.iter().filter(|s| s.n > 0).count().max(self.attempt),
                self.max_attempts,
                self.started_at.elapsed().as_secs(),
                self.budget_secs(),
                self.exclude_aids
            );
        }
        if !self.billed {
            if let Some(id) = self.pending_log_id {
                if pending_open(ctx.state, id).await {
                    if self.first.is_some() {
                        self.settle_first(ctx).await;
                    } else {
                        let (code, msg) = match self.last_err.as_ref() {
                            Some(e) => (e.http_status() as i32, e.message()),
                            None => (502, "No available models".to_string()),
                        };
                        crate::relay::proxy::close_pending_and_refund_inner(
                            ctx.state,
                            id,
                            code,
                            &msg,
                            "请求异常中断，预扣费已退回",
                            true,
                        )
                        .await;
                        self.billed = true;
                    }
                } else {
                    ctx.state.in_flight_logs.remove(&id);
                }
            }
        }
        self.billed = true;
        self.save(ctx.state).await;

        if self.merchant_review {
            return AppError::Conflict("交易待核对".into());
        }
        let last_err = self
            .last_err
            .take()
            .unwrap_or_else(|| AppError::UpstreamError("No available models".into()));
        if is_access_side_err(&last_err) {
            return last_err;
        }
        match self.first.take() {
            Some(f) => crate::relay::proxy::upstream_fail_with_model(
                f.status,
                &f.message,
                f.headers,
                ctx.ep,
                ctx.model,
                f.upstream_model.as_deref(),
            ),
            None => last_err,
        }
    }

    /// 按首败一次记账（仅 pending 复用；无 pending 则放弃以防双日志）
    async fn settle_first(&mut self, ctx: &HaBillCtx<'_>) {
        if self.billed {
            return;
        }
        if self.pending_log_id.is_none() {
            tracing::warn!(
                "[HA] 终态记账缺少 pending_log_id，放弃落库以防双日志 上游YID={}",
                self.first
                    .as_ref()
                    .map(|f| yid_label(f.channel.yid.as_deref()))
                    .unwrap_or("-")
            );
            return;
        }
        let total_latency_ms = self.total_latency_ms();
        let pending_log_id = self.pending_log_id;
        let Some(first) = self.first.as_mut() else {
            return;
        };
        let status = first.status;
        let fallback = first.message.clone();
        let channel = first.channel.clone();
        let endpoint = if first.endpoint.is_empty() {
            ctx.ep
        } else {
            first.endpoint.as_str()
        };

        let bill = first.bill.take();
        let prefer_http_status = match &bill {
            Some(b) => b.prefer_status.or(Some(status)),
            None => Some(status),
        };
        let (
            pre,
            gift,
            is_stream,
            req,
            resp_c,
            up_req,
            detail,
            _,
            response_body,
            client,
            up_req_id,
        ) = match bill {
            Some(b) => {
                let body = if b.response_body.is_empty() {
                    fallback.clone()
                } else {
                    b.response_body
                };
                let client = b
                    .client_msg
                    .unwrap_or_else(|| crate::relay::proxy::extract_error_message(&body));
                (
                    b.pre_deducted,
                    b.pre_deduct_gift,
                    b.is_stream,
                    b.request_content,
                    b.response_content,
                    b.upstream_req,
                    b.billing_detail,
                    b.latency_ms,
                    body,
                    client,
                    b.upstream_request_id,
                )
            }
            None => (
                0.0,
                0.0,
                0,
                String::new(),
                None,
                None,
                None,
                0,
                fallback.clone(),
                crate::relay::proxy::extract_error_message(&fallback),
                None,
            ),
        };
        let response_content =
            resp_c.or_else(|| (!response_body.is_empty()).then(|| response_body.clone()));

        let _ = crate::relay::proxy::record_zero_cost_fail(
            crate::relay::proxy::ZeroCostUpstreamFail {
                state: ctx.state,
                token: ctx.token,
                channel: &channel,
                model: ctx.model,
                prefer_http_status,
                endpoint,
                latency_ms: total_latency_ms,
                is_stream,
                request_content: req,
                response_body,
                response_content,
                upstream_req_content: up_req,
                billing_detail: detail,
                hint_category: ctx.hint_category,
                pending_log_id,
                db_model: ctx.db_model,
                client_msg: Some(&client),
                pre_deducted: pre,
                pre_deduct_gift: gift,
                upstream_request_id: up_req_id,
            },
        )
        .await;
        self.billed = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn push_snap(
        &mut self,
        channel: &Channel,
        status: u16,
        error: Option<String>,
        code: Option<String>,
        url: &str,
        ms: u32,
        ok: bool,
    ) {
        if channel_is_ha_flag(channel) == 0 {
            return;
        }
        if self.group_aid.is_none() {
            self.group_aid = Some(group_key(channel));
        }
        let yid = channel
            .yid
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("")
            .to_string();
        let n = (self.snaps.len() as u16).saturating_add(1);
        let wait_ms = self
            .pool
            .as_mut()
            .map(|p| std::mem::take(&mut p.wait_ms))
            .unwrap_or(0);
        self.snaps.push(HaSnap {
            n,
            yid,
            name: channel.name.clone(),
            status,
            error,
            code,
            url: url.to_string(),
            ms,
            wait_ms,
            ok: u8::from(ok),
            end: None,
            pool: None,
        });
    }

    /// 熔断 / exclude；返回是否续试（停切时写入末次 snap.end）
    fn try_switch(
        &mut self,
        state: &Arc<AppState>,
        channel: &Channel,
        fail_status: u16,
        msg: &str,
        err_code: Option<&str>,
        skip_kw: bool,
    ) -> bool {
        let aid = channel.group_aid.as_deref().unwrap_or("-");
        let yid = yid_label(channel.yid.as_deref());
        let n = self.attempt + 1;

        // 自用托管路由节点失败：将当前 hosting_self_{id} 排除入 exclude_aids，
        // 下一跳将自动切到路由组内下一个自用账号，或在 mode=2 下平滑回退至站点公共池（不污染站点熔断表与 ha_usage_logs）
        if channel.is_self_hosting() {
            if let Some(self_aid) = channel.group_aid.as_deref() {
                if !self.exclude_aids.iter().any(|a| a == self_aid) {
                    self.exclude_aids.push(self_aid.to_string());
                }
            }
            if n < self.max_attempts {
                crate::relay_debug!(
                    "[HostingSelf] 自用节点失败切换 状态码={} 子渠标识={} 尝试={}/{}",
                    fail_status,
                    aid,
                    n,
                    self.max_attempts
                );
                return true;
            }
            self.mark_end(format!("自用托管已达最大尝试 {n}/{}", self.max_attempts));
            return false;
        }

        let stop_reason = if !self.failover_on {
            Some("未启用切换".into())
        } else if let Some(ha_aid) = channel.group_aid.as_deref().filter(|a| is_ha_aid(a)) {
            if skip_kw {
                None
            } else if let Some(pattern) = match_err_keywords(msg, err_code, &self.rule.deny) {
                Some(format!("命中停切报错词「{pattern}」"))
            } else {
                trigger_ha_meltdown(
                    state,
                    ha_aid,
                    fail_status,
                    msg,
                    err_code,
                    channel.yid.as_deref(),
                    &self.rule,
                );
                None
            }
        } else {
            Some("非高可用子渠".into())
        };
        if let Some(reason) = stop_reason {
            crate::relay_debug!(
                "[HA] 停止无切换 原因={} 状态码={} 上游YID={} 子渠标识={} 尝试={}/{}",
                reason,
                fail_status,
                yid,
                aid,
                n,
                self.max_attempts
            );
            self.mark_end(reason);
            return false;
        }
        if !self.exclude_aids.iter().any(|a| a == aid) {
            self.exclude_aids.push(aid.to_string());
        }
        if !self.has_budget_for_retry() {
            let elapsed_s = self.started_at.elapsed().as_secs();
            let budget_s = self.budget_secs();
            crate::relay_debug!(
                "[HA] 切换取消(预算不足) 状态码={} 上游YID={} 子渠标识={} 已耗时={}s 预算={}s",
                fail_status,
                yid,
                aid,
                elapsed_s,
                budget_s
            );
            self.mark_end(format!("墙钟预算不足（已用{elapsed_s}s/{budget_s}s）"));
            return false;
        }
        if n >= self.max_attempts {
            crate::relay_debug!(
                "[HA] 切换取消(已达最大尝试) 状态码={} 上游YID={} 子渠标识={} 尝试={}/{}",
                fail_status,
                yid,
                aid,
                n,
                self.max_attempts
            );
            self.mark_end(format!("已达最大尝试 {n}/{}", self.max_attempts));
            return false;
        }

        crate::relay_debug!(
            "[HA] 切换 状态码={} 上游YID={} 子渠标识={} 尝试={}/{} 已排除={} 剩余预算={}s",
            fail_status,
            yid,
            aid,
            n,
            self.max_attempts,
            self.exclude_aids.len(),
            self.remaining_budget().map(|d| d.as_secs()).unwrap_or(0)
        );
        true
    }
}

/// pending 行仍为处理中（status_code=0）才允许补记终态，避免覆盖已落库行
async fn pending_open(state: &AppState, log_id: i64) -> bool {
    let code: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT status_code FROM logs WHERE id = ?"),
    )
    .bind(log_id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    matches!(code, Some(0))
}

/// 外层 Future 被取消（客户端在 `spawn_protected` 之外断连，如 HA 第 2+ 跳选渠 RPM 排队期间）时，
/// 关闭仍处理中的 pending 并原路退回预扣、释放在途预占。已结算（`billed`）或处于 `spawn_protected` 托管期间不介入；
/// `close_pending_and_refund` 自带 `status_code = 0` CAS，已被他处结算则空转。
impl Drop for HaAttempt {
    fn drop(&mut self) {
        if self.billed || self.in_protected.load(std::sync::atomic::Ordering::Acquire) {
            return;
        }
        let (Some(id), Some(state)) = (self.pending_log_id.take(), self.state.take()) else {
            return;
        };
        let drain_guard = state.relay_drain.enter();
        tokio::spawn(async move {
            let _drain_guard = drain_guard;
            crate::relay::proxy::close_pending_and_refund(
                &state,
                id,
                499,
                "Client Disconnected",
                "客户端连接中断，预扣费已退回",
            )
            .await;
        });
    }
}
