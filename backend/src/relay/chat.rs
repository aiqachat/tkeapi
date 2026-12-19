/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

// ── 聊天 & Responses API 处理 ──────────────────────────────────
// 统一管理 Chat Completions 和 Responses API 的请求处理逻辑

use super::{
    forward, proxy, response_formatter, router, stream, upstream_headers, usage_extractor,
};
use crate::error::{AppError, AppResult};
use crate::models::ApiToken;
use crate::AppState;
use axum::{
    extract::{Extension, OriginalUri, State},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

// ── Chat Completions (/v1/chat/completions) ──────────────────

pub async fn chat_completions(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    request: axum::http::Request<axum::body::Body>,
) -> AppResult<Response> {
    relay_chat(state, token, uri, request, false).await
}

// ── Responses API (/v1/responses, /api/v3/responses) ─────────

pub async fn responses_create(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    request: axum::http::Request<axum::body::Body>,
) -> AppResult<Response> {
    relay_chat(state, token, uri, request, true).await
}

/// 统一 Chat Completions / Responses 中继：共用渠道选择与重试逻辑；`is_responses` 区分格式转换、流式处理与日志前缀。
async fn relay_chat(
    state: Arc<AppState>,
    token: ApiToken,
    uri: axum::http::Uri,
    request: axum::http::Request<axum::body::Body>,
    is_responses: bool,
) -> AppResult<Response> {
    let req_start = std::time::Instant::now();
    let (mut parts, body_stream) = request.into_parts();
    let client_headers = parts.headers;
    let raw_path = uri.path();
    let (body, mut request_content_str) = if let Some(super::RawRequestContent(raw, parsed)) =
        parts.extensions.remove::<super::RawRequestContent>()
    {
        (parsed, raw)
    } else {
        let bytes = axum::body::to_bytes(body_stream, 50 * 1024 * 1024)
            .await
            .map_err(|e| AppError::BadRequest(format!("Failed to read request body: {}", e)))?;
        let parsed: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| AppError::BadRequest(format!("Invalid JSON: {}", e)))?;
        (parsed, proxy::sanitize_base64(&String::from_utf8_lossy(&bytes)))
    };

    let model = body["model"]
        .as_str()
        .ok_or_else(|| AppError::BadRequest("Missing required parameter: model".to_string()))?;
    let is_stream = body["stream"].as_bool().unwrap_or(false);
    let log_id = upstream_headers::resolve_request_log_id(Some("聊天"));

    let ctx = proxy::get_user_context(&state, &token.user_id, token.team_id).await?;
    proxy::require_merchant_pricing(&ctx)?;
    if ctx.merchant_id != 0 { request_content_str = body.to_string(); }
    proxy::check_model_permission(&state, &token, model, raw_path, Some("聊天")).await?;

    // 循环外一次性提取 Token 与请求特征，消除重试期间对大体积 AST 的重复深拷贝与递归遍历
    let mut base_features = usage_extractor::extract_request_features(&body);
    base_features.clear_unverified_flex();

    // 【一条日志原则】HA 重试复用同一条 pending，避免产生多条
    let mut ha = crate::relay::ha::HaAttempt::begin(&state, token.high_availability, req_start).await;
    let mut billing_rule_cache = None;
    let mut access_cache = None;
    let mut db_model: Option<crate::models::Model> = None;

    while ha.cont() {
        let attempt_start = std::time::Instant::now();

        // 1. 选择渠道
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
            Some("聊天"),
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

        // 2. 预扣费检查（带 channel 精确匹配同名模型；同时获取 Model 供下游复用）
        let (pre_deduction, resolved_cat) = match proxy::check_access_with_model(
            &state,
            &token,
            model,
            &ctx,
            Some("聊天"),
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

        // 模型映射：聊天/Responses 无分辨率档，跳过 body 解析
        let (resolved_model, mapping_source) =
            router::resolve_model(&channel, model, db_model.as_ref(), None);

        // 3. 解析转发规则（复用 db_model 避免重查 models 表）
        let mut resolved = match forward::resolve_forward_rule(
            &state,
            model,
            &resolved_cat,
            raw_path,
            Some(&channel),
            db_model.as_ref(),
        )
        .await
        {
            Some(r) => r,
            None => {
                if raw_path == "/api/v1/services/aigc/multimodal-generation/generation" {
                    // 本路径即官方上游，原样透传（勿套用 /v1/chat/completions 兼容规则）
                    forward::default_openai_forward(raw_path)
                } else if forward::model_has_forward_rules(&state, model, db_model.as_ref()).await {
                    let err = forward::record_unsupported_forward_error(
                        &state, &token, &channel, model, raw_path, "聊天",
                    )
                    .await;
                    ha.on_access_err(err);
                    break;
                } else if is_responses {
                    // 未配置规则的模型，默认按 OpenAI Responses 规范原样透传
                    forward::default_openai_forward(raw_path)
                } else {
                    forward::infer_forward_from_base_url(
                        &channel.base_url,
                        &resolved_cat,
                        db_model.as_ref(),
                    )
                }
            }
        };
        if let Err(e) = resolved.check_merchant_access(&channel, ctx.merchant_id) {
            ha.on_access_err(e);
            break;
        }

        let mut db_rule =
            proxy::get_model_billing_rule(&state, db_model.as_ref(), &mut billing_rule_cache)
                .await
                .cloned();

        // 上游请求体：统一走格式转换与后处理（涵盖 Chat、Responses 及三协议原生透传）
        let mut upstream_body: serde_json::Value = forward::transform_request_body(
            &resolved,
            &resolved_model,
            &body,
            "聊天",
            db_rule.as_ref(),
            Some(&state.http_client),
        )
        .await;

        // Completions：转发规则含 streamGenerateContent 时上游始终 SSE
        let is_stream = is_stream
            || (!is_responses && resolved.upstream_path.contains("streamGenerateContent"));
        // Gemini Completions 流式走 URL :streamGenerateContent?alt=sse，body 不带 stream（Interactions 路由除外）
        let gemini_stream = forward::apply_gemini_stream_path(
            &mut resolved,
            raw_path,
            uri.query(),
            is_stream && !is_responses,
        );
        if is_stream && !gemini_stream {
            upstream_body["stream"] = serde_json::json!(true);
        }
        let upstream_bytes =
            axum::body::Bytes::from(serde_json::to_vec(&upstream_body).unwrap_or_default());
        drop(upstream_body);
        let upstream_body_str = if ctx.merchant_id != 0 {
            String::from_utf8_lossy(&upstream_bytes).into_owned()
        } else if db_model.as_ref().is_some_and(|m| m.enable_log_content == 0) {
            request_content_str = String::new();
            String::new()
        } else {
            proxy::sanitize_base64(std::str::from_utf8(&upstream_bytes).unwrap_or_default())
        };

        let preferred_base =
            super::domain_pool::preferred_base_url(&channel.base_url, &channel.backup_base_urls);
        let url = forward::build_upstream_url(
            &preferred_base,
            &resolved,
            &resolved_model,
            &channel.api_key,
        );
        let auth_headers = forward::build_auth_headers(&resolved, &channel.api_key, true);
        let resolved_upstream_path =
            resolved.upstream_path.replace("${model}", &resolved_model);

        let target_type = resolved.target_type.clone();
        let log_tag = if is_responses {
            "[Responses]"
        } else {
            "[Chat]"
        };

        let masked_url = forward::mask_key_in_string(&url, &channel.api_key);

        crate::relay_debug!(
            "{} 尝试={} 模型={} 目标类型={} 鉴权={} 地址={} 渠道id={}",
            log_tag,
            ha.attempt,
            model,
            target_type,
            resolved.auth_type,
            masked_url,
            channel.id
        );

        let ep = format!("{}|{}", raw_path, masked_url);
        let mut stream_log_path = if is_stream {
            masked_url.clone()
        } else {
            resolved_upstream_path.clone()
        };

        if ha.pending_log_id.is_none() {
            match proxy::record_pending_log(proxy::PendingLog {
                    state: &state,
                    token: &token,
                    model,
                    endpoint: &ep,
                    is_stream: if is_stream { 1 } else { 0 },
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

        let bill_ctx = crate::relay::ha::HaBillCtx::new(&state, &token, model, &ep)
            .category(resolved_cat.as_str())
            .db(db_model.as_ref());
        let pending_log_id = ha.pending_log_id;
        let timeout_ctx = ha.timeout_ctx();
        let fail_buf = ha.buf();
        let (mut prompt_tokens, mut prompt_estimate_overflow) = estimate_prompt_tokens_parts(&body);
        if ctx.merchant_id != 0 && matches!(target_type.as_str(), "gemini" | "gemini_image") {
            (prompt_tokens, prompt_estimate_overflow) = raise_merchant_gemini_stringified_prompt(&body, crate::relay::forward::is_google_interactions_path(&resolved.upstream_path), prompt_tokens, prompt_estimate_overflow);
        }
        if ctx.merchant_id != 0 {
            (prompt_tokens, prompt_estimate_overflow) = raise_merchant_forwarded_tool_prompt(&body, target_type.as_str(), crate::relay::forward::is_google_interactions_path(&resolved.upstream_path), prompt_tokens, prompt_estimate_overflow);
        }
        let sent_upstream_path = resolved.upstream_path.clone();

        // 【连接保护】打上游 → 预扣 → 记账；拼响应体在 task 外
        let result_rx = super::spawn_protected(&state, &ha, {
            let (state, token, ctx) = (state.clone(), token.clone(), ctx.clone());
            let body = body.clone();
            let (mut channel, mut ep, db_model) = (channel.clone(), ep.clone(), db_model.clone());
            let (model, raw_path, target_type, resolved_cat) = (
                model.to_string(),
                raw_path.to_string(),
                target_type.clone(),
                resolved_cat.clone(),
            );
            let (mut features, client_headers, log_id, request_content_str) = (
                base_features.clone(),
                client_headers.clone(),
                log_id.clone(),
                request_content_str.clone(),
            );
            async move {
                let (pre_deduct_gift, pre_deduction) = proxy::pre_deduct_or_intercept(
                    &state,
                    &token,
                    &channel,
                    &model,
                    pre_deduction,
                    &ep,
                    req_start,
                    if is_stream { 1 } else { 0 },
                    &request_content_str,
                    &upstream_body_str,
                    None,
                    pending_log_id,
                    db_model.as_ref(),
                    Some(resolved_cat.as_str()),
                    ctx.merchant_id,
                )
                .await?;

                let park_transport = |err_msg: crate::relay::ha::DispatchError, req: &str, up_body: String| {
                    let bill = crate::relay::ha::FailBill::transport(
                        attempt_start.elapsed().as_millis() as u32,
                        err_msg.clone(),
                        req,
                        up_body,
                    )
                    .content(None)
                    .client(err_msg)
                    .pre(pre_deduction, pre_deduct_gift)
                    .stream(i64::from(is_stream));
                    crate::relay::ha::HaAttempt::park(&fail_buf, bill, None)
                };

                // 客户端安全头 → 渠道鉴权 → Content-Type（后写覆盖，禁止 sk 泄漏）
                // 托管渠道强制走严格公网 SSRF 隔离客户端并注入防递归回环头；多域名预设自动容灾切域
                let (hit_base, hit_url, resp) = match super::domain_pool::send_ha(
                    &channel,
                    timeout_ctx,
                    is_stream,
                    ctx.merchant_id,
                    &fail_buf,
                    |base_url| {
                        let req_url = forward::build_upstream_url(
                            base_url,
                            &resolved,
                            &resolved_model,
                            &channel.api_key,
                        );
                        let base_req = super::outbound_request(
                            &channel,
                            reqwest::Method::POST,
                            &req_url,
                        );
                        let builder = upstream_headers::apply_client_request_headers(
                            base_req,
                            &client_headers,
                            &log_id,
                        );
                        let builder = auth_headers
                            .iter()
                            .fold(builder, |b, (k, v)| b.header(k.as_str(), v.as_str()));
                        let builder = builder.header("Content-Type", "application/json");
                        let builder = crate::services::http_client::with_timeout_if(
                            builder,
                            !is_stream,
                            timeout_ctx.resolve(),
                        );
                        (req_url, builder.body(upstream_bytes.clone()))
                    },
                )
                .await
                {
                    Ok(pair) => pair,
                    Err(err_msg) => {
                        return Err(park_transport(
                            err_msg,
                            &request_content_str,
                            upstream_body_str,
                        ));
                    }
                };
                // 切域时同步更新记账 ep / stream_log_path 与渠道副本基址（管理员可见切域，用户侧日志不返回该字段）
                if hit_base != preferred_base {
                    let hit_masked = forward::mask_key_in_string(&hit_url, &channel.api_key);
                    ep = format!("{}|{}", raw_path, hit_masked);
                    stream_log_path = hit_masked;
                    channel.base_url = hit_base;
                }

                #[cfg(test)]
                if std::env::var_os("MERCHANT_E2E_ALL_PROTECTED_PANIC").is_some() && matches!(token.user_id.as_str(), "e2e-chat-drop" | "e2e-chat-stream" | "e2e-reason-failure") { panic!("injected chat protected task termination"); }
                if !resp.status().is_success() {
                    let status = resp.status().as_u16();
                    let upstream_hdrs = resp.headers().clone();
                    let err = resp.text().await.unwrap_or_default();
                    let display_err = proxy::upstream_error_text(status, &err);
                    let bill = crate::relay::ha::FailBill::http(
                        attempt_start.elapsed().as_millis() as u32,
                        status,
                        err.clone(),
                        &request_content_str,
                        upstream_body_str,
                    )
                    .body(display_err.clone())
                    .content(Some(err))
                    .client(display_err)
                    .pre(pre_deduction, pre_deduct_gift)
                    .stream(if is_stream { 1 } else { 0 });
                    return Err(crate::relay::ha::HaAttempt::park(
                        &fail_buf,
                        bill,
                        Some(upstream_hdrs),
                    ));
                }

                let cache_ctx =
                    super::cache_control::CachePolicyCtx::new(db_model.as_ref(), &channel);
                let as_stream =
                    is_stream || upstream_headers::is_stream_content_type(resp.headers());
                if as_stream {
                    return Ok(super::ProtectOut::Live(
                        stream::handle_chat_stream(
                            state,
                            token,
                            channel,
                            model,
                            resp,
                            ctx,
                            prompt_tokens,
                            prompt_estimate_overflow,
                            features,
                            request_content_str,
                            req_start,
                            target_type,
                            stream_log_path,
                            Some(upstream_body_str),
                            pre_deduction,
                            pre_deduct_gift,
                            raw_path,
                            None,
                            pending_log_id,
                            db_model,
                            db_rule,
                            cache_ctx,
                        )
                        .await
                        .into_response(),
                    ));
                }

                let headers = resp.headers().clone();
                let mut body_str = match resp.text().await {
                    Ok(s) => s,
                    Err(_) if ctx.merchant_id != 0 => String::new(),
                    Err(e) => {
                        return Err(park_transport(
                            format!("读取上游响应失败: {}", e).into(),
                            &request_content_str,
                            upstream_body_str,
                        ));
                    }
                };
                if ctx.merchant_id != 0 && !serde_json::from_str::<serde_json::Value>(&body_str).is_ok_and(|value| {
                    value.as_object().is_some_and(|object| !object.is_empty())
                        || value.as_array().is_some_and(|items| !items.is_empty())
                }) {
                    let request_id = upstream_headers::extract_upstream_request_id(&headers);
                    super::save_merchant_upstream_request_id(&state, pending_log_id, ctx.merchant_id, request_id.as_deref()).await;
                    super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, "商户聊天响应未完整读取或格式无效").await;
                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                }
                let (converted, post_err) = forward::check_upstream_post_error(
                    &body_str,
                    resolved_cat.as_str(),
                    false,
                );
                body_str = converted;
                if post_err.is_some() {
                    let err_text = proxy::extract_error_message(&body_str);
                    let bill = crate::relay::ha::FailBill::biz(
                        attempt_start.elapsed().as_millis() as u32,
                        body_str.clone(),
                        err_text,
                        &request_content_str,
                        upstream_body_str,
                    )
                    .pre(pre_deduction, pre_deduct_gift)
                    .stream(0);
                    return Err(crate::relay::ha::HaAttempt::park(
                        &fail_buf,
                        bill,
                        Some(headers),
                    ));
                }

                if let Some(response) = super::merchant_usage_review_response(&state, ctx.merchant_id, &body_str, pending_log_id) {
                    return Ok(super::ProtectOut::Review(response));
                }

                let mut usage_tokens = usage_extractor::enrich_features_from_response(&mut features, &body_str);
                if ctx.merchant_id != 0 { usage_extractor::apply_merchant_usage_roots(&mut usage_tokens, &body_str); }
                let official_completion = usage_tokens.completion;
                if ctx.merchant_id != 0 && usage_tokens.completion == 0 {
                    let (completion_tokens, completion_overflow) = crate::relay::stream::merchant_unpriced_completion_tokens(&body_str, false);
                    if completion_overflow || (completion_tokens > 0 && usage_tokens.prompt > i32::MAX - completion_tokens) {
                        tracing::warn!("[Chat] 商户输出保底超出可计价范围，保留冻结记录");
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    }
                    usage_tokens.completion = completion_tokens;
                    usage_tokens.total = usage_tokens.prompt + usage_tokens.completion;
                }
                if ctx.merchant_id != 0 && official_completion == 0 {
                    let (image, audio) = crate::relay::stream::merchant_unpriced_response_media(&body_str);
                    if (image && usage_tokens.output_image_tokens == 0) || audio {
                        tracing::warn!("[Chat] 商户响应含内联图片或音频数据但没有可结算的输出用量，保留冻结记录");
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    }
                }
                if ctx.merchant_id != 0 && usage_tokens.context_input_tokens() == 0 {
                    let Ok(sent) = serde_json::from_str::<serde_json::Value>(&upstream_body_str) else {
                        tracing::warn!("[Chat] 商户实际发出的请求无法解析，保留冻结记录");
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    };
                    let interactions = crate::relay::forward::is_google_interactions_path(&sent_upstream_path);
                    if crate::relay::stream::merchant_forwarded_context_reference(&sent, target_type.as_str(), interactions, &sent_upstream_path) {
                        tracing::warn!("[Chat] 商户请求引用了正文以外的上下文，保留冻结记录");
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    }
                    let (visual, audio) = crate::relay::stream::request_unpriced_input_media(&sent);
                    if (audio && usage_tokens.audio_tokens == 0) || (visual && usage_tokens.image_tokens == 0) {
                        tracing::warn!("[Chat] 商户请求含输入音频、图片或视频但没有可结算的输入用量，保留冻结记录");
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    }
                    match merchant_sent_text_increase(&body, &sent, interactions) {
                        None => {
                            tracing::warn!("[Chat] 商户实际发出的正文超出可计价范围，保留冻结记录");
                            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                            return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                        }
                        Some(extra) if extra > 0 && prompt_tokens > i32::MAX - extra => {
                            tracing::warn!("[Chat] 商户实际发出的正文超出可计价范围，保留冻结记录");
                            if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                            return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                        }
                        Some(extra) => { prompt_tokens += extra; }
                    }
                }
                if usage_tokens.context_input_tokens() == 0 && prompt_tokens > 0 {
                    usage_tokens.prompt = prompt_tokens;
                    if ctx.merchant_id != 0 && (prompt_estimate_overflow || i64::from(prompt_tokens) + i64::from(usage_tokens.completion) > i64::from(i32::MAX) || usage_extractor::merchant_total_exceeds_parts(&usage_tokens) || usage_tokens.cached > 0 || usage_tokens.cache_write > 0 || usage_tokens.cache_write_30m > 0 || usage_tokens.cache_write_12h > 0 || usage_tokens.cache_creation > 0 || usage_tokens.cache_creation_1h > 0 || usage_tokens.image_tokens > 0 || usage_tokens.audio_tokens > 0 || usage_tokens.audio_cached_tokens > 0) {
                        tracing::warn!("[Chat] 商户请求估算与上游输出合计超出可计价范围，保留冻结记录");
                        if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    }
                    usage_tokens.total = usage_tokens.prompt + usage_tokens.completion;
                }
                if let Some((user_u, rewritten)) = cache_ctx
                    .as_ref()
                    .and_then(|c| c.rewrite_json_body(&body_str, &usage_tokens))
                {
                    // 缓存命中控制：对外/计费用改写后用量，真实用量仅供管理端快照与供站成本
                    features.real_cached = Some(usage_tokens.cached);
                    features.real_usage = Some(std::mem::replace(&mut usage_tokens, user_u));
                    body_str = rewritten;
                }
                let (quota_used, detail) = super::calculate_relay_cost(
                    &state,
                    db_model.as_ref(),
                    db_rule.as_mut(),
                    &channel,
                    &ctx,
                    &usage_tokens,
                    &mut features,
                    mapping_source.as_deref(),
                    &model,
                    &resolved_model,
                    pending_log_id,
                )
                .await;
                #[cfg(feature = "commercial_plugins")]
                if ctx.merchant_id != 0 && usage_tokens.prompt == 0 && usage_tokens.completion == 0 && super::generic::merchant_zero_usage_requires_review(&features) {
                    tracing::warn!("[Chat] 商户 Token 响应缺少有效用量，保留冻结记录");
                    if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                }
                let committed = proxy::record_recoverable_bill(proxy::BillRecord {
                    ctx: crate::relay::ha::HaBillCtx::new(&state, &token, &model, &ep)
                        .category("聊天")
                        .db(db_model.as_ref()),
                    channel: &channel,
                    log_id: pending_log_id,
                    usage: usage_tokens,
                    cost: quota_used,
                    pre_deducted: pre_deduction,
                    pre_deduct_gift,
                    latency_ms: req_start.elapsed().as_millis() as u32,
                    is_stream: 0,
                    status_code: 200,
                    error_msg: None,
                    request: Some(request_content_str),
                    response: Some(body_str.clone()),
                    upstream_req: Some(upstream_body_str),
                    detail: Some(detail),
                    features: Some(features),
                    time_multiplier: db_rule.as_ref().map(|r| r.applied_multiplier),
                    db_rule: db_rule.as_ref(),
                    plugin_tag: None,
                    upstream_request_id:
                        crate::relay::upstream_headers::extract_upstream_request_id(&headers),
                }, ctx.merchant_id)
                .await;
                if ctx.merchant_id != 0 && !committed {
                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                }
                Ok(super::ProtectOut::Raw(super::UpstreamRaw::new(
                    headers, body_str,
                )))
            }
        });

        match super::join_protected(&mut ha, result_rx, &bill_ctx, &channel, Some(&url)).await {
            super::ProtectJoin::Ok(super::ProtectOut::Raw(raw)) => {
                let ms = attempt_start.elapsed().as_millis() as u32;
                ha.ok(&state, &channel, &url, ms).await;
                let mut final_body = if is_responses
                    || forward::is_anthropic_messages_path(raw_path)
                    || forward::is_google_native_path(raw_path)
                {
                    raw.body
                } else {
                    transform_chat_response(&raw.body, &target_type, model)
                };
                if let Ok(m) = serde_json::to_string(model) {
                    response_formatter::json_root_set(&mut final_body, "model", &m);
                }
                let resp = upstream_headers::json_with_upstream_headers(&raw.headers, final_body);
                return Ok(upstream_headers::with_request_id(resp, &log_id));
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
    }

    Err(ha
        .finish(
            &crate::relay::ha::HaBillCtx::new(&state, &token, model, raw_path)
                .category("聊天")
                .db(db_model.as_ref()),
        )
        .await)
}

// ── 公共辅助函数 ──────────────────────────────────────────────

const MEDIA_BLOCK_FLOOR_TOKENS: i32 = 258;
/// 多模态块识别：OpenAI 兼容（image_url / input_audio / video_url）与 Gemini（inlineData / fileData，REST 驼峰与下划线两种写法）以键识别
const MEDIA_KEYS: &[&str] = &[
    "image_url",
    "inlineData",
    "inline_data",
    "fileData",
    "file_data",
    "input_audio",
    "video_url",
];
/// Anthropic 图片/文档块与 Responses/Chat 文件块（`file_id` 形式无对应键，只能按 type 识别）
const MEDIA_TYPES: &[&str] = &["image", "image_url", "input_image", "document", "file", "input_file", "audio", "input_audio", "video", "video_url"];

fn sat_usize(total: &mut usize, add: usize, overflow: &mut bool) {
    if add > 0 && *total > usize::MAX - add { *overflow = true; }
    *total = total.saturating_add(add);
}

fn sat_i32(total: &mut i32, add: i32, overflow: &mut bool) {
    if add > 0 && *total > i32::MAX - add { *overflow = true; }
    *total = total.saturating_add(add);
}

fn count_content_units(val: &serde_json::Value) -> (usize, i32, bool) {
    if let Some(s) = val.as_str() {
        return (s.len(), 0, false);
    }
    if let Some(arr) = val.as_array() {
        let mut chars = 0usize;
        let mut media_tokens = 0i32;
        let mut overflow = false;
        for item in arr {
            let (c, m, item_overflow) = count_content_units(item);
            overflow |= item_overflow;
            sat_usize(&mut chars, c, &mut overflow);
            sat_i32(&mut media_tokens, m, &mut overflow);
        }
        return (chars, media_tokens, overflow);
    }
    if let Some(obj) = val.as_object() {
        let mut chars = 0usize;
        let mut media_tokens = 0i32;
        let mut overflow = false;
        if let Some(t) = obj.get("text").and_then(|v| v.as_str()) {
            sat_usize(&mut chars, t.len(), &mut overflow);
        }
        if let Some(c) = obj.get("content") {
            let (cc, cm, item_overflow) = count_content_units(c);
            overflow |= item_overflow;
            sat_usize(&mut chars, cc, &mut overflow);
            sat_i32(&mut media_tokens, cm, &mut overflow);
        }
        if let Some(parts) = obj.get("parts") {
            let (pc, pm, item_overflow) = count_content_units(parts);
            overflow |= item_overflow;
            sat_usize(&mut chars, pc, &mut overflow);
            sat_i32(&mut media_tokens, pm, &mut overflow);
        }
        let is_media_block = MEDIA_KEYS.iter().any(|k| obj.contains_key(*k))
            || (obj.contains_key("source") && obj.get("type").and_then(|v| v.as_str()) != Some("search_result"))
            || obj
                .get("type")
                .and_then(|v| v.as_str())
                .is_some_and(|t| MEDIA_TYPES.contains(&t));
        if is_media_block {
            sat_i32(&mut media_tokens, MEDIA_BLOCK_FLOOR_TOKENS, &mut overflow);
        }
        return (chars, media_tokens, overflow);
    }
    (0, 0, false)
}

fn json_payload_len(value: &serde_json::Value) -> usize {
    value.as_str().map(|text| text.len()).unwrap_or_else(|| value.to_string().len())
}

fn add_anthropic_tool_use(value: &serde_json::Value, extra: &mut usize) {
    if let Some(items) = value.as_array() {
        for item in items { add_anthropic_tool_use(item, extra); }
        return;
    }
    let Some(obj) = value.as_object() else { return };
    if obj.get("type").and_then(|item| item.as_str()).is_some_and(|kind| matches!(kind, "tool_use" | "server_tool_use" | "mcp_tool_use")) {
        if let Some(input) = obj.get("input") { *extra = extra.saturating_add(json_payload_len(input)); }
        if let Some(name) = obj.get("name").and_then(|item| item.as_str()) { *extra = extra.saturating_add(name.len()); }
    }
    if let Some(content) = obj.get("content") { add_anthropic_tool_use(content, extra); }
}

fn add_response_function_io(value: &serde_json::Value, extra: &mut usize) {
    let Some(items) = value.as_array() else { return };
    for item in items {
        match item.get("type").and_then(|kind| kind.as_str()) {
            Some("function_call") => {
                if let Some(name) = item.get("name").and_then(|value| value.as_str()) { *extra = extra.saturating_add(name.len()); }
                if let Some(field) = item.get("arguments") { *extra = extra.saturating_add(json_payload_len(field)); }
            }
            Some("function_call_output") => { if let Some(field) = item.get("output") { *extra = extra.saturating_add(json_payload_len(field)); } }
            Some("custom_tool_call") => {
                if let Some(name) = item.get("name").and_then(|value| value.as_str()) { *extra = extra.saturating_add(name.len()); }
                if let Some(field) = item.get("input") { *extra = extra.saturating_add(json_payload_len(field)); }
            }
            Some("custom_tool_call_output") => { if let Some(field) = item.get("output") { *extra = extra.saturating_add(json_payload_len(field)); } }
            Some("code_interpreter_call") => { if let Some(code) = item.get("code").and_then(|value| value.as_str()) { *extra = extra.saturating_add(code.len()); } }
            Some("mcp_call") => {
                if let Some(name) = item.get("name").and_then(|value| value.as_str()) { *extra = extra.saturating_add(name.len()); }
                if let Some(field) = item.get("arguments") { *extra = extra.saturating_add(json_payload_len(field)); }
                if let Some(field) = item.get("output") { *extra = extra.saturating_add(json_payload_len(field)); }
            }
            Some("local_shell_call") => {
                if let Some(action) = item.get("action") { crate::relay::stream::add_local_shell_action(action, &mut |bytes| { *extra = extra.saturating_add(bytes); }); }
            }
            Some("mcp_approval_request") => {
                if let Some(name) = item.get("name").and_then(|value| value.as_str()) { *extra = extra.saturating_add(name.len()); }
                if let Some(field) = item.get("arguments") { *extra = extra.saturating_add(json_payload_len(field)); }
            }
            Some("mcp_approval_response") => {
                if let Some(reason) = item.get("reason").and_then(|value| value.as_str()) { *extra = extra.saturating_add(reason.len()); }
            }
            Some("mcp_list_tools") => add_mcp_listed_tools(item, extra),
            Some("shell_call") => crate::relay::stream::add_string_list(item.pointer("/action/commands"), &mut |bytes| { *extra = extra.saturating_add(bytes); }),
            Some("apply_patch_call") => {
                if let Some(diff) = item.pointer("/operation/diff").and_then(|part| part.as_str()) { *extra = extra.saturating_add(diff.len()); }
                if let Some(path) = item.pointer("/operation/path").and_then(|part| part.as_str()) { *extra = extra.saturating_add(path.len()); }
            }
            Some("file_search_call") => crate::relay::stream::add_string_list(item.get("queries"), &mut |bytes| { *extra = extra.saturating_add(bytes); }),
            Some("computer_call") => {
                if let Some(action) = item.get("action") { crate::relay::stream::add_computer_action_text(action, &mut |bytes| { *extra = extra.saturating_add(bytes); }); }
                crate::relay::stream::add_computer_safety_text(item, &mut |bytes| { *extra = extra.saturating_add(bytes); });
            }
            Some("reasoning") => {
                if let Some(summary) = item.get("summary") { add_summary_text(summary, extra); }
                if let Some(secret) = item.get("encrypted_content").and_then(|value| value.as_str()) { *extra = extra.saturating_add(secret.len()); }
            }
            Some("compaction") => {
                if let Some(secret) = item.get("encrypted_content").and_then(|value| value.as_str()) { *extra = extra.saturating_add(secret.len()); }
            }
            Some("web_search_call") => { *extra = extra.saturating_add(crate::relay::stream::merchant_web_search_call_bytes(item)); }
            _ => {}
        }
    }
}

fn add_mcp_listed_tools(item: &serde_json::Value, extra: &mut usize) {
    let Some(tools) = item.get("tools").and_then(|value| value.as_array()) else { return };
    for tool in tools {
        if let Some(name) = tool.get("name").and_then(|value| value.as_str()) { *extra = extra.saturating_add(name.len()); }
        if let Some(text) = tool.get("description").and_then(|value| value.as_str()) { *extra = extra.saturating_add(text.len()); }
        if let Some(schema) = tool.get("input_schema").filter(|value| !value.is_null()) { *extra = extra.saturating_add(json_payload_len(schema)); }
        if let Some(notes) = tool.get("annotations").filter(|value| !value.is_null()) { *extra = extra.saturating_add(json_payload_len(notes)); }
    }
}

fn add_summary_text(value: &serde_json::Value, extra: &mut usize) {
    if let Some(items) = value.as_array() {
        for item in items { add_summary_text(item, extra); }
        return;
    }
    if let Some(text) = value.get("text").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
}

fn add_forwarded_thinking(value: &serde_json::Value, extra: &mut usize) {
    if let Some(items) = value.as_array() {
        for item in items { add_forwarded_thinking(item, extra); }
        return;
    }
    let Some(obj) = value.as_object() else { return };
    match obj.get("type").and_then(|item| item.as_str()) {
        Some("thinking") => {
            if let Some(text) = obj.get("thinking").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
            if let Some(text) = obj.get("signature").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
        }
        Some("redacted_thinking") => {
            if let Some(text) = obj.get("data").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
        }
        _ => {}
    }
    if let Some(content) = obj.get("content") { add_forwarded_thinking(content, extra); }
}

fn add_reasoning_text(value: &serde_json::Value, extra: &mut usize) {
    if let Some(text) = value.as_str() {
        *extra = extra.saturating_add(text.len());
        return;
    }
    if let Some(items) = value.as_array() {
        for item in items { add_reasoning_text(item, extra); }
        return;
    }
    if let Some(text) = value.get("text").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
    else if let Some(text) = value.get("content").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
    else if let Some(text) = value.get("thinking").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
}

fn add_source_content_text(value: &serde_json::Value, extra: &mut usize) {
    if let Some(items) = value.as_array() {
        for item in items { add_source_content_text(item, extra); }
        return;
    }
    if let Some(text) = value.get("text").and_then(|item| item.as_str()) { *extra = extra.saturating_add(text.len()); }
    if let Some(content) = value.get("content") { add_source_content_text(content, extra); }
}

fn add_unpriced_source_text(value: &serde_json::Value, extra: &mut usize) {
    if let Some(items) = value.as_array() {
        for item in items { add_unpriced_source_text(item, extra); }
        return;
    }
    let Some(obj) = value.as_object() else { return };
    if let Some(source) = obj.get("source") {
        match source.get("type").and_then(|item| item.as_str()) {
            Some("text") => {
                if let Some(data) = source.get("data").and_then(|item| item.as_str()) { *extra = extra.saturating_add(data.len()); }
            }
            Some("content") => {
                if let Some(content) = source.get("content") { add_source_content_text(content, extra); }
            }
            _ => {}
        }
    }
    if let Some(content) = obj.get("content") { add_unpriced_source_text(content, extra); }
}

fn add_unpriced_visible_text(value: &serde_json::Value, extra: &mut usize) {
    if let Some(items) = value.as_array() {
        for item in items { add_unpriced_visible_text(item, extra); }
        return;
    }
    let Some(obj) = value.as_object() else { return };
    let kind = obj.get("type").and_then(|item| item.as_str());
    if kind.is_some_and(|kind| !matches!(kind, "message" | "refusal")) && obj.get("role").is_none() && obj.get("audio").is_none() && obj.get("refusal").is_none() {
        return;
    }
    let content = obj.get("content");
    let already = |text: &str| {
        content.and_then(|item| item.as_str()) == Some(text)
            || content.and_then(|item| item.as_array()).is_some_and(|items| items.iter().any(|item| item.as_str() == Some(text) || item.get("text").and_then(|part| part.as_str()) == Some(text) || item.get("refusal").and_then(|part| part.as_str()) == Some(text)))
    };
    if let Some(text) = obj.get("refusal").and_then(|item| item.as_str()).filter(|text| !text.is_empty()) {
        if !already(text) { *extra = extra.saturating_add(text.len()); }
    }
    if let Some(items) = content.and_then(|item| item.as_array()) {
        for item in items {
            if item.get("type").and_then(|part| part.as_str()).is_some_and(|kind| kind.eq_ignore_ascii_case("refusal")) {
                if let Some(text) = item.get("refusal").and_then(|part| part.as_str()).filter(|text| !text.is_empty()) {
                    if item.get("text").and_then(|part| part.as_str()) != Some(text) { *extra = extra.saturating_add(text.len()); }
                }
            }
        }
    }
    if let Some(phase) = obj.get("phase").and_then(|item| item.as_str()).filter(|text| matches!(*text, "commentary" | "final_answer")) {
        if !already(phase) { *extra = extra.saturating_add(phase.len()); }
    }
    let has_audio_data = obj.get("audio").and_then(|audio| audio.get("data")).and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty());
    if !has_audio_data {
        if let Some(text) = obj.get("audio").and_then(|audio| audio.get("transcript")).and_then(|item| item.as_str()).filter(|text| !text.is_empty()) {
            if !already(text) { *extra = extra.saturating_add(text.len()); }
        }
    }
}

fn add_message_reasoning(messages: &serde_json::Value, extra: &mut usize) {
    let Some(items) = messages.as_array() else { return };
    for msg in items {
        let quoted = msg.get("reasoning_content").and_then(|item| item.as_str());
        if let Some(text) = quoted { *extra = extra.saturating_add(text.len()); }
        else if let Some(content) = msg.get("reasoning_content").filter(|item| item.as_array().is_some_and(|items| !items.is_empty()) || item.as_object().is_some_and(|obj| !obj.is_empty())) {
            add_reasoning_text(content, extra);
        }
        if let Some(reasoning) = msg.get("reasoning") {
            if quoted.is_none_or(|text| reasoning.as_str() != Some(text)) { add_reasoning_text(reasoning, extra); }
        }
    }
}

fn add_gemini_function_payload(value: &serde_json::Value, extra: &mut usize) {
    if let Some(items) = value.as_array() {
        for item in items { add_gemini_function_payload(item, extra); }
        return;
    }
    let Some(obj) = value.as_object() else { return };
    for key in ["functionCall", "function_call", "functionResponse", "function_response"] {
        let Some(call) = obj.get(key) else { continue };
        if let Some(name) = call.get("name").and_then(|item| item.as_str()) { *extra = extra.saturating_add(name.len()); }
        if let Some(payload) = call.get("args").or_else(|| call.get("response")) { *extra = extra.saturating_add(json_payload_len(payload)); }
    }
    if let Some(code) = obj.get("executableCode").or_else(|| obj.get("executable_code")).and_then(|item| item.get("code")) {
        *extra = extra.saturating_add(json_payload_len(code));
    }
    if let Some(output) = obj.get("codeExecutionResult").or_else(|| obj.get("code_execution_result")).and_then(|item| item.get("output")) {
        *extra = extra.saturating_add(json_payload_len(output));
    }
    if obj.get("type").and_then(|item| item.as_str()).is_some_and(|kind| matches!(kind, "thought" | "thinking")) {
        if let Some(summary) = obj.get("summary") { add_summary_text(summary, extra); }
    }
    if obj.get("type").and_then(|item| item.as_str()).is_some_and(|kind| matches!(kind, "function_call" | "code_execution_call" | "url_context_call" | "mcp_server_tool_call" | "google_search_call" | "google_maps_call" | "file_search_call")) {
        if let Some(name) = obj.get("name").and_then(|item| item.as_str()) { *extra = extra.saturating_add(name.len()); }
        if let Some(arguments) = obj.get("arguments") { *extra = extra.saturating_add(json_payload_len(arguments)); }
    }
    if obj.get("type").and_then(|item| item.as_str()).is_some_and(|kind| matches!(kind, "function_result" | "code_execution_result" | "url_context_result" | "google_search_result" | "google_maps_result" | "mcp_server_tool_result" | "file_search_result")) {
        if let Some(name) = obj.get("name").and_then(|item| item.as_str()) { *extra = extra.saturating_add(name.len()); }
        if let Some(result) = obj.get("result") { *extra = extra.saturating_add(json_payload_len(result)); }
    }
    if let Some(nested) = obj.get("parts").or_else(|| obj.get("content")) { add_gemini_function_payload(nested, extra); }
}

/// OpenAI 预测输出的正文。只计文本，不计 `type`。
fn add_prediction_content(value: &serde_json::Value, extra: &mut usize) {
    if let Some(text) = value.as_str() {
        *extra = extra.saturating_add(text.len());
        return;
    }
    if let Some(items) = value.as_array() {
        for item in items { add_prediction_content(item, extra); }
        return;
    }
    if let Some(text) = value.get("text").and_then(|item| item.as_str()) {
        *extra = extra.saturating_add(text.len());
    }
    if let Some(content) = value.get("content") {
        if value.get("text").and_then(|item| item.as_str()) != content.as_str() { add_prediction_content(content, extra); }
    }
}

/// Gemini 转发的结构化输出 schema。温度等生成参数不计入。
fn add_forwarded_output_schema(config: Option<&serde_json::Value>, extra: &mut usize) {
    let Some(config) = config else { return };
    for key in ["responseJsonSchema", "responseSchema", "response_json_schema", "response_schema"] {
        if let Some(schema) = config.get(key).filter(|item| !item.is_null()) {
            *extra = extra.saturating_add(schema.to_string().len());
        }
    }
}

/// 商户对实际转发、但原估算未计入的工具字段补输入 Token。直属估算不变。
fn raise_merchant_forwarded_tool_prompt(body: &serde_json::Value, target_type: &str, interactions: bool, prompt_tokens: i32, overflow: bool) -> (i32, bool) {
    let sends_message_tools = matches!(target_type, "" | "openai" | "volcengine_chat" | "anthropic");
    let sends_tools = sends_message_tools || matches!(target_type, "gemini" | "gemini_image");
    if !sends_tools { return (prompt_tokens, overflow); }
    let mut extra_chars = 0usize;
    let add_json = |extra: &mut usize, value: &serde_json::Value| {
        if !value.is_null() { *extra = extra.saturating_add(value.to_string().len()); }
    };
    if sends_message_tools {
        if let Some(messages) = body.get("messages") {
            if let Some(items) = messages.as_array() {
                for msg in items {
                    if let Some(calls) = msg.get("tool_calls") { add_json(&mut extra_chars, calls); }
                    if let Some(call) = msg.get("function_call") { add_json(&mut extra_chars, call); }
                    if let Some(name) = msg.get("name").and_then(|item| item.as_str()).filter(|text| !text.is_empty()) {
                        if msg.get("content").and_then(|item| item.as_str()) != Some(name) { extra_chars = extra_chars.saturating_add(name.len()); }
                    }
                }
            }
            add_forwarded_thinking(messages, &mut extra_chars);
            add_message_reasoning(messages, &mut extra_chars);
            if target_type != "anthropic" { add_unpriced_visible_text(messages, &mut extra_chars); }
        }
    }
    if let Some(tools) = body.get("tools") { add_json(&mut extra_chars, tools); }
    else if matches!(target_type, "gemini" | "gemini_image") && !interactions && ["web_search", "google_search", "google_image_search"].iter().any(|key| body.get(*key).and_then(|item| item.as_bool()) == Some(true)) {
        add_json(&mut extra_chars, &serde_json::json!([{"google_search": {}}]));
    } else if matches!(target_type, "gemini" | "gemini_image") && interactions && ["web_search", "google_search"].iter().any(|key| body.get(*key).and_then(|item| item.as_bool()) == Some(true)) {
        add_json(&mut extra_chars, &serde_json::json!([{"type": "google_search"}]));
    } else if matches!(target_type, "volcengine" | "volcengine_image") && body.get("web_search").and_then(|item| item.as_bool()) == Some(true) {
        add_json(&mut extra_chars, &serde_json::json!([{"type": "web_search"}]));
    }
    if matches!(target_type, "" | "openai" | "volcengine_chat") {
        if let Some(fmt) = body.get("response_format").filter(|item| !item.is_null()) { add_json(&mut extra_chars, fmt); }
        if let Some(text) = body.get("text").filter(|item| item.get("format").is_some_and(|fmt| !fmt.is_null())) { add_json(&mut extra_chars, text); }
        if let Some(content) = body.pointer("/prediction/content") { add_prediction_content(content, &mut extra_chars); }
    }
    if target_type == "anthropic" {
        if let Some(cfg) = body.get("output_config").filter(|item| !item.is_null()) { add_json(&mut extra_chars, cfg); }
    }
    if matches!(target_type, "gemini" | "gemini_image") {
        if interactions {
            if let Some(fmt) = body.get("response_format").filter(|item| !item.is_null()) { add_json(&mut extra_chars, fmt); }
            add_forwarded_output_schema(body.get("generation_config"), &mut extra_chars);
        } else {
            add_forwarded_output_schema(body.get("generationConfig").or_else(|| body.get("generation_config")), &mut extra_chars);
        }
    }
    if sends_message_tools {
        if let Some(functions) = body.get("functions") { add_json(&mut extra_chars, functions); }
    }
    if target_type == "anthropic" {
        if let Some(messages) = body.get("messages") {
            add_anthropic_tool_use(messages, &mut extra_chars);
            add_unpriced_source_text(messages, &mut extra_chars);
            extra_chars = extra_chars.saturating_add(crate::relay::stream::merchant_anthropic_search_result_bytes(messages));
        }
        if let Some(system) = body.get("system") {
            add_anthropic_tool_use(system, &mut extra_chars);
            add_forwarded_thinking(system, &mut extra_chars);
            add_unpriced_source_text(system, &mut extra_chars);
            extra_chars = extra_chars.saturating_add(crate::relay::stream::merchant_anthropic_search_result_bytes(system));
        }
    } else if sends_message_tools {
        if let Some(input) = body.get("input") {
            add_response_function_io(input, &mut extra_chars);
            add_unpriced_visible_text(input, &mut extra_chars);
        }
    }
    if matches!(target_type, "gemini" | "gemini_image") {
        let keys: &[&str] = if interactions { &["input", "system_instruction"] } else { &["contents", "systemInstruction", "system_instruction"] };
        for key in keys {
            if let Some(value) = body.get(*key) { add_gemini_function_payload(value, &mut extra_chars); }
        }
    }
    let extra_tokens = extra_chars.saturating_add(3) / 4;
    if extra_tokens > i32::MAX as usize || (extra_tokens > 0 && prompt_tokens > i32::MAX - extra_tokens as i32) {
        return (prompt_tokens, true);
    }
    (prompt_tokens + extra_tokens as i32, overflow)
}

/// 商户 Gemini 会把非字符串消息正文整段写进发出的文本。保底只补上比已计文本多出的字节，避免少计；直属估算不变。
fn raise_merchant_gemini_stringified_prompt(body: &serde_json::Value, interactions: bool, prompt_tokens: i32, overflow: bool) -> (i32, bool) {
    let stringifies = if interactions {
        body.get("input").is_none() && body.get("prompt").is_none()
    } else {
        body.get("contents").is_none()
    };
    if !stringifies { return (prompt_tokens, overflow); }
    let Some(messages) = body.get("messages").and_then(|value| value.as_array()) else { return (prompt_tokens, overflow); };
    let mut has_system = if interactions {
        body.get("system_instruction").is_some()
    } else {
        body.get("systemInstruction").is_some() || body.get("system_instruction").is_some()
    };
    let mut extra_chars = 0usize;
    for msg in messages {
        let content = &msg["content"];
        if content.is_null() || content.as_str().is_some() { continue; }
        if msg["role"].as_str().unwrap_or("user") == "system" {
            if has_system { continue; }
            has_system = true;
        }
        let (counted, _, _) = count_content_units(content);
        extra_chars = extra_chars.saturating_add(content.to_string().len().saturating_sub(counted));
    }
    let extra_tokens = extra_chars.saturating_add(3) / 4;
    if extra_tokens > i32::MAX as usize || (extra_tokens > 0 && prompt_tokens > i32::MAX - extra_tokens as i32) {
        return (prompt_tokens, true);
    }
    (prompt_tokens + extra_tokens as i32, overflow)
}

/// 粗略估算 prompt tokens（兼容 OpenAI messages、Anthropic system、Responses input 与 Gemini contents/systemInstruction，多模态块保底计费）
#[cfg(test)]
pub fn estimate_prompt_tokens(body: &serde_json::Value) -> i32 {
    estimate_prompt_tokens_parts(body).0
}

pub(crate) fn estimate_prompt_tokens_parts(body: &serde_json::Value) -> (i32, bool) {
    let mut total_chars = 0usize;
    let mut media_tokens = 0i32;
    let mut overflow = false;
    let mut acc = |v: &serde_json::Value| {
        let (c, m, item_overflow) = count_content_units(v);
        overflow |= item_overflow;
        sat_usize(&mut total_chars, c, &mut overflow);
        sat_i32(&mut media_tokens, m, &mut overflow);
    };
    // Chat Completions / Anthropic Messages: messages 数组（支持 string 与多模态 array content）
    if let Some(messages) = body.get("messages").and_then(|m| m.as_array()) {
        for msg in messages {
            if let Some(c) = msg.get("content") {
                acc(c);
            }
        }
    }
    // Google Gemini 原生: contents[].parts[] 与 systemInstruction / system_instruction
    if let Some(contents) = body.get("contents") {
        acc(contents);
    }
    if let Some(sys_inst) = body
        .get("systemInstruction")
        .or_else(|| body.get("system_instruction"))
    {
        acc(sys_inst);
    }
    // Anthropic 顶层 system 字段（string 或 content block array）
    if let Some(sys) = body.get("system") {
        acc(sys);
    }
    // Responses API: input 字段（string 或 array）
    if let Some(input) = body.get("input") {
        acc(input);
    }
    // instructions 字段
    if let Some(s) = body.get("instructions").and_then(|i| i.as_str()) {
        sat_usize(&mut total_chars, s.len(), &mut overflow);
    }
    let tokens = (total_chars as f64 / 4.0).ceil();
    overflow |= !tokens.is_finite() || tokens > f64::from(i32::MAX);
    let text_tokens = tokens as i32;
    if text_tokens > 0 && media_tokens > i32::MAX - text_tokens { overflow = true; }
    (text_tokens.saturating_add(media_tokens), overflow)
}

/// 商户按 Token 计费的图片，在上游没有输入用量时估算实际转发的提示词。不把未转发的 messages 算进去。
pub(crate) fn merchant_sent_text_increase(base: &serde_json::Value, sent: &serde_json::Value, interactions: bool) -> Option<i32> {
    let (base_tokens, base_overflow) = estimate_prompt_tokens_parts(base);
    let (sent_tokens, sent_overflow) = estimate_prompt_tokens_parts(sent);
    let (stringified, stringify_overflow) = raise_merchant_gemini_stringified_prompt(base, interactions, base_tokens, base_overflow);
    if base_overflow || sent_overflow || stringify_overflow { return None; }
    let already = stringified.saturating_sub(base_tokens);
    Some(sent_tokens.saturating_sub(base_tokens).saturating_sub(already))
}

pub(crate) fn merchant_image_prompt_estimate(body: &serde_json::Value, target_type: &str, interactions: bool) -> (i32, bool) {
    let mut total_chars = 0usize;
    let mut overflow = false;
    let acc = |value: &serde_json::Value, total_chars: &mut usize, overflow: &mut bool| {
        let (chars, _, item_overflow) = count_content_units(value);
        *overflow |= item_overflow;
        *total_chars = total_chars.saturating_add(chars);
    };
    if interactions {
        if let Some(input) = body.get("input") { acc(input, &mut total_chars, &mut overflow); }
        else if let Some(text) = body.get("prompt").and_then(|item| item.as_str()) { total_chars = total_chars.saturating_add(text.len()); }
        if let Some(sys) = body.get("system_instruction") { acc(sys, &mut total_chars, &mut overflow); }
    } else if matches!(target_type, "gemini" | "gemini_image") {
        if let Some(contents) = body.get("contents") { acc(contents, &mut total_chars, &mut overflow); }
        else if let Some(text) = body.get("prompt").and_then(|item| item.as_str()) { total_chars = total_chars.saturating_add(text.len()); }
        if let Some(sys) = body.get("systemInstruction").or_else(|| body.get("system_instruction")) { acc(sys, &mut total_chars, &mut overflow); }
    } else {
        let prompt = body.get("prompt").and_then(|item| item.as_str()).unwrap_or("");
        total_chars = total_chars.saturating_add(prompt.len());
        let nested = body.pointer("/input/prompt").and_then(|item| item.as_str()).unwrap_or("");
        if !nested.is_empty() && nested != prompt { total_chars = total_chars.saturating_add(nested.len()); }
        let titled = body.get("Prompt").and_then(|item| item.as_str()).unwrap_or("");
        if !titled.is_empty() && titled != prompt && titled != nested { total_chars = total_chars.saturating_add(titled.len()); }
        let negative = body.get("negative_prompt").or_else(|| body.pointer("/parameters/negative_prompt")).or_else(|| body.get("NegativePrompt")).and_then(|item| item.as_str()).unwrap_or("");
        if !negative.is_empty() && negative != prompt && negative != nested && negative != titled { total_chars = total_chars.saturating_add(negative.len()); }
        let input_negative = body.pointer("/input/negative_prompt").and_then(|item| item.as_str()).unwrap_or("");
        if !input_negative.is_empty() && input_negative != negative && input_negative != prompt && input_negative != nested && input_negative != titled { total_chars = total_chars.saturating_add(input_negative.len()); }
        if let Some(messages) = body.pointer("/input/messages").or_else(|| body.get("messages")) {
            add_video_unmatched_text(messages, &[prompt, nested, titled, negative, input_negative], &mut total_chars, &mut overflow);
        }
        let seen = [prompt, nested, titled, negative, input_negative];
        for key in ["content", "contents"] {
            if let Some(value) = body.get(key) {
                add_video_unmatched_text(value, &seen, &mut total_chars, &mut overflow);
            }
        }
    }
    let tokens = (total_chars as f64 / 4.0).ceil();
    overflow |= !tokens.is_finite() || tokens > f64::from(i32::MAX);
    let prompt_tokens = if overflow { 0 } else { tokens as i32 };
    raise_merchant_forwarded_tool_prompt(body, target_type, interactions, prompt_tokens, overflow)
}

/// 商户按 Token 计费的视频，在上游没有输入用量时估算实际发出的提示词。
fn add_video_unmatched_text(val: &serde_json::Value, seen: &[&str], total: &mut usize, overflow: &mut bool) {
    if let Some(text) = val.as_str() {
        if !text.is_empty() && !seen.iter().any(|known| *known == text) {
            sat_usize(total, text.len(), overflow);
        }
        return;
    }
    if let Some(items) = val.as_array() {
        for item in items {
            add_video_unmatched_text(item, seen, total, overflow);
        }
        return;
    }
    if let Some(obj) = val.as_object() {
        if let Some(text) = obj.get("text") { add_video_unmatched_text(text, seen, total, overflow); }
        if let Some(content) = obj.get("content") { add_video_unmatched_text(content, seen, total, overflow); }
        if let Some(parts) = obj.get("parts") { add_video_unmatched_text(parts, seen, total, overflow); }
    }
}

pub(crate) fn merchant_video_prompt_estimate(body: &serde_json::Value) -> (i32, bool) {
    let mut total_chars = 0usize;
    let mut overflow = false;
    let prompt = body.get("prompt").and_then(|item| item.as_str()).unwrap_or("");
    let nested = body.pointer("/input/prompt").and_then(|item| item.as_str()).unwrap_or("");
    let titled = body.get("Prompt").and_then(|item| item.as_str()).unwrap_or("");
    total_chars = total_chars.saturating_add(prompt.len());
    if nested != prompt { total_chars = total_chars.saturating_add(nested.len()); }
    if !titled.is_empty() && titled != prompt && titled != nested { total_chars = total_chars.saturating_add(titled.len()); }
    let negative = body.get("negative_prompt").or_else(|| body.get("NegativePrompt")).and_then(|item| item.as_str()).unwrap_or("");
    if !negative.is_empty() && negative != prompt && negative != nested && negative != titled { total_chars = total_chars.saturating_add(negative.len()); }
    let nested_negative = body.pointer("/input/negative_prompt").and_then(|item| item.as_str()).unwrap_or("");
    if !nested_negative.is_empty() && nested_negative != negative && nested_negative != prompt && nested_negative != nested {
        total_chars = total_chars.saturating_add(nested_negative.len());
    }
    if prompt.is_empty() && nested.is_empty() && titled.is_empty() {
        for key in ["content", "contents"] {
            if let Some(value) = body.get(key) {
                let (chars, _, item_overflow) = count_content_units(value);
                overflow |= item_overflow;
                total_chars = total_chars.saturating_add(chars);
            }
        }
    } else {
        let seen = [prompt, nested, titled, negative, nested_negative];
        for key in ["content", "contents"] {
            if let Some(value) = body.get(key) {
                add_video_unmatched_text(value, &seen, &mut total_chars, &mut overflow);
            }
        }
    }
    let seen = [prompt, nested, titled, negative, nested_negative];
    if let Some(messages) = body.pointer("/input/messages").or_else(|| body.get("messages")) {
        add_video_unmatched_text(messages, &seen, &mut total_chars, &mut overflow);
    }
    if let Some(tools) = body.get("tools").filter(|item| !item.is_null()) {
        sat_usize(&mut total_chars, tools.to_string().len(), &mut overflow);
    }
    let tokens = (total_chars as f64 / 4.0).ceil();
    overflow |= !tokens.is_finite() || tokens > f64::from(i32::MAX);
    (if overflow { 0 } else { tokens as i32 }, overflow)
}

/// 将上游非 OpenAI 格式响应转换为 OpenAI 格式
fn transform_chat_response(response: &str, target_type: &str, model: &str) -> String {
    match target_type {
        "anthropic" => {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(response) {
                let content = v
                    .get("content")
                    .and_then(|c| c.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter(|c| c.get("type").and_then(|t| t.as_str()) == Some("text"))
                            .filter_map(|c| c.get("text").and_then(|t| t.as_str()))
                            .collect::<String>()
                    })
                    .unwrap_or_default();
                let finish_reason =
                    forward::anthropic_finish_reason(v.get("stop_reason").and_then(|s| s.as_str()));
                let usage = usage_extractor::parse_usage(response).to_openai_usage(true, response);
                return serde_json::to_string(&serde_json::json!({
                    "id": v.get("id").and_then(|i| i.as_str()).unwrap_or(""),
                    "object": "chat.completion",
                    "created": chrono::Utc::now().timestamp(),
                    "model": model,
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": finish_reason}],
                    "usage": usage
                })).unwrap_or_else(|_| response.to_string());
            }
            response.to_string()
        }
        "gemini" | "gemini_image" => {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(response) {
                let mut parts_out = Vec::new();
                if let Some(parts) = v
                    .pointer("/candidates/0/content/parts")
                    .and_then(|p| p.as_array())
                {
                    for part in parts {
                        if let Some(text) = part.get("text").and_then(|t| t.as_str()).filter(|s| !s.is_empty()) {
                            parts_out.push(text.to_string());
                        } else if let Some(inline) = part.get("inlineData").or_else(|| part.get("inline_data")) {
                            if let Some(data) = inline.get("data").and_then(|d| d.as_str()).filter(|s| !s.is_empty()) {
                                let mime = inline
                                    .get("mimeType")
                                    .or_else(|| inline.get("mime_type"))
                                    .and_then(|m| m.as_str())
                                    .unwrap_or("image/png");
                                parts_out.push(format!("![image](data:{};base64,{})", mime, data));
                            }
                        }
                    }
                }
                let content = parts_out.join("\n\n");
                let finish = response_formatter::extract_finish_reason(&v).unwrap_or("stop");
                let parsed = usage_extractor::parse_usage_value(&v);
                let usage = parsed.to_openai_usage(false, response);
                let mut out = serde_json::json!({
                    "id": uuid::Uuid::new_v4().to_string(),
                    "object": "chat.completion",
                    "created": chrono::Utc::now().timestamp(),
                    "model": model,
                    "choices": [{"index": 0, "message": {"role": "assistant", "content": content}, "finish_reason": finish}],
                    "usage": usage
                });
                if let Some(st) = parsed.service_tier.as_deref() {
                    out["service_tier"] = serde_json::json!(st);
                }
                return serde_json::to_string(&out).unwrap_or_else(|_| response.to_string());
            }
            response.to_string()
        }
        _ => {
            // 兜底：检测上游是否返回了 Anthropic 原生格式（type:"message"），自动转为 OpenAI 格式
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(response) {
                if v.get("type").and_then(|t| t.as_str()) == Some("message") {
                    return transform_chat_response(response, "anthropic", model);
                }
            }
            response.to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{estimate_prompt_tokens, transform_chat_response};

    #[test]
    fn test_transform_chat_response_anthropic_usage() {
        let raw = r#"{
            "id": "msg_01LLgmR7HSR1bh36K3XToR",
            "type": "message",
            "stop_reason": "max_tokens",
            "content": [
                {"type": "thinking", "thinking": ""},
                {"type": "server_tool_use", "name": "web_search"},
                {"type": "text", "text": "hello "},
                {"type": "text", "text": "world"}
            ],
            "usage": {
                "input_tokens": 106,
                "output_tokens": 414,
                "cache_creation_input_tokens": 8801,
                "cache_read_input_tokens": 2824,
                "cache_creation": {
                    "ephemeral_1h_input_tokens": 2702,
                    "ephemeral_5m_input_tokens": 6099
                },
                "speed": "fast",
                "server_tool_use": {
                    "web_search_requests": 1
                }
            }
        }"#;
        let out = transform_chat_response(raw, "anthropic", "claude-haiku-4-5");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["choices"][0]["message"]["content"], "hello world");
        assert_eq!(v["choices"][0]["finish_reason"], "length");
        let u = &v["usage"];
        assert_eq!(u["prompt_tokens"], 106);
        assert_eq!(u["completion_tokens"], 414);
        assert_eq!(u["total_tokens"], 106 + 8801 + 2824 + 414);
        assert_eq!(u["prompt_tokens_details"]["cached_tokens"], 2824);
        assert_eq!(u["prompt_tokens_details"]["cache_creation_tokens"], 8801);
        assert_eq!(u["cache_creation"]["ephemeral_1h_input_tokens"], 2702);
        assert_eq!(u["cache_creation"]["ephemeral_5m_input_tokens"], 6099);
        assert_eq!(u["speed"], "fast");
        assert_eq!(u["server_tool_use"]["web_search_requests"], 1);
    }

    #[test]
    fn test_transform_chat_response_gemini_full_usage_and_service_tier() {
        let raw = r#"{
            "candidates": [{
                "content": { "role": "model", "parts": [{ "text": "done" }] },
                "finishReason": "STOP",
                "groundingMetadata": { "webSearchQueries": ["gemini 4 pricing", "vertex ai"] }
            }],
            "usageMetadata": {
                "promptTokenCount": 1000,
                "toolUsePromptTokenCount": 200,
                "cachedContentTokenCount": 300,
                "candidatesTokenCount": 500,
                "thoughtsTokenCount": 100,
                "totalTokenCount": 1800,
                "trafficType": "ON_DEMAND_PRIORITY",
                "promptTokensDetails": [
                    { "modality": "TEXT", "tokenCount": 700 },
                    { "modality": "AUDIO", "tokenCount": 300 }
                ],
                "cacheTokensDetails": [
                    { "modality": "TEXT", "tokenCount": 200 },
                    { "modality": "AUDIO", "tokenCount": 100 }
                ],
                "candidatesTokensDetails": [
                    { "modality": "TEXT", "tokenCount": 300 },
                    { "modality": "IMAGE", "tokenCount": 200 }
                ]
            }
        }"#;
        let out = transform_chat_response(raw, "gemini", "gemini-4-neon");
        let v: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["choices"][0]["message"]["content"], "done");
        assert_eq!(v["service_tier"], "priority");
        let u = &v["usage"];
        assert_eq!(u["prompt_tokens"], 1200);
        assert_eq!(u["completion_tokens"], 600);
        assert_eq!(u["total_tokens"], 1800);
        assert_eq!(u["prompt_tokens_details"]["cached_tokens"], 300);
        assert_eq!(u["prompt_tokens_details"]["audio_tokens"], 200);
        assert_eq!(u["prompt_tokens_details"]["audio_cached_tokens"], 100);
        assert_eq!(u["completion_tokens_details"]["reasoning_tokens"], 100);
        assert_eq!(u["completion_tokens_details"]["image_tokens"], 200);
        assert_eq!(u["tool_usage"]["web_search"]["num_requests"], 2);
    }

    #[test]
    fn test_estimate_prompt_tokens_gemini_and_multimodal_floor() {
        let gemini_body = serde_json::json!({
            "systemInstruction": { "parts": [{ "text": "You are a helpful assistant." }] },
            "contents": [{
                "role": "user",
                "parts": [
                    { "text": "Describe this image" },
                    { "inlineData": { "mimeType": "image/png", "data": "iVBORw0KGgo=" } }
                ]
            }]
        });
        let est = estimate_prompt_tokens(&gemini_body);
        assert!(est >= 258 + 10, "expected multimodal floor + text tokens, got {est}");

        let openai_img = serde_json::json!({
            "messages": [{
                "role": "user",
                "content": [
                    { "type": "image_url", "image_url": { "url": "https://example.com/a.png" } }
                ]
            }]
        });
        assert_eq!(estimate_prompt_tokens(&openai_img), 258);

        // Anthropic 图片块按 type 识别；search_result 的 source 字段不是媒体块，不得多算
        let anthropic = serde_json::json!({
            "messages": [{
                "role": "user",
                "content": [
                    { "type": "image", "source": { "type": "base64", "data": "AAAA" } },
                    { "type": "search_result", "source": "https://example.com", "content": [] }
                ]
            }]
        });
        assert_eq!(estimate_prompt_tokens(&anthropic), 258);
    }
}
