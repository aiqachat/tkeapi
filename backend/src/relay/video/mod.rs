/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: POST /v1/video/generations（对外主入口）；POST /v1/videos 与 POST /v1/videos/generations 为 OpenAI 兼容别名
//! - `mod.rs` — `video_generations`、黄金 8 步编排与连接保护提交闭环
//! - `helpers.rs` — 入口解析、样片溯源、规格门禁、按秒预扣校验、素材转换与 ComfyUI 隔离
//! - `tests.rs` — 视频入口纯函数单元测试

mod helpers;
#[cfg(test)]
mod tests;

use super::cascade::{
    cascade_check_resolution, cascade_check_video_quality_fps,
};
use super::{cascade, forward, ha, proxy, router, upstream_headers};
#[cfg(feature = "plugin_volcengine_enhance")]
use crate::api::plugins::{
    apply_volc_enhance_path, link_volcengine_enhance_log,
};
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

#[cfg(feature = "commercial_plugins")]
pub(crate) async fn verify_merchant_video_cascade_pricing(state: &AppState, log_id: Option<i64>, user_id: &str, merchant_id: i64, tag: &str) -> AppResult<()> {
    let verified: AppResult<()> = async {
        let candidate = crate::relay::cascade::merchant_cascade_pricing_from_tag(tag)
            .map_err(|_| AppError::Conflict("商户级联价格凭证无效，请核对任务".into()))?;
        let id = log_id.ok_or_else(|| AppError::Conflict("商户预扣日志不存在".into()))?;
        let frozen: Option<String> = sqlx::query_scalar("SELECT billing_features FROM logs WHERE id = $1 AND user_id = $2 AND merchant_id = $3 AND status_code = 0 AND is_completed = 0")
            .bind(id).bind(user_id).bind(merchant_id).fetch_one(&state.db.pool).await?;
        let frozen: serde_json::Value = frozen.as_deref().and_then(|value| serde_json::from_str(value).ok())
            .ok_or_else(|| AppError::Conflict("商户级联价格凭证缺失，请核对任务".into()))?;
        if frozen.get("locked_cascade_pricing").filter(|value| !value.is_null()) != candidate.as_ref() {
            return Err(AppError::Conflict("商户级联价格已变化，请核对任务".into()));
        }
        Ok(())
    }.await;
    if verified.is_err() {
        super::mark_merchant_submission_uncertain(state, log_id, merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await;
        if let Some(id) = log_id { state.in_flight_logs.remove(&id); }
    }
    verified
}

#[cfg(feature = "commercial_plugins")]
fn media_field_count(value: &serde_json::Value) -> i32 {
    let one = |item: &serde_json::Value| item.as_str().is_some_and(|text| !text.trim().is_empty()) || item.get("url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.get("image_url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) || item.pointer("/image_url/url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty());
    if let Some(items) = value.as_array() {
        items.iter().filter(|item| one(item)).fold(0i32, |count, _| count.saturating_add(1))
    } else if one(value) { 1 } else { 0 }
}

#[cfg(feature = "commercial_plugins")]
fn volcengine_frames_seconds(body: &serde_json::Value) -> Option<f64> {
    let draft_task = body.get("draft_task_id").is_some() || body.get("content").and_then(|value| value.as_array()).is_some_and(|items| items.iter().any(|item| item.get("type").and_then(|kind| kind.as_str()) == Some("draft_task")));
    if draft_task { return None; }
    let mut frames = body.get("frames").and_then(|value| value.as_f64().or_else(|| value.as_i64().map(|number| number as f64))).filter(|frames| frames.is_finite() && *frames > 0.0);
    let mut read = |text: &str| {
        let mut iter = text.split_whitespace();
        while let Some(token) = iter.next() {
            let raw = if token == "--frames" { iter.next() } else { token.strip_prefix("--frames=") };
            if let Some(raw) = raw {
                if let Ok(number) = raw.trim().parse::<f64>() {
                    if number.is_finite() && number > 0.0 {
                        frames = Some(frames.unwrap_or(0.0).max(number));
                    }
                }
            }
        }
    };
    if let Some(text) = body.get("prompt").and_then(|value| value.as_str()) { read(text); }
    if let Some(items) = body.get("content").and_then(|value| value.as_array()) {
        for item in items {
            if let Some(text) = item.get("text").and_then(|value| value.as_str()) { read(text); }
        }
    }
    frames.map(|frames| frames / 24.0).filter(|seconds| seconds.is_finite() && *seconds > 0.0)
}

#[cfg(feature = "commercial_plugins")]
fn bytefor_sent_image_count(body: &serde_json::Value) -> i32 {
    let fields = ["images", "image_urls", "image_url", "image"];
    let Some((chosen, count)) = fields.iter().find_map(|field| {
        let count = body.get(*field).map(media_field_count).unwrap_or(0);
        (count > 0).then_some((*field, count))
    }) else { return 0 };
    let extra = |field: &str| if field == chosen { 0 } else { body.get(field).map(media_field_count).unwrap_or(0) };
    count.saturating_add(extra("image")).saturating_add(extra("image_url"))
}

#[cfg(feature = "commercial_plugins")]
fn atp_sent_image_count(body: &serde_json::Value) -> Option<i32> {
    if let Some(items) = body.get("content").and_then(|value| value.as_array()) {
        let count = items.iter().filter(|item| item.is_object() && matches!(item.get("type").and_then(|kind| kind.as_str()), Some("first_frame" | "last_frame" | "refer_image" | "image_url" | "image"))).count();
        return i32::try_from(count).ok();
    }
    if let Some(media) = body.pointer("/input/media").and_then(|value| value.as_array()) {
        let count = media.iter().filter(|item| matches!(item.get("type").and_then(|kind| kind.as_str()), Some("first_frame" | "last_frame" | "reference_image")) && item.get("url").and_then(|url| url.as_str()).is_some_and(|url| !url.is_empty())).count();
        return i32::try_from(count).ok();
    }
    i32::try_from(crate::relay::forward::collect_urls(body, &["images", "image_urls", "image_url", "image"]).len()).ok()
}

#[cfg(feature = "commercial_plugins")]
fn sent_content_image_count(body: &serde_json::Value) -> Option<i32> {
    let content = crate::relay::forward::build_content_array(body);
    let items = content.as_array()?;
    let count = items.iter().filter(|item| matches!(item.get("type").and_then(|kind| kind.as_str()), Some("first_frame" | "last_frame" | "refer_image" | "image_url" | "image"))).count();
    i32::try_from(count).ok()
}

#[cfg(feature = "commercial_plugins")]
fn tencent_video_file_image_count(files: &[serde_json::Value]) -> i32 {
    files.iter().filter(|item| {
        let category = item.get("Category").and_then(|value| value.as_str()).unwrap_or("");
        if category.eq_ignore_ascii_case("Audio") || category.eq_ignore_ascii_case("Video") { return false; }
        item.get("Url").and_then(|value| value.as_str()).is_some_and(|text| !text.is_empty()) || item.get("Base64").and_then(|value| value.as_str()).is_some_and(|text| !text.is_empty())
    }).fold(0i32, |count, _| count.saturating_add(1))
}

#[cfg(feature = "commercial_plugins")]
fn tencent_enhance_prompt_enabled(body: &serde_json::Value) -> bool {
    if let Some(value) = body.get("EnhancePrompt").and_then(|value| value.as_str()) {
        return value.eq_ignore_ascii_case("enabled");
    }
    let Some(value) = body.get("prompt_extend").or_else(|| body.get("enhance_prompt")) else { return false };
    value.as_bool().unwrap_or(false) || value.as_str() == Some("true") || value.as_str().is_some_and(|text| text.eq_ignore_ascii_case("enabled"))
}

#[cfg(feature = "commercial_plugins")]
fn priced_duration(value: &serde_json::Value) -> Option<f64> {
    crate::relay::usage_extractor::extract_request_features(&serde_json::json!({ "duration": value })).duration_seconds.filter(|seconds| seconds.is_finite() && *seconds > 0.0)
}

#[cfg(feature = "commercial_plugins")]
fn kling_settings_duration(body: &serde_json::Value) -> Option<f64> {
    body.pointer("/settings/duration").and_then(priced_duration)
}

#[cfg(feature = "commercial_plugins")]
fn resolution_at(body: &serde_json::Value, pointer: &str) -> Option<String> {
    body.pointer(pointer).and_then(|value| crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": value })))
}

#[cfg(feature = "commercial_plugins")]
fn apply_explicit_resolution(features: &mut crate::relay::usage_extractor::ExtractedFeatures, resolution: Option<String>) -> bool {
    let Some(resolution) = resolution else { return false };
    if features.resolution.as_deref() == Some(resolution.as_str()) { return false; }
    features.resolution = Some(resolution);
    true
}

#[cfg(feature = "commercial_plugins")]
fn sent_resolution_differs(features: &crate::relay::usage_extractor::ExtractedFeatures, sent: &str) -> bool {
    !features.resolution.as_deref().is_some_and(|current| current.eq_ignore_ascii_case(sent))
}

#[cfg(feature = "commercial_plugins")]
fn dashscope_parameter_duration(body: &serde_json::Value) -> Option<f64> {
    body.pointer("/parameters/duration").and_then(priced_duration)
}

#[cfg(feature = "commercial_plugins")]
fn atp_sent_duration(value: &serde_json::Value) -> Option<f64> {
    let seconds = value.as_i64().or_else(|| value.as_f64().map(|seconds| seconds as i64))?;
    (seconds > 0).then_some(seconds as f64)
}

#[cfg(feature = "commercial_plugins")]
fn atp_written_seconds(body: &serde_json::Value) -> i64 {
    let numeric = |value: &serde_json::Value| value.as_i64().or_else(|| value.as_f64().map(|seconds| seconds as i64));
    body.pointer("/parameters/duration").and_then(numeric).or_else(|| body.get("duration").and_then(numeric)).unwrap_or(5)
}

#[cfg(feature = "commercial_plugins")]
fn token103_written_seconds(body: &serde_json::Value) -> i64 {
    body.get("duration").or_else(|| body.pointer("/settings/duration")).and_then(|value| value.as_i64().or_else(|| value.as_str().and_then(|text| text.trim().trim_end_matches('s').parse().ok()))).unwrap_or(5)
}

#[cfg(feature = "commercial_plugins")]
fn jimeng_frames_seconds(body: &serde_json::Value) -> Option<f64> {
    let frames = body.get("frames")?.as_f64().or_else(|| body.get("frames")?.as_i64().map(|frames| frames as f64))?;
    if !frames.is_finite() || frames <= 0.0 { return None; }
    let seconds = if (frames - 121.0).abs() < 1e-3 { 5.0 } else if (frames - 241.0).abs() < 1e-3 { 10.0 } else { (frames - 1.0) / 24.0 };
    (seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

#[cfg(feature = "commercial_plugins")]
fn passthrough_media_image_count(body: &serde_json::Value, include_top_level_media: bool) -> i32 {
    let count_items = |items: &[serde_json::Value]| items.iter().filter(|item| {
        matches!(item.get("type").and_then(|kind| kind.as_str()), Some("first_frame" | "last_frame" | "reference_image"))
            && item.get("url").and_then(|url| url.as_str()).is_some_and(|url| !url.is_empty())
    }).count() as i32;
    if body.get("input").is_some() {
        return body.pointer("/input/media").and_then(|value| value.as_array()).map(|items| count_items(items)).unwrap_or(0);
    }
    if include_top_level_media {
        return body.get("media").and_then(|value| value.as_array()).map(|items| count_items(items)).unwrap_or(0);
    }
    0
}

#[cfg(feature = "commercial_plugins")]
fn kling_unmerged_content_images(body: &serde_json::Value) -> i32 {
    fn walk(items: &[serde_json::Value]) -> i32 {
        items.iter().fold(0i32, |count, item| {
            let own = i32::from(matches!(item.get("type").and_then(|kind| kind.as_str()), Some("first_frame" | "last_frame" | "refer_image" | "image_url" | "image")));
            let nested = item.get("content").and_then(|value| value.as_array()).map(|items| walk(items)).unwrap_or(0);
            count.saturating_add(own).saturating_add(nested)
        })
    }
    body.get("contents").and_then(|value| value.as_array()).map(|items| walk(items)).unwrap_or(0)
}

#[cfg(feature = "commercial_plugins")]
fn kling_passthrough_reference_images(body: &serde_json::Value) -> i32 {
    fn walk(items: &[serde_json::Value]) -> i32 {
        items.iter().fold(0i32, |count, item| {
            let own = i32::from(item.get("type").and_then(|kind| kind.as_str()) == Some("reference_image"));
            let nested = item.get("content").and_then(|value| value.as_array()).map(|items| walk(items)).unwrap_or(0);
            count.saturating_add(own).saturating_add(nested)
        })
    }
    body.get("contents").and_then(|value| value.as_array()).map(|items| walk(items)).unwrap_or(0)
}

#[cfg(feature = "commercial_plugins")]
fn kling_middle_frame_count(body: &serde_json::Value) -> i32 {
    let Some(items) = body.get("contents").and_then(|value| value.as_array()) else { return 0 };
    items.iter().map(|item| {
        let own = i32::from(item.get("type").and_then(|kind| kind.as_str()) == Some("middle_frame"));
        let nested = item.get("content").and_then(|value| value.as_array()).map(|children| children.iter().filter(|child| child.get("type").and_then(|kind| kind.as_str()) == Some("middle_frame")).count() as i32).unwrap_or(0);
        own.saturating_add(nested)
    }).fold(0, i32::saturating_add)
}

async fn probe_fal_reference_features(client: &reqwest::Client, body: &serde_json::Value, require_all: bool) -> Result<crate::relay::usage_extractor::ExtractedFeatures, String> {
    let mut features = crate::relay::usage_extractor::extract_request_features(body);
    let video_urls = proxy::extract_request_video_urls(body, require_all)?;
    let audio_urls = proxy::extract_request_audio_urls(body, require_all)?;
    if !video_urls.is_empty() || !audio_urls.is_empty() {
        let (video_seconds, audio_seconds) = tokio::try_join!(
            proxy::sum_remote_media_duration(client, &video_urls, require_all),
            proxy::sum_remote_media_duration(client, &audio_urls, require_all),
        )?;
        if video_seconds > 0.0 { features.video_ref_seconds = Some(video_seconds); }
        if audio_seconds > 0.0 { features.audio_ref_seconds = Some(audio_seconds); }
    }
    Ok(features)
}

/// POST /v1/video/generations — Submit a video generation task
pub async fn video_generations(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Response> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // 计数在任务入队前加上，关闭流程不会把「已受理、还没跑到第一行」的提交看成空闲
    let guard = state.relay_drain.enter();
    let job = upstream_headers::propagate_request_log_id(async move {
        let _guard = guard;
        video_generations_job(state, token, uri, headers, body, tx).await;
    });
    #[cfg(feature = "commercial_plugins")]
    tokio::spawn(crate::api::plugins::error_mapping::propagate_relay_error_scope(job));
    #[cfg(not(feature = "commercial_plugins"))]
    tokio::spawn(job);
    match rx.await {
        Ok(r) => r,
        Err(_) => Err(AppError::Internal("视频受理中断".into())),
    }
}

async fn video_generations_job(
    state: Arc<AppState>,
    token: ApiToken,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
    mut body: serde_json::Value,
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
    let log_id = upstream_headers::resolve_request_log_id_with_headers(&headers, Some("视频"));
    let mut client_task_id = String::new();
    let raw_path = uri.path();
    let (entry_path, is_openai_entry) = helpers::normalize_entry_path(raw_path);
    // 必须在补写 body["model"] 前完成原始请求体脱敏，确保落库日志与客户端入参完全一致
    let request_content_str =
        proxy::sanitize_base64(&serde_json::to_string(&body).unwrap_or_default());

    let (model_str, mut db_model, category) =
        match helpers::resolve_entry_model(&state, &token, raw_path, &mut body).await {
            Ok(v) => v,
            Err(e) => bail!(e),
        };
    let model = model_str.as_str();
    // 1. Token 模型权限校验（渠道选择前快速拦截）
    if let Err(e) =
        proxy::check_model_permission(&state, &token, model, &entry_path, Some(category)).await
    {
        bail!(e);
    }

    let ctx = match proxy::get_user_context(&state, &token.user_id, token.team_id).await {
        Ok(v) => v,
        Err(e) => bail!(e),
    };
    if let Err(e) = proxy::require_merchant_pricing(&ctx) {
        bail!(e);
    }

    let mut billing_rule_cache = None;
    let mut access_cache = None;

    let draft = match helpers::resolve_draft_pin(&state, &token, &body, model).await {
        Ok(v) => v,
        Err(e) => bail!(e),
    };
    let helpers::DraftPin { pinned_channel, real_id: draft_real_id, has_video: draft_has_video, duration_seconds: draft_duration } = draft;

    // 循环外一次性提取请求体基础特征与显式分辨率，供路由映射、门禁校验、HA 切渠与预扣/结算全程复用
    let mut base_req_features = crate::relay::usage_extractor::extract_request_features(&body);
    base_req_features.has_video |= draft_has_video;
    base_req_features.duration_seconds = base_req_features.duration_seconds.or(draft_duration);
    let base_req_res = crate::relay::usage_extractor::extract_explicit_resolution(&body);
    let base_duration_secs =
        super::pricing::pre_deduct_video_seconds(base_req_features.duration_seconds);

    let mut ha = crate::relay::ha::HaAttempt::begin(&state, token.high_availability, req_start).await;
    if pinned_channel.is_some() {
        ha.max_attempts = 1;
    }

    while ha.cont() {
        let attempt_start = std::time::Instant::now();
        // 2. 渠道选择（若为样片二阶段则强制锁定原渠道，杜绝跨子渠道漂移）
        let channel = if let Some(ref pc) = pinned_channel {
            ha.on_channel(pc);
            pc.clone()
        } else {
            let mut ha_pool = ha.init_pool();
            if let Some(p) = &mut ha_pool { p.pre_cost_mul = base_duration_secs; }
            match proxy::select_channel_with_db(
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
            }
        };

        // 3. 预扣费检查（带 channel 精确匹配同名模型的预扣费金额，同时复用基准 Model）
        let (mut pre_deduction, resolved_cat) = match proxy::check_access_with_model(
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

        // 转发规则（复用 db_model 避免重查 models 表）
        let mut resolved = match forward::resolve_or_infer_forward(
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
        forward::apply_channel_provider(&mut resolved, &channel);
        if let Err(e) = resolved.check_merchant_access(&channel, ctx.merchant_id) {
            ha.on_access_err(e);
            break;
        }
        #[cfg(feature = "plugin_volcengine_enhance")]
        if resolved.target_type == "volcengine_media_enhance" {
            apply_volc_enhance_path(&mut resolved, model);
        }

        // 模型映射：视频走分辨率/分场景档（复用循环外预提取的 base_req_features；映射关系依赖本轮 Channel/子配）
        let (mut final_resolved_model, mut mapping_source) =
            router::resolve_model_with_features(&channel, model, db_model.as_ref(), &base_req_features);

        let db_rule =
            proxy::get_model_billing_rule(&state, db_model.as_ref(), &mut billing_rule_cache)
                .await
                .cloned();
        forward::resolve_magi_dynamic_path(&mut resolved, &body, raw_path);
        let mut upstream_body: serde_json::Value = forward::transform_request_body(
            &resolved,
            &final_resolved_model,
            &body,
            &resolved_cat,
            db_rule.as_ref(),
            Some(&state.http_client),
        )
        .await;
        helpers::rewrite_draft_task_id(&mut upstream_body, draft_real_id.as_deref());

        macro_rules! bail_pre_err {
            ($err:expr) => {{
                let err: AppError = $err;
                let msg = err.message();
                proxy::record_error_log(
                    &state,
                    &token,
                    Some(&channel),
                    model,
                    err.http_status(),
                    &raw_path,
                    &resolved_cat,
                    &msg,
                )
                .await;
                ha.on_access_err(err);
                break;
            }};
        }

        // 视频模型动态预扣费：自预测（<=0 如火山-1）按10秒预扣防透支，缺省5秒，正数按实际秒数
        let ref_video_secs = if resolved.target_type == "token103_dashscope" {
            match forward::probe_token103_dashscope_ref_video(&state.http_client, &mut upstream_body).await {
                Ok(secs) => secs,
                Err(e) => bail_pre_err!(AppError::BadRequest(e)),
            }
        } else {
            None
        };
        // ArkLin 视频超分直接从规整化后的 upstream_body 提取特征，防止客户端 size 被按图片像素分档污染或伪造 duration 逃逸计费
        let mut req_features = if resolved.target_type == "arklin_video_sr" {
            let mut feat = crate::relay::usage_extractor::extract_request_features(&upstream_body);
            feat.duration_seconds = None;
            feat
        } else {
            crate::relay::usage_extractor::features_from_pre_extracted(
                base_req_features.clone(),
                Some(&upstream_body),
                None,
            )
        };
        req_features.has_video |= draft_has_video;
        if let Some(secs) = ref_video_secs {
            req_features.video_ref_seconds = Some(secs);
        }
        #[cfg(feature = "commercial_plugins")]
        let merchant_audio_on = ctx.merchant_id != 0 && resolved.target_type == "kling_video" && req_features.sound.as_deref() != Some("on") && [&body, &upstream_body].into_iter().any(|value| {
            value.pointer("/settings/audio").or_else(|| value.get("audio")).and_then(|item| item.as_str()).is_some_and(|audio| {
                let audio = audio.trim();
                !audio.is_empty() && !audio.eq_ignore_ascii_case("off") && !audio.eq_ignore_ascii_case("false")
            })
        });
        #[cfg(feature = "commercial_plugins")]
        if merchant_audio_on {
            req_features.sound = Some("on".to_string());
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_kling_content_images = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "kling_video" && ["image", "image_urls", "image_url", "images", "image[]", "image_list", "subject_image_list", "reference_image_urls", "image_reference"].into_iter().any(|field| matches!(body.get(field), Some(value) if value.as_str().is_some_and(|text| !text.is_empty()) || value.as_array().is_some_and(|items| items.iter().any(|item| item.as_str().is_some_and(|text| !text.is_empty()) || item.is_object())) || value.is_object())) {
            let extra = kling_unmerged_content_images(&body);
            if extra > 0 {
                if let Some(count) = req_features.image_ref_count.unwrap_or(0).checked_add(extra) {
                    req_features.image_ref_count = Some(count);
                    req_features.has_image_ref = true;
                    merchant_kling_content_images = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "kling_video" {
            let extra = kling_passthrough_reference_images(&body);
            if extra > 0 {
                if let Some(count) = req_features.image_ref_count.unwrap_or(0).checked_add(extra) {
                    req_features.image_ref_count = Some(count);
                    req_features.has_image_ref = true;
                    merchant_kling_content_images = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let merchant_frame_refs = if ctx.merchant_id != 0 && resolved.target_type == "kling_video" {
            [&body, &upstream_body].into_iter().map(kling_middle_frame_count).max().unwrap_or(0)
        } else { 0 };
        #[cfg(feature = "commercial_plugins")]
        if merchant_frame_refs > 0 {
            if let Some(count) = req_features.image_ref_count.unwrap_or(0).checked_add(merchant_frame_refs) {
                req_features.image_ref_count = Some(count);
                req_features.has_image_ref = true;
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "kling_video" && body.get("contents").is_none() && (resolved.upstream_path.contains("omni-video") || body.get("prompt").is_none() || body.get("settings").is_none()) {
            if let Ok(count) = i32::try_from(crate::relay::forward::collect_urls(&body, &["images", "image_urls", "image_url", "image"]).len()) {
                if req_features.image_ref_count.unwrap_or(0) != count {
                    req_features.image_ref_count = (count > 0).then_some(count);
                    req_features.has_image_ref = count > 0;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let merchant_output_audio = ctx.merchant_id != 0 && !req_features.has_audio && matches!(resolved.target_type.as_str(), "token103_video" | "dashscope") && [&body, &upstream_body].into_iter().any(|value| {
            let item = if resolved.target_type == "dashscope" {
                value.get("audio").or_else(|| value.pointer("/parameters/audio")).or_else(|| value.get("generate_audio"))
            } else {
                value.get("generate_audio").or_else(|| value.pointer("/settings/audio")).or_else(|| value.get("audio"))
            };
            item.is_some_and(|item| item.as_bool() == Some(true) || item.as_str().is_some_and(|text| {
                let text = text.trim();
                text.eq_ignore_ascii_case("true") || text.eq_ignore_ascii_case("on") || text.eq_ignore_ascii_case("native") || text.eq_ignore_ascii_case("auto")
            }))
        });
        #[cfg(feature = "commercial_plugins")]
        if merchant_output_audio {
            req_features.has_audio = true;
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_dashscope_duration = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "dashscope" {
            if let Some(seconds) = [&body, &upstream_body].into_iter().filter_map(dashscope_parameter_duration).reduce(f64::max) {
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                    merchant_dashscope_duration = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_kling_duration = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "kling_video" {
            if let Some(seconds) = [&body, &upstream_body].into_iter().filter_map(kling_settings_duration).reduce(f64::max) {
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                    merchant_kling_duration = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_kling_resolution = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "kling_video" {
            // 样片转正按实际发包档位冻结，缺省分辨率由可灵转发器确定。
            let source = if pinned_channel.is_some() { &upstream_body } else { &body };
            merchant_kling_resolution = apply_explicit_resolution(&mut req_features, resolution_at(source, "/settings/resolution"));
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_dashscope_resolution = ctx.merchant_id != 0 && resolved.target_type == "dashscope" && {
            let from_parameters = apply_explicit_resolution(&mut req_features, resolution_at(&body, "/parameters/resolution"));
            let from_size = !from_parameters && body.get("input").is_none() && body.get("resolution").and_then(|value| value.as_str()).is_none_or(|text| text.trim().is_empty()) && body.get("size").and_then(|value| value.as_str()).is_some_and(|size| {
                let size = size.trim();
                !size.is_empty() && !size.contains(['x', 'X', '*', '×', ':'])
            }) && apply_explicit_resolution(&mut req_features, body.get("size").and_then(|value| value.as_str()).and_then(|size| crate::relay::usage_extractor::extract_resolution(&serde_json::json!({ "resolution": size }))));
            from_parameters || from_size
        };
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "kling_video" && pinned_channel.is_none() && body.pointer("/settings/resolution").and_then(|value| value.as_str()).is_none_or(|text| text.trim().is_empty()) {
            let passthrough = body.get("contents").is_some() || (!resolved.upstream_path.contains("omni-video") && body.get("prompt").is_some() && body.get("settings").is_some());
            if !(passthrough && body.pointer("/settings/resolution").is_some()) {
                let resolution = body.get("resolution").and_then(|value| value.as_str()).filter(|text| !text.trim().is_empty()).unwrap_or("720p");
                if sent_resolution_differs(&req_features, resolution) && apply_explicit_resolution(&mut req_features, Some(resolution.to_string())) {
                    merchant_kling_resolution = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "dashscope" && body.get("input").is_none() && body.get("resolution").is_none() && body.pointer("/parameters/resolution").is_none() && body.get("size").and_then(|value| value.as_str()).is_none_or(|text| text.trim().is_empty()) {
            if sent_resolution_differs(&req_features, "720P") && apply_explicit_resolution(&mut req_features, Some("720P".to_string())) {
                merchant_dashscope_resolution = true;
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_tencent_images = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "tencent_vod_video" {
            if let Some(files) = body.get("FileInfos").and_then(|value| value.as_array()) {
                let count = tencent_video_file_image_count(files);
                if req_features.image_ref_count.unwrap_or(0) != count {
                    req_features.image_ref_count = (count > 0).then_some(count);
                    req_features.has_image_ref = count > 0;
                    merchant_tencent_images = true;
                }
            } else if body.get("FileInfos").is_none() {
                if let Some(count) = crate::relay::forward::tencent_vod_video_built_image_count(&body) {
                    if req_features.image_ref_count.unwrap_or(0) != count {
                        req_features.image_ref_count = (count > 0).then_some(count);
                        req_features.has_image_ref = count > 0;
                    }
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_tencent_resolution = ctx.merchant_id != 0 && resolved.target_type == "tencent_vod_video" && {
            let from_output = apply_explicit_resolution(&mut req_features, resolution_at(&body, "/OutputConfig/Resolution"));
            let from_settings = !from_output && body.get("OutputConfig").is_none() && apply_explicit_resolution(&mut req_features, resolution_at(&body, "/settings/resolution"));
            from_output || from_settings
        };
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "tencent_vod_video" && body.get("OutputConfig").is_none() && body.pointer("/settings/resolution").and_then(|value| value.as_str()).is_none() && body.get("resolution").and_then(|value| value.as_str()).is_none() && sent_resolution_differs(&req_features, "720P") && apply_explicit_resolution(&mut req_features, Some("720P".to_string())) {
            merchant_tencent_resolution = true;
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_tencent_duration = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "tencent_vod_video" {
            let seconds = if body.get("OutputConfig").is_some() {
                body.pointer("/OutputConfig/Duration").and_then(priced_duration)
            } else {
                body.pointer("/settings/duration").and_then(priced_duration)
            };
            if let Some(seconds) = seconds {
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                    merchant_tencent_duration = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let merchant_prompt_extend = ctx.merchant_id != 0 && resolved.target_type == "tencent_vod_video" && !req_features.prompt_extend && tencent_enhance_prompt_enabled(&body);
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_jimeng_images = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "jimeng_video" && (body.get("binary_data_base64").is_some() || body.get("image_urls").is_some()) {
            let count = media_field_count(body.get("binary_data_base64").unwrap_or(&serde_json::Value::Null)).max(media_field_count(body.get("image_urls").unwrap_or(&serde_json::Value::Null)));
            if count > req_features.image_ref_count.unwrap_or(0) {
                req_features.image_ref_count = Some(count);
                req_features.has_image_ref = true;
                merchant_jimeng_images = true;
            }
        } else if ctx.merchant_id != 0 && resolved.target_type == "jimeng_video" {
            let urls = crate::relay::forward::collect_urls(&body, &["images", "image_urls", "image_url", "image"]);
            if let (Some(first), Ok(count)) = (urls.first(), i32::try_from(urls.len())) {
                if count > 0 && req_features.image_ref_count.unwrap_or(0) != count {
                    req_features.image_ref_count = Some(count);
                    req_features.has_image_ref = true;
                }
                if count > 0 && crate::relay::forward::is_b64(first, 1) {
                    merchant_jimeng_images = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if merchant_prompt_extend { req_features.prompt_extend = true; }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "atp_video" {
            if let Some(count) = atp_sent_image_count(&body) {
                if req_features.image_ref_count.unwrap_or(0) != count {
                    req_features.image_ref_count = (count > 0).then_some(count);
                    req_features.has_image_ref = count > 0;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let merchant_atp_resolution = ctx.merchant_id != 0 && resolved.target_type == "atp_video" && body.pointer("/parameters/resolution").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty()) && apply_explicit_resolution(&mut req_features, resolution_at(&body, "/parameters/resolution"));
        #[cfg(feature = "commercial_plugins")]
        let merchant_vidu_resolution = ctx.merchant_id != 0 && resolved.target_type == "vidu" && body.get("resolution").is_none() && apply_explicit_resolution(&mut req_features, Some("540p".to_string()));
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_vidu_reference = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "vidu" {
            if let Some(count) = ["images", "image_urls", "image_url", "image"].into_iter().find_map(|field| {
                let count = body.get(field).map(media_field_count).unwrap_or(0);
                (count > 0).then_some(count)
            }) {
                if req_features.image_ref_count.unwrap_or(0) != count {
                    req_features.image_ref_count = Some(count);
                    req_features.has_image_ref = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_openai_resolution = ctx.merchant_id != 0 && resolved_cat == "视频" && matches!(resolved.target_type.as_str(), "openai" | "apimart") && db_rule.as_ref().map(|rule| rule.billing_type.as_str()) != Some("tokens") && body.get("resolution").is_none() && body.get("draft").and_then(|value| value.as_bool()) == Some(true) && apply_explicit_resolution(&mut req_features, Some("480p".to_string()));
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved_cat == "视频" && matches!(resolved.target_type.as_str(), "openai" | "apimart") && db_rule.as_ref().map(|rule| rule.billing_type.as_str()) != Some("tokens") {
            if body.get("resolution").is_none() && body.get("draft").and_then(|value| value.as_bool()) != Some(true) && apply_explicit_resolution(&mut req_features, Some("720p".to_string())) {
                // 转发在没有 resolution 字段时写入 720p。提示词或嵌套分辨率会在合并时占住更低档，不冻结就会在落库前被重新抽掉。
                merchant_openai_resolution = true;
            }
            let has_draft_task = body.get("draft_task_id").is_some() || body.get("content").and_then(|value| value.as_array()).is_some_and(|items| items.iter().any(|item| item.get("type").and_then(|kind| kind.as_str()) == Some("draft_task")));
            if body.get("duration").is_none() && !has_draft_task && req_features.duration_seconds.is_none_or(|seconds| !seconds.is_finite() || seconds <= 0.0) {
                req_features.duration_seconds = Some(5.0);
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_fal_images = false;
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_fal_video = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "fal_video" {
            let content_images = body.get("content").and_then(|value| value.as_array()).map(|items| items.iter().filter(|item| {
                item.get("type").and_then(|kind| kind.as_str()) == Some("image_url") && [item.get("url"), item.get("image"), item.get("image_url"), item.pointer("/image_url/url")].into_iter().flatten().any(|value| value.as_str().is_some_and(|text| !text.is_empty()) || value.get("url").and_then(|url| url.as_str()).is_some_and(|text| !text.is_empty()))
            }).fold(0i32, |count, _| count.saturating_add(1)));
            let count = if let Some(urls) = body.get("reference_image_urls") {
                Some(media_field_count(urls))
            } else if content_images.is_some_and(|count| count > 0) {
                content_images
            } else {
                ["images", "image_urls", "image_url", "image"].into_iter().find_map(|field| {
                    let count = body.get(field).map(media_field_count).unwrap_or(0);
                    (count > 0).then_some(count)
                })
            };
            if let Some(count) = count {
            if req_features.image_ref_count.unwrap_or(0) != count {
                req_features.image_ref_count = (count > 0).then_some(count);
                req_features.has_image_ref = count > 0;
                if req_features.duration_seconds.is_none() && body.get("duration").is_none() {
                    req_features.duration_seconds = Some(5.0);
                }
                merchant_fal_images = true;
            }
            }
            if let Some(value) = body.get("reference_video_urls").filter(|value| !value.is_null()) {
                let sent = if let Some(text) = value.as_str() {
                    Some(!text.is_empty())
                } else {
                    value.as_array().map(|items| !items.is_empty())
                };
                if let Some(sent) = sent {
                    if req_features.has_video != sent {
                        req_features.has_video = sent;
                        if req_features.duration_seconds.is_none() && body.get("duration").is_none() {
                            req_features.duration_seconds = Some(5.0);
                        }
                        merchant_fal_video = true;
                    }
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "fal_video" && body.get("duration").is_none() && req_features.duration_seconds.is_none_or(|seconds| !seconds.is_finite() || seconds <= 0.0) {
            req_features.duration_seconds = Some(5.0);
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_bytefor_resolution = ctx.merchant_id != 0 && resolved.target_type == "bytefor_video" && body.get("resolution").is_none() && body.get("quality").and_then(|value| value.as_str()).is_some_and(|quality| {
            let quality = quality.trim();
            quality.eq_ignore_ascii_case("hd") || quality.eq_ignore_ascii_case("high")
        }) && apply_explicit_resolution(&mut req_features, Some("1080p".to_string()));
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "bytefor_video" && body.get("resolution").is_none() && !merchant_bytefor_resolution {
            if sent_resolution_differs(&req_features, "720p") && apply_explicit_resolution(&mut req_features, Some("720p".to_string())) {
                merchant_bytefor_resolution = true;
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "bytefor_video" && body.get("duration").is_none() && req_features.duration_seconds.is_none_or(|seconds| !seconds.is_finite() || seconds <= 0.0) {
            req_features.duration_seconds = Some(5.0);
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && matches!(resolved.target_type.as_str(), "volcengine" | "minimax_video" | "token103_video") {
            if let Some(count) = sent_content_image_count(&body) {
                if req_features.image_ref_count.unwrap_or(0) != count {
                    req_features.image_ref_count = (count > 0).then_some(count);
                    req_features.has_image_ref = count > 0;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let merchant_volcengine_resolution = ctx.merchant_id != 0 && resolved.target_type == "volcengine" && body.get("resolution").and_then(|value| value.as_str()).is_none_or(|text| text.trim().is_empty()) && crate::relay::usage_extractor::extract_resolution(&body).is_none() && {
            let draft_task = body.get("draft_task_id").is_some() || body.get("content").and_then(|value| value.as_array()).is_some_and(|items| items.iter().any(|item| item.get("type").and_then(|kind| kind.as_str()) == Some("draft_task")));
            !draft_task && body.get("draft").and_then(|value| value.as_bool()) == Some(true)
        } && apply_explicit_resolution(&mut req_features, Some("480p".to_string()));
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "volcengine" && !merchant_volcengine_resolution && body.get("resolution").and_then(|value| value.as_str()).is_none_or(|text| text.trim().is_empty()) && crate::relay::usage_extractor::extract_resolution(&body).is_none() {
            apply_explicit_resolution(&mut req_features, Some("720p".to_string()));
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_volcengine_frames = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "volcengine" {
            if let Some(seconds) = volcengine_frames_seconds(&body) {
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                    merchant_volcengine_frames = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "token103_video" {
            let written = token103_written_seconds(&body);
            if written > 0 {
                let seconds = written as f64;
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                }
            }
            if req_features.resolution.as_deref().is_none_or(|text| text.trim().is_empty()) {
                apply_explicit_resolution(&mut req_features, Some(crate::relay::usage_extractor::extract_resolution(&body).unwrap_or_else(|| "720p".to_string())));
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_atp_duration = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "atp_video" {
            if let Some(seconds) = body.pointer("/parameters/duration").and_then(atp_sent_duration) {
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                    merchant_atp_duration = true;
                }
            }
            let written = atp_written_seconds(&body);
            if written > 0 {
                let seconds = written as f64;
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_jimeng_duration = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "jimeng_video" {
            if let Some(seconds) = [&body, &upstream_body].into_iter().filter_map(jimeng_frames_seconds).reduce(f64::max) {
                if req_features.duration_seconds.is_none_or(|current| !current.is_finite() || current < seconds) {
                    req_features.duration_seconds = Some(seconds);
                    merchant_jimeng_duration = true;
                }
            }
        }
        #[cfg(feature = "commercial_plugins")]
        let merchant_atp_images = if ctx.merchant_id != 0 && matches!(resolved.target_type.as_str(), "atp_video" | "dashscope") {
            let top_level = resolved.target_type == "dashscope";
            [&body, &upstream_body].into_iter().map(|value| passthrough_media_image_count(value, top_level)).max().unwrap_or(0)
        } else { 0 };
        #[cfg(feature = "commercial_plugins")]
        if merchant_atp_images > req_features.image_ref_count.unwrap_or(0) {
            req_features.image_ref_count = Some(merchant_atp_images);
            req_features.has_image_ref = true;
        }
        #[cfg(feature = "commercial_plugins")]
        let mut merchant_bytefor_images = false;
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "bytefor_video" {
            let count = bytefor_sent_image_count(&body);
            if count > req_features.image_ref_count.unwrap_or(0) {
                req_features.image_ref_count = Some(count);
                req_features.has_image_ref = true;
                merchant_bytefor_images = true;
            }
        }
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_atp_images = 0;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_audio_on = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_frame_refs = 0;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_kling_content_images = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_output_audio = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_dashscope_duration = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_kling_duration = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_kling_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_dashscope_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_tencent_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_tencent_images = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_tencent_duration = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_atp_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_vidu_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_vidu_reference = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_volcengine_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_volcengine_frames = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_openai_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_bytefor_resolution = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_fal_images = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_fal_video = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_atp_duration = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_jimeng_duration = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_jimeng_images = false;
        #[cfg(not(feature = "commercial_plugins"))]
        let merchant_bytefor_images = false;

        let upstream_req_res = base_req_res
            .is_none()
            .then(|| crate::relay::usage_extractor::extract_explicit_resolution(&upstream_body))
            .flatten();
        let req_res = base_req_res.as_deref().or(upstream_req_res.as_deref());

        // 通用视频模型分辨率与画质帧率校验（有计费档位配置且未开启时提前拦截，非分辨率计费全放行）
        if !resolved.is_cascade {
            let check = if db_rule
                .as_ref()
                .is_some_and(|r| r.billing_rule == "video_quality")
            {
                cascade_check_video_quality_fps(db_rule.as_ref(), req_res, req_features.fps)
            } else if let Some(res_str) = req_res {
                cascade_check_resolution(db_rule.as_ref(), "", res_str)
            } else {
                Ok(())
            };
            if let Err(e) = check {
                bail_pre_err!(e);
            }
        }

        // ArkLin 视频超分无入参 duration 且上游结案响应也不返回 duration：
        // 在前置阶段对入参 video_url 探测真实输入视频时长并写入 req_features.duration_seconds，
        // 使按秒预扣与异步结案算费（通过 logs.billing_features）共用真实输入视频秒数
        if resolved.target_type == "arklin_video_sr" {
            let video_urls = match proxy::extract_request_video_urls(&upstream_body, ctx.merchant_id != 0) {
                Ok(urls) => urls,
                Err(e) => bail_pre_err!(AppError::BadRequest(e)),
            };
            if video_urls.is_empty() {
                bail_pre_err!(AppError::BadRequest(
                    "缺少输入视频链接 (input.video_url)".into()
                ));
            }
            match proxy::sum_remote_media_duration(&state.http_client, &video_urls, ctx.merchant_id != 0).await {
                Ok(dur) => {
                    req_features.duration_seconds = Some(if dur > 0.0 { dur } else { 10.0 });
                }
                Err(e) => {
                    bail_pre_err!(AppError::BadRequest(e));
                }
            }
        }
        let duration_seconds =
            super::pricing::pre_deduct_video_seconds(req_features.duration_seconds);
        let unit_pre = pre_deduction;
        if unit_pre > 0.0 {
            pre_deduction = crate::money::round_money(unit_pre * duration_seconds);
            if ha.pending_log_id.is_none()
                && !proxy::funds_cover_pre_deduction(
                    &state,
                    &token,
                    ctx.merchant_id,
                    ctx.balance,
                    pre_deduction,
                    db_model.as_ref(),
                    model,
                )
                .await
            {
                let currency_unit = crate::api::settings::get_currency_settings(&state)
                    .await
                    .currency_unit;
                let wallet_label = if token.team_id > 0 {
                    "团队创建者可用余额不足"
                } else {
                    "账户余额不足"
                };
                let err_msg = format!(
                    "{wallet_label}，视频生成按秒预扣冻结：{}{}/秒 × {:.0}秒 = {}{}",
                    crate::money::format_clean_money(unit_pre),
                    currency_unit,
                    duration_seconds,
                    crate::money::format_clean_money(pre_deduction),
                    currency_unit
                );
                bail_pre_err!(AppError::PaymentRequired(err_msg));
            }
        }

        let cascade_tag_json = if resolved.is_cascade {
            match cascade::prepare_s1(cascade::CascadeS1PrepareCtx {
                state: &state, token: &token, ctx: &ctx, entry_path: &entry_path, model,
                body: &body, upstream_body: &mut upstream_body, resolved: &resolved,
                db_rule: db_rule.as_ref(), req_features: &mut req_features,
                req_res: req_res, has_draft: pinned_channel.is_some(),
            })
            .await
            {
                Ok(v) => Some(v),
                Err(e) => bail_pre_err!(e),
            }
        } else {
            None
        };

        // 转换兜底与级联底座分辨率都已写入正文和 req_features 后，只对齐一次模型
        router::align_sent_model(
            &channel,
            model,
            db_model.as_ref(),
            &req_features,
            &mut upstream_body,
            &mut final_resolved_model,
            &mut mapping_source,
        );

        // 原生端点的 upstream_path 以转发规则为准。只有兼容入口、且命中对应厂商才按载荷改子端点。
        if is_openai_entry {
            forward::resolve_kling_dynamic_path(&mut resolved, &upstream_body);
            if resolved.target_type == "vidu" {
                forward::resolve_vidu_dynamic_path(&mut resolved, &body, Some(&req_features));
            }
        }
        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 && resolved.target_type == "vidu" && resolved.upstream_path.contains("reference2video") && db_rule.as_ref().is_some_and(|rule| rule.billing_rule == "vidu_video") && !req_features.has_video && !req_features.has_audio && req_features.image_ref_count.unwrap_or(0) <= 2 {
            req_features.has_audio = true;
            merchant_vidu_reference = true;
        }

        let preferred_base =
            super::domain_pool::preferred_base_url(&channel.base_url, &channel.backup_base_urls);
        let url = forward::build_upstream_url(
            &preferred_base,
            &resolved,
            &final_resolved_model,
            &channel.api_key,
        );

        // 【一条日志原则】请求前预记录日志（model 记录用户请求的第1个模型 ID）
        let ep = format!(
            "{}|{}",
            raw_path,
            resolved
                .upstream_path
                .replace("${model}", &final_resolved_model)
        );

        if client_task_id.is_empty() && (resolved.fast_response || resolved.is_cascade) {
            client_task_id = super::response_formatter::new_task_id_for_target(&resolved.target_type);
        }

        // plugin_tag：系统任务号标记(快返/级联) / 级联上下文 / 客户端 callback
        let client_cb = super::vendor_callback::extract_client_callback_url(&body);
        let mut plugin_tag = helpers::build_plugin_tag(
            &client_task_id, cascade_tag_json, client_cb.as_deref(), &headers,
        );

        if resolved.upstream_asset_convert && resolved.upstream_asset_binding_id.is_none() {
            bail_pre_err!(AppError::BadRequest("转发规则缺少 upstream_asset_binding_id".into()));
        }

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
                .await {
                Ok(id) => ha.set_pending(Some(id)),
                Err(e) => { ha.on_access_err(e); break; }
            }
            #[cfg(feature = "plugin_volcengine_enhance")]
            if resolved.target_type == "volcengine_media_enhance" {
                if let Some(pk) = ha.pending_log_id {
                    link_volcengine_enhance_log(&state, pk).await;
                }
            }
        } else if let Some(id) = ha.pending_log_id {
            if let Err(e) = proxy::sync_fallback_pending_holds(&state, &token, id, &channel, &mut access_cache).await {
                ha.on_access_err(e);
                break;
            }
        }

        // 上游体根级有 callback_url：改写为系统地址（logs 主键 id）；原地址已存 plugin_tag.cb
        if let (Some(_), Some(pk)) = (&client_cb, ha.pending_log_id) {
            let sys = super::vendor_callback::system_callback_url(
                pk,
                Some(&headers),
                None,
                &state.config.jwt_secret,
            );
            super::vendor_callback::rewrite_upstream_callback(&mut upstream_body, &sys);
        }

        let mut upstream_body_str = proxy::sanitize_base64(&upstream_body.to_string());

        // 在极速响应返回、素材转换及请求上游之前先行完成行锁预扣与实时资金校验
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

        #[cfg(feature = "commercial_plugins")]
        if ctx.merchant_id != 0 {
            if let Err(e) = verify_merchant_video_cascade_pricing(&state, ha.pending_log_id, &token.user_id, ctx.merchant_id, plugin_tag.as_deref().unwrap_or("")).await {
                bail!(e);
            }
        }

        if resolved.fast_response && ha.pending_log_id.is_some() && ctx.merchant_id == 0 {
            if let Some(tx) = ack_tx.take() {
                let ack_body = forward::route_accept_body(raw_path, &client_task_id, model);
                let _ = tx.send(Ok(helpers::build_video_create_response(
                    raw_path, &log_id, None, &client_task_id, ack_body,
                )));
            }
        }

        // 【连接保护】素材转换+上游请求+预扣+落库放独立 task，客户端断开后仍能完成
        let pending_log_id = ha.pending_log_id;
        let mapping_detail: Option<String> =
            mapping_source.map(|src| format!("{}: {} ➞ {}", src, model, final_resolved_model));
        let timeout_ctx = ha.timeout_ctx();
        let fail_buf = ha.buf();
        let cascade_video_urls = cascade::collect_s1_ref_video_urls(&resolved, db_rule.as_ref(), &body);
        let result_rx = super::spawn_protected(&state, &ha, {
            let merchant_id = ctx.merchant_id;
            let (state, token, ep) = (state.clone(), token.clone(), ep.clone());
            let (model, raw_path, resolved_cat) = (model.to_string(), raw_path.to_string(), resolved_cat.clone());
            let (request_content_str, dm, resolved, db_rule) = (request_content_str.clone(), db_model.clone(), resolved.clone(), db_rule.clone());
            let client_task_id = client_task_id.clone();
            let mut channel = channel.clone();
            async move {
                #[cfg(feature = "commercial_plugins")]
                let mut ark_submission_intent: Option<i64> = None;
                macro_rules! open_fail {
                    ($status:expr, $body:expr, $detail:expr) => {{
                        let _ = proxy::record_zero_cost_fail(proxy::ZeroCostUpstreamFail {
                            state: &state,
                            token: &token,
                            channel: &channel,
                            model: &model,
                            prefer_http_status: Some($status),
                            endpoint: &ep,
                            latency_ms: req_start.elapsed().as_millis() as u32,
                            is_stream: 0,
                            request_content: request_content_str.clone(),
                            response_body: $body,
                            response_content: None,
                            upstream_req_content: None,
                            billing_detail: $detail,
                            hint_category: Some(resolved_cat.as_str()),
                            pending_log_id,
                            db_model: dm.as_ref(),
                            client_msg: None,
                            pre_deducted: pre_deduction,
                            pre_deduct_gift,
                            upstream_request_id: None,
                        })
                        .await;
                    }};
                }
                let video_urls = match cascade_video_urls {
                    Ok(urls) => urls,
                    Err(e) => {
                        open_fail!(400, e.clone(), None);
                        return Err(AppError::BadRequest(e));
                    }
                };
                if let Err(e) = cascade::probe_s1_input_duration(&state.http_client, &video_urls, &mut plugin_tag).await {
                    open_fail!(400, e.clone(), None);
                    return Err(AppError::BadRequest(e));
                }
                let is_fal_reference = db_rule
                    .as_ref()
                    .is_some_and(|r| r.billing_rule == "fal_ref_video");
                let mut pre_features = if is_fal_reference && merchant_id == 0 {
                    match probe_fal_reference_features(&state.http_client, &upstream_body, false).await {
                        Ok(features) => Some(features),
                        Err(e) => {
                            open_fail!(400, e.clone(), None);
                            return Err(AppError::BadRequest(e));
                        }
                    }
                } else if is_fal_reference {
                    None
                } else {
                    (draft_has_video || merchant_audio_on || merchant_frame_refs > 0 || merchant_kling_content_images || merchant_output_audio || merchant_dashscope_duration || merchant_dashscope_resolution || merchant_kling_duration || merchant_kling_resolution || merchant_tencent_resolution || merchant_tencent_duration || merchant_tencent_images || merchant_atp_resolution || merchant_atp_duration || merchant_vidu_resolution || merchant_vidu_reference || merchant_volcengine_resolution || merchant_volcengine_frames || merchant_openai_resolution || merchant_bytefor_resolution || merchant_fal_images || merchant_fal_video || merchant_jimeng_duration || merchant_atp_images > 0 || merchant_jimeng_images || merchant_bytefor_images).then_some(req_features.clone())
                };
                let asset_convert_log = match helpers::run_asset_convert(
                    &state, &token.user_id, &resolved, &mut upstream_body,
                )
                .await
                {
                    Ok(log) => log,
                    Err((status_code, full_err, client_err, detail)) => {
                        if resolved.upstream_asset_convert {
                            return Err(ha::HaAttempt::park(
                                &fail_buf,
                                ha::FailBill::http(
                                    attempt_start.elapsed().as_millis() as u32,
                                    status_code,
                                    full_err,
                                    request_content_str.clone(),
                                    String::new(),
                                )
                                .client(client_err)
                                .detail_opt(detail)
                                .not_sent()
                                .pre(pre_deduction, pre_deduct_gift),
                                None,
                            ));
                        }
                        open_fail!(status_code, full_err, detail);
                        return Err(AppError::BadRequest(client_err));
                    }
                };
                if is_fal_reference && merchant_id != 0 {
                    pre_features = match probe_fal_reference_features(&state.http_client, &upstream_body, true).await {
                        Ok(features) => Some(features),
                        Err(e) => {
                            open_fail!(400, e.clone(), None);
                            return Err(AppError::BadRequest(e));
                        }
                    };
                }

                let (mut response_content_str, upstream_hdrs, upstream_req, upstream_task_id) = if resolved.target_type == "comfyui"
                {
                    #[cfg(feature = "plugin_comfyui")]
                    {
                        let target =
                            match crate::api::plugins::comfyui_bridge::resolve_submit_target(
                                &state,
                                &upstream_body,
                                &channel,
                            )
                            .await
                            {
                                Ok(v) => v,
                                Err(e) => {
                                    let msg = e.message();
                                    let bill = crate::relay::ha::FailBill::biz(
                                        attempt_start.elapsed().as_millis() as u32,
                                        msg.clone(),
                                        msg,
                                        request_content_str.clone(),
                                        String::new(),
                                    )
                                    .not_sent()
                                    .pre(pre_deduction, pre_deduct_gift);
                                    return Err(crate::relay::ha::HaAttempt::park(
                                        &fail_buf, bill, None,
                                    ));
                                }
                            };
                        match crate::api::plugins::comfyui_bridge::submit_video(
                            Arc::clone(&state),
                            &upstream_body,
                            &target,
                            pending_log_id,
                            Some(token.user_id.as_str()),
                        )
                        .await
                        {
                            Ok(ack) => {
                                drop(upstream_body);
                                channel.base_url = ack.base_url.clone();
                                let body = ack.openai_body();
                                (body, axum::http::HeaderMap::new(), ack.prompt_json, ack.task_id)
                            }
                            Err(e) => {
                                if merchant_id != 0 && e.commit_uncertain {
                                    tracing::warn!("[Video] 商户 ComfyUI 受理提交结果无法确认，保留冻结记录: {}", e.error);
                                    super::mark_merchant_submission_uncertain(&state, pending_log_id, merchant_id, "ComfyUI 受理结果不确定，请核对队列和节点后处理").await;
                                    if let Some(id) = pending_log_id {
                                        state.in_flight_logs.remove(&id);
                                    }
                                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                                }
                                let msg = e.error.message();
                                let bill = crate::relay::ha::FailBill::http(
                                    attempt_start.elapsed().as_millis() as u32,
                                    e.error.http_status(),
                                    msg.clone(),
                                    request_content_str.clone(),
                                    e.prompt_json,
                                )
                                .pre(pre_deduction, pre_deduct_gift)
                                .client(msg);
                                return Err(crate::relay::ha::HaAttempt::park(
                                    &fail_buf, bill, None,
                                ));
                            }
                        }
                    }
                    #[cfg(not(feature = "plugin_comfyui"))]
                    {
                        let bill = crate::relay::ha::FailBill::biz(
                            attempt_start.elapsed().as_millis() as u32,
                            "当前服务暂不可用",
                            "当前服务暂不可用",
                            request_content_str.clone(),
                            String::new(),
                        )
                        .not_sent()
                        .pre(pre_deduction, pre_deduct_gift);
                        return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, None));
                    }
                } else {
                    let body_bytes = forward::prepare_request_auth_bytes(
                        &resolved,
                        &channel.api_key,
                        &mut upstream_body,
                    );
                    // 素材转换与腾讯云 SubAppId 注入会改写 upstream_body，需刷新日志副本
                    if resolved.asset_convert
                        || resolved.upstream_asset_convert
                        || resolved.target_type == "tencent_vod_video"
                    {
                        upstream_body_str = proxy::sanitize_base64(&upstream_body.to_string());
                    }
                    #[cfg(feature = "commercial_plugins")]
                    let ark_endpoint = upstream_body.get("model").and_then(|value|value.as_str());
                    let build = |base_url: &str| {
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
                        let builder = crate::services::http_client::with_timeout(
                            forward::apply_request_auth_bytes(
                                builder,
                                &resolved,
                                &channel.api_key,
                                body_bytes.clone(),
                                base_url,
                            ),
                            timeout_ctx.resolve(),
                        );
                        (req_url, builder)
                    };
                    #[cfg(feature = "commercial_plugins")]
                    let pinned = if let Some(endpoint) = ark_endpoint.filter(|ep| ep.starts_with("ep-")) {
                        let primary_url = forward::build_upstream_url(&channel.base_url, &resolved, &final_resolved_model, &channel.api_key);
                        let (_, builder) = build(&channel.base_url);
                        ark_submission_intent = crate::relay::ark_task_ownership::prepare_send_ownership(
                            &state, &channel, pending_log_id, &primary_url, Some(endpoint),
                            &builder, merchant_id, &resolved, &final_resolved_model,
                        ).await?;
                        ark_submission_intent.is_some().then_some(builder)
                    } else { None };
                    #[cfg(not(feature = "commercial_plugins"))]
                    let pinned: Option<reqwest::RequestBuilder> = None;
                    drop(upstream_body);
                    let sent = if let Some(builder) = pinned {
                        timeout_ctx.send(builder, false).await.map(|resp| (channel.base_url.clone(), resp))
                    } else {
                        super::domain_pool::send_ha(&channel, timeout_ctx, false, merchant_id, &fail_buf, build).await.map(|(base, _, resp)| (base, resp))
                    };
                    let (hit_base, resp) = match sent {
                        Ok(pair) => pair,
                        Err(err_msg) => {
                            #[cfg(feature = "commercial_plugins")]
                            if err_msg.not_sent {
                                if let (Some(intent), Some(log)) = (ark_submission_intent, pending_log_id) {
                                    let mut release = state.db.pool.begin().await?;
                                    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *release).await?;
                                    crate::relay::ark_task_ownership::release_not_sent(&mut release, intent, log, crate::relay::ha::DispatchEvidence::NotSent).await?;
                                    release.commit().await?;
                                }
                            }
                            let latency_ms = attempt_start.elapsed().as_millis() as u32;
                            let bill = crate::relay::ha::FailBill::transport(
                                latency_ms,
                                err_msg,
                                &request_content_str,
                                upstream_body_str,
                            )
                            .pre(pre_deduction, pre_deduct_gift)
                            .detail_opt(asset_convert_log.clone());
                            return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, None));
                        }
                    };
                    // 记账日志 upstream_url 按实际命中域名拼接（管理员可见切域，用户侧日志不返回该字段）
                    channel.base_url = hit_base;

                    #[cfg(test)]
                    if std::env::var_os("MERCHANT_E2E_ALL_PROTECTED_PANIC").is_some() && token.user_id == "e2e-video-drop" { panic!("injected video protected task termination"); }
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
                        .pre(pre_deduction, pre_deduct_gift)
                        .detail_opt(asset_convert_log.clone());
                        #[cfg(feature = "commercial_plugins")]
                        let bill = if ark_submission_intent.is_some() { bill.acceptance_unknown() } else { bill };
                        return Err(crate::relay::ha::HaAttempt::park(
                            &fail_buf,
                            bill,
                            Some(upstream_hdrs),
                        ));
                    }

                    let upstream_hdrs = resp.headers().clone();
                    let data = match resp.bytes().await {
                        Ok(data) => data,
                        Err(error) if merchant_id != 0 => {
                            let bill = crate::relay::ha::FailBill::transport(
                                attempt_start.elapsed().as_millis() as u32,
                                error.to_string(),
                                &request_content_str,
                                upstream_body_str,
                            )
                            .pre(pre_deduction, pre_deduct_gift)
                            .detail_opt(asset_convert_log.clone());
                            return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, Some(upstream_hdrs)));
                        }
                        Err(_) => Default::default(),
                    };
                    let original_response = String::from_utf8_lossy(&data);
                    let (mut body_str, mut post_err) = forward::check_upstream_post_error(
                        &original_response,
                        resolved_cat.as_str(),
                        crate::relay::response_formatter::is_openai_compatible_path(&raw_path),
                    );
                    let upstream_task_id = serde_json::from_str::<serde_json::Value>(&body_str)
                        .map(|value| crate::relay::response_formatter::extract_async_task_id(&value))
                        .unwrap_or_default();
                    if post_err.is_none() && !client_task_id.is_empty() && merchant_id == 0 && upstream_task_id.is_empty() {
                        post_err = Some(body_str.clone());
                    }
                    if let Some(mut err_response) = post_err {
                        if forward::needs_official_client_wrap(&raw_path, &resolved.target_type) {
                            err_response = forward::wrap_official_client(
                                &raw_path,
                                &err_response,
                                &model,
                                &request_content_str,
                                "",
                            );
                            body_str = err_response.clone();
                        }
                        let latency_ms = attempt_start.elapsed().as_millis() as u32;
                        let bill = crate::relay::ha::FailBill::biz(
                            latency_ms,
                            body_str,
                            err_response,
                            request_content_str,
                            upstream_body_str,
                        )
                        .pre(pre_deduction, pre_deduct_gift)
                        .detail("请求失败");
                        let bill = bill.original_response(&original_response);
                        #[cfg(feature = "commercial_plugins")]
                        let bill = if ark_submission_intent.is_some() { bill.acceptance_unknown() } else { bill };
                        return Err(crate::relay::ha::HaAttempt::park(
                            &fail_buf,
                            bill,
                            Some(upstream_hdrs),
                        ));
                    }
                    (body_str, upstream_hdrs, upstream_body_str, upstream_task_id)
                };

                if merchant_id != 0 && upstream_task_id.is_empty() {
                    // A missing task ID does not prove the upstream rejected the generation.
                    let bill = crate::relay::ha::FailBill::transport(
                        attempt_start.elapsed().as_millis() as u32,
                        "上游受理响应缺少任务 ID",
                        &request_content_str,
                        upstream_req,
                    )
                    .pre(pre_deduction, pre_deduct_gift)
                    .content(Some(response_content_str));
                    return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, Some(upstream_hdrs)));
                }

                let latency_ms = req_start.elapsed().as_millis() as u32;
                let freeze_title = if unit_pre > 0.0 {
                    let currency_unit = crate::api::settings::get_currency_settings(&state)
                        .await
                        .currency_unit;
                    format!(
                        "异步任务预扣费冻结(按秒) | 预扣: {}{}/秒 × {:.0}秒 = 冻结: {}{}",
                        crate::money::format_clean_money(unit_pre),
                        currency_unit,
                        duration_seconds,
                        crate::money::format_clean_money(pre_deduction),
                        currency_unit
                    )
                } else {
                    "异步任务处理中(冻结)".to_string()
                };
                let mut billing_detail = freeze_title;
                for extra in [&asset_convert_log, &mapping_detail].into_iter().flatten() {
                    billing_detail.push_str(" | ");
                    billing_detail.push_str(extra);
                }
                if !upstream_task_id.is_empty() {
                    super::forward::remember_upstream_task(&mut plugin_tag, &upstream_task_id);
                    if resolved.is_cascade {
                        crate::relay::cascade::cascade_remember_s1(&mut plugin_tag, &upstream_task_id);
                    }
                    #[cfg(feature = "commercial_plugins")]
                    crate::relay::ark_task_ownership::persist_writer_acceptance(
                        &state.db.pool, ark_submission_intent, pending_log_id, &response_content_str,
                        plugin_tag.as_deref().unwrap_or("{}"), &state.config.encryption_key,
                    ).await?;
                    if !client_task_id.is_empty() {
                        crate::relay::response_formatter::force_json_task_id(
                            &mut response_content_str,
                            &client_task_id,
                        );
                    }
                }
                let mut final_response_str = crate::relay::response_formatter::apply_format(
                    &raw_path,
                    &resolved_cat,
                    &response_content_str,
                    false,
                    None,
                );
                if forward::is_official_route(&raw_path) && !final_response_str.contains("\"error\":") {
                    final_response_str = forward::wrap_official_client(
                        &raw_path,
                        &final_response_str,
                        &model,
                        &request_content_str,
                        "",
                    );
                }
                if let Ok(m) = serde_json::to_string(&model) {
                    crate::relay::response_formatter::json_root_set(&mut final_response_str, "model", &m);
                }
                if let Some(features) = pre_features { req_features.merge(features); }
                let recovery_merchant = if resolved.target_type == "comfyui" { 0 } else { merchant_id };
                #[cfg(feature = "commercial_plugins")]
                let recovery_merchant = if ark_submission_intent.is_some() { 0 } else { recovery_merchant };
                let committed = proxy::record_recoverable_async_bill(proxy::BillRecord {
                    ctx: crate::relay::ha::HaBillCtx::new(&state, &token, &model, &ep)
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
                    upstream_req: Some(upstream_req),
                    detail: Some(billing_detail),
                    features: Some(req_features),
                    time_multiplier: db_rule.as_ref().map(|r| r.applied_multiplier),
                    db_rule: None,
                    plugin_tag: plugin_tag.as_deref(),
                    upstream_request_id: upstream_headers::extract_upstream_request_id(
                        &upstream_hdrs,
                    ),
                }, recovery_merchant, &resolved, &final_resolved_model)
                .await;

                #[cfg(feature = "commercial_plugins")]
                if let Some(intent) = ark_submission_intent {
                    let accepted: bool = sqlx::query_scalar("SELECT state = 'accepted' FROM mc_ark_submission_intents WHERE id = $1")
                        .bind(intent).fetch_one(&state.db.pool).await?;
                    if !committed || !accepted {
                        super::mark_merchant_submission_uncertain(&state, pending_log_id, merchant_id, "Ark 受理证据已保存，等待原子记账认领").await;
                        return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                    }
                }
                if merchant_id != 0 && !committed {
                    return Ok(super::ProtectOut::Review(super::merchant_settlement_review_response()));
                }

                Ok(super::ProtectOut::Raw(super::UpstreamRaw::new(upstream_hdrs, final_response_str)))
            }
        });

        let bill_ctx = crate::relay::ha::HaBillCtx::new(&state, &token, model, &ep)
            .category(resolved_cat.as_str())
            .db(db_model.as_ref());
        match super::join_protected(&mut ha, result_rx, &bill_ctx, &channel, Some(&url)).await {
            super::ProtectJoin::Ok(super::ProtectOut::Raw(raw)) => {
                let ms = attempt_start.elapsed().as_millis() as u32;
                ha.ok(&state, &channel, &url, ms).await;
                if let Some(tx) = ack_tx.take() {
                    let body = forward::normalize_origin_video_url(raw.body);
                    let _ = tx.send(Ok(helpers::build_video_create_response(
                        raw_path, &log_id, Some(&raw.headers), &client_task_id, body,
                    )));
                }
                return;
            }
            super::ProtectJoin::Ok(super::ProtectOut::Review(resp)) => {
                if ctx.merchant_id != 0 { super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await; }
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
                super::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, "请求处理异常终止，请核对上游后处理").await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                ha.save(&state).await;
                if let Some(tx) = ack_tx.take() {
                    let _ = tx.send(Ok(upstream_headers::with_request_id(super::merchant_settlement_review_response(), &log_id)));
                }
                return;
            }
            super::ProtectJoin::Stop | super::ProtectJoin::Terminated => break,
        }
    }

    let err = ha
        .finish(
            &crate::relay::ha::HaBillCtx::new(&state, &token, model, raw_path)
                .category(category)
                .db(db_model.as_ref()),
        )
        .await;
    if let Some(tx) = ack_tx.take() {
        let _ = tx.send(Err(err));
    }
}
