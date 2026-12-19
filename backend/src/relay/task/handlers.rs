/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::*;
use crate::error::{AppError, AppResult};
use crate::models::ApiToken;
use crate::AppState;
use axum::{
    extract::{Extension, OriginalUri, Path, Query, State},
    response::Response,
};
use std::collections::HashMap;
use std::sync::Arc;

// ── DELETE /v1/video/generations/{task_id} | /v1/tasks/{task_id} ──

/// 校验异步任务归属并返回最新日志主键（外部通用令牌走纯净 `AND token_id = ?`，避免 PG `OR` 阻碍索引）
pub(crate) async fn find_owned_task_log_id(
    db: &crate::db::Database,
    task_id: &str,
    token: &ApiToken,
) -> AppResult<i64> {
    let isolated_tid = token.isolated_task_token_id();
    let token_clause = if isolated_tid.is_some() { " AND token_id = ?" } else { "" };
    let sql = db.format_query(&format!(
        "SELECT id FROM logs WHERE task_id = ? AND task_id <> '' AND user_id = ?{token_clause} ORDER BY id DESC LIMIT 1"
    ));
    let mut q = sqlx::query_scalar(&sql).bind(task_id).bind(&token.user_id);
    if let Some(tid) = isolated_tid {
        q = q.bind(tid);
    }
    q.fetch_optional(&db.pool)
        .await?
        .ok_or_else(|| AppError::Forbidden("无权操作此任务或任务不存在".to_string()))
}

/// DELETE 异步任务（校验归属；节点确认取消成功后才退冻结预扣，已出片则取消失败并照常扣费）
pub async fn task_cancel(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Path(task_id): Path<String>,
) -> AppResult<Response> {
    if task_id.is_empty() {
        return Err(AppError::BadRequest("任务不存在".into()));
    }
    let log_id = find_owned_task_log_id(&state.db, &task_id, &token).await?;

    let cancelled = {
        #[cfg(feature = "plugin_comfyui")]
        {
            crate::api::plugins::comfyui_bridge::cancel_video(&state, &task_id, log_id).await?
        }
        #[cfg(not(feature = "plugin_comfyui"))]
        {
            let _ = log_id;
            false
        }
    };
    if cancelled {
        return Ok(Response::builder()
            .status(200)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(
                serde_json::json!({ "message": "任务已取消" }).to_string(),
            ))
            .unwrap());
    }

    crate::relay::native::cancel_volcengine_video_by_log_id(&state, log_id, true, &token.user_id).await?;

    Ok(Response::builder()
        .status(200)
        .header("Content-Type", "application/json")
        .body(axum::body::Body::from(
            serde_json::json!({ "message": "任务已取消" }).to_string(),
        ))
        .unwrap())
}

// ── GET /tasks?task_ids=${task_id} ──

/// GET /tasks?task_ids=${task_id} — 可灵 3.0 / Omni 官方轮询入口
/// 仅支持可灵官方参数 task_ids
pub async fn kling_tasks_query(
    state: State<Arc<AppState>>,
    token: Extension<ApiToken>,
    uri: OriginalUri,
    Query(params): Query<HashMap<String, String>>,
) -> AppResult<Response> {
    let task_id = params
        .get("task_ids")
        .and_then(|s| s.split(',').next())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("Missing required query parameter: task_ids".into()))?;

    task_status(
        state,
        token,
        uri,
        axum::extract::Path(task_id),
        Query(params),
    )
    .await
}

// ── GET /v1/video/generations/{task_id} | /v1/tasks/{task_id} ──

/// GET 异步任务状态（/v1/video/generations|tasks/{id}）
pub async fn task_status(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    Path(task_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> AppResult<Response> {
    let raw_path = uri.path();

    if task_id.is_empty() {
        return Err(AppError::BadRequest("任务不存在".into()));
    }
    // 先按 (task_id, id) 取主键，再回表拿大字段，避免 Bitmap Heap 展开 TOAST 后排序；外部通用令牌走纯净 token_id 过滤
    let isolated_tid = token.isolated_task_token_id();
    let token_clause = if isolated_tid.is_some() { " AND token_id = ?" } else { "" };
    let sql = format_task_relay_sql(
        &state,
        &format!(
            "id = (SELECT id FROM logs WHERE task_id = ? AND task_id <> '' AND user_id = ?{token_clause} ORDER BY id DESC LIMIT 1)"
        ),
    );
    let mut q = sqlx::query_as::<_, TaskRelayLogRow>(&sql)
        .bind(&task_id)
        .bind(&token.user_id);
    if let Some(tid) = isolated_tid {
        q = q.bind(tid);
    }
    let mut log = q
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("任务不存在".into()))?;
    #[cfg(feature = "commercial_plugins")]
    if log.merchant_id > 0 && log.is_completed == 0
        && crate::relay::cascade::cascade_plugin_tag_present(&log.plugin_tag)
        && crate::relay::cascade::billing::recover_media_artifact(&state, log.id).await? {
        log = sqlx::query_as::<_, TaskRelayLogRow>(&format_task_relay_sql(&state, "id = ?"))
            .bind(log.id).fetch_one(&state.db.pool).await?;
    }
    #[cfg(feature = "commercial_plugins")]
    ensure_unambiguous_task_owner(&state, &log).await?;
    #[cfg(feature = "commercial_plugins")]
    if let Some(response) = super::cache::refunded_cascade_response(raw_path, &task_id, &log) {
        return Ok(response);
    }
    #[cfg(feature = "commercial_plugins")]
    if let Some(body) = super::settle::settle_saved_poll_failure(&state, &log, raw_path, None).await? {
        return Ok(json_poll_response(body));
    }
    // model：logs 优先，否则用 query
    if log.model.is_empty() {
        if let Some(m) = params.get("model") {
            log.model.clone_from(m);
        }
    }
    if log.is_completed == 0
        && (crate::relay::forward::awaiting_video_submit(&log.response_content, &log.plugin_tag)
            || is_async_retry_inflight(log.id))
    {
        return Ok(json_poll_response(crate::relay::forward::route_accept_body(
            raw_path, &task_id, &log.model,
        )));
    }

    #[cfg(feature = "commercial_plugins")]
    let saved_success = super::poll_evidence::load_saved_poll_success(&state, &log, super::poll_evidence::PollRecovery::Disabled)
        .await.map_err(|_| AppError::Conflict("原任务成功凭证待核对".into()))?;
    // 与选渠同源水合（channel_config_id 还原 HA 子配）
    #[cfg(feature = "commercial_plugins")]
    let original_route = if saved_success.is_some() { None } else {
        super::poll_evidence::load_accepted_task_poll_route(&state, &log).await
            .map_err(|_| AppError::Conflict("原任务查询凭证待核对".into()))?
    };
    #[cfg(feature = "commercial_plugins")]
    let single_stage_route = original_route.as_ref().filter(|route| route.stage == 0);
    #[cfg(feature = "commercial_plugins")]
    let channel = if let Some(saved) = &saved_success {
        Some(saved.settlement_route().channel.clone())
    } else if let Some(route) = single_stage_route {
        Some(route.channel.clone())
    } else {
        fetch_channel_for_task_log(&state, &log).await
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let channel = fetch_channel_for_task_log(&state, &log).await;

    // 模型一次查出，转发规则与结算共用（按提交时 mid 精确定位，见 find_task_model）
    let db_model = match (&channel, log.model.is_empty()) {
        (Some(c), false) => {
            crate::relay::proxy::find_task_model(
                &state,
                &log.model_mid,
                &log.model,
                category_hint(&log.category),
                Some(c),
            )
            .await
        }
        _ => None,
    };

    let proto_cat = media_protocol_category(&log.category, &log.endpoint);
    #[cfg_attr(not(feature = "commercial_plugins"), allow(unused_mut, unused_variables))]
    let (mut resolved, s1_poll_only) = log.resolve_poll_forward(
        &state, channel.as_ref(), db_model.as_ref(),
        #[cfg(feature = "commercial_plugins")]
        saved_success.as_ref().map(|saved| &saved.settlement_route().resolved)
            .or_else(|| single_stage_route.map(|route| &route.resolved)),
        #[cfg(feature = "commercial_plugins")]
        original_route.as_ref(),
    ).await?;

    #[cfg(feature = "commercial_plugins")]
    if log.is_completed == 0 && crate::relay::cascade::merchant_s2_ready_requires_review(log.merchant_id, &log.plugin_tag, &log.post_response, &log.response_content) {
        mark_cascade_pricing_review(&state, &log).await;
        return Err(AppError::Conflict("商户级联来源凭证无效，请核对任务".into()));
    }

    #[cfg(feature = "commercial_plugins")]
    let use_cached_response = saved_success.is_none();
    #[cfg(not(feature = "commercial_plugins"))]
    let use_cached_response = true;
    if use_cached_response {
        let cached_upstream = (log.is_completed == 1 && log.status_code != 200)
            .then(|| {
                crate::relay::proxy::upstream_model_from_plugin_tag(&log.plugin_tag)
                    .or_else(|| crate::relay::proxy::extract_upstream_model_from_req(&log.upstream_req_content))
                    .or_else(|| channel.as_ref().map(|c| log.resolve_poll_model(c, db_model.as_ref())))
            })
            .flatten();

        if let Some(resp) =
            try_client_poll_from_logs(&state, raw_path, &task_id, &log, &resolved.target_type, cached_upstream.as_deref()).await
        {
            return Ok(resp);
        }
    }

    #[cfg(feature = "commercial_plugins")]
    if crate::relay::cascade::restore_merchant_cascade_pricing(log.merchant_id, &log.billing_features, &log.plugin_tag, &mut resolved).is_err() {
        mark_cascade_pricing_review(&state, &log).await;
        return Err(AppError::Conflict("商户级联价格凭证无效，请核对任务".into()));
    }

    if log.model.is_empty() {
        return Err(AppError::BadRequest("缺少 model".into()));
    }
    let channel = channel.ok_or_else(|| AppError::BadRequest("渠道不存在".into()))?;

    // 与提交/结算阶段一致：按日志快照还原分辨率与场景以命中 res_model_mapping，传入映射后的上游模型 id
    #[cfg(feature = "commercial_plugins")]
    let poll_model = single_stage_route.map(|route| route.model.clone())
        .unwrap_or_else(|| log.resolve_poll_model(&channel, db_model.as_ref()));
    #[cfg(not(feature = "commercial_plugins"))]
    let poll_model = log.resolve_poll_model(&channel, db_model.as_ref());
    let prepare_poll = || crate::relay::cascade::cascade_prepare_poll(
        resolved.is_cascade,
        &log.post_response,
        &channel,
        &resolved,
        &log.plugin_tag,
        &task_id,
        &poll_model,
    );
    #[cfg(feature = "commercial_plugins")]
    let prepared = saved_success.as_ref().map_or_else(prepare_poll, |saved| {
        Ok(saved.local_plan(&log, &channel, &resolved))
    });
    #[cfg(not(feature = "commercial_plugins"))]
    let prepared = prepare_poll();
    let plan = match prepared {
        Ok(plan) => plan,
        Err((err_text, status)) => {
            if log.merchant_id != 0 && !resolved.is_cascade {
                return Err(AppError::Conflict("商户任务状态待核对".into()));
            }
            // S2 提交失败且无任务号。商户须在退款事务中核验未发包回执。
            let committed = settle_failure(
                &state,
                log.id,
                &err_text,
                status,
                2,
                Some(log.to_failure_meta()),
            )
            .await;
            if log.merchant_id != 0 {
                if !committed {
                    return Err(AppError::Conflict("商户任务退款未提交，请稍后重试".into()));
                }
                crate::relay::cascade::cascade_scrub_and_update_log_tag(&state, log.id, &log.plugin_tag).await;
            }
            #[cfg(feature = "commercial_plugins")]
            if !committed { ensure_unambiguous_task_owner(&state, &log).await?; }
            return Ok(json_poll_response(crate::relay::response_formatter::format_async_task_failed(
                raw_path,
                proto_cat,
                &task_id,
                &err_text,
                Some(status),
            )));
        }
    };

    #[cfg(feature = "commercial_plugins")]
    let plan = {
        let mut plan = plan;
        if let Some(route) = original_route.as_ref() { route.overlay_s1(&mut plan); }
        plan
    };
    #[cfg(feature = "commercial_plugins")]
    let (poll_channel, poll_resolved) = if plan.stage == 1 {
        (plan.poll.channel.as_ref(), plan.poll.resolved.as_ref())
    } else { (&channel, &resolved) };
    #[cfg(feature = "commercial_plugins")]
    let mut progress_proof = None;
    #[cfg(feature = "commercial_plugins")]
    let evidence_result = if let Some(saved) = saved_success {
        Ok(saved.into_poll_result())
    } else {
        super::poll_evidence::dispatch_poll(&state, &log, poll_channel, poll_resolved, &plan, "task_status", super::poll_evidence::PollRecovery::Disabled).await
    };
    #[cfg(feature = "commercial_plugins")]
    let poll_result = match evidence_result {
        Ok((output, evidence)) => {
            match evidence {
                Some(super::poll_evidence::PollEvidence::Settlement(proof)) => log.poll_evidence = Some(proof),
                Some(super::poll_evidence::PollEvidence::Progress(proof)) => progress_proof = Some(proof),
                None => {}
            }
            Ok(output)
        }
        Err(error) => Err(error),
    };
    #[cfg(not(feature = "commercial_plugins"))]
    let poll_result = run_upstream_poll(&state, &log, &channel, &resolved, &plan).await;
    let UpstreamPollOk {
        url,
        body: get_resp_str,
        resp_json,
        task_status,
    } = match poll_result {
        Ok(r) => r,
        Err(UpstreamPollFail::Retryable { status, message }) => {
            return Err(crate::relay::proxy::upstream_fail(status, &message, None, raw_path));
        }
        Err(UpstreamPollFail::SettlementPending { message }) => {
            return Err(AppError::Conflict(message));
        }
        Err(UpstreamPollFail::Settled { status, message }) => {
            let clean = crate::relay::proxy::replace_upstream_model_in_error(
                &message,
                &log.model,
                Some(&poll_model),
            );
            let body = crate::relay::response_formatter::format_async_task_failed(
                raw_path,
                proto_cat,
                &task_id,
                &clean,
                Some(status),
            );
            return Ok(json_poll_response(body));
        }
    };
    let crate::relay::cascade::CascadePollPlan {
        stage: cascade_stage,
        post_resp_json,
        poll,
    } = plan;
    crate::relay_debug!(
        "[TaskPoll] 日志ID={} 任务ID={} 阶段={} 状态={} URL={}",
        log.id,
        task_id,
        cascade_stage,
        task_status,
        url
    );
    #[cfg(feature = "commercial_plugins")]
    let s1_digest = if log.merchant_id != 0 && cascade_stage == 1 && task_status == "succeeded" {
        record_merchant_s1_observation(&state, &log, poll.task_id.as_ref(), &get_resp_str).await
    } else { None };
    let mut get_resp_str = get_resp_str;
    if crate::relay::forward::tag_is_video_accept(&log.plugin_tag) {
        crate::relay::response_formatter::force_json_task_id(&mut get_resp_str, &task_id);
    }

    // 组落库体基准：腾讯云转 OpenAI 规整化；若发起端点是官方路由且成功，提前转为官方响应体（前置于级联增强）
    let target_type = if cascade_stage == 1 { &poll.resolved.target_type } else { &resolved.target_type };
    let is_tencent = !get_resp_str.is_empty()
        && crate::relay::forward::is_tencent_target(target_type);
    let mut store_body = if is_tencent {
        crate::relay::response_formatter::format_openai(proto_cat, &get_resp_str, true, Some(&task_id))
    } else {
        get_resp_str.clone()
    };
    if crate::relay::forward::needs_official_client_wrap(raw_path, &resolved.target_type) {
        let bf = official_wrap_features(&log, &resp_json, &store_body);
        store_body = crate::relay::forward::wrap_official_client(
            raw_path,
            &store_body,
            &log.model,
            &log.request_content,
            &bf,
        );
    }

    // 异步产物终态（非级联 S2）：在 TOS 转存前校验产物域名白名单；开启重生成时无缝切渠或按失败全额退款
    if task_status == "succeeded" && cascade_stage != 2 {
        if let Some(res) = check_and_retry_async_asset_domain(
            &state,
            &log,
            &channel,
            &resolved,
            db_model.as_ref(),
            &resp_json,
        )
        .await
        {
            return Ok(json_poll_response(match res {
                Ok(()) => crate::relay::forward::route_accept_body(raw_path, &task_id, &log.model),
                Err((status, _)) => crate::relay::response_formatter::format_async_task_failed(
                    raw_path,
                    proto_cat,
                    &task_id,
                    crate::relay::ha::ASSET_DOMAIN_CLIENT_MSG,
                    Some(status),
                ),
            }));
        }
    }

    // 异步任务终态失败（非级联 S2）：驱动 HA 健康状态机，开启重提且存在健康备渠时无缝切渠原地重提
    if task_status == "failed"
        && cascade_stage != 2
        && try_retry_async_failed_task(
            &state,
            &log,
            &channel,
            &resolved,
            db_model.as_ref(),
            &resp_json,
            Some(token.high_availability),
        )
        .await
    {
        return Ok(json_poll_response(crate::relay::forward::route_accept_body(
            raw_path, &task_id, &log.model,
        )));
    }

    // S1 成功 → 提交 S2（若配置跳过 S2，则直接出片并按 res_mul 放大倍率结案）
    let is_skip_s2 = crate::relay::cascade::cascade_is_skip_s2(&log.plugin_tag);
    if cascade_stage == 1 && task_status == "succeeded" {
        #[cfg(feature = "commercial_plugins")]
        if s1_poll_only {
            mark_cascade_pricing_review(&state, &log).await;
            return Err(AppError::Conflict("底座已完成，等待恢复原级联转发规则".into()));
        }
        if !is_skip_s2 {
            #[cfg(feature = "commercial_plugins")]
            if log.merchant_id != 0 {
                super::poll_evidence::handoff_cascade_s1(&state, &log).await?;
            }
            let base_video_url = crate::relay::response_formatter::find_urls(&resp_json)
                .into_iter()
                .next()
                .unwrap_or_default();
            crate::relay::cascade::cascade_stage2_submit(
                &state,
                log.to_s2_submit_ctx(&channel, &base_video_url, &store_body, &resolved),
            );
            // 用刚拿到的已规整/官方格式轮询体（勿用瘦 POST ack）；前裁/提交在 cascade 后台
            let mut s1_raw = store_body.clone();
            crate::relay::response_formatter::force_json_task_id(&mut s1_raw, &task_id);
            return Ok(json_poll_response(crate::relay::cascade::cascade_s2_client_processing(
                raw_path,
                &log.category,
                &s1_raw,
                &task_id,
                &log.plugin_tag,
                &log.model,
            )));
        } else {
            #[cfg(feature = "commercial_plugins")]
            if log.merchant_id != 0 { super::poll_evidence::handoff_cascade_s1(&state, &log).await?; }
            #[cfg(feature = "commercial_plugins")]
            if !crate::relay::cascade::merchant_cascade_usage_scale_valid(&log.billing_features, &store_body, &log.plugin_tag, &log.request_content, &resolved) {
                return Err(AppError::Conflict("商户级联 Token 倍率无效，任务保留待核对".into()));
            }
            let Some(mul) = crate::relay::cascade::cascade_apply_s1_res_mul(&mut store_body, &log.plugin_tag, &log.request_content, &resolved, None, &log.billing_features).await else {
                return Err(AppError::Conflict("商户级联用量缩放失败，任务保留待核对".into()));
            };
            crate::relay_debug!("[Cascade S1 直出] id={} 倍率={:.2} 跳过S2直接出片", task_id, mul);
        }
    }

    if resolved.is_cascade && cascade_stage == 1 {
        crate::relay::response_formatter::force_json_task_id(&mut store_body, &task_id);
    } else if !resolved.is_cascade && !log.model.is_empty() {
        crate::relay::response_formatter::json_root_set(
            &mut store_body,
            "model",
            &serde_json::json!(log.model).to_string(),
        );
    }

    let mut s1_raw = if cascade_stage == 2 {
        crate::relay::cascade::cascade_s1_raw_from_log(&log.response_content).to_string()
    } else {
        String::new()
    };
    // S2 成功：后裁/抽帧；未就绪或忙则回处理中，避免重复处理
    let mut _s2_guard = None;
    if cascade_stage == 2 && task_status == "succeeded" {
        #[cfg(feature = "commercial_plugins")]
        if !crate::relay::cascade::merchant_cascade_usage_scale_valid(&log.billing_features, &s1_raw, &log.plugin_tag, &log.request_content, &resolved) {
            return Err(AppError::Conflict("商户级联 Token 倍率无效，任务保留待核对".into()));
        }
        _s2_guard = crate::relay::cascade::cascade_on_s2_succeeded(
            &state,
            log.id,
            &poll,
            &mut s1_raw,
            &mut store_body,
            &log.plugin_tag,
            &log.request_content,
            &log.billing_features,
            log.merchant_id,
            &log.user_id,
            &log.task_id,
            &log.post_response,
            &log.response_content,
        )
        .await;
        if _s2_guard.is_none() {
            return Ok(json_poll_response(crate::relay::cascade::cascade_s2_client_processing(
                raw_path,
                &log.category,
                &s1_raw,
                &task_id,
                &log.plugin_tag,
                &log.model,
            )));
        }
    }
    // TOS：成功且非级联 S1（若跳过 S2 则 S1 即终态）。Comfy 渠道 TOS 已在 poll_video 落桶，此处跳过避免二次 persist
    if task_status == "succeeded"
        && (cascade_stage != 1 || is_skip_s2)
        && target_type != "comfyui"
    {
        let user_rf = crate::relay::tos_persist::response_format_from_request(&log.request_content);
        store_body = crate::relay::tos_persist::persist_for_channel(
            &state,
            &channel,
            &store_body,
            proto_cat,
            user_rf.as_deref(),
        )
        .await;
    }
    if cascade_stage == 2 && task_status == "succeeded" {
        // S2 成功叠 S1+S2 落库
        store_body = crate::relay::cascade::cascade_combine_stages(&s1_raw, &store_body);
    }
    match task_status.as_str() {
        "succeeded" => {
            // 结算 CAS 同写终态 body，避免倍率 usage 被未结案重试再乘、或被 pending 覆盖
            #[cfg(feature = "commercial_plugins")]
            if log.merchant_id != 0 && cascade_stage == 1 && is_skip_s2 {
                let allowed = match s1_digest.as_deref() {
                    Some(digest) => crate::relay::task::merchant_skip_s2_observation_allows_settle(&state, &log, digest).await,
                    None => true,
                };
                if !allowed {
                    return Err(AppError::Conflict("商户级联转换前观察与本次响应不一致，请等待核对".into()));
                }
            }
            #[cfg(feature = "commercial_plugins")]
            if let Some(proof) = log.poll_evidence.as_mut() {
                proof.bind_inputs(&store_body, &resp_json).map_err(|_| AppError::Conflict("商户结算输入来源无法确认".into()))?;
            }
            let committed = settle_success(
                &state,
                &log,
                &store_body,
                &resp_json,
                &url,
                &channel,
                cascade_stage,
                db_model.as_ref(),
                &resolved.res_mul,
                #[cfg(feature = "commercial_plugins")]
                s1_digest.as_deref(),
                #[cfg(not(feature = "commercial_plugins"))]
                None,
            )
            .await;
            if log.merchant_id != 0 {
                #[cfg(feature = "commercial_plugins")]
                let delivery_pending_usage = log.poll_evidence.as_ref().is_some_and(|proof| proof.delivery_pending_usage());
                #[cfg(not(feature = "commercial_plugins"))]
                let delivery_pending_usage = false;
                if !committed && !delivery_pending_usage {
                    return Err(AppError::Conflict("商户任务结算未提交，请稍后重试".into()));
                }
                if committed { crate::relay::cascade::cascade_scrub_and_update_log_tag(&state, log.id, &log.plugin_tag).await; }
            }
            #[cfg(feature = "commercial_plugins")]
            if !committed { ensure_unambiguous_task_owner(&state, &log).await?; }
            if log.merchant_id == 0 { crate::relay::cascade::cascade_scrub_and_update_log_tag(&state, log.id, &log.plugin_tag).await; }
            crate::services::notification::spawn_low_balance_check_throttled(
                &state,
                &token.user_id,
            );
            crate::relay_debug!(
                "[TaskBilling] log_id={} 模型={} 阶段={} url={}",
                log.id,
                log.model,
                cascade_stage,
                url
            );
        }
        "failed" => {
            let err_text = crate::relay::proxy::extract_error_message(&store_body);
            if cascade_stage == 2 && log.merchant_id == 0 {
                crate::relay::cascade::cascade_persist_s2_fail(
                    &state,
                    log.id,
                    &post_resp_json,
                    &s1_raw,
                    &store_body,
                    &err_text,
                    "Cascade S2",
                )
                .await;
            } else {
                persist_open_poll_response(&state, log.id, &store_body, Some(&err_text)).await;
            }
            let status_code = crate::relay::proxy::infer_error_status_code_from_str(&store_body);
            log.status_code = status_code as i64;
            let committed = settle_failure(
                &state,
                log.id,
                &err_text,
                status_code,
                cascade_stage,
                Some(log.to_failure_meta()),
            )
            .await;
            if log.merchant_id != 0 && !committed {
                return Err(AppError::Conflict("商户任务退款未提交，请稍后重试".into()));
            }
            #[cfg(feature = "commercial_plugins")]
            if !committed { ensure_unambiguous_task_owner(&state, &log).await?; }
            if committed || log.merchant_id == 0 { crate::relay::cascade::cascade_scrub_and_update_log_tag(&state, log.id, &log.plugin_tag).await; }
            crate::relay_debug!(
                "[TaskRefund] log_id={} 模型={} 阶段={} url={} code={}",
                log.id,
                log.model,
                cascade_stage,
                url,
                status_code
            );
        }
        _ => {
            persist_open_poll_progress(
                &state,
                &log,
                cascade_stage,
                &s1_raw,
                &store_body,
                #[cfg(feature = "commercial_plugins")]
                progress_proof,
            )
            .await.map_err(|_| AppError::Conflict("商户轮询进度凭证未提交，请稍后核对".into()))?;
            if log.merchant_id > 0 && cascade_stage == 2 && matches!(task_status.as_str(), "pending" | "in_progress") {
                crate::relay::cascade::cascade_maybe_resubmit_s2(&state, &log, &channel, &resolved, &post_resp_json, false);
            }
        }
    }

    // 对外：S2 成功叠 URL / 失败 failed / 进行中处理中；其余腾讯或 apply_format
    let log_status = u16::try_from(log.status_code).ok();
    let mut out = match (cascade_stage, task_status.as_str()) {
        (2, "succeeded") => crate::relay::cascade::cascade_format_completed_resp(
            raw_path,
            &log.category,
            &store_body,
            &log.plugin_tag,
            &task_id,
            &log.model,
            &crate::relay::proxy::extract_error_message(&store_body),
            log_status,
        ),
        (2, "failed") => crate::relay::response_formatter::format_async_task_failed(
            raw_path,
            &log.category,
            &task_id,
            &crate::relay::proxy::extract_error_message(&store_body),
            log_status,
        ),
        (2, _) => crate::relay::cascade::cascade_s2_client_processing(
            raw_path,
            &log.category,
            &s1_raw,
            &task_id,
            &log.plugin_tag,
            &log.model,
        ),
        // live 结案失败也须 status:failed（与缓存路径一致）
        (_, "failed") => {
            let formatted = if is_tencent {
                store_body
            } else {
                crate::relay::response_formatter::apply_format(
                    raw_path,
                    proto_cat,
                    &store_body,
                    true,
                    Some(&task_id),
                )
            };
            ensure_client_async_failed(
                raw_path,
                proto_cat,
                &task_id,
                &formatted,
                &formatted,
                log_status,
            )
        }
        (1, _) => crate::relay::cascade::cascade_s2_client_processing(
            raw_path,
            proto_cat,
            &store_body,
            &task_id,
            &log.plugin_tag,
            &log.model,
        ),
        _ if is_tencent => store_body,
        _ => crate::relay::response_formatter::apply_format(
            raw_path,
            proto_cat,
            &store_body,
            true,
            Some(&task_id),
        ),
    };
    // 仅图片双向对齐（视频只返 URL，跳过大 JSON）
    if proto_cat.contains("图片") {
        let rf = crate::relay::tos_persist::response_format_from_request(&log.request_content);
        out = crate::relay::tos_persist::align_response_format(&out, rf.as_deref()).await;
    }
    // 级联对外统一 cgt，防上游 poll 体 id 泄漏
    if resolved.is_cascade {
        crate::relay::response_formatter::force_json_task_id(&mut out, &task_id);
    }
    if task_status == "failed" {
        out = crate::relay::proxy::replace_upstream_model_in_error(&out, &log.model, Some(&poll_model));
    }
    // S2 终态：转发客户端 callback
    if cascade_stage == 2 && (task_status == "succeeded" || task_status == "failed") {
        crate::relay::vendor_callback::forward_official_to_client(&log.plugin_tag, &out).await;
    }
    let out = crate::relay::forward::enrich_client_poll(target_type, &out, log.to_poll_ctx(raw_path));
    #[cfg(feature = "commercial_plugins")]
    let out = if log.poll_evidence.as_ref().is_some_and(|proof| proof.delivery_pending_usage()) {
        // Generation succeeded; money remains frozen under the durable success
        // claim. Do not expose a fabricated zero usage as a settled free task.
        let mut response: serde_json::Value = serde_json::from_str(&out)
            .map_err(|_| AppError::Conflict("任务结果格式无效，保留冻结待核对".into()))?;
        response.as_object_mut().ok_or_else(|| AppError::Conflict("任务结果格式无效，保留冻结待核对".into()))?.remove("usage");
        response["billing_status"] = serde_json::json!("pending_review");
        response.to_string()
    } else { out };
    state
        .download_signer
        .record_urls_from_text(&token.user_id, &out);
    Ok(json_poll_response(out))
}
