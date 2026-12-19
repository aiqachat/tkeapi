/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: POST /v1/3d/generations（3D 生成独立入口，同步支持火山原生入口多模态分发）
//! - 复用黄金 8 步、HA 外环、连接保护提交、快返 ACK、厂商回调代理与单次固定预扣冻结；
//! - 与视频业务（样片二阶段、级联超分、按秒预扣、ComfyUI/MediaKit）彻底物理隔离。

use super::{
    domain_pool, forward, ha, proxy, response_formatter, router, upstream_headers, usage_extractor,
    vendor_callback,
};
use crate::models::{ApiToken, Model};
use crate::{
    error::{AppError, AppResult},
    AppState,
};
use axum::{
    extract::{Extension, OriginalUri, State},
    response::Response,
    Json,
};
use std::sync::Arc;

const CATEGORY: &str = "3D";

#[inline]
fn build_plugin_tag(
    client_task_id: &str,
    client_cb: Option<&str>,
    headers: &axum::http::HeaderMap,
) -> Option<String> {
    (!client_task_id.is_empty() || client_cb.is_some()).then(|| {
        let mut tag = serde_json::json!({});
        if !client_task_id.is_empty() {
            tag["la"] = serde_json::json!(1);
        }
        if let Some(u) = client_cb {
            vendor_callback::stash_cb_in_plugin_tag(&mut tag, u, headers);
        }
        tag.to_string()
    })
}

#[inline]
fn build_freeze_detail(
    pre_deduction: f64,
    currency_unit: &str,
    mapping_detail: Option<&str>,
) -> String {
    let mut detail = if pre_deduction > 0.0 {
        format!(
            "异步任务预扣费冻结 | 冻结: {}{}",
            crate::money::format_clean_money(pre_deduction),
            currency_unit
        )
    } else {
        "异步任务处理中(冻结)".to_string()
    };
    if let Some(extra) = mapping_detail {
        detail.push_str(" | ");
        detail.push_str(extra);
    }
    detail
}

/// POST /v1/3d/generations — Submit a 3D generation task
pub async fn threed_generations(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Response> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let guard = state.relay_drain.enter();
    let job = upstream_headers::propagate_request_log_id(async move {
        let _guard = guard;
        threed_generations_job(state, token, uri, headers, body, tx).await;
    });
    #[cfg(feature = "commercial_plugins")]
    tokio::spawn(crate::api::plugins::error_mapping::propagate_relay_error_scope(job));
    #[cfg(not(feature = "commercial_plugins"))]
    tokio::spawn(job);
    match rx.await {
        Ok(r) => r,
        Err(_) => Err(AppError::Internal("3D 任务受理中断".into())),
    }
}

async fn threed_generations_job(
    state: Arc<AppState>,
    token: ApiToken,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    body: serde_json::Value,
    ack_tx: tokio::sync::oneshot::Sender<AppResult<Response>>,
) {
    let mut ack_tx = Some(ack_tx);
    macro_rules! bail {
        ($e:expr) => {{
            if let Some(tx) = ack_tx.take() {
                let _ = tx.send(Err($e));
            }
            return;
        }};
    }

    let req_start = std::time::Instant::now();
    let log_id = upstream_headers::resolve_request_log_id_with_headers(&headers, Some(CATEGORY));
    let raw_path = uri.path();
    let request_content_str =
        proxy::sanitize_base64(&serde_json::to_string(&body).unwrap_or_default());

    let Some(model_owned) = body["model"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        bail!(AppError::BadRequest(
            "Missing required parameter: model".to_string()
        ));
    };
    let model = model_owned.as_str();

    // 1. Token 模型权限校验与用户上下文（渠道选择前快速拦截）
    if let Err(e) =
        proxy::check_model_permission(&state, &token, model, raw_path, Some(CATEGORY)).await
    {
        bail!(e);
    }
    let ctx = match proxy::get_user_context(&state, &token.user_id, token.team_id).await {
        Ok(v) => v,
        Err(e) => bail!(e),
    };

    // 循环外一次性提取基础请求特征，供映射、结算与日志复用
    let base_req_features = usage_extractor::extract_request_features(&body);
    let mut client_task_id = String::new();
    let mut db_model: Option<Model> = None;
    let (mut billing_rule_cache, mut access_cache) = (None, None);
    let mut ha = ha::HaAttempt::begin(&state, token.high_availability, req_start).await;

    while ha.cont() {
        let attempt_start = std::time::Instant::now();

        // 2. 渠道选择（pre_cost_mul 保持默认 1.0，单次固定预扣）
        let mut ha_pool = ha.init_pool();
        let channel = match proxy::select_channel_with_db(
            &state,
            &token,
            model,
            &ctx,
            raw_path,
            db_model.as_ref(),
            &ha.exclude_aids,
            !ha.had_upstream,
            Some(CATEGORY),
            &mut ha_pool,
        )
        .await
        {
            Ok(c) => {
                ha.note_pool(ha_pool);
                ha.on_channel(&c);
                c
            }
            Err(e) => {
                ha.note_pool(ha_pool);
                ha.on_select_err(e);
                break;
            }
        };

        // 3. 准入与单次预扣额校验（首轮回填 db_model，后续切渠 0 查库）
        let (pre_deduction, resolved_cat) = match proxy::check_access_with_model(
            &state,
            &token,
            model,
            &ctx,
            Some(CATEGORY),
            &channel,
            db_model.as_ref(),
            &mut access_cache,
            &mut billing_rule_cache,
        )
        .await
        {
            Ok((pre, m, cat)) => {
                if db_model.is_none() {
                    db_model = m;
                }
                (pre, cat)
            }
            Err(e) => {
                ha.on_access_err(e);
                break;
            }
        };

        // 4. 转发规则与请求体转换
        let mut resolved = match forward::resolve_or_infer_forward(
            &state,
            &token,
            &channel,
            model,
            &resolved_cat,
            raw_path,
            raw_path,
            db_model.as_ref(),
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                ha.on_access_err(e);
                break;
            }
        };
        forward::apply_channel_provider(&mut resolved, &channel);

        let (mut final_resolved_model, mut mapping_source) = router::resolve_model_with_features(
            &channel,
            model,
            db_model.as_ref(),
            &base_req_features,
        );
        let db_rule =
            proxy::get_model_billing_rule(&state, db_model.as_ref(), &mut billing_rule_cache)
                .await
                .cloned();
        let mut upstream_body = forward::transform_request_body(
            &resolved,
            &final_resolved_model,
            &body,
            &resolved_cat,
            db_rule.as_ref(),
            Some(&state.http_client),
        )
        .await;
        router::align_sent_model(
            &channel,
            model,
            db_model.as_ref(),
            &base_req_features,
            &mut upstream_body,
            &mut final_resolved_model,
            &mut mapping_source,
        );

        let preferred_base =
            domain_pool::preferred_base_url(&channel.base_url, &channel.backup_base_urls);
        let url = forward::build_upstream_url(
            &preferred_base,
            &resolved,
            &final_resolved_model,
            &channel.api_key,
        );
        let ep = format!(
            "{}|{}",
            raw_path,
            resolved
                .upstream_path
                .replace("${model}", &final_resolved_model)
        );
        if client_task_id.is_empty() && resolved.fast_response {
            client_task_id = response_formatter::new_task_id_for_target(&resolved.target_type);
        }
        let client_cb = vendor_callback::extract_client_callback_url(&body);
        let plugin_tag = build_plugin_tag(&client_task_id, client_cb.as_deref(), &headers);

        // 5. 【一条日志原则】挂起流水落库
        if ha.pending_log_id.is_none() {
            match proxy::record_pending_log(proxy::PendingLog {
                state: &state,
                token: &token,
                model,
                endpoint: &ep,
                is_stream: 0,
                request_content: Some(&request_content_str),
                upstream_url: Some(&url),
                channel: &channel,
                plugin_tag: plugin_tag.as_deref(),
                category: Some(resolved_cat.as_str()),
                db_model: db_model.as_ref(),
                billing_rule: db_rule.as_ref(),
                forward_eid: Some(&resolved.eid),
                requested_log_id: Some(&log_id),
                task_id: Some(&client_task_id),
                inflight_seq: proxy::take_inflight_seq(&mut access_cache),
            })
            .await
            {
                Ok(id) => ha.set_pending(Some(id)),
                Err(e) => {
                    ha.on_access_err(e);
                    break;
                }
            }
        } else if let Some(id) = ha.pending_log_id {
            if let Err(e) =
                proxy::sync_fallback_pending_holds(&state, &token, id, &channel, &mut access_cache)
                    .await
            {
                ha.on_access_err(e);
                break;
            }
        }

        if let (Some(_), Some(pk)) = (&client_cb, ha.pending_log_id) {
            let sys = vendor_callback::system_callback_url(
                pk,
                Some(&headers),
                None,
                &state.config.jwt_secret,
            );
            vendor_callback::rewrite_upstream_callback(&mut upstream_body, &sys);
        }
        let upstream_body_str = proxy::sanitize_base64(&upstream_body.to_string());

        // 6. 行锁预扣费（单次固定预扣额；必须在快返 ACK 之前完成）
        let (pre_deduct_gift, pre_deduction) = match proxy::pre_deduct_or_intercept(
            &state,
            &token,
            &channel,
            model,
            pre_deduction,
            &ep,
            req_start,
            0,
            &request_content_str,
            &upstream_body_str,
            None,
            ha.pending_log_id,
            db_model.as_ref(),
            Some(resolved_cat.as_str()),
            ctx.merchant_id,
        )
        .await
        {
            Ok(frozen) => frozen,
            Err(e) => {
                if ha.retry_channel_quota(&channel, &e) {
                    continue;
                }
                ha.on_access_err(e);
                break;
            }
        };

        if resolved.fast_response && ha.pending_log_id.is_some() && ctx.merchant_id == 0 {
            if let Some(tx) = ack_tx.take() {
                let ack_body = forward::route_accept_body(raw_path, &client_task_id, model);
                let ack = upstream_headers::with_request_id(
                    axum::response::Response::builder()
                        .status(200)
                        .header("Content-Type", "application/json")
                        .body(axum::body::Body::from(ack_body))
                        .unwrap(),
                    &log_id,
                );
                let _ = tx.send(Ok(ack));
            }
        }

        // 7. 【连接保护】上游请求 + 冻结记账（按状态组/路由组/负载组紧凑 Move）
        let (pending_log_id, timeout_ctx, fail_buf, merchant_id) =
            (ha.pending_log_id, ha.timeout_ctx(), ha.buf(), ctx.merchant_id);
        let mapping_detail =
            mapping_source.map(|src| format!("{}: {} ➞ {}", src, model, final_resolved_model));
        let result_rx = super::spawn_protected(&state, &ha, {
            let (state, token, mut channel, dm, time_multiplier) = (
                state.clone(),
                token.clone(),
                channel.clone(),
                db_model.clone(),
                db_rule.as_ref().map(|r| r.applied_multiplier),
            );
            let (ep, raw_path, resolved_cat, model, final_resolved_model, resolved) = (
                ep.clone(),
                raw_path.to_string(),
                resolved_cat.clone(),
                model.to_string(),
                final_resolved_model,
                resolved,
            );
            let (
                request_content_str,
                upstream_body_str,
                mut plugin_tag,
                client_task_id,
                req_features,
            ) = (
                request_content_str.clone(),
                upstream_body_str,
                plugin_tag,
                client_task_id.clone(),
                base_req_features.clone(),
            );
            async move {
                let body_bytes = forward::prepare_request_auth_bytes(
                    &resolved,
                    &channel.api_key,
                    &mut upstream_body,
                );
                drop(upstream_body);
                let ms = || attempt_start.elapsed().as_millis() as u32;

                let (mut response_content_str, upstream_hdrs, upstream_tid, hit_base) =
                    match domain_pool::send_ha(
                        &channel,
                        timeout_ctx,
                        false,
                        merchant_id,
                        &fail_buf,
                        |base_url| {
                            let req_url = forward::build_upstream_url(
                                base_url,
                                &resolved,
                                &final_resolved_model,
                                &channel.api_key,
                            );
                            let b =
                                super::outbound_request(&channel, reqwest::Method::POST, &req_url)
                                    .header("Content-Type", "application/json");
                            let b = forward::apply_request_auth_bytes(
                                b,
                                &resolved,
                                &channel.api_key,
                                body_bytes.clone(),
                                base_url,
                            );
                            (
                                req_url,
                                crate::services::http_client::with_timeout(
                                    b,
                                    timeout_ctx.resolve(),
                                ),
                            )
                        },
                    )
                    .await
                    {
                        Err(err_msg) => {
                            return Err(ha::HaAttempt::park(
                                &fail_buf,
                                ha::FailBill::transport(
                                    ms(),
                                    err_msg,
                                    &request_content_str,
                                    upstream_body_str,
                                )
                                .pre(pre_deduction, pre_deduct_gift),
                                None,
                            ));
                        }
                        Ok((hit_base, _, resp)) => {
                            let status = resp.status().as_u16();
                            let upstream_hdrs = resp.headers().clone();
                            if !resp.status().is_success() {
                                let err = resp.text().await.unwrap_or_default();
                                return Err(ha::HaAttempt::park(
                                    &fail_buf,
                                    ha::FailBill::http(
                                        ms(),
                                        status,
                                        err,
                                        &request_content_str,
                                        upstream_body_str,
                                    )
                                    .pre(pre_deduction, pre_deduct_gift),
                                    Some(upstream_hdrs),
                                ));
                            }
                            let data = resp.bytes().await.unwrap_or_default();
                            let raw_str = String::from_utf8_lossy(&data).to_string();
                            let (body_str, mut post_err) = forward::check_upstream_post_error(
                                &raw_str,
                                resolved_cat.as_str(),
                                response_formatter::is_openai_compatible_path(&raw_path),
                            );
                            let mut tid = String::new();
                            if post_err.is_none() && !client_task_id.is_empty() {
                                if let Ok(v) = serde_json::from_str(&body_str) {
                                    tid = response_formatter::extract_async_task_id(&v);
                                }
                                if tid.is_empty() {
                                    post_err = Some(body_str.clone());
                                }
                            }
                            if let Some(err_response) = post_err {
                                return Err(ha::HaAttempt::park(
                                    &fail_buf,
                                    ha::FailBill::biz(
                                        ms(),
                                        body_str,
                                        err_response,
                                        request_content_str.clone(),
                                        upstream_body_str,
                                    )
                                    .detail("请求失败")
                                    .pre(pre_deduction, pre_deduct_gift),
                                    Some(upstream_hdrs),
                                ));
                            }
                            (body_str, upstream_hdrs, tid, hit_base)
                        }
                    };

                channel.base_url = hit_base;
                let latency_ms = req_start.elapsed().as_millis() as u32;
                let currency_unit = if pre_deduction > 0.0 {
                    crate::api::settings::get_currency_settings(&state)
                        .await
                        .currency_unit
                } else {
                    String::new()
                };
                let billing_detail =
                    build_freeze_detail(pre_deduction, &currency_unit, mapping_detail.as_deref());
                if !client_task_id.is_empty() && !upstream_tid.is_empty() {
                    forward::remember_upstream_task(&mut plugin_tag, &upstream_tid);
                    response_formatter::json_replace_str(
                        &mut response_content_str,
                        &upstream_tid,
                        &client_task_id,
                    );
                }
                let mut final_response_str = response_formatter::apply_format(
                    &raw_path,
                    &resolved_cat,
                    &response_content_str,
                    false,
                    None,
                );
                if let Ok(m) = serde_json::to_string(&model) {
                    response_formatter::json_root_set(&mut final_response_str, "model", &m);
                }

                let committed = proxy::record_recoverable_async_bill(
                    proxy::BillRecord {
                        ctx: ha::HaBillCtx::new(&state, &token, &model, &ep)
                            .category(resolved_cat.as_str())
                            .db(dm.as_ref())
                            .forward_eid(&resolved.eid),
                        channel: &channel,
                        log_id: pending_log_id,
                        usage: Default::default(),
                        cost: pre_deduction,
                        pre_deducted: pre_deduction,
                        pre_deduct_gift,
                        latency_ms,
                        is_stream: 0,
                        status_code: 200,
                        error_msg: None,
                        request: Some(request_content_str),
                        response: Some(final_response_str.clone()),
                        upstream_req: Some(upstream_body_str),
                        detail: Some(billing_detail),
                        features: Some(req_features),
                        time_multiplier,
                        db_rule: None,
                        plugin_tag: plugin_tag.as_deref(),
                        upstream_request_id: upstream_headers::extract_upstream_request_id(
                            &upstream_hdrs,
                        ),
                    },
                    merchant_id,
                    &resolved,
                    &final_resolved_model,
                )
                .await;
                if merchant_id != 0 && !committed {
                    return Ok(super::ProtectOut::Review(
                        super::merchant_settlement_review_response(),
                    ));
                }

                Ok(super::ProtectOut::Raw(super::UpstreamRaw::new(
                    upstream_hdrs,
                    final_response_str,
                )))
            }
        });

        let bill_ctx = ha::HaBillCtx::new(&state, &token, model, &ep)
            .category(resolved_cat.as_str())
            .db(db_model.as_ref());
        match super::join_protected(&mut ha, result_rx, &bill_ctx, &channel, Some(&url)).await {
            super::ProtectJoin::Ok(super::ProtectOut::Raw(raw)) => {
                ha.ok(
                    &state,
                    &channel,
                    &url,
                    attempt_start.elapsed().as_millis() as u32,
                )
                .await;
                if let Some(tx) = ack_tx.take() {
                    let _ = tx.send(Ok(upstream_headers::with_request_id(
                        upstream_headers::json_with_upstream_headers(&raw.headers, raw.body),
                        &log_id,
                    )));
                }
                return;
            }
            super::ProtectJoin::Ok(super::ProtectOut::Review(resp)) => {
                if ctx.merchant_id != 0 {
                    super::mark_merchant_submission_uncertain(
                        &state,
                        pending_log_id,
                        ctx.merchant_id,
                        crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON,
                    )
                    .await;
                }
                ha.retain_pending_for_review();
                ha.save(&state).await;
                if let Some(tx) = ack_tx.take() {
                    let _ = tx.send(Ok(upstream_headers::with_request_id(resp, &log_id)));
                }
                return;
            }
            super::ProtectJoin::Ok(super::ProtectOut::Live(resp)) => {
                if let Some(tx) = ack_tx.take() {
                    let _ = tx.send(Ok(upstream_headers::with_request_id(resp, &log_id)));
                }
                return;
            }
            super::ProtectJoin::Retry => {
                ha.bump();
                continue;
            }
            super::ProtectJoin::Terminated if ctx.merchant_id != 0 => {
                ha.retain_pending_for_review();
                super::mark_merchant_submission_uncertain(
                    &state,
                    pending_log_id,
                    ctx.merchant_id,
                    "请求处理异常终止，请核对上游后处理",
                )
                .await;
                if let Some(id) = pending_log_id {
                    state.in_flight_logs.remove(&id);
                }
                ha.save(&state).await;
                if let Some(tx) = ack_tx.take() {
                    let _ = tx.send(Ok(upstream_headers::with_request_id(
                        super::merchant_settlement_review_response(),
                        &log_id,
                    )));
                }
                return;
            }
            super::ProtectJoin::Stop | super::ProtectJoin::Terminated => break,
        }
    }

    let err = ha
        .finish(
            &ha::HaBillCtx::new(&state, &token, model, raw_path)
                .category(CATEGORY)
                .db(db_model.as_ref()),
        )
        .await;
    if let Some(tx) = ack_tx.take() {
        let _ = tx.send(Err(err));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_freeze_detail_omits_per_second_label() {
        let paid = build_freeze_detail(2.4, "¥", Some("映射: a ➞ b"));
        assert_eq!(paid, "异步任务预扣费冻结 | 冻结: 2.4¥ | 映射: a ➞ b");
        assert!(!paid.contains("按秒"));

        let free = build_freeze_detail(0.0, "¥", None);
        assert_eq!(free, "异步任务处理中(冻结)");
    }

    #[test]
    fn build_plugin_tag_tracks_fast_response_and_callback() {
        let headers = axum::http::HeaderMap::new();
        assert!(build_plugin_tag("", None, &headers).is_none());

        let tag: serde_json::Value = serde_json::from_str(
            &build_plugin_tag("cgt-123", Some("https://client.example/cb"), &headers).unwrap(),
        )
        .unwrap();
        assert_eq!(tag["la"], 1);
        assert_eq!(tag["cb"], "https://client.example/cb");
    }
}
