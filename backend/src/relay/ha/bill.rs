/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! HA 上游失败账单模型（`FailBill` / `HaBillCtx`）与错误状态码/错误码提取分类。

use super::attempt::DispatchError;
use crate::error::AppError;
use crate::models::{ApiToken, Model};
use crate::AppState;
use std::sync::Arc;

/// Dispatch evidence comes from the upstream outcome constructor, never from
/// the inferred outward HTTP status (transport failures also use 502).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DispatchEvidence {
    #[default]
    Unknown,
    ConfirmedFailure,
    NotSent,
}

impl DispatchEvidence {
    pub(crate) fn proves_failure(self) -> bool {
        matches!(self, Self::ConfirmedFailure | Self::NotSent)
    }
}

fn failure_evidence(body: &str) -> DispatchEvidence {
    use crate::relay::{response_formatter, usage_extractor};

    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        let mut usage = usage_extractor::UsageTokens::default();
        usage_extractor::parse_usage_from_value(&mut usage, &value);
        if !response_formatter::extract_async_task_id(&value).is_empty()
            || usage.prompt > 0 || usage.completion > 0
            || usage_extractor::has_priced_usage_beside_prompt(&usage)
            || usage_extractor::count_response_images(body).is_some_and(|count| count > 0)
            || !response_formatter::find_urls(&value).is_empty()
        {
            return DispatchEvidence::Unknown;
        }
    }
    DispatchEvidence::ConfirmedFailure
}

/// spawn 内上游失败暂存（不写 logs）；外环 [`HaAttempt::fail`] 终态再记账
#[derive(Debug, Default)]
pub struct FailBill {
    pub(crate) dispatch_evidence: DispatchEvidence,
    pub latency_ms: u32,
    pub response_body: String,
    pub response_content: Option<String>,
    pub upstream_req: Option<String>,
    pub billing_detail: Option<String>,
    pub prefer_status: Option<u16>,
    pub client_msg: Option<String>,
    pub pre_deducted: f64,
    pub pre_deduct_gift: f64,
    pub is_stream: i64,
    pub request_content: String,
    pub upstream_request_id: Option<String>,
    /// 网关主动触发换渠（如产物域名违规重生成）：跳过上游报错词拦截与重复熔断
    pub skip_kw_match: bool,
}

impl FailBill {
    /// 传输/连接失败（默认 502；`response_content` 默认同 body）
    #[inline]
    pub fn transport(
        latency_ms: u32,
        msg: impl Into<DispatchError>,
        request: impl Into<String>,
        upstream: impl Into<String>,
    ) -> Self {
        let error = msg.into();
        let evidence = if error.not_sent { DispatchEvidence::NotSent } else { DispatchEvidence::Unknown };
        let msg = error.message;
        Self {
            dispatch_evidence: evidence,
            latency_ms,
            response_body: msg.clone(),
            response_content: Some(msg),
            upstream_req: Some(upstream.into()),
            prefer_status: Some(502),
            request_content: request.into(),
            ..Default::default()
        }
    }

    /// HTTP 非 2xx（body 同时写入 response_body / response_content）
    #[inline]
    pub fn http(
        latency_ms: u32,
        status: u16,
        body: impl Into<String>,
        request: impl Into<String>,
        upstream: impl Into<String>,
    ) -> Self {
        let body = body.into();
        Self {
            dispatch_evidence: failure_evidence(&body),
            latency_ms,
            response_body: body.clone(),
            response_content: Some(body),
            upstream_req: Some(upstream.into()),
            prefer_status: Some(status),
            request_content: request.into(),
            ..Default::default()
        }
    }

    /// HTTP 200 业务失败（直接从响应体提取上游业务 code 作为 prefer_status，避免置空退化为 502）
    #[inline]
    pub fn biz(
        latency_ms: u32,
        body: impl Into<String>,
        client_msg: impl Into<String>,
        request: impl Into<String>,
        upstream: impl Into<String>,
    ) -> Self {
        let body = body.into();
        let prefer_status = Some(crate::relay::proxy::infer_error_status_code_from_str(&body));
        Self {
            dispatch_evidence: failure_evidence(&body),
            latency_ms,
            response_body: body.clone(),
            response_content: Some(body),
            upstream_req: Some(upstream.into()),
            prefer_status,
            client_msg: Some(client_msg.into()),
            request_content: request.into(),
            ..Default::default()
        }
    }

    /// The caller rejected the request before the generation dispatch path.
    pub(crate) fn not_sent(mut self) -> Self {
        self.dispatch_evidence = DispatchEvidence::NotSent;
        self
    }

    #[cfg(feature = "commercial_plugins")]
    pub(crate) fn acceptance_unknown(mut self) -> Self {
        self.dispatch_evidence = DispatchEvidence::Unknown;
        self
    }

    /// The unformatted response can still show accepted work after error formatting.
    pub(crate) fn original_response(mut self, body: &str) -> Self {
        if failure_evidence(body) == DispatchEvidence::Unknown {
            self.dispatch_evidence = DispatchEvidence::Unknown;
        }
        self
    }

    #[inline]
    pub fn stream(mut self, s: i64) -> Self {
        self.is_stream = s;
        self
    }

    #[inline]
    pub fn detail(mut self, d: impl Into<String>) -> Self {
        self.billing_detail = Some(d.into());
        self
    }

    #[inline]
    pub fn detail_opt(mut self, d: Option<String>) -> Self {
        self.billing_detail = d;
        self
    }

    #[inline]
    pub fn pre(mut self, pre: f64, gift: f64) -> Self {
        self.pre_deducted = pre;
        self.pre_deduct_gift = gift;
        self
    }

    #[inline]
    pub fn content(mut self, c: Option<String>) -> Self {
        self.response_content = c;
        self
    }

    #[inline]
    pub fn body(mut self, b: impl Into<String>) -> Self {
        self.response_body = b.into();
        self
    }

    #[inline]
    pub fn client(mut self, m: impl Into<String>) -> Self {
        self.client_msg = Some(m.into());
        self
    }

    #[inline]
    pub fn upstream_request_id(mut self, req_id: Option<String>) -> Self {
        self.upstream_request_id = req_id;
        self
    }

    #[inline]
    pub fn skip_kw_match(mut self) -> Self {
        self.skip_kw_match = true;
        self
    }
}

/// [`super::HaAttempt::fail`] / [`super::HaAttempt::finish`] 共用记账上下文
pub struct HaBillCtx<'a> {
    pub state: &'a Arc<AppState>,
    pub token: &'a ApiToken,
    pub model: &'a str,
    pub ep: &'a str,
    pub hint_category: Option<&'a str>,
    pub db_model: Option<&'a Model>,
    pub forward_eid: Option<&'a str>,
}

impl<'a> HaBillCtx<'a> {
    #[inline]
    pub fn new(state: &'a Arc<AppState>, token: &'a ApiToken, model: &'a str, ep: &'a str) -> Self {
        Self {
            state,
            token,
            model,
            ep,
            hint_category: None,
            db_model: None,
            forward_eid: None,
        }
    }

    #[inline]
    pub fn category(mut self, c: &'a str) -> Self {
        self.hint_category = Some(c);
        self
    }

    #[inline]
    pub fn db(mut self, m: Option<&'a Model>) -> Self {
        self.db_model = m;
        self
    }

    #[inline]
    pub fn forward_eid(mut self, eid: &'a str) -> Self { self.forward_eid = Some(eid); self }
}

#[inline]
pub(super) fn status_msg(err: &AppError) -> (u16, String) {
    match err {
        AppError::UpstreamHttpError(s, m, _) => (*s, m.clone()),
        AppError::UpstreamError(m) => (502, m.clone()),
        other => (other.http_status(), other.message()),
    }
}

pub(super) fn fail_status_msg(b: &FailBill) -> (u16, String) {
    let raw_status = b
        .prefer_status
        .unwrap_or_else(|| crate::relay::proxy::infer_error_status_code_from_str(&b.response_body));
    let status = crate::relay::proxy::normalize_error_http_status(raw_status);
    let msg = match b.prefer_status {
        Some(_) => crate::relay::proxy::upstream_error_text(status, &b.response_body),
        None => crate::relay::proxy::extract_error_message(&b.response_body),
    };
    (status, msg)
}

/// 由暂存账单构造上游错误（不写库，保留原始错误体，由 finish 按入口路径统一决策是否转 OpenAI）
pub(super) fn err_of(bill: &FailBill, headers: Option<axum::http::HeaderMap>) -> AppError {
    let (status, msg) = fail_status_msg(bill);
    let raw = bill.client_msg.as_deref().unwrap_or(&msg);
    AppError::UpstreamHttpError(status, raw.to_string(), headers)
}

/// 本系统自身/业务侧错误：仅上游 HTTP/传输错误允许进入 HA 切换与报错词匹配，其余内部与校验错误一律直返
#[inline]
pub(super) fn is_access_side_err(err: &AppError) -> bool {
    !matches!(
        err,
        AppError::UpstreamHttpError(_, _, _)
            | AppError::UpstreamError(_)
            | AppError::Reqwest(_)
    )
}

/// 从上游响应体 JSON 中提取 error.code（如 `InvalidParameter`），用于 snap 溯源。
/// 复用 `response_formatter::extract_error_code_from_value`，无匹配返回 `None`。
pub(super) fn extract_err_code(body: &str) -> Option<String> {
    let raw = body.find('{').map(|i| &body[i..]).unwrap_or(body);
    let v = serde_json::from_str::<serde_json::Value>(raw).ok()?;
    crate::relay::response_formatter::extract_error_code_from_value(&v)
}

/// 匹配错误黑白名单关键词：优先上游结构化错误码精确匹配（忽略大小写），兜底错误文本子串模糊匹配。
pub(super) fn match_err_keywords<'a>(
    error_message: &str,
    err_code: Option<&str>,
    list: &'a [String],
) -> Option<&'a str> {
    if list.is_empty() {
        return None;
    }

    // 1. 优先上游结构化错误码精准匹配（大小写无关）
    if let Some(code) = err_code.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(matched) = list.iter().find(|p| p.trim().eq_ignore_ascii_case(code)) {
            return Some(matched.as_str());
        }
    }

    // 2. 兜底错误文本子串模糊匹配
    if !error_message.is_empty() {
        let err_lower = error_message.to_lowercase();
        return list
            .iter()
            .find(|p| {
                let p_trimmed = p.trim();
                !p_trimmed.is_empty() && err_lower.contains(&p_trimmed.to_lowercase())
            })
            .map(String::as_str);
    }

    None
}
