/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: 通用透传处理器
//! 处理 Embedding（向量）和 Rerank（排序）模型请求。
//! 请求体直接透传，仅替换 model 字段；响应直接返回上游 JSON。
//! 遵循与 audio.rs 一致的 7 步流水线模式。

use super::{forward, proxy, router, upstream_headers, usage_extractor};
use crate::models::ApiToken;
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

// ── 类别推断 ────────────────────────────────────────────────────

/// 本 handler 仅服务向量/排序两类
fn infer_category(path: &str) -> &'static str {
    if path.contains("rerank") {
        "排序"
    } else {
        "向量"
    }
}

fn generic_null_usage_can_be_omitted(response: &serde_json::Value, category: &str) -> bool {
    use serde_json::Value;
    if !response.get("usage").is_some_and(Value::is_null) {
        return false;
    }
    let results = if category == "排序" {
        response.get("results").or_else(|| response.pointer("/output/results"))
    } else {
        response.get("data")
    };
    results.and_then(Value::as_array).is_some_and(|items| !items.is_empty() && items.iter().all(|item| {
        if category == "排序" {
            item.get("index").and_then(Value::as_u64).is_some()
                && item.get("relevance_score").and_then(Value::as_f64).is_some_and(f64::is_finite)
        } else {
            item.get("embedding").is_some_and(|embedding| {
                embedding.as_array().is_some_and(|values| !values.is_empty()
                    && values.iter().all(|value| value.as_f64().is_some_and(f64::is_finite)))
                    || embedding.as_str().is_some_and(|base64| !base64.trim().is_empty())
            })
        }
    }))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_zero_usage_requires_review(features: &usage_extractor::ExtractedFeatures) -> bool {
    features.merchant_settlement_price.as_ref().and_then(|price| price.rule_snapshot.as_ref())
        .and_then(|snapshot| snapshot.pointer("/rule/billing_type")).and_then(|value| value.as_str())
        .is_none_or(|billing_type| billing_type == "tokens")
}

// ── 主处理函数 ──────────────────────────────────────────────────

/// 通用透传处理器 — Embedding / Rerank
pub async fn generic_relay(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Response> {
    let req_start = std::time::Instant::now();
    let raw_path = uri.path();
    let entry_path = raw_path.to_string();
    let category = infer_category(raw_path);
    let log_id = upstream_headers::resolve_request_log_id(Some(category));
    let request_content_str =
        proxy::sanitize_base64(&serde_json::to_string(&body).unwrap_or_default());

    let model = body["model"]
        .as_str()
        .ok_or_else(|| AppError::BadRequest("Missing required parameter: model".to_string()))?;

    // ── 1. Token 模型权限校验（渠道选择前快速拦截） ──
    proxy::check_model_permission(&state, &token, model, &entry_path, Some(category)).await?;

    // ── 2. 用户上下文 ──
    let ctx = proxy::get_user_context(&state, &token.user_id, token.team_id).await?;
    proxy::require_merchant_pricing(&ctx)?;

    // ── 3. 渠道选择 + HA failover ──
    let mut ha = crate::relay::ha::HaAttempt::begin(&state, token.high_availability, req_start).await;
    let mut billing_rule_cache = None;
    let mut access_cache = None;
    let mut db_model: Option<crate::models::Model> = None;

    while ha.cont() {
        let attempt_start = std::time::Instant::now();
        let mut ha_pool = ha.init_pool();
        let channel = match proxy::select_channel_with_db(
            &state,
            &token,
            model,
            &ctx,
            &entry_path,
            db_model.as_ref(),
            &ha.exclude_aids,
            !ha.had_upstream,
            Some(category),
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

        // ── 4. 预扣费检查 ──
        let (pre_deduction, resolved_cat) = match proxy::check_access_with_model(
            &state,
            &token,
            model,
            &ctx,
            Some(category),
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
                if ha.retry_channel_quota(&channel, &e) {
                    continue;
                }
                ha.on_access_err(e);
                break;
            }
        };

        // ── 5. 转发规则解析 ──
        let resolved = match forward::resolve_or_infer_forward(
            &state,
            &token,
            &channel,
            model,
            &resolved_cat,
            &entry_path,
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
        if let Err(e) = resolved.check_merchant_access(&channel, ctx.merchant_id) {
            ha.on_access_err(e);
            break;
        }

        // 模型映射：向量/排序无分辨率档，跳过 body 解析
        let (final_resolved_model, mapping_source) =
            router::resolve_model(&channel, model, db_model.as_ref(), None);

        // 查询计费规则（同 billing_rule_id 复用，供计费阶段使用）
        let mut db_rule =
            proxy::get_model_billing_rule(&state, db_model.as_ref(), &mut billing_rule_cache)
                .await
                .cloned();

        // ── 6. 请求体透传（仅替换 model 字段） ──
        let mut upstream_body = body.clone();
        upstream_body["model"] = serde_json::json!(&final_resolved_model);

        let preferred_base =
            super::domain_pool::preferred_base_url(&channel.base_url, &channel.backup_base_urls);
        let url = forward::build_upstream_url(
            &preferred_base,
            &resolved,
            &final_resolved_model,
            &channel.api_key,
        );

        // 【一条日志原则】请求前预记录日志
        let ep = format!(
            "{}|{}",
            raw_path,
            resolved
                .upstream_path
                .replace("${model}", &final_resolved_model)
        );

        let masked_url = forward::mask_key_in_string(&url, &channel.api_key);
        crate::relay_debug!(
            "[Generic] 模型={} 类别={} 目标类型={} URL={}",
            model,
            category,
            resolved.target_type,
            masked_url
        );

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
                    plugin_tag: None,
                    category: Some(resolved_cat.as_str()),
                    db_model: db_model.as_ref(),
                    billing_rule: db_rule.as_ref(),
                    forward_eid: Some(&resolved.eid),
                    requested_log_id: Some(&log_id),
                    task_id: None,
                    inflight_seq: proxy::take_inflight_seq(&mut access_cache),
                })
                .await {
                Ok(id) => ha.set_pending(Some(id)),
                Err(e) => { ha.on_access_err(e); break; }
            }
        } else if let Some(id) = ha.pending_log_id {
            if let Err(e) = proxy::sync_fallback_pending_holds(&state, &token, id, &channel, &mut access_cache).await {
                ha.on_access_err(e);
                break;
            }
        }

        // 【连接保护】上游请求+预扣+落库放独立 task，客户端断开后仍能完成
        let pending_log_id = ha.pending_log_id;
        let timeout_ctx = ha.timeout_ctx();
        let fail_buf = ha.buf();

        let result_rx = super::spawn_protected(&state, &ha, {
            let (state, token, mut channel, ctx) = (state.clone(), token.clone(), channel.clone(), ctx.clone());
            let (model, ep) = (model.to_string(), ep.clone());
            let (request_content_str, db_model, resolved_cat) = (request_content_str.clone(), db_model.clone(), resolved_cat.clone());
            async move {
                // 先执行资金锁校验与预扣冻结（防并发透支），失败分支通过 FailBill 挂载预扣额自动退还
                let upstream_body_str = proxy::sanitize_base64(&upstream_body.to_string());
                let (pre_deduct_gift, pre_deduction) = proxy::pre_deduct_or_intercept(
                    &state,
                    &token,
                    &channel,
                    &model,
                    pre_deduction,
                    &ep,
                    req_start,
                    0,
                    &request_content_str,
                    &upstream_body_str,
                    None,
                    pending_log_id,
                    db_model.as_ref(),
                    Some(resolved_cat.as_str()),
                    ctx.merchant_id,
                )
                .await?;

                // 构建并发送上游请求（统一鉴权 + 设置请求体；托管渠道走 SSRF 隔离客户端 + 防环头；多域名预设自动容灾切域）
                let body_bytes = forward::prepare_request_auth_bytes(
                    &resolved,
                    &channel.api_key,
                    &mut upstream_body,
                );
                #[cfg(test)]
                let direct_panic_input = upstream_body["input"] == "direct-panic";
                drop(upstream_body);
                let (hit_base, _, resp) = match super::domain_pool::send_ha(
                    &channel,
                    timeout_ctx,
                    false,
                    ctx.merchant_id,
                    &fail_buf,
                    |base_url| {
                        let req_url = forward::build_upstream_url(
                            base_url,
                            &resolved,
                            &final_resolved_model,
                            &channel.api_key,
                        );
                        let builder = super::outbound_request(
                            &channel,
                            reqwest::Method::POST,
                            &req_url,
                        )
                        .header("Content-Type", "application/json");
                        let b = forward::apply_request_auth_bytes(
                            builder,
                            &resolved,
                            &channel.api_key,
                            body_bytes.clone(),
                            base_url,
                        );
                        (req_url, crate::services::http_client::with_timeout(b, timeout_ctx.resolve()))
                    },
                )
                .await
                {
                    Ok(pair) => pair,
                    Err(err_msg) => {
                        let latency_ms = attempt_start.elapsed().as_millis() as u32;
                        let bill = crate::relay::ha::FailBill::transport(
                            latency_ms,
                            err_msg,
                            &request_content_str,
                            upstream_body_str,
                        )
                        .pre(pre_deduction, pre_deduct_gift);
                        return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, None));
                    }
                };
                // 记账日志 upstream_url 按实际命中域名拼接（管理员可见切域，用户侧日志不返回该字段）
                channel.base_url = hit_base;

                #[cfg(test)]
                if (std::env::var_os("MERCHANT_E2E_PROTECTED_PANIC").is_some() || (std::env::var_os("MERCHANT_E2E_DIRECT_PANIC").is_some() && token.user_id == "e2e-direct" && direct_panic_input)) && resp.status().is_success() { panic!("injected protected task termination"); }

                let status = resp.status().as_u16();
                if !resp.status().is_success() {
                    let upstream_hdrs = resp.headers().clone();
                    let err = resp.text().await.unwrap_or_default();
                    let latency_ms = attempt_start.elapsed().as_millis() as u32;
                    let bill = crate::relay::ha::FailBill::http(
                        latency_ms,
                        status,
                        err,
                        &request_content_str,
                        upstream_body_str,
                    )
                    .pre(pre_deduction, pre_deduct_gift);
                    return Err(crate::relay::ha::HaAttempt::park(
                        &fail_buf,
                        bill,
                        Some(upstream_hdrs),
                    ));
                }

                // 读取响应体文本
                let upstream_hdrs = resp.headers().clone();
                let request_id = upstream_headers::extract_upstream_request_id(&upstream_hdrs);
                let mut resp_text = match resp.text().await {
                    Ok(body) => body,
                    Err(e) if ctx.merchant_id != 0 => {
                        tracing::warn!("[Generic] 商户上游响应读取失败，保留冻结记录: {}", e);
                        super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, request_id.as_deref()).await;
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    }
                    Err(_) => String::new(),
                };
                let usage_body = if ctx.merchant_id != 0 {
                    let parsed = serde_json::from_str::<serde_json::Value>(&resp_text).ok().filter(|value| {
                        value.is_object() || value.is_array()
                    });
                    let Some(mut parsed) = parsed else {
                        tracing::warn!("[Generic] 商户上游响应不是有效 JSON，保留冻结记录");
                        super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, request_id.as_deref()).await;
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    };
                    if generic_null_usage_can_be_omitted(&parsed, category) {
                        if let Some(object) = parsed.as_object_mut() { object.remove("usage"); }
                        Some(parsed.to_string())
                    } else { None }
                } else { None };

                // 上游 body 级错误检测（HTTP 200 但业务失败）
                let (converted, post_err) = forward::check_upstream_post_error(
                    &resp_text,
                    resolved_cat.as_str(),
                    false,
                );
                resp_text = converted;
                if let Some(err_response) = post_err {
                    let latency_ms = attempt_start.elapsed().as_millis() as u32;
                    let bill = crate::relay::ha::FailBill::biz(
                        latency_ms,
                        resp_text,
                        err_response,
                        request_content_str,
                        upstream_body_str,
                    )
                    .pre(pre_deduction, pre_deduct_gift);
                    return Err(crate::relay::ha::HaAttempt::park(
                        &fail_buf,
                        bill,
                        Some(upstream_hdrs),
                    ));
                }

                let usage = if ctx.merchant_id != 0 {
                    let Some(usage) = usage_extractor::parse_merchant_usage_with_input_total(usage_body.as_deref().unwrap_or(&resp_text), true) else {
                        super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, request_id.as_deref()).await;
                        let reason = format!("{}：向量或排序用量无法确认", proxy::MERCHANT_SETTLEMENT_REVIEW_REASON);
                        super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, &reason).await;
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    };
                    usage
                } else {
                    let mut usage = usage_extractor::parse_usage(&resp_text);
                    // 保留直属向量化/重排总量归入输入的历史口径。
                    if usage.prompt == 0 && usage.completion > 0 {
                        usage.prompt = usage.completion;
                        usage.completion = 0;
                    }
                    let known_sum = (usage.prompt + usage.completion).max(usage.image_tokens + usage.completion);
                    if usage.total > known_sum {
                        usage.prompt = (usage.total - usage.completion).max(usage.prompt);
                    }
                    usage
                };
                // ── 计费结算 ──
                let latency_ms = req_start.elapsed().as_millis() as u32;
                let mut features = usage_extractor::ExtractedFeatures::default();

                let (cost, billing_detail) = crate::relay::calculate_relay_cost(
                    &state,
                    db_model.as_ref(),
                    db_rule.as_mut(),
                    &channel,
                    &ctx,
                    &usage,
                    &mut features,
                    mapping_source.as_deref(),
                    &model,
                    &final_resolved_model,
                    pending_log_id,
                )
                .await;

                #[cfg(feature = "commercial_plugins")]
                if ctx.merchant_id != 0 && usage.prompt == 0 && usage.completion == 0 && merchant_zero_usage_requires_review(&features) {
                    super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, request_id.as_deref()).await;
                    let reason = format!("{}：向量或排序响应缺少可计费用量", proxy::MERCHANT_SETTLEMENT_REVIEW_REASON);
                    super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, &reason).await;
                    if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                }

                let committed = proxy::record_recoverable_bill(proxy::BillRecord {
                    ctx: crate::relay::ha::HaBillCtx::new(&state, &token, &model, &ep)
                        .category(resolved_cat.as_str())
                        .db(db_model.as_ref()),
                    channel: &channel,
                    log_id: pending_log_id,
                    usage,
                    cost,
                    pre_deducted: pre_deduction,
                    pre_deduct_gift,
                    latency_ms,
                    is_stream: 0,
                    status_code: 200,
                    error_msg: None,
                    request: Some(request_content_str),
                    response: Some(resp_text.clone()),
                    upstream_req: Some(upstream_body_str),
                    detail: Some(billing_detail),
                    features: Some(features),
                    time_multiplier: db_rule.as_ref().map(|r| r.applied_multiplier),
                    db_rule: db_rule.as_ref(),
                    plugin_tag: None,
                    upstream_request_id: request_id,
                }, ctx.merchant_id)
                .await;
                if ctx.merchant_id != 0 && !committed {
                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                }

                Ok(super::ProtectOut::Raw(super::UpstreamRaw::new(upstream_hdrs, resp_text)))
            }
        });

        let bill_ctx = crate::relay::ha::HaBillCtx::new(&state, &token, model, &ep)
            .category(resolved_cat.as_str())
            .db(db_model.as_ref());
        match super::join_protected(&mut ha, result_rx, &bill_ctx, &channel, Some(&url)).await {
            super::ProtectJoin::Ok(super::ProtectOut::Raw(raw)) => {
                let ms = attempt_start.elapsed().as_millis() as u32;
                ha.ok(&state, &channel, &url, ms).await;
                let mut resp_body = raw.body;
                if let Ok(m) = serde_json::to_string(model) {
                    super::response_formatter::json_root_set(&mut resp_body, "model", &m);
                }
                return Ok(upstream_headers::with_request_id(
                    upstream_headers::json_with_upstream_headers(&raw.headers, resp_body),
                    &log_id,
                ));
            }
            super::ProtectJoin::Ok(super::ProtectOut::Review(resp)) => {
                if ctx.merchant_id != 0 { super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await; }
                ha.retain_pending_for_review();
                ha.save(&state).await;
                return Ok(upstream_headers::with_request_id(resp, &log_id));
            }
            super::ProtectJoin::Ok(super::ProtectOut::Live(resp)) => {
                return Ok(upstream_headers::with_request_id(resp, &log_id));
            }
            super::ProtectJoin::Retry => {
                ha.bump();
                continue;
            }
            super::ProtectJoin::Terminated if ctx.merchant_id != 0 => {
                ha.retain_pending_for_review();
                super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, "请求处理异常终止，请核对上游后处理").await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                ha.save(&state).await;
                return Ok(upstream_headers::with_request_id(super::merchant_settlement_review_response(), &log_id));
            }
            super::ProtectJoin::Stop | super::ProtectJoin::Terminated => break,
        }
    } // end while

    Err(ha
        .finish(
            &crate::relay::ha::HaBillCtx::new(&state, &token, model, &entry_path)
                .category(category)
                .db(db_model.as_ref()),
        )
        .await)
}

#[cfg(all(test, feature = "commercial_plugins"))]
mod tests {
    #[test]
    fn null_usage_can_be_omitted_only_with_a_known_output() {
        let vector = serde_json::json!({"data":[{"embedding":[0.1,0.2]}],"usage":null});
        assert!(super::generic_null_usage_can_be_omitted(&vector, "向量"));
        let ranking = serde_json::json!({"results":[{"index":0,"relevance_score":0.8}],"usage":null});
        assert!(super::generic_null_usage_can_be_omitted(&ranking, "排序"));
        for body in [
            serde_json::json!({"status":"accepted","usage":null}),
            serde_json::json!({"data":[],"usage":null}),
            serde_json::json!({"data":[{"embedding":[null]}],"usage":null}),
            serde_json::json!({"data":[{"embedding":[0.1]}],"usage":"invalid"}),
        ] {
            assert!(!super::generic_null_usage_can_be_omitted(&body, "向量"));
        }
    }

    #[test]
    fn zero_usage_follows_calculated_frozen_rule() {
        let mut features = crate::relay::usage_extractor::ExtractedFeatures::default();
        assert!(super::merchant_zero_usage_requires_review(&features));
        features.merchant_settlement_price = Some(crate::relay::usage_extractor::MerchantSettlementPrice {
            charge: 1.0, base_cost: 1.0, rule_snapshot: None,
        });
        assert!(super::merchant_zero_usage_requires_review(&features));
        let price = features.merchant_settlement_price.as_mut().unwrap();
        price.rule_snapshot = Some(serde_json::json!({"rule":{"billing_type":"tokens"}}));
        assert!(super::merchant_zero_usage_requires_review(&features));
        features.merchant_settlement_price.as_mut().unwrap().rule_snapshot = Some(serde_json::json!({"rule":{"billing_type":"requests"}}));
        assert!(!super::merchant_zero_usage_requires_review(&features));
    }
}
