/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 级联阶段二（S2）容错状态机：错误三分类、24h 粘性熔断、20h 阶梯退避与超时/唤醒/手动重提。

use super::stage2::{cascade_stage2_submit, preserve_s2_retry_trace};
use super::{
    cascade_combine_stages, cascade_json_ptr_in, cascade_s1_raw_from_log, parse_tag_json,
    tag_is_tencent,
};
use crate::models::Channel;
use crate::relay::{forward, proxy, response_formatter};
use crate::AppState;
use std::sync::Arc;

#[cfg(feature = "commercial_plugins")]
use super::billing;

/// 阶段二错误三分类：区分账户凭证异常、临时异常与不可逆请求异常
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum S2ErrKind {
    /// 账户欠费、密钥失效、权限/存储桶异常：24h 粘性熔断 + 阶梯退避重提
    Account,
    /// 限流、5xx、连接中断或上游任务执行失败：仅阶梯退避重提（不熔断）
    Transient,
    /// 400/404/422 等视频源/参数不可逆错误：立即终态退款（不重提）
    Request,
}

/// 入参为插件已归一的 HTTP 状态码（火山 `normalize_error_http_status`、腾讯 `classify_tencent_mps_err`）
#[cfg_attr(
    not(any(feature = "plugin_tencent_enhance", feature = "plugin_volcengine_enhance")),
    allow(dead_code)
)]
#[inline]
pub(crate) fn classify_s2_err(status: u16) -> S2ErrKind {
    match status {
        401..=403 => S2ErrKind::Account,
        429 => S2ErrKind::Transient,
        400..=499 => S2ErrKind::Request,
        _ => S2ErrKind::Transient,
    }
}

/// 提取阶段二关联的熔断与唤醒 Key（火山用渠道 `group_aid`，腾讯云用全局插件 Key）
#[inline]
pub(crate) fn s2_melt_key(plugin_tag: &str) -> Option<String> {
    let v = parse_tag_json(plugin_tag)?;
    if tag_is_tencent(&v) {
        Some("plugin_tencent_enhance".to_string())
    } else {
        cascade_json_ptr_in(&v, "/cascade/group_aid", false)
    }
}

/// 阶段二失败自动重提阶梯退避时间表（秒，第 9 档起固定 1 小时封顶：15s -> 30s -> 1m -> 2m -> 5m -> 10m -> 20m -> 40m -> 1h）
const S2_FAIL_BACKOFF_SECS: &[i64] = &[15, 30, 60, 120, 300, 600, 1200, 2400, 3600];

/// 阶段二保本总等待窗口（20 小时）：最后一档（第 `max_fail_retry` 次）自动补齐至满 20h（期间支持任务列表点「同步」或唤醒重提）
pub(crate) const S2_HOLD_WINDOW_SECS: i64 = 20 * 3600;

#[inline]
pub(crate) fn cascade_s2_backoff_secs(fail_seq_1based: i64) -> i64 {
    let idx = (fail_seq_1based.max(1) as usize - 1).min(S2_FAIL_BACKOFF_SECS.len() - 1);
    S2_FAIL_BACKOFF_SECS[idx]
}

/// 手动强制重提最小冷却间隔（秒）
pub(crate) const S2_MANUAL_RESUBMIT_COOLDOWN_SECS: i64 = 30;

/// 当前任务关联熔断 Key 的最近唤醒时间戳（仅级联 S2 退避读取）
#[inline]
fn s2_wake_ts(state: &AppState, plugin_tag: &str) -> Option<i64> {
    if state.s2_wake.is_empty() {
        return None;
    }
    s2_melt_key(plugin_tag).and_then(|k| state.s2_wake.get(&k).map(|v| *v))
}

/// 是否处于阶段二退避等待（未到期且无新唤醒）；供后台轮询在查渠道/模型前零查库短路。
pub(crate) fn cascade_is_s2_backoff_waiting(
    state: &AppState,
    post_response: &str,
    plugin_tag: &str,
) -> bool {
    if !post_response.contains("\"s2_next_at\"") {
        return false;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(post_response) else {
        return false;
    };
    v.get("s2_next_at").is_some()
        && !cascade_check_s2_should_resubmit(
            &v,
            0,
            chrono::Utc::now().timestamp(),
            s2_wake_ts(state, plugin_tag),
            false,
        )
}

/// 纯函数：计算本次 S2 失败的退避目标 `(s2_fail, s2_next_at)`；`None` 表示应终态结案退款。
/// 未到期提前探测（手动重提 / 唤醒）再失败时保持原计数与到期时间，绝不消耗自动退避次数。
pub(crate) fn cascade_s2_backoff_target(
    raw_post_resp: &serde_json::Value,
    kind: S2ErrKind,
    max_fail_retry: i64,
    now_ts: i64,
) -> Option<(i64, i64)> {
    if kind == S2ErrKind::Request || max_fail_retry <= 0 {
        return None;
    }
    let prev_fail = raw_post_resp
        .get("s2_fail")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    if let Some(next_at) = raw_post_resp
        .get("s2_next_at")
        .and_then(|v| v.as_i64())
        .filter(|&na| now_ts < na)
    {
        return Some((prev_fail.clamp(1, max_fail_retry), next_at));
    }
    (prev_fail < max_fail_retry).then(|| {
        let next_fail = prev_fail + 1;
        let secs = if next_fail == max_fail_retry {
            let prev_sum: i64 = (1..next_fail).map(cascade_s2_backoff_secs).sum();
            (S2_HOLD_WINDOW_SECS - prev_sum).max(cascade_s2_backoff_secs(next_fail))
        } else {
            cascade_s2_backoff_secs(next_fail)
        };
        (next_fail, now_ts + secs)
    })
}

/// 阶段二提交/轮询失败统一处理：
/// - `Account` 类错误触发 24h 粘性熔断；
/// - `Account` / `Transient` 类错误且未耗尽 `max_fail_retry` 时写入 `s2_next_at` 退避等待并返回 `true`；
/// - 若为未到期提前探测（`now_ts < prev_next_at`）再次失败，保持原 `s2_fail` 与 `s2_next_at` 不变，绝不消耗自动退避次数；
/// - `Request` 类错误或退避次数耗尽时写入终态失败（无 `s2_next_at`）并返回 `false`。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn cascade_s2_fail_or_backoff(
    state: &AppState,
    log_id: i64,
    plugin_tag: &str,
    raw_post_resp: &serde_json::Value,
    s1_raw: &str,
    err_msg: &str,
    s2_raw: &str,
    kind: S2ErrKind,
    max_fail_retry: i64,
    upstream_req: Option<String>,
    #[cfg(feature = "commercial_plugins")] unaccepted: Option<(&str, billing::MediaOperation, Option<billing::FailedPreCrop>)>,
) -> bool {
    if kind == S2ErrKind::Account {
        if let Some(key) = s2_melt_key(plugin_tag) {
            let until = std::time::Instant::now() + std::time::Duration::from_secs(86400);
            crate::relay::ha::insert_hard_melted(&state.failed_channels, &key, until);
        }
    }

    let now_ts = chrono::Utc::now().timestamp();
    let s1_post = raw_post_resp.get("stage1").unwrap_or(raw_post_resp);
    let s2_err_val = serde_json::from_str::<serde_json::Value>(s2_raw)
        .ok()
        .filter(|v| v.is_object() && response_formatter::find_id(v).is_empty())
        .unwrap_or_else(|| serde_json::json!(err_msg));
    let mut updated = serde_json::json!({ "stage1": s1_post, "stage2": s2_err_val });
    let clean_err = proxy::sanitize_error_message(err_msg);
    let target = cascade_s2_backoff_target(raw_post_resp, kind, max_fail_retry, now_ts);
    // 有退避额度：写入退避进度（预扣保持冻结）；否则写终态失败，由下次 prepare_poll / settle_failure 退款
    let err_text = match target {
        Some((next_fail, next_at)) => {
            updated["s2_submitted_at"] = serde_json::json!(now_ts);
            updated["s2_retry"] = raw_post_resp
                .get("s2_retry")
                .cloned()
                .unwrap_or(serde_json::json!(0));
            updated["s2_fail"] = serde_json::json!(next_fail);
            updated["s2_next_at"] = serde_json::json!(next_at);
            crate::relay_debug!(
                "[Cascade S2 Backoff] log_id={} kind={:?} fail={}/{} next_at={}",
                log_id,
                kind,
                next_fail,
                max_fail_retry,
                next_at
            );
            format!("[S2_BACKOFF:{next_fail}/{max_fail_retry}] {clean_err}")
        }
        None => {
            #[cfg(feature = "commercial_plugins")]
            if let Some((_, operation, _)) = &unaccepted {
                updated["s2_terminal_unaccepted"] = serde_json::json!(operation.id);
            }
            clean_err
        }
    };
    preserve_s2_retry_trace(&mut updated, raw_post_resp, None);
    let post = updated.to_string();
    let response = cascade_combine_stages(s1_raw, s2_raw);
    #[cfg(feature = "commercial_plugins")]
    if let Some((claim, operation, failed_crop)) = unaccepted {
        // Keep the unaccepted result and its terminal/backoff state recoverable
        // together, including a crash after recording the provider outcome.
        let artifact = billing::MediaArtifact {
            expected_tag: plugin_tag.to_string(), expected_post: claim.to_string(),
            expected_response: s1_raw.to_string(), tag: plugin_tag.to_string(), post,
            response, upstream_request: upstream_req, clear_error: false, error: Some(err_text),
        };
        let result = match failed_crop {
            Some(crop) => billing::finish_failed_precrop(state, operation, &crop, &artifact).await,
            None => billing::finish_unaccepted_media_operation(state, operation, "local_preparation_failed_no_dispatch", Some(&artifact)).await,
        };
        if let Err(error) = result {
            tracing::warn!(log_id, "商户未发包结果保存或恢复未完成: {}", error);
        }
        return target.is_some();
    }
    let _ = sqlx::query(&state.db.format_query(
        "UPDATE logs SET post_response = ?, response_content = ?, error_message = ?, upstream_req_content = COALESCE(?, upstream_req_content) WHERE id = ? AND is_completed = 0",
    ))
    .bind(post)
    .bind(response)
    .bind(&err_text)
    .bind(&upstream_req)
    .bind(log_id)
    .execute(&state.db.pool)
    .await;
    target.is_some()
}

/// 阶段二最大超时重提次数（防止上游永久故障引发无限重提）
const MAX_S2_RESUBMIT: i64 = 3;

/// 纯函数判定阶段二是否已达超时重提阈值（运行已满 `timeout_mins` 分钟且未超最大重提次数）
pub(crate) fn cascade_check_s2_stale(
    post_resp_json: &serde_json::Value,
    timeout_mins: i64,
    now_ts: i64,
) -> bool {
    let retry = post_resp_json
        .get("s2_retry")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let Some(submitted_at) = post_resp_json
        .get("s2_submitted_at")
        .and_then(|v| v.as_i64())
        .filter(|&ts| ts > 0 && retry < MAX_S2_RESUBMIT)
    else {
        return false;
    };
    now_ts - submitted_at >= timeout_mins.max(1).saturating_mul(60)
}

/// 纯函数判定阶段二是否应触发重新提交：
/// - 退避态（无任务 ID 且有 `s2_next_at`）：到期 / 新唤醒 / 管理员强制（冷却由调用方 `sync_single_task` 校验）；
/// - 运行态（有任务 ID）：运行超时重提。
pub(crate) fn cascade_check_s2_should_resubmit(
    post_resp_json: &serde_json::Value,
    timeout_mins: i64,
    now_ts: i64,
    wake_ts: Option<i64>,
    force: bool,
) -> bool {
    let s2_id = post_resp_json
        .get("stage2")
        .map(response_formatter::find_id)
        .unwrap_or_default();
    if !s2_id.is_empty() {
        return cascade_check_s2_stale(post_resp_json, timeout_mins, now_ts);
    }
    let Some(next_at) = post_resp_json.get("s2_next_at").and_then(|v| v.as_i64()) else {
        return false;
    };
    let submitted_at = post_resp_json
        .get("s2_submitted_at")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    force || now_ts >= next_at || wake_ts.is_some_and(|wts| wts > submitted_at)
}

/// 阶段二自愈重提（涵盖失败退避到期/唤醒/手动重提，以及运行超时自动废弃重提）
pub(crate) fn cascade_maybe_resubmit_s2(
    state: &Arc<AppState>,
    log: &super::super::task::TaskRelayLogRow,
    channel: &Channel,
    resolved: &forward::ResolvedForward,
    post_resp_json: &serde_json::Value,
    force: bool,
) -> bool {
    if !cascade_check_s2_should_resubmit(
        post_resp_json,
        resolved.s2_timeout_mins,
        chrono::Utc::now().timestamp(),
        s2_wake_ts(state, &log.plugin_tag),
        force,
    ) {
        return false;
    }
    if state.cascade_s2_inflight.contains_key(&log.id) {
        return true;
    }
    let s1_raw = cascade_s1_raw_from_log(&log.response_content);
    let Ok(s1_val) = serde_json::from_str::<serde_json::Value>(s1_raw) else {
        return false;
    };
    let Some(base_video_url) = response_formatter::find_urls(&s1_val).into_iter().next() else {
        return false;
    };
    cascade_stage2_submit(
        state,
        log.to_s2_submit_ctx(channel, &base_video_url, s1_raw, resolved),
    );
    true
}
