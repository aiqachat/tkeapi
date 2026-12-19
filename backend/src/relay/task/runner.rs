/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use super::settle::clear_poll_fail;
use crate::relay::cascade::{CascadeS2PollErr, CascadeS2PollOk};
use crate::error::AppError;
use crate::relay::url_utils::join_url;
use crate::AppState;

/// 连续请求失败上限（任务状态轮询 / 后台 TaskPoller 共用）
pub(crate) const POLL_FAIL_LIMIT: u32 = 100;

/// 查询前倒序休眠 4→4→3→此后 2s；若休眠会越过 `deadline` 则返回 false。
pub(crate) async fn poll_wait_before_query(attempt: u32, deadline: tokio::time::Instant) -> bool {
    let delay = 6u64.saturating_sub(attempt.max(2) as u64).max(2);
    if tokio::time::Instant::now() + std::time::Duration::from_secs(delay) > deadline {
        return false;
    }
    tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
    true
}

/// 单次上游轮询结果（手动 GET / 后台共用）
pub(crate) struct UpstreamPollOk {
    pub url: String,
    pub body: String,
    pub resp_json: serde_json::Value,
    pub task_status: String,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum UpstreamPollFail {
    /// 临时错：HTTP 映射失败 / 后台计入 POLL_FAIL
    #[error("[poll:{status}] {message}")]
    Retryable { status: u16, message: String },
    /// 商户资金事务未提交，不计入上游轮询失败次数。
    #[error("{message}")]
    SettlementPending { message: String },
    /// 终态错：已 `refund_poll_terminal`
    #[error("{message}")]
    Settled {
        status: u16,
        message: String,
    },
}

impl From<CascadeS2PollOk> for UpstreamPollOk {
    fn from(ok: CascadeS2PollOk) -> Self {
        Self {
            url: ok.url,
            body: ok.body,
            resp_json: ok.resp_json,
            task_status: ok.task_status,
        }
    }
}

/// jimeng ctx + send_poll + 清 POLL_FAIL + 状态归一
pub(crate) async fn run_upstream_poll(
    state: &std::sync::Arc<AppState>,
    log: &TaskRelayLogRow,
    channel: &crate::models::Channel,
    resolved: &crate::relay::forward::ResolvedForward,
    plan: &crate::relay::cascade::CascadePollPlan<'_>,
) -> Result<UpstreamPollOk, UpstreamPollFail> {
    let cascade_stage = plan.stage;
    let poll = &plan.poll;
    let target_type = resolved.target_type.as_str();
    let retry_err = |status: u16, message: String| {
        tracing::warn!(
            "[TaskPoll] log_id={} task_id={} status={} 轮询异常继续重试: {}",
            log.id,
            &log.task_id,
            status,
            crate::relay::proxy::extract_error_message(&message)
        );
        UpstreamPollFail::Retryable { status, message }
    };
    if cascade_stage == 2 {
        let running = || UpstreamPollOk {
            url: String::new(),
            body: String::new(),
            resp_json: serde_json::Value::Null,
            task_status: "running".to_string(),
        };
        // S2 退避等待（无任务 ID）：到期/唤醒则重提，否则保持处理中；绝不以空 ID 打上游
        if poll.task_id.is_empty() {
            if log.merchant_id != 0 {
                return Err(UpstreamPollFail::SettlementPending { message: "商户 S2 无任务号须由提交调度推进，轮询不得重提".into() });
            }
            crate::relay::cascade::cascade_maybe_resubmit_s2(
                state,
                log,
                channel,
                resolved,
                &plan.post_resp_json,
                false,
            );
            return Ok(running());
        }
        let res = crate::relay::cascade::cascade_s2_poll(state, &log.plugin_tag, poll, log.id, log.merchant_id != 0).await;
        // S2 上游任务失败：仍有退避额度则转入退避重提（预扣保持冻结）；额度耗尽走原终态结算，不重复落库
        if let Ok(ref ok) = res {
            if log.merchant_id == 0 && ok.task_status == "failed"
                && crate::relay::cascade::cascade_s2_backoff_target(
                    &plan.post_resp_json,
                    crate::relay::cascade::S2ErrKind::Transient,
                    resolved.s2_fail_retry_max,
                    chrono::Utc::now().timestamp(),
                )
                .is_some()
            {
                let s1_raw = crate::relay::cascade::cascade_s1_raw_from_log(&log.response_content);
                let err_text = crate::relay::proxy::extract_error_message(&ok.body);
                crate::relay::cascade::cascade_s2_fail_or_backoff(
                    state,
                    log.id,
                    &log.plugin_tag,
                    &plan.post_resp_json,
                    s1_raw,
                    &err_text,
                    &ok.body,
                    crate::relay::cascade::S2ErrKind::Transient,
                    resolved.s2_fail_retry_max,
                    None,
                    #[cfg(feature = "commercial_plugins")]
                    None,
                )
                .await;
                return Ok(running());
            }
        }
        let is_pending = match &res {
            Ok(ok) => ok.task_status != "succeeded" && ok.task_status != "failed",
            Err(CascadeS2PollErr::Retryable { .. }) => true,
            #[cfg(not(all(
                feature = "plugin_tencent_enhance",
                feature = "plugin_volcengine_enhance"
            )))]
            Err(CascadeS2PollErr::Settled { .. }) => false,
        };
        if is_pending && log.merchant_id == 0
            && crate::relay::cascade::cascade_maybe_resubmit_s2(
                state,
                log,
                channel,
                resolved,
                &plan.post_resp_json,
                false,
            )
        {
            return Ok(running());
        }
        return res.map(Into::into).map_err(|e| match e {
            CascadeS2PollErr::Retryable { status, message } => retry_err(status, message),
            #[cfg(not(all(
                feature = "plugin_tencent_enhance",
                feature = "plugin_volcengine_enhance"
            )))]
            CascadeS2PollErr::Settled { status, message } => {
                if log.merchant_id != 0 {
                    // Missing local adapter is not an upstream terminal result.
                    UpstreamPollFail::SettlementPending { message }
                } else {
                    UpstreamPollFail::Settled { status, message }
                }
            }
        });
    }

    let mut jimeng_fb = None;
    let jimeng_ctx = build_jimeng_poll_ctx(
        target_type,
        &log.upstream_req_content,
        &log.request_content,
        &log.plugin_tag,
        &mut jimeng_fb,
    );
    let (url, body) = match send_poll_request(
        state,
        poll.channel.as_ref(),
        poll.resolved.as_ref(),
        poll.task_id.as_ref(),
        poll.model.as_ref(),
        jimeng_ctx,
        log.merchant_id != 0,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            let (status, retryable) = e.classify();
            // 401/402 先触发 HA 渠道硬熔断防新单继续命中坏渠道；401 走可重试不立即退费，防上游已扣费而本地误退
            crate::relay::ha::record_async_poll_auth_failure(state, channel, status, &e.message)
                .await;
            if log.merchant_id != 0 || retryable_poll_error(target_type, log.merchant_id, retryable) {
                return Err(retry_err(status, e.message));
            }
            let committed = refund_poll_terminal(state, log, cascade_stage, &e.message, status).await;
            if log.merchant_id != 0 && !committed {
                return Err(UpstreamPollFail::SettlementPending { message: "商户任务退款未提交，请稍后重试".into() });
            }
            return Err(UpstreamPollFail::Settled {
                status,
                message: e.message,
            });
        }
    };
    if crate::relay::forward::is_tencent_target(target_type) {
        crate::relay_debug!(
            "[PollTask] 腾讯云原始响应 任务ID={}, 响应体={}",
            &log.task_id,
            body
        );
    }
    let resp_json = serde_json::from_str::<serde_json::Value>(&body).unwrap_or_default();
    let raw_status = crate::relay::response_formatter::extract_raw_status(&resp_json);
    if log.merchant_id != 0 && (raw_status.is_empty() || raw_status.eq_ignore_ascii_case("unknown") || raw_status.eq_ignore_ascii_case("not_found")) {
        return Err(UpstreamPollFail::SettlementPending { message: "上游未返回明确任务状态，保留领取等待核对".into() });
    }
    if log.merchant_id != 0 && (!resp_json.is_object()
        || (normalize_task_status(&raw_status) != "failed" && crate::relay::response_formatter::is_upstream_error_response(&resp_json))) {
        return Err(UpstreamPollFail::Retryable { status: 502, message: "上游任务状态无法确认".into() });
    }
    if let Some(error) = log.error_message.as_deref().filter(|message| message.starts_with("[POLL_FAIL:")) {
        clear_poll_fail(state, log.id, error).await;
    }
    let task_status = classify_poll_body_status(&resp_json).map_err(|(s, m)| retry_err(s, m))?;
    if task_status == "failed" {
        // A query timeout or an expired lookup is not a terminal provider result.
        // Leave the claim readable so the original task can be queried again.
        if log.merchant_id > 0 && cascade_stage == 0
            && matches!(raw_status.trim().to_ascii_lowercase().as_str(), "timeout" | "expired" | "abort")
        {
            return Err(retry_err(502, "上游查询未确认任务终态".into()));
        }
        let status = crate::relay::proxy::infer_error_status_code(&resp_json);
        crate::relay::ha::record_async_poll_auth_failure(state, channel, status, &body).await;
    }
    let task_status = if log.merchant_id != 0 {
        explicit_poll_progress(target_type, poll.task_id.as_ref(), &body)
            .map_or(task_status, str::to_owned)
    } else {
        task_status
    };
    Ok(UpstreamPollOk {
        url,
        body,
        resp_json,
        task_status,
    })
}

/// Cancellation checks share the poll claim and durable response protocol.
/// A queue-like normalization alone cannot authorize releasing that claim.
#[cfg(feature = "commercial_plugins")]
pub(crate) async fn registered_cancel_check(
    state: &std::sync::Arc<AppState>, log_id: i64,
    channel: &crate::models::Channel, upstream_path: &str, upstream_task: &str,
) -> crate::error::AppResult<bool> {
    let log = sqlx::query_as::<_, TaskRelayLogRow>(&format_task_relay_sql(state, "id = ?"))
        .bind(log_id).fetch_one(&state.db.pool).await?;
    let resolved = crate::relay::forward::ResolvedForward {
        target_type: "volcengine".into(), upstream_path: upstream_path.into(),
        poll_path: Some(format!("{}/{}", upstream_path.trim_end_matches('/'), upstream_task)),
        ..Default::default()
    };
    let result = super::poll_evidence::run_registered_poll(state, &log, channel, &resolved, &log.model, "cancel_check", super::poll_evidence::PollRecovery::Disabled).await;
    match result {
        Ok((_, output, _)) if matches!(output.task_status.as_str(), "succeeded" | "failed") => {
            // false asks the caller to release its lane before replay settlement.
            Ok(false)
        }
        Ok((attempt, output, _)) => {
            let proof = super::poll_evidence::NonterminalPollProof::from_result(attempt, 0, upstream_task, "volcengine", &output)
                .map_err(|_| crate::error::AppError::Conflict("取消前查询凭证待核对，任务领取与冻结保留".into()))?;
            super::poll_evidence::complete_nonterminal(state, &log, proof, None).await?;
            if matches!(crate::relay::response_formatter::extract_raw_status(&output.resp_json).to_ascii_lowercase().as_str(), "queued" | "pending" | "submitted") {
                Ok(true)
            } else {
                Err(crate::error::AppError::BadRequest("任务已开始生成，无法取消".into()))
            }
        }
        _ => Err(crate::error::AppError::Conflict("取消前查询凭证待核对，任务领取与冻结保留".into())),
    }
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn freeze_cancel_target(
    state: &AppState, claim: uuid::Uuid, log: i64, user: &str, merchant: i64,
    channel: i64, config: Option<i64>, task: &str, url: &str, key: &str,
) -> crate::error::AppResult<String> {
    let body = serde_json::json!({"log":log,"user":user,"merchant":merchant,"channel":channel,"config":config,"task":task,"url":url,"key":key}).to_string();
    Ok(super::poll_evidence::encrypt_envelope(&state.config.encryption_key, claim,
        &UpstreamPollOk { url:"cancel_target_v1".into(), body, resp_json:serde_json::Value::Null, task_status:"cancel_target".into() }, None, "cancel_target")?)
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn frozen_cancel_target(
    state: &AppState, claim: uuid::Uuid, log: i64, user: &str, channel: i64, config: Option<i64>, task: &str,
) -> crate::error::AppResult<(String, String)> {
    let invalid = || crate::error::AppError::Conflict("原取消冻结账号或任务凭据缺失，请人工核对".into());
    let encrypted: Option<String> = sqlx::query_scalar("SELECT encrypted_plan FROM mc_task_poll_attempts WHERE log_id=$1 AND attempt_id=$2 AND source='cancel_check'")
        .bind(log).bind(claim).fetch_optional(&state.db.pool).await?;
    let envelope = super::poll_evidence::decrypt_envelope(&state.config.encryption_key, claim, &encrypted.ok_or_else(invalid)?, None, "cancel_target").map_err(|_| invalid())?;
    let value: serde_json::Value = serde_json::from_str(&envelope.body).map_err(|_| invalid())?;
    let merchant: Option<i64> = sqlx::query_scalar("SELECT merchant_id FROM logs WHERE id=$1 AND user_id=$2")
        .bind(log).bind(user).fetch_optional(&state.db.pool).await?;
    if envelope.url != "cancel_target_v1" || envelope.task_status != "cancel_target"
        || value["log"] != serde_json::json!(log) || value["user"] != user
        || value["merchant"] != serde_json::json!(merchant) || value["channel"] != serde_json::json!(channel)
        || value["config"] != serde_json::json!(config) || value["task"] != task { return Err(invalid()); }
    Ok((value["url"].as_str().ok_or_else(invalid)?.into(), value["key"].as_str().ok_or_else(invalid)?.into()))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn recover_cancel_terminal(
    state: &AppState, log_id: i64, claim: uuid::Uuid, upstream_task: &str, url: &str, body: String,
) -> crate::error::AppResult<()> {
    let log = sqlx::query_as::<_, TaskRelayLogRow>(&format_task_relay_sql(state, "id = ?"))
        .bind(log_id).fetch_one(&state.db.pool).await?;
    super::poll_evidence::reconcile_cancel_terminal(state, &log, claim, upstream_task, url, body).await
}

pub(super) fn retryable_poll_error(target_type: &str, merchant_id: i64, retryable: bool) -> bool {
    retryable || (target_type == "comfyui" && merchant_id != 0)
}

// ── 轮询请求 ────────────────────────────────────────────────────

/// 轮询请求失败：HTTP 非 2xx 带真实 status；连接失败无 status（一律可重试）。
#[derive(Debug)]
pub(crate) struct PollReqErr {
    pub(crate) http_status: Option<u16>,
    pub(crate) message: String,
}

impl PollReqErr {
    pub(crate) fn transport(message: String) -> Self {
        Self {
            http_status: None,
            message,
        }
    }

    pub(crate) fn from_http_parts(http: u16, err_body: String) -> Self {
        let detail = crate::relay::proxy::extract_error_message(&err_body);
        // 有上游文案则原样；勿拼 HTTP reason phrase（会污染 OpenAI message）
        let message = if detail.is_empty() {
            format!("渠道返回错误状态码: {}", http)
        } else {
            detail
        };
        Self {
            http_status: Some(http),
            message,
        }
    }

    /// (规范化状态码, 是否可重试) — 直接用 HTTP 码，不反解析文案；500 与 429/5xx 网关同属可重试。
    pub(crate) fn classify(&self) -> (u16, bool) {
        match self.http_status {
            Some(s) => {
                let s = crate::relay::proxy::normalize_error_http_status(s);
                (s, crate::relay::proxy::is_poll_transport_retryable(s))
            }
            None => {
                let inferred = crate::relay::proxy::infer_error_status_code_from_str(&self.message);
                let status = if inferred >= 500 { inferred } else { 502 };
                (status, true)
            }
        }
    }
}

/// 判定轮询响应 JSON 的任务状态：
/// - 无任务状态的接口/系统级错误（如腾讯云 HTTP 200 `Response.Error`）或非 JSON 对象 → `Err((retry_status, message))` 走轮询重试；
/// - 具备任务状态 → `Ok(task_status)`，仅当任务本身明确失败（如 `Status="FINISH"` 且 `ErrCode!=0`、或 `status="failed"`）时返回 `"failed"`。
pub(crate) fn classify_poll_body_status(
    resp_json: &serde_json::Value,
) -> Result<String, (u16, String)> {
    if !resp_json.is_object() {
        return Err((502, "渠道返回非 JSON 对象响应".to_string()));
    }
    let raw_status = crate::relay::response_formatter::extract_raw_status(resp_json);
    if raw_status.is_empty()
        && crate::relay::response_formatter::is_upstream_error_response(resp_json)
    {
        let status = Some(crate::relay::proxy::infer_error_status_code(resp_json))
            .filter(|&c| crate::relay::proxy::is_poll_transport_retryable(c))
            .unwrap_or(502);
        return Err((
            status,
            crate::relay::response_formatter::extract_error_message(resp_json),
        ));
    }
    Ok(normalize_task_status(&raw_status).to_string())
}

/// 轮询非 2xx：识别显式业务终态与老网关伪 500；429 与 5xx 瞬时抖动严格走传输错重试。
#[cfg(test)]
pub(crate) fn poll_non_2xx_result(
    url: String,
    http: u16,
    body: String,
) -> Result<(String, String), PollReqErr> {
    poll_non_2xx_result_with_policy(url, http, body, false)
}

pub(super) fn poll_non_2xx_result_with_policy(url: String, http: u16, body: String, require_explicit_status: bool) -> Result<(String, String), PollReqErr> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&body) {
        // 1. 显式带有 failed 业务终态（无论 HTTP 是 400 还是老网关透出的 500），直接结案
        if crate::relay::response_formatter::parse_raw_status_to_standard(
            &crate::relay::response_formatter::extract_raw_status(&v),
        ) == "failed" {
            return Ok((url, body));
        }

        // 2. 业务错误体且不可传输重试（或 5xx 内嵌明确 4xx 业务码），补充 failed 终态结案；可重试码（401/403/429/5xx）严禁误判退费
        let is_terminal_err = !crate::relay::proxy::is_poll_transport_retryable(http)
            || crate::relay::response_formatter::extract_error_code_from_value(&v)
                .and_then(|c| crate::relay::proxy::classify_error_code(&c))
                .is_some_and(|code| {
                    (400..500).contains(&code)
                        && !crate::relay::proxy::is_poll_transport_retryable(code)
                });

        if !require_explicit_status && is_terminal_err && crate::relay::response_formatter::is_upstream_error_response(&v) {
            let mut v = v;
            v["status"] = serde_json::json!("failed");
            return Ok((url, v.to_string()));
        }
    }

    // 3. 瞬时网络/限流错误（429/5xx）或纯文本错误，统一走传输重试
    Err(PollReqErr::from_http_parts(http, body))
}

/// 构建轮询 URL + 鉴权 + 发送（GET/后台/`poll_task_result` 共用）。
/// 成功返回 (poll_url, body)；失败返回结构化 [`PollReqErr`]。
/// `model` 须为映射后的上游 id（与 image 同步轮询一致）。
pub(crate) async fn send_poll_request(
    state: &AppState,
    channel: &crate::models::Channel,
    resolved: &crate::relay::forward::ResolvedForward,
    task_id: &str,
    model: &str,
    jimeng_ctx: Option<(&str, &str)>, // (upstream_req_content, request_content)
    require_explicit_status: bool,
) -> Result<(String, String), PollReqErr> {
    if require_explicit_status && (task_id.is_empty() || channel.id <= 0) {
        return Err(PollReqErr::transport("轮询请求身份缺失".into()));
    }
    if resolved.target_type == "comfyui" {
        #[cfg(feature = "plugin_comfyui")]
        {
            let channel_tos = channel.storage_persist();
            return crate::api::plugins::comfyui_bridge::poll_video(state, task_id, channel_tos)
                .await
                .map_err(|e| PollReqErr {
                    http_status: Some(e.http_status()),
                    message: crate::relay::proxy::sanitize_error_message(&e.message()),
                });
        }
        #[cfg(not(feature = "plugin_comfyui"))]
        {
            let _ = state;
            return Err(PollReqErr {
                http_status: Some(400),
                message: "当前服务暂不可用".into(),
            });
        }
    }

    let is_tencent = crate::relay::forward::is_tencent_target(&resolved.target_type);
    let is_tencent_mps = resolved.target_type.starts_with("tencent_mps");
    let is_jimeng = resolved.target_type.starts_with("jimeng_");

    // 即梦AI：POST 轮询（req_key + task_id + 可选 req_json）
    if is_jimeng {
        let (ak, sk) = crate::relay::forward::parse_jimeng_key(&channel.api_key);
        // req_key 从 upstream_req_content 提取
        let (upstream_req_str, request_content_str) = jimeng_ctx.unwrap_or(("", ""));
        let jimeng_req_key = serde_json::from_str::<serde_json::Value>(upstream_req_str)
            .ok()
            .and_then(|v| {
                v.get("req_key")
                    .and_then(|r| r.as_str().map(|s| s.to_string()))
            })
            .unwrap_or_else(|| model.to_string());
        let mut poll_body = serde_json::json!({
            "req_key": jimeng_req_key,
            "task_id": task_id
        });
        // req_json 组装：优先用户原始请求(request_content)中的 req_json > OpenAI 参数转换 + 兜底
        // 注意：火山引擎 CV API 要求 req_json 为 JSON 字符串格式，非嵌套对象
        if let Ok(req) = serde_json::from_str::<serde_json::Value>(request_content_str) {
            if let Some(rj) = req.get("req_json") {
                // 用户直接传入的 req_json：确保为字符串格式
                poll_body["req_json"] = if rj.is_string() {
                    rj.clone()
                } else {
                    serde_json::json!(serde_json::to_string(rj).unwrap_or_default())
                };
            } else {
                let mut assembled = serde_json::Map::new();
                // return_url：即梦火山引擎原生参数。显式指定 b64_json 则返回 base64，其他情况遵循即梦默认行为返回 URL
                let return_url = if let Some(rf) = req
                    .get("response_format")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    rf != "b64_json"
                } else {
                    true // 即梦原生默认返回 URL
                };
                assembled.insert("return_url".to_string(), serde_json::json!(return_url));
                if req
                    .get("watermark")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    assembled.insert(
                        "logo_info".to_string(),
                        serde_json::json!({"add_logo": true}),
                    );
                }
                poll_body["req_json"] = serde_json::json!(serde_json::to_string(
                    &serde_json::json!(assembled)
                )
                .unwrap_or_default());
            }
        } else {
            // request_content 解析失败时仍兜底 return_url
            poll_body["req_json"] = serde_json::json!("{\"return_url\":true}");
        }
        let body_str = serde_json::to_string(&poll_body).unwrap_or_default();
        let poll_url_of = |base: &str| {
            format!(
                "{}/?Action=CVSync2AsyncGetResult&Version=2022-08-31",
                base.trim_end_matches('/')
            )
        };
        let (hit_base, resp) = crate::relay::domain_pool::send_channel(channel, true, |base_url| {
            let headers = crate::relay::forward::build_jimeng_headers(
                ak,
                sk,
                "CVSync2AsyncGetResult",
                &body_str,
                base_url,
            );
            let mut builder = crate::relay::outbound_request(
                channel,
                reqwest::Method::POST,
                &poll_url_of(base_url),
            )
            .header("Content-Type", "application/json")
            .timeout(std::time::Duration::from_secs(30));
            for (k, v) in headers {
                builder = builder.header(k, v);
            }
            // 使用已签名的 body_str 发送，避免 .json() 重新序列化导致签名不匹配
            builder.body(body_str.clone())
        })
        .await
        .map_err(|e| {
            PollReqErr::transport(crate::relay::proxy::sanitize_error_message(&format!(
                "请求渠道失败: {}",
                e
            )))
        })?;
        let poll_url = poll_url_of(&hit_base);
        if !resp.status().is_success() {
            let http = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            let result = poll_non_2xx_result_with_policy(poll_url, http, body, require_explicit_status)?;
            if require_explicit_status { validate_poll_response_identity(&resolved.target_type, task_id, &result.1)?; }
            return Ok(result);
        }
        let body = resp.text().await.unwrap_or_default();
        if require_explicit_status { validate_poll_response_identity(&resolved.target_type, task_id, &body)?; }
        return Ok((poll_url, body));
    }

    let poll_path = if is_tencent {
        "/".to_string()
    } else if let Some(ref custom_path) = resolved.poll_path {
        custom_path
            .replace("${task_id}", task_id)
            .replace("${model}", model)
    } else if resolved.target_type.is_empty()
        || resolved.target_type == "openai"
        || resolved.target_type == "apimart"
    {
        format!("/v1/tasks/{}", task_id)
    } else {
        let path = resolved.upstream_path.replace("${model}", model);
        format!("{}/{}", path.trim_end_matches('/'), task_id)
    };

    let url_of = |base_url: &str| {
        if is_tencent {
            match base_url.trim().trim_end_matches('/') {
                "" if is_tencent_mps => "https://mps.tencentcloudapi.com".to_string(),
                "" => "https://vod.tencentcloudapi.com".to_string(),
                base => base.to_string(),
            }
        } else {
            let effective_base =
                crate::relay::forward::normalize_dashscope_base_url(base_url, &poll_path);
            join_url(effective_base, &poll_path)
        }
    };
    let (hit_base, resp) = crate::relay::domain_pool::send_channel(channel, true, |base_url| {
        let url = url_of(base_url);
        if is_tencent {
            let (body_str, tc_headers) = if is_tencent_mps {
                let (ak, sk) = crate::relay::forward::parse_tencent_mps_key(&channel.api_key);
                let body_str =
                    serde_json::to_string(&serde_json::json!({ "TaskId": task_id }))
                        .unwrap_or_default();
                let headers = crate::relay::forward::build_tencent_mps_headers(
                    ak,
                    sk,
                    "DescribeImageTaskDetail",
                    &body_str,
                    &url,
                );
                (body_str, headers)
            } else {
                let (ak, sk, sub_app_id) =
                    crate::relay::forward::parse_tencent_vod_key(&channel.api_key);
                let body_str = serde_json::to_string(&serde_json::json!({
                    "TaskId": task_id,
                    "SubAppId": sub_app_id
                }))
                .unwrap_or_default();
                let headers = crate::relay::forward::build_tencent_vod_headers(
                    ak,
                    sk,
                    "DescribeTaskDetail",
                    &body_str,
                    &url,
                );
                (body_str, headers)
            };
            let mut builder =
                crate::relay::outbound_request(channel, reqwest::Method::POST, &url)
                    .timeout(std::time::Duration::from_secs(30));
            for (k, v) in tc_headers {
                builder = builder.header(k, v);
            }
            // 使用已签名的 body_str 发送，避免 .json() 重新序列化导致签名不匹配
            builder.body(body_str)
        } else {
            let auth =
                crate::relay::forward::build_auth_headers(resolved, &channel.api_key, false);
            let mut builder =
                crate::relay::outbound_request(channel, reqwest::Method::GET, &url)
                    .timeout(std::time::Duration::from_secs(30));
            for (k, v) in auth {
                builder = builder.header(k, v);
            }
            builder
        }
    })
    .await
    .map_err(|e| {
        PollReqErr::transport(crate::relay::proxy::sanitize_error_message(&format!(
            "请求渠道失败: {}",
            e
        )))
    })?;
    let url = url_of(&hit_base);
    let http = resp.status().as_u16();
    let ok = resp.status().is_success();
    let body = resp.text().await.unwrap_or_default();
    let (url, body) = if ok {
        (url, body)
    } else {
        crate::services::http_client::evict_relay_pool_on_edge_error(
            channel.is_any_hosting(),
            http,
            &body,
        );
        poll_non_2xx_result_with_policy(url, http, body, require_explicit_status)?
    };
    if require_explicit_status { validate_poll_response_identity(&resolved.target_type, task_id, &body)?; }
    let enrich_client =
        crate::services::http_client::relay_outbound_client(channel.is_any_hosting());
    crate::relay::forward::enrich_poll_response(resolved, &enrich_client, channel, &url, body, require_explicit_status, task_id)
        .await
        .map_err(|e| PollReqErr {
            http_status: e.http_status,
            message: crate::relay::proxy::sanitize_error_message(&e.message),
        })
}

/// The authenticated request fixes channel + task identity even when the vendor
/// omits an ID. Any explicit task ID in its response must match that request.
pub(super) fn validate_poll_response_identity(target: &str, task: &str, body: &str) -> Result<(), PollReqErr> {
    let invalid = || PollReqErr::transport("上游轮询任务身份或状态无法确认".into());
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| invalid())?;
    if task.is_empty() || !value.is_object() { return Err(invalid()); }
    let ids: &[&str] = if crate::relay::forward::is_tencent_target(target) {
        &["/Response/TaskId", "/TaskId", "/id"]
    } else if target == "fal_video" {
        &["/request_id"]
    } else {
        &["/id", "/task_id", "/data/task_id", "/data/id", "/data/0/task_id", "/task/id", "/task/task_id", "/output/task_id"]
    };
    for path in ids {
        if let Some(id) = value.pointer(path) {
            if !poll_response_id_matches(id, task) { return Err(invalid()); }
        }
    }
    let vendor_id = if crate::relay::forward::is_tencent_target(target) {
        crate::relay::usage_extractor::tencent_aigc_task(&value).and_then(|node| node.get("TaskId"))
    } else {
        match target {
            "kling" | "kling_video" | "kling_image" => value.pointer("/data/0/id"),
            "jimeng_image" | "jimeng_video" => value.pointer("/data/taskCode"),
            _ => None,
        }
    };
    if vendor_id.is_some_and(|id| !poll_response_id_matches(id, task)) { return Err(invalid()); }
    let raw = crate::relay::response_formatter::extract_raw_status(&value);
    if raw.is_empty() || raw.eq_ignore_ascii_case("unknown") { return Err(invalid()); }
    Ok(())
}

fn poll_response_id_matches(id: &serde_json::Value, task: &str) -> bool {
    id.as_str() == Some(task) || id.as_i64().is_some_and(|number| number.to_string() == task)
}

/// Explicit per-protocol progress states. Never use the generic normalizer's
/// missing-status fallback as evidence that an operation is still running.
pub(super) fn explicit_poll_progress(target: &str, task: &str, body: &str) -> Option<&'static str> {
    validate_poll_response_identity(target, task, body).ok()?;
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    if crate::relay::response_formatter::is_upstream_error_response(&value) { return None; }
    let raw = crate::relay::response_formatter::extract_raw_status(&value).trim().to_ascii_lowercase();
    let (queued, running): (&[&str], &[&str]) = match target {
        "fal_video" => (&["in_queue"], &["in_progress"]),
        "kling" | "kling_video" | "kling_image" => (&["submitted"], &["processing"]),
        "minimax_video" | "minimax_image" => (&["queueing", "pending"], &["preparing", "processing", "running"]),
        "jimeng_image" | "jimeng_video" => (&["not_start"], &["in_queue", "generating"]),
        "dashscope" | "dashscope_video" | "dashscope_image" => (&["pending"], &["running"]),
        target if crate::relay::forward::is_tencent_target(target) => (&["waiting"], &["processing", "in_progress"]),
        // https://atptoken.ai/docs/media-video/ lists queued/running explicitly.
        "atp_video" => (&["queued"], &["running"]),
        // MediaKit S2 uses these same explicit states before its terminal body.
        "volcengine_media_enhance" => (&[], &["running", "in_progress"]),
        "vidu" | "vidu_video" => (&["created", "queueing"], &["processing"]),
        "volcengine" | "volcengine_video" | "token103_video" | "bytefor_video" | "arklin_video_sr" => (&["queued", "pending", "submitted"], &["running", "processing", "in_progress"]),
        "" | "openai" | "apimart" | "comfyui" => (&["queued", "pending", "submitted", "created"], &["running", "processing", "in_progress"]),
        // This is the same request-bound generic GET seam used for custom
        // poll_path rules and the default task endpoint. Recognize its explicit
        // root task status, independently of the submission adapter's name.
        _ if value.get("status").and_then(serde_json::Value::as_str).is_some() =>
            (&["queued", "pending"], &["running", "in_progress"]),
        _ => return None,
    };
    if queued.contains(&raw.as_str()) { Some("pending") }
    else if running.contains(&raw.as_str()) { Some("in_progress") }
    else { None }
}

// ── 通用轮询 ────────────────────────────────────────────────────

/// [`poll_task_result`] 可选参数；缺省适合 MediaKit 等无 model/即梦上下文场景。
#[derive(Clone, Copy)]
pub struct PollTaskOpts<'a> {
    pub model: &'a str,
    pub category: &'a str,
    pub timeout_secs: u64,
    /// `(upstream_req_content, request_content)`，即梦等厂商需要
    pub jimeng_ctx: Option<(&'a str, &'a str)>,
    pub require_explicit_status: bool,
}

impl Default for PollTaskOpts<'_> {
    fn default() -> Self {
        Self {
            model: "",
            category: "",
            timeout_secs: 300,
            jimeng_ctx: None,
            require_explicit_status: false,
        }
    }
}

/// 同步轮询统一失败面：文案与状态码已在轮询侧解析完毕。
#[derive(Debug, Clone)]
pub struct PollFail {
    pub message: String,
    pub http_status: u16,
    /// 仅任务终态失败有上游响应体；请求失败 / 超时为 None
    pub body: Option<String>,
    pub timed_out: bool,
}

/// 异步任务通用轮询结果（通道测试 / 同步图 / MediaKit 共用）。
#[derive(Debug, Clone)]
pub enum PollOutcome {
    Succeeded(String),
    Failed(PollFail),
}

impl PollOutcome {
    /// 任务终态响应体（成功或 status=failed）；请求失败/超时为 None。
    pub fn into_terminal_body(self) -> Option<String> {
        match self {
            Self::Succeeded(b) => Some(b),
            Self::Failed(f) => f.body,
        }
    }
}

/// 异步任务通用轮询（供通道测试 / 同步图 / 裁剪等场景复用）。
/// 仅轮询上游获取终态响应，不执行计费结算。
///
/// 策略：每次查询前倒序休眠 4→4→3→此后 2s；可重试错误连续达 [`POLL_FAIL_LIMIT`] 终止；
/// 不可重试（如 400）立即失败并保留上游文案，不伪装成超时。
pub async fn poll_task_result(
    state: &AppState,
    channel: &crate::models::Channel,
    resolved: &crate::relay::forward::ResolvedForward,
    task_id: &str,
    opts: PollTaskOpts<'_>,
) -> PollOutcome {
    let is_tencent = crate::relay::forward::is_tencent_target(&resolved.target_type);
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(opts.timeout_secs);
    let mut consecutive_errors: u32 = 0;
    let mut attempt: u32 = 0;

    crate::relay_debug!(
        "[PollTask] 开始轮询 任务ID={}, 超时={}秒",
        task_id,
        opts.timeout_secs
    );

    loop {
        if tokio::time::Instant::now() >= deadline {
            break;
        }
        attempt += 1;
        if !poll_wait_before_query(attempt, deadline).await {
            break;
        }

        let (status, msg, retryable) = match send_poll_request(
            state,
            channel,
            resolved,
            task_id,
            opts.model,
            opts.jimeng_ctx,
            opts.require_explicit_status,
        )
        .await
        {
            Ok((_url, body)) => {
                let resp_json: serde_json::Value =
                    serde_json::from_str(&body).unwrap_or_default();
                match classify_poll_body_status(&resp_json) {
                    Ok(task_status) => {
                        consecutive_errors = 0;
                        crate::relay_debug!(
                            "[PollTask] 轮询第 {} 次, 任务ID={}, 状态={}",
                            attempt,
                            task_id,
                            task_status
                        );
                        if task_status == "succeeded" || task_status == "failed" {
                            let store_body = if is_tencent {
                                crate::relay_debug!(
                                    "[PollTask] 腾讯云原始响应 任务ID={}, 响应体={}",
                                    task_id,
                                    body
                                );
                                crate::relay::response_formatter::format_openai(
                                    opts.category,
                                    &body,
                                    true,
                                    Some(task_id),
                                )
                            } else {
                                body
                            };
                            if task_status == "succeeded" {
                                return PollOutcome::Succeeded(store_body);
                            }
                            return PollOutcome::Failed(PollFail {
                                message: crate::relay::response_formatter::extract_error_message(
                                    &resp_json,
                                ),
                                http_status: crate::relay::proxy::infer_error_status_code(
                                    &resp_json,
                                ),
                                body: Some(store_body),
                                timed_out: false,
                            });
                        }
                        continue;
                    }
                    Err((s, m)) => (s, m, true),
                }
            }
            Err(e) => {
                let (s, r) = e.classify();
                (s, e.message, r)
            }
        };

        let should_abort = !retryable || {
            consecutive_errors += 1;
            tracing::warn!(
                "[PollTask] task_id={} 轮询异常({}/{}): {}",
                task_id,
                consecutive_errors,
                POLL_FAIL_LIMIT,
                msg
            );
            consecutive_errors >= POLL_FAIL_LIMIT
        };
        if should_abort {
            return PollOutcome::Failed(PollFail {
                message: msg,
                http_status: status,
                body: None,
                timed_out: false,
            });
        }
    }

    PollOutcome::Failed(PollFail {
        message: format!("任务处理超时，请稍后查询结果，任务ID: {}", task_id),
        http_status: 504,
        body: None,
        timed_out: true,
    })
}

static ASYNC_RETRY_INFLIGHT: std::sync::LazyLock<dashmap::DashSet<i64>> =
    std::sync::LazyLock::new(dashmap::DashSet::new);

struct RetryInflightGuard(i64);
impl Drop for RetryInflightGuard {
    fn drop(&mut self) {
        ASYNC_RETRY_INFLIGHT.remove(&self.0);
    }
}

#[inline]
pub(crate) fn is_async_retry_inflight(log_id: i64) -> bool {
    ASYNC_RETRY_INFLIGHT.contains(&log_id)
}

enum AsyncRetryMode {
    AssetDomain(crate::relay::ha::AssetDomainHit),
    TaskFailed {
        plan: crate::relay::ha::AsyncFailRetryPlan,
        status: u16,
        err_code: Option<String>,
        err_msg: String,
    },
}

impl AsyncRetryMode {
    #[inline]
    fn max_retries(&self) -> u32 {
        match self {
            Self::AssetDomain(h) => h.max_retries,
            Self::TaskFailed { plan, .. } => plan.max_retries,
        }
    }

    fn old_snap(&self, ch: &crate::models::Channel, end: &str, asset_fail: Option<u16>) -> serde_json::Value {
        let tmp;
        let (st, code, err, url) = match self {
            Self::AssetDomain(h) => {
                tmp = format!("域名 {} 不在白名单，已关闭此上游", h.host);
                (asset_fail.unwrap_or(200), Some(crate::relay::ha::ASSET_DOMAIN_DISABLE_CODE), tmp.as_str(), h.url.as_str())
            }
            Self::TaskFailed { status, err_code, err_msg, .. } => {
                (*status, err_code.as_deref(), err_msg.as_str(), "")
            }
        };
        crate::relay::ha::build_ha_async_snap(ch, st, code, err, url, false, end)
    }

    #[inline]
    fn terminal_err<'a>(&'a self, st: u16, msg: &'a str) -> (u16, &'a str) {
        match self {
            Self::AssetDomain(_) => (st, crate::relay::ha::ASSET_DOMAIN_CLIENT_MSG),
            Self::TaskFailed { plan, status, err_msg, .. } if !plan.err_last => (*status, err_msg),
            Self::TaskFailed { .. } => (st, msg),
        }
    }
}

/// 异步切渠重提跨跳不变上下文（避免每跳重复读取计费规则与解析 `billing_features`）
struct AsyncRetryCtx {
    state: std::sync::Arc<AppState>,
    log: TaskRelayLogRow,
    old_resolved: crate::relay::forward::ResolvedForward,
    db_model: Option<crate::models::Model>,
    db_rule: Option<crate::models::BillingRule>,
    base_feat: crate::relay::usage_extractor::ExtractedFeatures,
    req_body: serde_json::Value,
    base_tag: serde_json::Value,
}

/// 从 `plugin_tag` 解析异步重提计数器（兼容历史 `adr` 与新 `afr`）与累计排除子渠列表
pub(crate) fn retry_tag_state(tag_str: &str) -> (serde_json::Value, u32, Vec<String>) {
    let tag_val = serde_json::from_str::<serde_json::Value>(tag_str)
        .ok()
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    let prev = tag_val
        .get("afr")
        .or_else(|| tag_val.get("adr"))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as u32;
    let excl = tag_val["afr_excl"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::trim))
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    (tag_val, prev, excl)
}

#[inline]
pub(crate) fn push_retry_exclude(excl: &mut Vec<String>, aid: Option<&str>) {
    if let Some(a) = aid.map(str::trim).filter(|s| !s.is_empty()) {
        if !excl.iter().any(|x| x == a) {
            excl.push(a.to_string());
        }
    }
}

/// 异步产物（图片/视频/级联 S1）白名单校验 + 违规重生成唯一入口：
/// - `None`：合规或未开启重生成，继续正常落库与结算；
/// - `Some(Ok(()))`：已在后台切同模型下一个健康子渠原地重提交（基于 `log.request_content` 重转换，
///   同一条 `logs` 行、对外 `task_id` 与预扣资金不变，客户端轮询全程无感）；
/// - `Some(Err((status, why)))`：无法重生成（已记 HA 日志、覆写 failed 响应体并全额退款，绝不返回非白名单 URL）；
///   `status` 取真实失败码，对外文案固定 [`ASSET_DOMAIN_CLIENT_MSG`]，`why` 仅管理员可见。
pub(crate) async fn check_and_retry_async_asset_domain(
    state: &std::sync::Arc<AppState>,
    log: &TaskRelayLogRow,
    old_channel: &crate::models::Channel,
    old_resolved: &crate::relay::forward::ResolvedForward,
    db_model: Option<&crate::models::Model>,
    resp_json: &serde_json::Value,
) -> Option<Result<(), (u16, String)>> {
    let hit = crate::relay::ha::check_asset_domains(state, old_channel, resp_json, Some(log.id))
        .await?;
    // 商户已登记原任务的受理凭证，不能以普通重生成覆盖原任务或走普通退款。
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id != 0 {
        super::types::mark_cascade_pricing_review(state, log).await;
        return Some(Err((409, "产物域名不符合规则，商户任务待核对".into())));
    }
    Some(
        launch_async_channel_retry(
            state,
            log,
            old_channel,
            old_resolved,
            db_model,
            AsyncRetryMode::AssetDomain(hit),
        )
        .await,
    )
}

/// 异步任务轮询终态失败（非级联 S2）：
/// - 驱动 HA 健康状态机（401/402 硬熔断、429/5xx 软降级退避，命中 deny/allow 按规则处理）；
/// - 若开启 `async_fail_retry`、属渠道侧故障、非样片二阶段且成功切出下一健康子渠重提，返回 `true`（保持任务处理中）。
pub(crate) async fn try_retry_async_failed_task(
    state: &std::sync::Arc<AppState>,
    log: &TaskRelayLogRow,
    old_channel: &crate::models::Channel,
    old_resolved: &crate::relay::forward::ResolvedForward,
    db_model: Option<&crate::models::Model>,
    resp_json: &serde_json::Value,
    token_ha: Option<i64>,
) -> bool {
    let status = crate::relay::proxy::infer_error_status_code(resp_json);
    let err_msg = crate::relay::response_formatter::extract_error_message(resp_json);
    let err_code = crate::relay::response_formatter::extract_error_code_from_value(resp_json);
    let Some(plan) = crate::relay::ha::on_async_task_failed(
        state,
        old_channel,
        status,
        &err_msg,
        err_code.as_deref(),
    )
    .await
    .filter(|p| p.retry_enabled)
    else {
        return false;
    };
    let token_off = match (token_ha, log.token_id.filter(|&id| id > 0)) {
        (Some(v), _) => v == 0,
        (None, Some(tid)) => {
            let sql = state
                .db
                .format_query("SELECT COALESCE(high_availability, 0) FROM api_tokens WHERE id = ?");
            sqlx::query_scalar::<_, i64>(&sql)
                .bind(tid)
                .fetch_optional(&state.db.pool)
                .await
                .ok()
                .flatten()
                == Some(0)
        }
        (None, None) => false,
    };
    if log.merchant_id != 0 || token_off {
        crate::relay_debug!("[AsyncRetry] 令牌关闭HA不切渠 task={}", log.task_id);
        return false;
    }
    launch_async_channel_retry(
        state,
        log,
        old_channel,
        old_resolved,
        db_model,
        AsyncRetryMode::TaskFailed { plan, status, err_code, err_msg },
    )
    .await
    .is_ok()
}

async fn pick_retry_channel(
    state: &std::sync::Arc<AppState>,
    log: &TaskRelayLogRow,
    user_ctx: &crate::relay::proxy::UserContext,
    exclude: &[String],
    mids: Option<&[String]>,
) -> Result<crate::models::Channel, AppError> {
    crate::relay::router::select_channel(
        state,
        &log.model,
        &user_ctx.user_group,
        &user_ctx.level_id,
        exclude,
        mids,
        &mut None,
        Some((log.user_id.as_str(), log.team_id)),
    )
    .await
}

async fn launch_async_channel_retry(
    state: &std::sync::Arc<AppState>,
    log: &TaskRelayLogRow,
    old_channel: &crate::models::Channel,
    old_resolved: &crate::relay::forward::ResolvedForward,
    db_model: Option<&crate::models::Model>,
    mode: AsyncRetryMode,
) -> Result<(), (u16, String)> {
    if !ASYNC_RETRY_INFLIGHT.insert(log.id) {
        return Ok(());
    }
    let guard = RetryInflightGuard(log.id);
    let is_asset_domain = matches!(mode, AsyncRetryMode::AssetDomain(_));
    let max_retries = mode.max_retries();

    let (tag_val, prev_retries, mut exclude) = retry_tag_state(&log.plugin_tag);
    push_retry_exclude(&mut exclude, old_channel.group_aid.as_deref());
    let mids = db_model.map(|m| vec![m.mid.clone()]);

    let prep: Result<_, AppError> = async {
        if prev_retries + 1 >= max_retries {
            return Err(AppError::UpstreamError(format!(
                "已达最大尝试次数（{}）",
                max_retries
            )));
        }

        let raw = log.request_content.trim();
        let mut req_body = serde_json::from_str::<serde_json::Value>(raw)
            .ok()
            .filter(|_| !raw.is_empty() && !raw.contains("base64数据"))
            .ok_or_else(|| AppError::UpstreamError("请求参数未记录或含脱敏数据无法切渠重提".into()))?;
        if !is_asset_domain && crate::relay::forward::extract_draft_task_id(&req_body).is_some() {
            return Err(AppError::UpstreamError("样片二阶段不支持切渠重提".into()));
        }
        if req_body
            .get("model")
            .and_then(|v| v.as_str())
            .is_none_or(str::is_empty)
            && !log.model.is_empty()
        {
            req_body["model"] = serde_json::json!(log.model);
        }

        let user_ctx = crate::relay::proxy::get_user_context(state, &log.user_id, log.team_id).await?;
        let first_ch = pick_retry_channel(state, log, &user_ctx, &exclude, mids.as_deref()).await?;
        Ok((first_ch, req_body, user_ctx))
    }
    .await;

    let (first_ch, req_body, user_ctx) = match prep {
        Ok(v) => v,
        Err(e) => {
            let (st, why) = (e.http_status(), e.message());
            crate::relay_debug!(
                "[AsyncRetry] 取消切渠 task={} 原渠={} ({}/{}) 原因={}",
                log.task_id, old_channel.name, prev_retries, max_retries, why
            );
            let (final_st, asset_st, only_if_exists) = match mode {
                AsyncRetryMode::AssetDomain(_) => (st, Some(st), false),
                AsyncRetryMode::TaskFailed { status, .. } => (status, None, prev_retries == 0),
            };
            crate::relay::ha::record_ha_async_attempts(
                &state.db,
                log.id,
                old_channel,
                [mode.old_snap(old_channel, &why, asset_st)],
                false,
                final_st,
                only_if_exists,
            )
            .await;
            if is_asset_domain {
                refund_poll_terminal(state, log, 0, crate::relay::ha::ASSET_DOMAIN_CLIENT_MSG, st)
                    .await;
            }
            return Err((st, why));
        }
    };

    let mut pending_old = Some(mode.old_snap(old_channel, &format!("切换子渠 {}", first_ch.name), None));
    let db_rule = crate::relay::proxy::get_model_billing_rule(state, db_model, &mut None)
        .await
        .cloned();
    let mut base_feat: crate::relay::usage_extractor::ExtractedFeatures =
        serde_json::from_str(&log.billing_features).unwrap_or_default();
    if base_feat.resolution.is_none() {
        base_feat.resolution = base_feat
            .size
            .as_deref()
            .and_then(crate::relay::usage_extractor::parse_pixel_resolution);
    }
    let ctx = AsyncRetryCtx {
        state: std::sync::Arc::clone(state),
        log: log.clone(),
        old_resolved: old_resolved.clone(),
        db_model: db_model.cloned(),
        db_rule,
        base_feat,
        req_body,
        base_tag: tag_val,
    };
    let drain_guard = state.relay_drain.enter();

    tokio::spawn(async move {
        let (_guard, _drain) = (guard, drain_guard);
        let mut cur_ch = first_ch;
        let mut retry_num = prev_retries + 1;

        loop {
            match submit_async_retry_hop(&ctx, &cur_ch, retry_num, &exclude).await {
                Ok(None) => return,
                Ok(Some(masked_url)) => {
                    let note = format!(
                        "已切至 {} {}",
                        cur_ch.name,
                        if is_asset_domain { "重生成" } else { "重提" }
                    );
                    crate::relay_debug!(
                        "[AsyncRetry] task={} {} ({}/{})",
                        ctx.log.task_id, note, retry_num, max_retries
                    );
                    let snap = crate::relay::ha::build_ha_async_snap(
                        &cur_ch, 200, None, "", &masked_url, true, &note,
                    );
                    crate::relay::ha::record_ha_async_attempts(
                        &ctx.state.db, ctx.log.id, &cur_ch, pending_old.take().into_iter().chain([snap]),
                        true, 200, false,
                    )
                    .await;
                    return;
                }
                Err((st, code, msg)) => {
                    let retryable = crate::relay::ha::on_async_task_failed(
                        &ctx.state, &cur_ch, st, &msg, code.as_deref(),
                    )
                    .await
                    .is_some();
                    let next = if retry_num + 1 < max_retries && retryable {
                        push_retry_exclude(&mut exclude, cur_ch.group_aid.as_deref());
                        pick_retry_channel(
                            &ctx.state, &ctx.log, &user_ctx, &exclude, mids.as_deref(),
                        )
                        .await
                        .ok()
                    } else {
                        None
                    };
                    let next_note = next.as_ref().map(|c| format!("切换子渠 {}", c.name));
                    let step = next_note.as_deref().unwrap_or("退款结案");
                    crate::relay_debug!(
                        "[AsyncRetry] 单跳失败 task={} 子渠={} ({}/{}) status={} -> {}: {}",
                        ctx.log.task_id, cur_ch.name, retry_num, max_retries, st, step, msg
                    );
                    let end = next_note.as_deref().unwrap_or(msg.as_str());
                    let (final_status, client_err) = if next.is_some() {
                        (st, "")
                    } else {
                        mode.terminal_err(st, &msg)
                    };
                    let snap = crate::relay::ha::build_ha_async_snap(
                        &cur_ch, st, code.as_deref(), &msg, "", false, end,
                    );
                    crate::relay::ha::record_ha_async_attempts(
                        &ctx.state.db, ctx.log.id, &cur_ch, pending_old.take().into_iter().chain([snap]),
                        false, final_status, false,
                    )
                    .await;
                    if let Some(next_ch) = next {
                        cur_ch = next_ch;
                        retry_num += 1;
                        continue;
                    }
                    refund_poll_terminal(&ctx.state, &ctx.log, 0, client_err, final_status).await;
                    return;
                }
            }
        }
    });
    Ok(())
}

async fn submit_async_retry_hop(
    ctx: &AsyncRetryCtx,
    next_ch: &crate::models::Channel,
    next_retry_num: u32,
    exclude: &[String],
) -> Result<Option<String>, (u16, Option<String>, String)> {
    let raw_path = ctx.log.endpoint.split('|').next().unwrap_or("");
    let req_path = if raw_path.is_empty() {
        category_to_entry_path(&ctx.log.category, &ctx.log.endpoint)
    } else {
        raw_path
    };
    let rule_path = if req_path == "/v1/images/edits" { "/v1/images/generations" } else { req_path };

    let mut resolved = crate::relay::forward::resolve_forward_rule(
        &ctx.state,
        &ctx.log.model,
        &ctx.log.category,
        rule_path,
        Some(next_ch),
        ctx.db_model.as_ref(),
    )
    .await
    .unwrap_or_else(|| ctx.old_resolved.clone());
    crate::relay::forward::refine_target_type(&mut resolved, &next_ch.base_url);
    crate::relay::forward::apply_channel_provider(&mut resolved, next_ch);
    if resolved.target_type == "comfyui" {
        return Err((502, None, "目标渠道不支持通用 HTTP 异步重提".into()));
    }
    if raw_path == "/v1/images/edits"
        && matches!(resolved.target_type.as_str(), "gpt" | "openai" | "apimart")
    {
        resolved.upstream_path = raw_path.to_string();
    }

    let mut next_model = crate::relay::router::resolve_model_with_features(
        next_ch, &ctx.log.model, ctx.db_model.as_ref(), &ctx.base_feat,
    ).0;
    crate::relay::forward::resolve_magi_dynamic_path(&mut resolved, &ctx.req_body, raw_path);
    let proto_cat = media_protocol_category(&ctx.log.category, &ctx.log.endpoint);
    let mut upstream_body = crate::relay::forward::transform_request_body(
        &resolved,
        &next_model,
        &ctx.req_body,
        proto_cat,
        ctx.db_rule.as_ref(),
        Some(&ctx.state.http_client),
    )
    .await;

    let mut feat = ctx.base_feat.clone();
    if resolved.is_cascade {
        if let Some(target_key) = ctx
            .base_tag
            .pointer("/cascade/resolution")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            if let Ok(base_res) =
                crate::relay::cascade::cascade_resolve_base(target_key, &resolved.res_base)
            {
                upstream_body["resolution"] = serde_json::json!(base_res);
                feat.resolution = Some(base_res);
            }
        }
    }
    crate::relay::router::align_sent_model(
        next_ch,
        &ctx.log.model,
        ctx.db_model.as_ref(),
        &feat,
        &mut upstream_body,
        &mut next_model,
        &mut None,
    );
    if crate::relay::response_formatter::is_openai_compatible_path(req_path) {
        crate::relay::forward::resolve_kling_dynamic_path(&mut resolved, &upstream_body);
        if resolved.target_type == "vidu" {
            crate::relay::forward::resolve_vidu_dynamic_path(&mut resolved, &ctx.req_body, None);
        }
    }
    if ctx.base_tag.get("cb").is_some() {
        let sys = crate::relay::vendor_callback::system_callback_url(
            ctx.log.id, None, ctx.base_tag["cb_base"].as_str(), &ctx.state.config.jwt_secret,
        );
        crate::relay::vendor_callback::rewrite_upstream_callback(&mut upstream_body, &sys);
    }
    let jimeng_req_key = resolved
        .target_type
        .starts_with("jimeng_")
        .then(|| upstream_body["req_key"].as_str().unwrap_or(&next_model).to_string());

    let convert_errs = if resolved.upstream_asset_convert {
        let binding_id = resolved
            .upstream_asset_binding_id
            .ok_or_else(|| (400, None, "转发规则缺少 upstream_asset_binding_id".into()))?;
        crate::relay::asset_convert::convert_content_urls_via_upstream(
            &ctx.state,
            &ctx.log.user_id,
            binding_id,
            &mut upstream_body,
        )
        .await
        .1
    } else if resolved.asset_convert {
        crate::relay::asset_convert::convert_content_urls(
            &ctx.state,
            &ctx.log.user_id,
            &resolved.asset_convert_ns,
            &mut upstream_body,
            resolved.asset_moderation,
        )
        .await
        .1
    } else {
        Vec::new()
    };
    if !convert_errs.is_empty() {
        let full = convert_errs.join("; ");
        return Err((crate::relay::proxy::infer_error_status_code_from_str(&full), None, full));
    }

    let body_bytes = crate::relay::forward::prepare_request_auth_bytes(
        &resolved,
        &next_ch.api_key,
        &mut upstream_body,
    );
    drop(upstream_body);
    let stored_upstream_req = (!crate::relay::proxy::tag_has_temp_req_context(Some(&ctx.log.plugin_tag)))
        .then(|| std::str::from_utf8(&body_bytes).ok().map(crate::relay::proxy::sanitize_base64))
        .flatten();

    let url_of = |base: &str| {
        crate::relay::forward::build_upstream_url(base, &resolved, &next_model, &next_ch.api_key)
    };
    let (hit_base, resp) = crate::relay::domain_pool::send_channel(next_ch, false, |base_url| {
        let base_req = crate::relay::outbound_request(
            next_ch,
            reqwest::Method::POST,
            &url_of(base_url),
        )
        .header("Content-Type", "application/json")
        .timeout(std::time::Duration::from_secs(60));
        crate::relay::forward::apply_request_auth_bytes(
            base_req,
            &resolved,
            &next_ch.api_key,
            body_bytes.clone(),
            base_url,
        )
    })
    .await
    .map_err(|e| {
        (502, None, format!("切渠重提交失败: {}", crate::relay::proxy::sanitize_error_message(&e)))
    })?;
    let url = url_of(&hit_base);
    let upstream_req_id = crate::relay::upstream_headers::extract_upstream_request_id(resp.headers());
    let status = resp.status();
    let mut body = resp.text().await.unwrap_or_default();
    let resp_v = serde_json::from_str::<serde_json::Value>(&body).unwrap_or_default();
    if !status.is_success() {
        return Err((
            crate::relay::proxy::normalize_error_http_status(status.as_u16()),
            crate::relay::response_formatter::extract_error_code_from_value(&resp_v),
            crate::relay::proxy::extract_error_message(&body),
        ));
    }
    if crate::relay::response_formatter::is_upstream_error_response(&resp_v) {
        return Err((
            crate::relay::proxy::infer_error_status_code(&resp_v),
            crate::relay::response_formatter::extract_error_code_from_value(&resp_v),
            crate::relay::response_formatter::extract_error_message(&resp_v),
        ));
    }
    let new_tid = crate::relay::response_formatter::extract_async_task_id(&resp_v);
    if new_tid.is_empty() {
        return Err((502, None, "切渠重提未返回有效任务ID".into()));
    }
    crate::relay::response_formatter::force_json_task_id(&mut body, &ctx.log.task_id);

    let mut tag_val = ctx.base_tag.clone();
    tag_val["la"] = serde_json::json!(1);
    tag_val["upstream_task"] = serde_json::json!(new_tid);
    tag_val["afr"] = serde_json::json!(next_retry_num);
    tag_val["afr_excl"] = serde_json::json!(exclude);
    if let Some(c) = tag_val.get_mut("cascade").and_then(|v| v.as_object_mut()) {
        c.insert("s1_task_id".into(), serde_json::json!(new_tid));
    }
    if let Some(ref req_key) = jimeng_req_key {
        tag_val["jimeng_poll"] = serde_json::json!({
            "req_key": req_key,
            "response_format": ctx.req_body["response_format"].as_str().unwrap_or(""),
            "watermark": ctx.req_body["watermark"].as_bool().unwrap_or(false),
        });
    } else if let Some(obj) = tag_val.as_object_mut() {
        obj.remove("jimeng_poll");
    }
    if !next_model.is_empty() && next_model != ctx.log.model {
        tag_val["upstream_model"] = serde_json::json!(next_model);
    } else if let Some(obj) = tag_val.as_object_mut() {
        obj.remove("upstream_model");
    }

    let next_cfg_id = crate::relay::ha::resolve_log_config_id(&ctx.state, next_ch).await;
    let masked_url = crate::relay::forward::mask_key_in_string(&url, &next_ch.api_key);
    let next_eid = (!resolved.eid.is_empty()).then_some(resolved.eid.as_str());
    let updated = sqlx::query(&ctx.state.db.format_query(
        "UPDATE logs SET channel_id = ?, channel_config_id = ?, forward_eid = COALESCE(?, forward_eid), \
         upstream_url = ?, upstream_request_id = COALESCE(?, upstream_request_id), \
         upstream_req_content = ?, post_response = ?, response_content = NULL, \
         plugin_tag = ?, error_message = NULL, \
         hosting_mode = ?, hosting_account_id = ?, hosting_provider_uid = ?, hosting_locked_discount = ? \
         WHERE id = ? AND is_completed = 0",
    ))
    .bind(next_ch.id)
    .bind(next_cfg_id)
    .bind(next_eid)
    .bind(&masked_url)
    .bind(&upstream_req_id)
    .bind(stored_upstream_req)
    .bind(&body)
    .bind(tag_val.to_string())
    .bind(&next_ch.hosting_mode)
    .bind(next_ch.hosting_account_id)
    .bind(next_ch.hosting_owner_uid.as_deref().unwrap_or(""))
    .bind(next_ch.effective_hosting_locked_rate())
    .bind(ctx.log.id)
    .execute(&ctx.state.db.pool)
    .await
    .map_err(|e| (502, None, format!("切渠重提更新日志失败: {e}")))?;

    if updated.rows_affected() == 0 {
        return Ok(None);
    }
    if ctx.log.cost > 0.0 {
        migrate_frozen_channel_quota(
            &ctx.state,
            ctx.log.channel_id,
            ctx.log.channel_config_id,
            next_ch.id,
            next_cfg_id,
            ctx.log.cost,
        )
        .await;
    }
    Ok(Some(masked_url))
}

async fn migrate_frozen_channel_quota(
    state: &AppState,
    old_ch_id: i64,
    old_cfg_id: Option<i64>,
    new_ch_id: i64,
    new_cfg_id: Option<i64>,
    amount: f64,
) {
    let (ch_changed, cfg_changed) = (old_ch_id != new_ch_id, old_cfg_id != new_cfg_id);
    if !ch_changed && !cfg_changed {
        return;
    }
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let flushed_exhausted = if amount > 0.0 {
        crate::relay::channel_quota::flush_targets_if_pending(
            &state.db,
            (ch_changed && old_ch_id > 0).then_some(old_ch_id),
            cfg_changed
                .then_some(old_cfg_id.filter(|&id| id > 0))
                .flatten(),
        )
        .await
    } else {
        None
    };
    let Ok(mut tx) = state.db.pool.begin().await else {
        crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted).await;
        return;
    };
    let res: anyhow::Result<()> = async {
        if ch_changed && old_ch_id > 0 {
            crate::relay::channel_quota::refund_channel(
                &state.db, &mut tx, old_ch_id, amount, &site_tz,
            )
            .await?;
        }
        if cfg_changed {
            if let Some(cid) = old_cfg_id.filter(|&id| id > 0) {
                crate::relay::channel_quota::refund_config(
                    &state.db, &mut tx, cid, amount, &site_tz,
                )
                .await?;
            }
        }
        if ch_changed && new_ch_id > 0 {
            crate::relay::channel_quota::consume_channel_in_tx(&state.db, &mut tx, new_ch_id, amount, &site_tz).await?;
        }
        if let Some(cid) = new_cfg_id.filter(|&id| cfg_changed && id > 0) {
            crate::relay::channel_quota::consume_config_in_tx(&state.db, &mut tx, cid, amount, &site_tz).await?;
        }
        tx.commit().await?;
        Ok(())
    }
    .await;
    match res {
        Ok(()) => {
            crate::relay::router::invalidate_channel_cache();
            crate::relay::router::invalidate_channel_configs_cache();
            if cfg_changed {
                if let Some(cid) = old_cfg_id.filter(|&id| id > 0) {
                    crate::relay::channel_quota::sync_config_quota_bindings(state, cid).await;
                }
                if let Some(cid) = new_cfg_id.filter(|&id| id > 0) {
                    crate::relay::channel_quota::sync_config_quota_bindings(state, cid).await;
                }
            } else {
                crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted).await;
            }
        }
        Err(e) => {
            crate::relay::channel_quota::sync_flushed_exhausted(state, flushed_exhausted).await;
            tracing::warn!("[AsyncRetry] 迁移冻结渠道额度失败: {:?}", e);
        }
    }
}
