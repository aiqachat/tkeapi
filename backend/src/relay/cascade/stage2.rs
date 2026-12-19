/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 级联阶段二（S2）生命周期编排：轮询规划与执行、异步前裁与提交、成功防并发后处理、失败落库与凭证终态擦除。

#[cfg(any(feature = "plugin_tencent_enhance", feature = "plugin_volcengine_enhance"))]
use super::backoff::classify_s2_err;
use super::format::cascade_scrub_plugin_tag_for_user;
use super::s1::{cascade_crop_rect, resolve_cascade_transcode_480p};
use super::*;
use crate::models::Channel;
use crate::relay::task::normalize_task_status;
use crate::AppState;
use std::sync::Arc;

/// 上游轮询目标（手动 GET / 后台轮询共用）
pub(crate) struct CascadePollTarget<'a> {
    pub channel: std::borrow::Cow<'a, Channel>,
    pub resolved: std::borrow::Cow<'a, forward::ResolvedForward>,
    pub task_id: std::borrow::Cow<'a, str>,
    pub model: std::borrow::Cow<'a, str>,
}

impl CascadePollTarget<'_> {
    fn to_owned(&self) -> CascadePollTarget<'static> {
        CascadePollTarget {
            channel: std::borrow::Cow::Owned(self.channel.clone().into_owned()),
            resolved: std::borrow::Cow::Owned(self.resolved.clone().into_owned()),
            task_id: std::borrow::Cow::Owned(self.task_id.clone().into_owned()),
            model: std::borrow::Cow::Owned(self.model.clone().into_owned()),
        }
    }
}

/// S2 提交入参（手动 GET / 后台共用，避免 10+ 散参）
pub(crate) struct CascadeS2SubmitCtx {
    pub task_id: String,
    pub log_id: i64,
    pub merchant_id: i64,
    pub user_id: String,
    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(dead_code))]
    pub team_id: i64,
    pub post_response: String,
    pub request_content: String,
    pub upstream_req: String,
    pub channel: Channel,
    pub base_video_url: String,
    pub plugin_tag: String,
    pub stage1_response: String,
    /// 转发规则配置（含 crop_480p, transcode_480p 等）
    pub resolved: forward::ResolvedForward,
}

enum CascadeCropFailure {
    Unconfirmed,
    #[cfg(all(feature = "commercial_plugins", any(feature = "plugin_volcengine_enhance", feature = "plugin_tencent_enhance")))]
    Terminal(billing::FailedPreCrop),
}

async fn cascade_maybe_crop(
    state: &AppState,
    engine: &str,
    video_url: &str,
    s1: &serde_json::Value,
    target_res: &str,
    hints: &[&serde_json::Value],
    resolved: &forward::ResolvedForward,
    ch: &Channel,
    auth_type: &str,
    relay_log_id: i64,
    merchant: bool,
    pre_crop: bool,
) -> Result<String, CascadeCropFailure> {
    #[cfg(not(all(feature = "commercial_plugins", any(feature = "plugin_volcengine_enhance", feature = "plugin_tencent_enhance"))))]
    let _ = pre_crop;
    let Some((tlx, tly, brx, bry)) = cascade_crop_rect(s1, target_res, hints, resolved)
    else {
        return Ok(video_url.to_string());
    };
    let cropped = match engine {
        "tencent" => {
            #[cfg(feature = "plugin_tencent_enhance")]
            {
                #[cfg(feature = "commercial_plugins")]
                if merchant && pre_crop {
                    return crate::api::plugins::tencent_enhance::crop_tencent_cascade_video_with_evidence(
                        state, video_url, tlx, tly, brx, bry, Some(relay_log_id), merchant,
                    ).await.map_err(|error| match error.terminal_crop_task {
                        Some(task_id) => CascadeCropFailure::Terminal(billing::FailedPreCrop { provider: "tencent", task_id, message: error.message }),
                        None => CascadeCropFailure::Unconfirmed,
                    });
                }
                crate::api::plugins::crop_tencent_cascade_video(
                    state,
                    video_url,
                    tlx,
                    tly,
                    brx,
                    bry,
                    Some(relay_log_id),
                    merchant,
                )
                .await
                .ok()
            }
            #[cfg(not(feature = "plugin_tencent_enhance"))]
            {
                let _ = (state, tlx, tly, brx, bry, relay_log_id);
                None
            }
        }
        _ => {
            #[cfg(feature = "plugin_volcengine_enhance")]
            {
                #[cfg(feature = "commercial_plugins")]
                if merchant && pre_crop {
                    return crate::api::plugins::volc_enhance::crop_volc_cascade_video_with_evidence(
                        state, ch, auth_type, video_url, tlx, tly, brx, bry, Some(relay_log_id), merchant, true,
                    ).await.map_err(|error| match error.terminal_crop_task {
                        Some(task_id) => CascadeCropFailure::Terminal(billing::FailedPreCrop { provider: "volc", task_id, message: error.message }),
                        None => CascadeCropFailure::Unconfirmed,
                    });
                }
                crate::api::plugins::crop_volc_cascade_video(
                    state,
                    ch,
                    auth_type,
                    video_url,
                    tlx,
                    tly,
                    brx,
                    bry,
                    Some(relay_log_id),
                    merchant,
                )
                .await
                .ok()
            }
            #[cfg(not(feature = "plugin_volcengine_enhance"))]
            {
                let _ = (ch, auth_type, tlx, tly, brx, bry);
                None
            }
        }
    };
    cropped.or_else(|| (!merchant).then(|| video_url.to_string())).ok_or(CascadeCropFailure::Unconfirmed)
}

fn set_s2_video_url(s2: &mut serde_json::Value, url: &str) {
    if let Some(res_obj) = s2.pointer_mut("/result").and_then(|v| v.as_object_mut()) {
        res_obj.insert("video_url".into(), serde_json::json!(url));
    }
}

/// 抽尾帧 + MOV 转码（转为目标分辨率后再依次执行抽尾帧与 MOV 转码）。失败跳过，不整单失败。
async fn cascade_s2_postprocess(
    state: &AppState,
    poll: &CascadePollTarget<'_>,
    s2_raw: &mut String,
    s1_raw: &str,
    request_content: &str,
    plugin_tag: &str,
    need_last_frame: bool,
    is_mov: bool,
    relay_log_id: i64,
    merchant: bool,
) -> bool {
    let s2_ch = poll.channel.as_ref();
    let s2_auth = poll.resolved.auth_type.as_str();
    let engine = cascade_json_str(plugin_tag, "/cascade/engine").unwrap_or_else(|| "volc".into());
    let mut s2: serde_json::Value = serde_json::from_str(s2_raw).unwrap_or(serde_json::json!({}));
    let Some(video_url) = s2_first_video_url(&s2) else {
        return !merchant;
    };
    let mut s2_modified = false;
    let s1: serde_json::Value = serde_json::from_str(s1_raw).unwrap_or(serde_json::json!({}));
    let req: serde_json::Value = serde_json::from_str(request_content).unwrap_or(serde_json::json!({}));
    let target = cascade_json_str(plugin_tag, "/cascade/resolution").or_else(|| cascade_json_str(request_content, "/resolution")).unwrap_or_else(|| "720p".into());
    let video_url = if poll.resolved.crop_timing == "post" {
        let Ok(cropped) = cascade_maybe_crop(
            state, &engine, &video_url, &s1, &target, &[&req], &poll.resolved, s2_ch, s2_auth, relay_log_id, merchant,
            false,
        ).await else { return false; };
        if cropped != video_url {
            set_s2_video_url(&mut s2, &cropped);
            s2_modified = true;
        }
        cropped
    } else { video_url };

    if need_last_frame {
        let frame: Option<String> = match engine.as_str() {
            "tencent" => {
                #[cfg(feature = "plugin_tencent_enhance")]
                {
                    crate::api::plugins::extract_tencent_last_frame(
                        state,
                        &video_url,
                        Some(relay_log_id),
                        merchant,
                    )
                    .await
                    .ok()
                }
                #[cfg(not(feature = "plugin_tencent_enhance"))]
                {
                    let _ = (state, &video_url);
                    None
                }
            }
            _ => {
                #[cfg(feature = "plugin_volcengine_enhance")]
                {
                    crate::api::plugins::extract_volc_last_frame(
                        state,
                        s2_ch,
                        s2_auth,
                        &video_url,
                        Some(relay_log_id),
                        merchant,
                    )
                    .await
                    .ok()
                }
                #[cfg(not(feature = "plugin_volcengine_enhance"))]
                {
                    let _ = &video_url;
                    None
                }
            }
        };
        if let Some(frame) = frame {
            if let Some(obj) = s2.as_object_mut() {
                obj.insert("last_frame_url".into(), serde_json::json!(frame));
            }
            s2_modified = true;
        } else {
            crate::relay_debug!("[Cascade S2] 尾帧跳过");
            if merchant { return false; }
        }
    }

    if is_mov {
        let mov_res: Result<String, String> = match engine.as_str() {
            "tencent" => {
                #[cfg(feature = "plugin_tencent_enhance")]
                {
                    crate::api::plugins::transcode_tencent_mov(
                        state,
                        &video_url,
                        Some(relay_log_id),
                        merchant,
                    )
                    .await
                }
                #[cfg(not(feature = "plugin_tencent_enhance"))]
                {
                    let _ = (state, &video_url);
                    Err("封装插件未编译".into())
                }
            }
            _ => {
                #[cfg(feature = "plugin_volcengine_enhance")]
                {
                    crate::api::plugins::transcode_volc_mov(
                        state,
                        s2_ch,
                        s2_auth,
                        &video_url,
                        Some(relay_log_id),
                        merchant,
                    )
                    .await
                }
                #[cfg(not(feature = "plugin_volcengine_enhance"))]
                {
                    let _ = &video_url;
                    Err("封装插件未编译".into())
                }
            }
        };
        match mov_res {
            Ok(mov_url) => {
                set_s2_video_url(&mut s2, &mov_url);
                s2_modified = true;
            }
            Err(e) => {
                tracing::warn!("[Cascade S2] MOV 转码失败: {}", e);
                if merchant { return false; }
            }
        }
    }

    if s2_modified {
        *s2_raw = s2.to_string();
    }
    true
}

/// S2 成功落库前：进程内防并发；usage×res_mul；S1 有尾帧或请求 MOV 时后台异步抽帧/转码写入 `s2_ready`。
/// 无需后处理时直属任务同步结算；商户任务先持久化就绪凭证，后续轮询再核对成本。
pub(crate) async fn cascade_on_s2_succeeded<'a>(
    state: &'a Arc<AppState>,
    log_id: i64,
    poll: &CascadePollTarget<'_>,
    s1_raw: &mut String,
    s2_raw: &mut String,
    plugin_tag: &str,
    request_content: &str,
    billing_features: &str,
    merchant_id: i64,
    user_id: &str,
    source_task_id: &str,
    post_response: &str,
    source_response: &str,
) -> Option<CascadeS2InflightGuard<'a>> {
    #[cfg(feature = "commercial_plugins")]
    let merchant = merchant_id != 0 || is_merchant_cascade(billing_features);
    #[cfg(not(feature = "commercial_plugins"))]
    let merchant = {
        let _ = (user_id, source_task_id, post_response, source_response);
        // This binary cannot register or recover a merchant media operation.
        if merchant_id != 0 { return None; }
        false
    };
    #[cfg(feature = "commercial_plugins")]
    if merchant && (merchant_id <= 0 || !is_merchant_cascade(billing_features)) { return None; }
    #[cfg(feature = "commercial_plugins")]
    if merchant {
        let value: serde_json::Value = serde_json::from_str(billing_features).ok()?;
        crate::relay::proxy::frozen_merchant_snapshot(&value, merchant_id).ok().flatten()?;
        if billing::recover_media_artifact(state, log_id).await.ok()? { return None; }
        if s1_raw.as_str() != cascade_s1_raw_from_log(source_response) { return None; }
        let identity = billing::CascadeCostIdentity { log_id, merchant_id, user_id, gateway_task_id: source_task_id };
        billing::validate_s2_progress(state, &identity, &poll.task_id, plugin_tag, post_response, source_response, billing_features).await.ok()?;
    }
    if let Some((s1, s2)) = cascade_s2_ready(plugin_tag) {
        #[cfg(feature = "commercial_plugins")]
        if merchant {
            if !merchant_s2_body_deliverable(&s2) { return None; }
            let mut tag: serde_json::Value = serde_json::from_str(plugin_tag).ok()?;
            if !merchant_s2_binding_matches(&tag, post_response, s1_raw) { return None; }
            let identity = billing::CascadeCostIdentity { log_id, merchant_id, user_id, gateway_task_id: source_task_id };
            let ready = tag.pointer_mut("/cascade/s2_ready")?;
            if let Some(signature) = ready.get("usage_mac") {
                use hmac::Mac;
                let signature = hex::decode(signature.as_str()?).ok()?;
                merchant_ready_usage_mac(&state.config.encryption_key, &identity, billing_features, ready)?
                    .verify_slice(&signature).ok()?;
                *s1_raw = s1;
            } else {
                let _guard = CascadeS2InflightGuard::try_acquire(&state.cascade_s2_inflight, log_id)?;
                cascade_apply_s1_res_mul(s1_raw, plugin_tag, request_content, poll.resolved.as_ref(), Some(&s2), billing_features).await?;
                ready["s1"] = serde_json::json!(s1_raw);
                merchant_ready_usage_seal(&state.config.encryption_key, &identity, billing_features, ready)?;
                let tag = tag.to_string();
                if let Err(error) = billing::publish_s2_ready_tag(
                    state, &identity, plugin_tag, post_response, source_response, billing_features, &tag,
                ).await {
                    tracing::warn!(log_id, %error, "商户 S2 用量凭证写入失败");
                }
                return None;
            }
        } else { *s1_raw = s1; }
        #[cfg(not(feature = "commercial_plugins"))]
        { *s1_raw = s1; }
        *s2_raw = s2;
        return CascadeS2InflightGuard::try_acquire(&state.cascade_s2_inflight, log_id);
    }
    #[cfg(feature = "commercial_plugins")]
    if merchant && !merchant_s2_body_deliverable(s2_raw) { return None; }
    if state.cascade_s2_inflight.contains_key(&log_id) {
        return None;
    }
    let need_last_frame = serde_json::from_str::<serde_json::Value>(s1_raw)
        .ok()
        .is_some_and(|s1| response_formatter::find_last_frame_url(&s1).is_some());
    let is_mov = cascade_json_str(plugin_tag, "/cascade/output_format")
        .or_else(|| cascade_json_str(request_content, "/output_format"))
        .is_some_and(|fmt| fmt.eq_ignore_ascii_case("mov"));
    let needs_post_crop = poll.resolved.crop_480p && poll.resolved.crop_timing == "post";
    if !need_last_frame && !is_mov && !needs_post_crop {
        let guard = CascadeS2InflightGuard::try_acquire(&state.cascade_s2_inflight, log_id)?;
        cascade_apply_s1_res_mul(s1_raw, plugin_tag, request_content, poll.resolved.as_ref(), Some(s2_raw), billing_features).await?;
        #[cfg(feature = "commercial_plugins")]
        if merchant {
            let mut value: serde_json::Value = serde_json::from_str(plugin_tag).ok()?;
            let cascade = value.get_mut("cascade")?.as_object_mut()?;
            // A historical marker may represent crop work removed from live policy.
            // Keep the hold even when the current policy requires no postprocessing.
            if cascade.contains_key("s2_postprocessing") || cascade.contains_key("s2_ready") { return None; }
            let binding = merchant_s2_binding(post_response, cascade_s1_raw_from_log(source_response), &poll.task_id)?;
            let identity = billing::CascadeCostIdentity { log_id, merchant_id, user_id, gateway_task_id: source_task_id };
            let mut ready = serde_json::json!({"s1": s1_raw, "s2": s2_raw, "binding": binding});
            merchant_ready_usage_seal(&state.config.encryption_key, &identity, billing_features, &mut ready)?;
            cascade.insert("s2_ready".into(), ready);
            if let Err(error) = billing::publish_s2_ready_tag(
                state, &identity, plugin_tag, post_response, source_response, billing_features, &value.to_string(),
            ).await {
                tracing::warn!(log_id, %error, "商户 S2 产物凭证写入失败");
            }
            return None;
        }
        return Some(guard);
    }
    let state_bg = Arc::clone(state);
    let poll = poll.to_owned();
    let mut s1 = s1_raw.clone();
    let mut s2 = s2_raw.clone();
    let plugin_tag = plugin_tag.to_string();
    let request_content = request_content.to_string();
    let billing_features = billing_features.to_string();
    #[cfg(feature = "commercial_plugins")]
    let (user_id, source_task_id, post_response, source_response) = (
        user_id.to_string(), source_task_id.to_string(), post_response.to_string(), source_response.to_string(),
    );
    tokio::spawn(async move {
        let Some(_g) = CascadeS2InflightGuard::try_acquire(&state_bg.cascade_s2_inflight, log_id)
        else {
            return;
        };
        if !merchant && cascade_apply_s1_res_mul(&mut s1, &plugin_tag, &request_content, poll.resolved.as_ref(), Some(&s2), &billing_features).await.is_none() {
            return;
        }
        #[cfg(feature = "commercial_plugins")]
        let postprocessing = if merchant {
            let identity = billing::CascadeCostIdentity { log_id, merchant_id, user_id: &user_id, gateway_task_id: &source_task_id };
            match billing::begin_s2_postprocessing(
                &state_bg, &identity, &poll.task_id, &plugin_tag, &post_response, &source_response, &billing_features,
            ).await {
                Ok(claim) => Some(claim),
                Err(error) => {
                    tracing::warn!(log_id, "商户级联后处理登记失败: {}", error);
                    return;
                }
            }
        } else { None };
        if !cascade_s2_postprocess(
            &state_bg,
            &poll,
            &mut s2,
            &s1,
            &request_content,
            &plugin_tag,
            need_last_frame,
            is_mov,
            log_id,
            merchant,
        )
        .await { return; }
        #[cfg(feature = "commercial_plugins")]
        let tag = postprocessing.as_ref().map_or(plugin_tag.as_str(), |(_, claim)| claim.as_str());
        #[cfg(not(feature = "commercial_plugins"))]
        let tag = plugin_tag.as_str();
        let mut v = serde_json::from_str::<serde_json::Value>(tag).unwrap_or(serde_json::json!({}));
        if let Some(cascade) = v.get_mut("cascade").and_then(serde_json::Value::as_object_mut) { cascade.remove("s2_postprocessing"); }
        v["cascade"]["s2_ready"] = serde_json::json!({ "s1": s1, "s2": s2 });
        #[cfg(feature = "commercial_plugins")]
        if merchant {
            let Some(binding) = merchant_s2_binding(&post_response, cascade_s1_raw_from_log(&source_response), &poll.task_id) else { return; };
            // Commit the media artifact before the next poll measures usage.
            v["cascade"]["s2_ready"]["binding"] = binding;
        }
        let t = v.to_string();
        #[cfg(feature = "commercial_plugins")]
        if let Some((operation, claim)) = postprocessing {
            let artifact = billing::MediaArtifact {
                expected_tag: claim, expected_post: post_response.clone(),
                expected_response: source_response.clone(), tag: t, post: post_response,
                response: source_response, upstream_request: None, clear_error: false, error: None,
            };
            if let Err(error) = billing::finish_media_artifact(&state_bg, operation, &artifact).await {
                tracing::warn!(log_id, "商户后处理产物保存或恢复未完成: {}", error);
            }
            return;
        }

        let _ = sqlx::query(
            &state_bg
                .db
                .format_query("UPDATE logs SET plugin_tag = ? WHERE id = ? AND COALESCE(merchant_id, 0) = 0"),
        )
        .bind(&t)
        .bind(log_id)
        .execute(&state_bg.db.pool)
        .await;
    });
    None
}

/// 阶段一出参 + 阶段二增强请求；`s1_raw` 空（未开 enable_log）→ None。
pub(super) fn cascade_upstream_req_combined(s1_raw: &str, s2: &serde_json::Value) -> Option<String> {
    if s1_raw.is_empty() {
        return None;
    }
    let parsed: serde_json::Value = serde_json::from_str(s1_raw).unwrap_or(serde_json::json!({}));
    let s1 = parsed.get("stage1").cloned().unwrap_or(parsed);
    Some(serde_json::json!({ "stage1": s1, "stage2": s2 }).to_string())
}

async fn cascade_s2_maybe_pre_crop(
    state: &AppState,
    ctx: &CascadeS2SubmitCtx,
    s1_json: &serde_json::Value,
    up_hint: &serde_json::Value,
    hints: &[&serde_json::Value],
    target_resolution: &str,
    engine: &str,
    ch: &Channel,
    auth_type: &str,
) -> Result<String, CascadeCropFailure> {
    if ctx.resolved.crop_timing == "post" || cascade_crop_rect(s1_json, target_resolution, hints, &ctx.resolved).is_none() {
        return Ok(ctx.base_video_url.clone());
    }
    if let Some(prev_url) = up_hint
        .pointer("/stage2/video_url")
        .or_else(|| up_hint.pointer("/stage2/InputInfo/UrlInputInfo/Url"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Ok(prev_url.to_string());
    }
    cascade_maybe_crop(
        state, engine, &ctx.base_video_url, s1_json, target_resolution, hints,
        &ctx.resolved, ch, auth_type, ctx.log_id, ctx.merchant_id != 0,
        true,
    ).await
}

pub(crate) struct CascadeS2PollOk {
    pub url: String,
    pub body: String,
    pub resp_json: serde_json::Value,
    pub task_status: String,
}

pub(crate) enum CascadeS2PollErr {
    Retryable {
        status: u16,
        message: String,
    },
    /// 插件未编译：不回落通用 GET。两家都编译时不会构造。
    #[cfg(not(all(
        feature = "plugin_tencent_enhance",
        feature = "plugin_volcengine_enhance"
    )))]
    Settled {
        status: u16,
        message: String,
    },
}

/// S2 单次查询：按引擎走插件；未编译则 Settled，不回落通用 GET。
#[cfg_attr(
    not(any(
        feature = "plugin_tencent_enhance",
        feature = "plugin_volcengine_enhance"
    )),
    allow(unreachable_code, unused_variables)
)]
pub(crate) async fn cascade_s2_poll(
    state: &AppState,
    plugin_tag: &str,
    poll: &CascadePollTarget<'_>,
    log_id: i64,
    merchant: bool,
) -> Result<CascadeS2PollOk, CascadeS2PollErr> {
    let task_id = poll.task_id.as_ref();
    let r = if parse_tag_json(plugin_tag).as_ref().is_some_and(tag_is_tencent) {
        #[cfg(not(feature = "plugin_tencent_enhance"))]
        {
            let _ = state;
            return Err(CascadeS2PollErr::Settled {
                status: 400,
                message: "封装插件未编译".into(),
            });
        }
        #[cfg(feature = "plugin_tencent_enhance")]
        crate::api::plugins::poll_tencent_cascade_stage2(state, task_id, log_id, merchant).await
    } else {
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        {
            let _ = poll;
            return Err(CascadeS2PollErr::Settled {
                status: 400,
                message: "封装插件未编译".into(),
            });
        }
        #[cfg(feature = "plugin_volcengine_enhance")]
        crate::api::plugins::poll_volc_cascade_stage2(
            state,
            poll.channel.as_ref(),
            poll.resolved.as_ref(),
            task_id,
            poll.model.as_ref(),
            log_id,
            merchant,
        )
        .await
    };
    match r {
        Ok((url, resp_json)) => {
            let task_status =
                normalize_task_status(&response_formatter::extract_raw_status(&resp_json))
                    .to_string();
            Ok(CascadeS2PollOk {
                url,
                body: resp_json.to_string(),
                resp_json,
                task_status,
            })
        }
        Err(message) => Err(CascadeS2PollErr::Retryable {
            status: 502,
            message,
        }),
    }
}

/// 级联轮询决策与目标（供 GET 状态查询与后台 Poller 一体化调用）
pub(crate) struct CascadePollPlan<'a> {
    pub stage: u8,
    pub post_resp_json: serde_json::Value,
    pub poll: CascadePollTarget<'a>,
}

/// 统一解析 post_response、计算级联阶段并组装轮询目标
pub(crate) fn cascade_prepare_poll<'a>(
    is_cascade: bool,
    post_response: &str,
    channel: &'a Channel,
    resolved: &'a forward::ResolvedForward,
    plugin_tag: &str,
    task_id: &'a str,
    poll_model: &'a str,
) -> Result<CascadePollPlan<'a>, (String, u16)> {
    // 级联基因守卫：任务历史中必须持有级联上下文（plugin_tag 含 cascade），否则物理拦截降为单阶段，坚决杜绝误判
    let is_cascade = is_cascade && cascade_plugin_tag_present(plugin_tag);
    let post_resp_json: serde_json::Value = if is_cascade {
        serde_json::from_str(post_response).unwrap_or(serde_json::json!({}))
    } else {
        serde_json::json!({})
    };
    let stage = if !is_cascade {
        0
    } else if post_resp_json.get("stage2").is_some() {
        2
    } else {
        1
    };

    let poll = if stage == 2 {
        let stage2_val = &post_resp_json["stage2"];
        let s2_id = response_formatter::find_id(stage2_val);
        if s2_id.is_empty() {
            // 若处于阶梯退避等待重提状态（含 s2_next_at），不按终态失败结算，交由 run_upstream_poll 判定是否到期重提
            if post_resp_json
                .get("s2_next_at")
                .and_then(|v| v.as_i64())
                .is_some()
            {
                return Ok(CascadePollPlan {
                    stage: 2,
                    post_resp_json,
                    poll: CascadePollTarget {
                        channel: std::borrow::Cow::Borrowed(channel),
                        resolved: std::borrow::Cow::Borrowed(resolved),
                        task_id: std::borrow::Cow::Borrowed(""),
                        model: std::borrow::Cow::Borrowed(poll_model),
                    },
                });
            }
            return Err(cascade_stage2_failure(stage2_val));
        }
        if parse_tag_json(plugin_tag).as_ref().is_some_and(tag_is_tencent) {
            CascadePollTarget {
                channel: std::borrow::Cow::Borrowed(channel),
                resolved: std::borrow::Cow::Borrowed(resolved),
                task_id: std::borrow::Cow::Owned(s2_id),
                model: std::borrow::Cow::Borrowed(poll_model),
            }
        } else {
            #[cfg(not(feature = "plugin_volcengine_enhance"))]
            {
                let _ = (channel, resolved, poll_model);
                return Err(("封装插件未编译".into(), 400));
            }
            #[cfg(feature = "plugin_volcengine_enhance")]
            {
                #[allow(unused_mut)]
                let (ch, mut res, model) =
                    crate::api::plugins::volc_s2_poll_target(channel, resolved, plugin_tag);
                #[cfg(feature = "commercial_plugins")]
                res.invalid_res_mul_keys.clone_from(&resolved.invalid_res_mul_keys);
                CascadePollTarget {
                    channel: std::borrow::Cow::Owned(ch),
                    resolved: std::borrow::Cow::Owned(res),
                    task_id: std::borrow::Cow::Owned(s2_id),
                    model: std::borrow::Cow::Owned(model),
                }
            }
        }
    } else {
        let tag = parse_tag_json(plugin_tag).unwrap_or_default();
        let poll_task_id = cascade_json_ptr_in(&tag, "/cascade/s1_task_id", false)
            .or_else(|| cascade_json_ptr_in(&tag, "/upstream_task", false))
            .map(std::borrow::Cow::Owned)
            .unwrap_or(std::borrow::Cow::Borrowed(task_id));
        CascadePollTarget {
            channel: std::borrow::Cow::Borrowed(channel),
            resolved: std::borrow::Cow::Borrowed(resolved),
            task_id: poll_task_id,
            model: std::borrow::Cow::Borrowed(poll_model),
        }
    };

    Ok(CascadePollPlan {
        stage,
        post_resp_json,
        poll,
    })
}

/// 统一补齐阶段二重试/退避计数与历次阶段二任务 ID 轨迹（仅当发生过重提或退避即 `retry > 0 || fail > 0` 时紧跟 `s2_retry` 写入 `s2_retry_task_ids`，无重试零冗余）
pub(super) fn preserve_s2_retry_trace(
    updated: &mut serde_json::Value,
    raw_post_resp: &serde_json::Value,
    current_id: Option<&str>,
) {
    for k in ["s2_retry", "s2_fail"] {
        if updated.get(k).is_none() {
            if let Some(n) = raw_post_resp.get(k).and_then(|v| v.as_i64()).filter(|&n| n > 0) {
                updated[k] = serde_json::json!(n);
            }
        }
    }
    if !["s2_retry", "s2_fail"]
        .iter()
        .any(|k| updated[k].as_i64().is_some_and(|n| n > 0))
    {
        return;
    }
    let prev_id = raw_post_resp
        .get("stage2")
        .map(response_formatter::find_id)
        .unwrap_or_default();
    let mut ids: Vec<String> = Vec::new();
    for id in raw_post_resp["s2_retry_task_ids"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .chain([prev_id.as_str(), current_id.unwrap_or("")])
    {
        let id = id.trim();
        if !id.is_empty() && !ids.iter().any(|x| x == id) {
            ids.push(id.to_string());
        }
    }
    if !ids.is_empty() {
        updated["s2_retry_task_ids"] = serde_json::json!(ids);
    }
}

/// S2 失败落库（GET/后台共用）；仅未结案可写。
pub(crate) async fn cascade_persist_s2_fail(
    state: &AppState,
    log_id: i64,
    post_resp_json: &serde_json::Value,
    s1_raw: &str,
    store_body: &str,
    err_text: &str,
    log_prefix: &str,
) {
    crate::relay_debug!("[{}] S2失败 log_id={} err={}", log_prefix, log_id, err_text);
    let mut updated = serde_json::json!({
        "stage1": post_resp_json["stage1"],
        "stage2": err_text
    });
    preserve_s2_retry_trace(&mut updated, post_resp_json, None);
    let updated = updated.to_string();
    let resp_content = cascade_combine_stages(s1_raw, store_body);
    crate::relay::task::persist_open_poll_fields(state, log_id, &resp_content, Some(err_text), Some(&updated)).await;
}

/// 终态清理 plugin_tag 中的密钥等敏感字段并落库（非级联或无变更直接短路返回）
pub(crate) async fn cascade_scrub_and_update_log_tag(
    state: &AppState,
    log_id: i64,
    plugin_tag: &str,
) {
    if !plugin_tag.contains("\"cascade\"") {
        return;
    }
    let mut tag = Some(plugin_tag.to_string());
    if cascade_scrub_plugin_tag_for_user(&mut tag) {
        if let Some(t) = tag {
            let _ = sqlx::query(
                &state
                    .db
                    .format_query("UPDATE logs SET plugin_tag = ? WHERE id = ?"),
            )
            .bind(&t)
            .bind(log_id)
            .execute(&state.db.pool)
            .await;
        }
    }
}

/// S2 提交：立刻返回，前裁+提交在后台做。失败只落库，退费由下次 prepare_poll / settle。
pub(crate) fn cascade_stage2_submit(state: &Arc<AppState>, ctx: CascadeS2SubmitCtx) {
    if state.cascade_s2_inflight.contains_key(&ctx.log_id) {
        crate::relay_debug!("[Cascade S2] 跳过 log_id={}（忙）", ctx.log_id);
        return;
    }
    crate::relay_debug!("[Cascade S1] 成功→S2 id={}", ctx.task_id);
    let state = Arc::clone(state);
    tokio::spawn(async move {
        cascade_stage2_submit_run(&state, &ctx).await;
    });
}

async fn cascade_stage2_submit_run(state: &Arc<AppState>, ctx: &CascadeS2SubmitCtx) {
    #[cfg(not(feature = "commercial_plugins"))]
    if ctx.merchant_id != 0 { return; }

    let Some(_guard) = CascadeS2InflightGuard::try_acquire(&state.cascade_s2_inflight, ctx.log_id)
    else {
        crate::relay_debug!("[Cascade S2] 跳过 log_id={}（忙）", ctx.log_id);
        return;
    };
    #[cfg(feature = "commercial_plugins")]
    if ctx.merchant_id != 0 {
        match billing::recover_media_artifact(state, ctx.log_id).await {
            Ok(false) => {},
            Ok(true) => return,
            Err(error) => {
                tracing::warn!(log_id = ctx.log_id, "商户级联恢复待核对: {}", error);
                return;
            }
        }
    }
    // 防重复提交：持锁后按主键回读，post_response 已被并发轮询推进或已结案则放弃，避免重复向上游提交 S2 产生双份成本
    let current: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT COALESCE(post_response, '') FROM logs WHERE id = ? AND is_completed = 0",
    ))
    .bind(ctx.log_id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();
    if current.as_deref() != Some(ctx.post_response.as_str()) {
        crate::relay_debug!("[Cascade S2] 跳过 log_id={}（状态已变更）", ctx.log_id);
        return;
    }

    let raw_post_resp: serde_json::Value =
        serde_json::from_str(&ctx.post_response).unwrap_or(serde_json::json!({}));
    let prev_retry = raw_post_resp
        .get("s2_retry")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    // 仅当上一轮 S2 已拿到任务 ID（运行超时废弃重提）才计入 s2_retry；失败退避只计 s2_fail
    let s2_retry = prev_retry
        + i64::from(
            raw_post_resp
                .get("stage2")
                .is_some_and(|v| !response_formatter::find_id(v).is_empty()),
        );
    let post_resp = raw_post_resp
        .get("stage1")
        .cloned()
        .unwrap_or_else(|| raw_post_resp.clone());

    let mut s1_body = ctx.stage1_response.clone();
    response_formatter::force_json_task_id(&mut s1_body, &ctx.task_id);
    let s1_json: serde_json::Value =
        serde_json::from_str(&s1_body).unwrap_or(serde_json::json!({}));

    #[cfg(feature = "commercial_plugins")]
    let mut media_operation = if ctx.merchant_id != 0 {
        match billing::begin_media_operation(state, ctx.log_id, &ctx.post_response).await {
            Ok(operation) => Some(operation),
            Err(error) => {
                tracing::warn!(log_id = ctx.log_id, "商户级联提交清单登记失败: {}", error);
                return;
            }
        }
    } else { None };

    let merchant_claim = if ctx.merchant_id != 0 {
        let claim = serde_json::json!({"stage1": &post_resp, "stage2": {"status": "submitting"}}).to_string();
        let result = sqlx::query(&state.db.format_query("UPDATE logs SET post_response = ?, response_content = ? WHERE id = ? AND user_id = ? AND merchant_id = ? AND task_id = ? AND status_code = 200 AND is_completed = 0 AND COALESCE(post_response, '') = ?"))
            .bind(&claim).bind(&s1_body).bind(ctx.log_id).bind(&ctx.user_id).bind(ctx.merchant_id).bind(&ctx.task_id).bind(&ctx.post_response)
            .execute(&state.db.pool).await;
        if !result.is_ok_and(|result| result.rows_affected() == 1) {
            tracing::warn!("[Cascade S2] 商户提交权未取得，保留记录待核对 log_id={}", ctx.log_id);
            #[cfg(feature = "commercial_plugins")]
            if let Some(operation) = media_operation.take() {
                let _ = billing::finish_unaccepted_media_operation(state, operation, "local_claim_not_acquired_no_dispatch", None).await;
            }

            return;
        }
        Some(claim)
    } else { None };

    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(unused_mut))]
    #[cfg_attr(
        not(any(
            feature = "plugin_tencent_enhance",
            feature = "plugin_volcengine_enhance"
        )),
        allow(unused_mut)
    )]
    let mut effective_plugin_tag = ctx.plugin_tag.clone();
    let engine = cascade_json_str(&ctx.plugin_tag, "/cascade/engine").unwrap_or_else(|| "volc".into());
    let target_resolution = cascade_json_str(&ctx.plugin_tag, "/cascade/resolution")
        .or_else(|| cascade_json_str(&ctx.request_content, "/resolution"))
        .unwrap_or_else(|| "720p".into());

    let req_hint: serde_json::Value =
        serde_json::from_str(&ctx.request_content).unwrap_or(serde_json::json!({}));
    let up_hint: serde_json::Value =
        serde_json::from_str(&ctx.upstream_req).unwrap_or(serde_json::json!({}));
    let s1_up_hint = up_hint.get("stage1").unwrap_or(&up_hint);
    let ratio_opt = cascade_json_root_str(&s1_json, "ratio")
        .or_else(|| cascade_json_root_str(s1_up_hint, "ratio"))
        .or_else(|| cascade_json_root_str(&req_hint, "ratio"));
    let target_wh =
        resolve_cascade_transcode_480p(&s1_json, &target_resolution, ratio_opt, &ctx.resolved);
    #[cfg_attr(
        not(any(
            feature = "plugin_tencent_enhance",
            feature = "plugin_volcengine_enhance"
        )),
        allow(unused_variables)
    )]
    let target_limit = if target_wh.is_some() {
        None
    } else {
        resolve_cascade_res_limit(&ctx.resolved.res_limit, &target_resolution, ratio_opt).or_else(
            || {
                serde_json::from_str::<serde_json::Value>(&ctx.plugin_tag)
                    .ok()
                    .and_then(|v| v.pointer("/cascade/res_limit")?.as_i64())
                    .filter(|&l| (128..=4320).contains(&l))
            },
        )
    };

    let mut dispatch_not_entered = ctx.base_video_url.is_empty();
    #[cfg(all(feature = "commercial_plugins", any(feature = "plugin_volcengine_enhance", feature = "plugin_tencent_enhance")))]
    let finish_precrop = |tag: String, crop: billing::FailedPreCrop, operation: Option<billing::MediaOperation>| {
        let (post, s1, claim) = (&raw_post_resp, &s1_body, merchant_claim.as_deref());
        async move {
            let (Some(operation), Some(claim)) = (operation, claim) else { return; };
            let message = "阶段二前置裁剪失败，未提交增强任务";
            let _ = cascade_s2_fail_or_backoff(
                state, ctx.log_id, &tag, post, s1, message, message, S2ErrKind::Request, 0, None,
                Some((claim, operation, Some(crop))),
            ).await;
        }
    };
    let submit_res: Result<
        (String, serde_json::Value, serde_json::Value),
        (String, S2ErrKind, String, Option<serde_json::Value>),
    > = if ctx.base_video_url.is_empty() {
        let msg = "底座视频生成成功但未能获取到视频直链地址".to_string();
        Err((msg.clone(), S2ErrKind::Request, msg, None))
    } else if engine == "tencent" {
        #[cfg(not(feature = "plugin_tencent_enhance"))]
        {
            dispatch_not_entered = true;
            let msg = "封装插件未编译".to_string();
            Err((msg.clone(), S2ErrKind::Request, msg, None))
        }
        #[cfg(feature = "plugin_tencent_enhance")]
        {
            let video_url = match cascade_s2_maybe_pre_crop(
                state,
                ctx,
                &s1_json,
                &up_hint,
                &[s1_up_hint, &req_hint],
                &target_resolution,
                &engine,
                &ctx.channel,
                "",
            )
            .await {
                Ok(url) => url,
                #[cfg(feature = "commercial_plugins")]
                Err(CascadeCropFailure::Terminal(crop)) => {
                    finish_precrop(effective_plugin_tag, crop, media_operation.take()).await;
                    return;
                }
                Err(CascadeCropFailure::Unconfirmed) => return,
            };
            crate::api::plugins::submit_tencent_cascade_stage2(
                state,
                ctx.log_id,
                &video_url,
                &target_resolution,
                target_limit,
                target_wh,
                ctx.merchant_id != 0,
            )
            .await
            .map_err(|(err_msg, status)| {
                (err_msg.clone(), classify_s2_err(status), err_msg, None)
            })
        }
    } else {
        #[cfg(not(feature = "plugin_volcengine_enhance"))]
        {
            dispatch_not_entered = true;
            let msg = "封装插件未编译".to_string();
            Err((msg.clone(), S2ErrKind::Request, msg, None))
        }
        #[cfg(feature = "plugin_volcengine_enhance")]
        {
            let is_resubmit = s2_retry > 0
                || raw_post_resp
                    .get("s2_fail")
                    .and_then(|v| v.as_i64())
                    .is_some_and(|n| n > 0);
            match crate::api::plugins::prepare_volc_s2_for_submit(
                state,
                ctx.log_id,
                &ctx.user_id,
                ctx.team_id,
                &ctx.channel,
                &ctx.plugin_tag,
                is_resubmit,
                &target_resolution,
                target_limit,
            )
            .await
            {
                Ok((enhance_ch, mut volc_resolved, final_model, scene, tag)) => {
                    effective_plugin_tag = tag;
                    let volc_model_mid = volc_resolved.mid.clone().unwrap_or_default();
                    let base_video_url = match cascade_s2_maybe_pre_crop(
                        state,
                        ctx,
                        &s1_json,
                        &up_hint,
                        &[s1_up_hint, &req_hint],
                        &target_resolution,
                        &engine,
                        &enhance_ch,
                        volc_resolved.auth_type.as_str(),
                    )
                    .await {
                        Ok(url) => url,
                        #[cfg(feature = "commercial_plugins")]
                        Err(CascadeCropFailure::Terminal(crop)) => {
                            finish_precrop(effective_plugin_tag, crop, media_operation.take()).await;
                            return;
                        }
                        Err(CascadeCropFailure::Unconfirmed) => return,
                    };
                    crate::api::plugins::submit_volc_cascade_stage2(
                        state,
                        &enhance_ch,
                        &mut volc_resolved,
                        &final_model,
                        &base_video_url,
                        &target_resolution,
                        target_limit,
                        target_wh,
                        &volc_model_mid,
                        scene.as_deref(),
                        ctx.log_id,
                        ctx.merchant_id != 0,
                    )
                    .await
                    .map_err(|(err_msg, err_status, raw_text, volc_payload)| {
                        let s2_raw = if raw_text.trim().is_empty() {
                            err_msg.clone()
                        } else {
                            raw_text
                        };
                        (
                            err_msg,
                            classify_s2_err(err_status),
                            s2_raw,
                            Some(volc_payload),
                        )
                    })
                }
                // 本地无可用渠道（非上游账户错误）：仅退避重提，不写熔断以免误伤恢复后的渠道
                Err(err_msg) => {
                    dispatch_not_entered = true;
                    Err((err_msg.clone(), S2ErrKind::Transient, err_msg, None))
                },
            }
        }
    };

    match submit_res {
        Ok((stage2_id, post_json, s2_payload)) => {
            let mut updated = serde_json::json!({
                "stage1": &post_resp,
                "stage2": post_json,
                "s2_submitted_at": chrono::Utc::now().timestamp(),
                "s2_retry": s2_retry,
            });
            preserve_s2_retry_trace(&mut updated, &raw_post_resp, Some(&stage2_id));
            let upstream_combined = cascade_upstream_req_combined(&ctx.upstream_req, &s2_payload);
            #[cfg(feature = "commercial_plugins")]
            if let Some(operation) = media_operation.take() {
                let artifact = billing::MediaArtifact {
                    expected_tag: ctx.plugin_tag.clone(), expected_post: merchant_claim.clone().unwrap_or_default(),
                    expected_response: s1_body.clone(), tag: effective_plugin_tag.clone(), post: updated.to_string(),
                    response: s1_body.clone(), upstream_request: upstream_combined.clone(), clear_error: true, error: None,
                };
                if let Err(error) = billing::finish_media_artifact(state, operation, &artifact).await {
                    tracing::warn!(log_id = ctx.log_id, "商户 S2 受理产物保存或恢复未完成: {}", error);
                }
                return;
            }
            let _ = sqlx::query(&state.db.format_query(
                "UPDATE logs SET post_response = ?, response_content = ?, error_message = NULL, upstream_req_content = COALESCE(?, upstream_req_content) WHERE id = ? AND is_completed = 0 AND (?::bigint = 0 OR (merchant_id = ? AND user_id = ? AND task_id = ? AND status_code = 200 AND post_response = ?))",
            ))
            .bind(updated.to_string())
            .bind(&s1_body)
            .bind(&upstream_combined)
            .bind(ctx.log_id)
            .bind(ctx.merchant_id).bind(ctx.merchant_id).bind(&ctx.user_id).bind(&ctx.task_id).bind(&merchant_claim)
            .execute(&state.db.pool)
            .await;
            crate::relay_debug!(
                "[Cascade S2] 提交成功 engine={} 日志ID={} 阶段1={} 阶段2={} 分辨率={}",
                engine,
                ctx.log_id,
                ctx.task_id,
                stage2_id,
                target_resolution
            );
        }
        Err((err_msg, kind, s2_raw, s2_payload)) => {
            if ctx.merchant_id != 0 && !dispatch_not_entered {
                tracing::warn!(log_id = ctx.log_id, "商户级联二阶段提交结果待核对: {}", err_msg);
                return;
            }
            #[cfg(feature = "commercial_plugins")]
            let unaccepted = if ctx.merchant_id == 0 {
                None
            } else {
                let (Some(operation), Some(claim)) = (media_operation.take(), merchant_claim.as_deref()) else { return; };
                Some((claim, operation, None))
            };
            let upstream_combined =
                s2_payload.and_then(|p| cascade_upstream_req_combined(&ctx.upstream_req, &p));
            let _ = cascade_s2_fail_or_backoff(
                state,
                ctx.log_id,
                &effective_plugin_tag,
                &raw_post_resp,
                &s1_body,
                &err_msg,
                &s2_raw,
                kind,
                ctx.resolved.s2_fail_retry_max,
                upstream_combined,
                #[cfg(feature = "commercial_plugins")]
                unaccepted,
            )
            .await;
        }
    }
}
