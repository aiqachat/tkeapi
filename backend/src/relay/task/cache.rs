/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::AppState;
use axum::response::Response;

#[cfg(feature = "commercial_plugins")]
pub(super) fn refunded_cascade_response(
    raw_path: &str, task_id: &str, log: &TaskRelayLogRow,
) -> Option<Response> {
    if log.is_completed != 1 || log.merchant_id <= 0 || log.status_code == 200
        || (log.billing_detail.as_deref() != Some(super::settle::S2_REFUND_DETAIL)
            && crate::relay::cascade::cascade_json_str(&log.post_response, "/s2_terminal_unaccepted").is_none())
    {
        return None;
    }
    Some(json_poll_response(crate::relay::response_formatter::format_async_task_failed(
        raw_path, &log.category, task_id, log.error_message.as_deref().unwrap_or("生成失败"),
        u16::try_from(log.status_code).ok(),
    )))
}

/// logs 可服务客户端则 Some；否则 None 打上游。未完成级联只回处理中（防 S1 成片）。
pub(crate) async fn try_client_poll_from_logs(
    state: &AppState,
    raw_path: &str,
    task_id: &str,
    log: &TaskRelayLogRow,
    target_type: &str,
    upstream_model: Option<&str>,
) -> Option<Response> {
    let completed = log.is_completed == 1;
    // 未完成且非 S2 提交/退避等待中：退避已到期或允许打上游 → 不走 logs 短路（默认 true）
    if !completed
        && !state.cascade_s2_inflight.contains_key(&log.id)
        && !crate::relay::cascade::cascade_is_s2_backoff_waiting(
            state,
            &log.post_response,
            &log.plugin_tag,
        )
        && (log.post_response.contains("\"s2_next_at\"")
            || (log.merchant_id != 0 && log.post_response.contains("\"s2_terminal_unaccepted\""))
            || crate::relay::relay_settings::get_cached_relay_settings(&state.db)
                .await
                .manual_poll_upstream)
    {
        return None;
    }

    // 商户未结案时缓存不能作为成功结果；后台结算提交后才能交付。
    if !completed && log.merchant_id != 0 {
        return Some(json_poll_response(crate::relay::forward::route_accept_body(
            raw_path, task_id, &log.model,
        )));
    }

    let category = media_protocol_category(&log.category, &log.endpoint);
    let content = log.response_content.as_str();
    let log_status = u16::try_from(log.status_code).ok();
    let finish = |b: &str| {
        let mut out = crate::relay::forward::enrich_client_poll(
            target_type,
            b,
            log.to_poll_ctx(raw_path),
        );
        if completed && log.status_code != 200 {
            out = crate::relay::proxy::replace_upstream_model_in_error(
                &out,
                &log.model,
                upstream_model,
            );
        }
        if completed && log.status_code == 200 {
            state
                .download_signer
                .record_urls_from_text(&log.user_id, &out);
        }
        Some(json_poll_response(out))
    };
    let cached = match serde_json::from_str::<serde_json::Value>(content) {
        Ok(v) if v.as_object().is_some_and(|m| !m.is_empty()) => v,
        _ => {
            if completed && log.status_code != 200 {
                crate::relay_debug!("[TaskPoll] {} 已失败无缓存", task_id);
                let raw_err = if !content.trim().is_empty() {
                    content
                } else {
                    log.error_message.as_deref().unwrap_or("Generation failed")
                };
                let mut body = ensure_client_async_failed(raw_path, category, task_id, "", raw_err, log_status);
                if !log.model.is_empty() {
                    crate::relay::response_formatter::json_root_set(
                        &mut body,
                        "model",
                        &serde_json::json!(log.model).to_string(),
                    );
                }
                return finish(&body);
            }
            // 已结案成功但详情已被定时清理：直接回终态，严禁穿透上游（防级联误判 S1 重提、非级联重复转存）
            if completed {
                crate::relay_debug!("[TaskPoll] {} 已完成且详情已清理→终态", task_id);
                let base = serde_json::json!({
                    "id": task_id,
                    "status": "succeeded",
                    "model": log.model,
                })
                .to_string();
                let body = crate::relay::response_formatter::apply_format(
                    raw_path,
                    category,
                    &base,
                    true,
                    Some(task_id),
                );
                return finish(&body);
            }
            crate::relay_debug!("[TaskPoll] {} 无status→上游", task_id);
            return None;
        }
    };

    let is_cascade = cached.get("stage1").is_some() || cached.get("stage2").is_some();
    // 未完成且无 status（非 S2 组合体）→ 先打上游（攒数据，便于后续级联）
    if !completed
        && !is_cascade
        && crate::relay::response_formatter::extract_raw_status(&cached).is_empty()
    {
        crate::relay_debug!("[TaskPoll] {} 无status→上游", task_id);
        return None;
    }

    // 未完成级联：有 stage1 用 stage1，否则整份响应（早期扁平体即整包）
    if !completed && (is_cascade || crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag)) {
        let s1_raw = crate::relay::cascade::cascade_s1_raw_from_log(content);
        crate::relay_debug!(
            "[TaskPoll] 日志ID={} 任务ID={} 级联处理中 status={}",
            log.id,
            task_id,
            log.status_code
        );
        return finish(&crate::relay::cascade::cascade_s2_client_processing(
            raw_path,
            category,
            s1_raw,
            task_id,
            &log.plugin_tag,
            &log.model,
        ));
    }

    // completed，或未完成非级联且带 status
    let body = if is_cascade {
        crate::relay::cascade::cascade_format_completed_resp(
            raw_path,
            category,
            content,
            &log.plugin_tag,
            task_id,
            &log.model,
            "生成失败",
            log_status,
        )
    } else {
        let mut formatted = crate::relay::response_formatter::apply_format(
            raw_path,
            category,
            content,
            true,
            Some(task_id),
        );
        if completed && log.status_code != 200 {
            formatted = ensure_client_async_failed(
                raw_path,
                category,
                task_id,
                &formatted,
                content,
                log_status,
            );
        }
        if category.contains("图片") {
            let rf = crate::relay::tos_persist::response_format_from_request(&log.request_content);
            formatted =
                crate::relay::tos_persist::align_response_format(&formatted, rf.as_deref()).await;
        }
        if !log.model.is_empty() {
            crate::relay::response_formatter::json_root_set(
                &mut formatted,
                "model",
                &serde_json::json!(log.model).to_string(),
            );
        }
        formatted
    };
    crate::relay_debug!(
        "[TaskPoll] 日志ID={} 任务ID={} 走缓存 completed={} status={}",
        log.id,
        task_id,
        completed,
        log.status_code
    );
    finish(&body)
}
