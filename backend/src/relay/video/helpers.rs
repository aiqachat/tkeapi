/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 视频中继辅助函数：入口归一、模型与样片解析、规格门禁、按秒预扣校验、素材转换及 ComfyUI 桥接。

use super::super::{forward, proxy, task, usage_extractor};
use crate::error::{AppError, AppResult};
use crate::models::{ApiToken, Channel, Model};
use crate::AppState;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct DraftPin {
    pub pinned_channel: Option<Channel>,
    pub real_id: Option<String>,
    pub has_video: bool,
    pub duration_seconds: Option<f64>,
}

/// OpenAI 兼容别名统一收口为 `/v1/video/generations`，其余路径原样交给转发规则。
#[inline]
pub(super) fn normalize_entry_path(raw_path: &str) -> (String, bool) {
    let entry_path = if raw_path == "/v1/videos" || raw_path == "/v1/videos/generations" {
        "/v1/video/generations".to_string()
    } else {
        raw_path.to_string()
    };
    let is_openai_entry = entry_path == "/v1/video/generations";
    (entry_path, is_openai_entry)
}

/// 组装视频提交成功响应（透传可选上游头与 `x-request-id`）；Sand.ai 原生 `/v2/generations` 对齐 `202 Accepted` 与 `Location`
pub(super) fn build_video_create_response(
    raw_path: &str,
    log_id: &str,
    upstream_headers: Option<&axum::http::HeaderMap>,
    task_id: &str,
    body: String,
) -> axum::response::Response {
    let is_magi = forward::trim_route_path(raw_path) == "/v2/generations";
    let loc = is_magi
        .then(|| {
            let parsed;
            let id = if !task_id.is_empty() {
                task_id
            } else if let Some(raw) =
                super::super::response_formatter::json_root_raw_value(&body, "id")
                    .filter(|&r| r != "null")
            {
                parsed = serde_json::from_str::<String>(raw)
                    .unwrap_or_else(|_| raw.trim().to_string());
                parsed.as_str()
            } else {
                ""
            };
            (!id.is_empty())
                .then(|| axum::http::HeaderValue::from_str(&format!("/v2/generations/{id}")).ok())
                .flatten()
        })
        .flatten();

    let mut resp = match upstream_headers {
        Some(hdrs) => super::super::upstream_headers::json_with_upstream_headers(hdrs, body),
        None => axum::response::Response::builder()
            .status(200)
            .header("Content-Type", "application/json")
            .body(axum::body::Body::from(body))
            .unwrap(),
    };
    if is_magi {
        *resp.status_mut() = axum::http::StatusCode::ACCEPTED;
        if let Some(v) = loc {
            resp.headers_mut().insert(axum::http::header::LOCATION, v);
        }
    }
    super::super::upstream_headers::with_request_id(resp, log_id)
}

/// 可灵原生 `/{端点}/{模型}` 且 body 无 model 时提取模型段；其它两段路径不视为模型 ID。
pub(super) fn extract_kling_path_model(raw_path: &str) -> Option<&str> {
    let model_id = raw_path
        .strip_prefix("/text-to-video/")
        .or_else(|| raw_path.strip_prefix("/image-to-video/"))
        .or_else(|| raw_path.strip_prefix("/omni-video/"))
        .or_else(|| raw_path.strip_prefix("/draft-to-video/"))?
        .trim()
        .trim_end_matches('/');
    (!model_id.is_empty() && !model_id.contains('/')).then_some(model_id)
}

/// 解析请求模型与入口分类（兼容 body.model、可灵原生路径与火山深度动捕工具路由）
pub(super) async fn resolve_entry_model(
    state: &Arc<AppState>,
    token: &ApiToken,
    raw_path: &str,
    body: &mut serde_json::Value,
) -> AppResult<(String, Option<Model>, &'static str)> {
    let mut model_opt = body["model"].as_str().map(str::to_string);
    if model_opt.is_none() {
        if let Some(model_id) = extract_kling_path_model(raw_path) {
            model_opt = Some(model_id.to_string());
            body["model"] = serde_json::json!(model_id);
        }
    }

    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(unused_mut))]
    let mut category = "视频";
    #[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(unused_mut))]
    let mut db_model = None;

    // 火山深度动捕官方请求体含可选 `"model": "standard"`（档位而非本系统模型 ID），命中路径时优先按路由解析预置模型
    #[cfg(feature = "plugin_volcengine_enhance")]
    if model_opt.is_none() || raw_path.contains("/tools/video-depth") {
        if let Some(m) = crate::api::plugins::resolve_volc_video_model(
            state, token, raw_path, body["tool_version"].as_str(),
        )
        .await?
        {
            model_opt = Some(m.model_id.clone());
            db_model = Some(m);
            category = "媒体工具";
        }
    }
    #[cfg(not(feature = "plugin_volcengine_enhance"))]
    let _ = (state, token);

    let model = model_opt
        .ok_or_else(|| AppError::BadRequest("Missing required parameter: model".to_string()))?;
    Ok((model, db_model, category))
}

pub(super) use super::super::forward::extract_draft_task_id;

const DRAFT_LOG_COLS: &str = "channel_id, channel_config_id, plugin_tag, COALESCE(has_video, 0), \
     COALESCE(hosting_mode, ''), hosting_account_id, hosting_locked_discount, \
     COALESCE(billing_features, '')";

type DraftLogRow = (
    i64,
    Option<i64>,
    Option<String>,
    i64,
    String,
    Option<i64>,
    Option<f64>,
    String,
);

/// 样片模式二阶段：溯源锁定原渠道并提取阶段一真实任务号、视频标记与时长
pub(super) async fn resolve_draft_pin(
    state: &AppState,
    token: &ApiToken,
    body: &serde_json::Value,
    model: &str,
) -> AppResult<DraftPin> {
    let Some(draft_id) = extract_draft_task_id(body) else {
        return Ok(DraftPin::default());
    };

    async fn fetch(state: &AppState, user_id: &str, cond: &str, val: &str) -> Option<DraftLogRow> {
        let q = state
            .db
            .format_query(&format!("SELECT {DRAFT_LOG_COLS} FROM logs WHERE {cond} LIMIT 1"));
        sqlx::query_as::<_, DraftLogRow>(&q)
            .bind(user_id)
            .bind(val)
            .fetch_optional(&state.db.pool)
            .await
            .ok()
            .flatten()
    }

    let mut row = fetch(state, &token.user_id, "user_id = ? AND task_id = ? ORDER BY id DESC", draft_id).await;
    if row.is_none() {
        // 可灵官方 480p 样片视频 ID（data[0].outputs[0].id）不同于 task_id，终态已写入 plugin_tag.draft_id，按近 14 天成功视频日志回查
        if let Ok(quoted) = serde_json::to_string(draft_id) {
            let needle = format!(r#""draft_id":{quoted}"#);
            row = fetch(
                state,
                &token.user_id,
                "user_id = ? AND action_type = '视频' AND is_completed = 1 AND status_code = 200 \
                 AND created_at >= CURRENT_TIMESTAMP - INTERVAL '14 days' \
                 AND STRPOS(COALESCE(plugin_tag, ''), ?) > 0 ORDER BY created_at DESC",
                &needle,
            )
            .await;
        }
    }

    let Some((cid, cfg_id, tag, hv, h_mode, h_acc, h_disc, bf_str)) = row else {
        return Err(AppError::BadRequest("未找到引用的样片任务记录".into()));
    };
    let Some(ch) = task::hydrate_channel_from_log(state, cid, cfg_id, &h_mode, h_acc, model, h_disc)
        .await
        .filter(|c| c.status != 0)
    else {
        return Err(AppError::BadRequest("原样片所属渠道已失效或不存在".into()));
    };
    let real_id = tag
        .as_deref()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .and_then(|v| {
            v["draft_id"]
                .as_str()
                .or_else(|| v["upstream_task"].as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty() && *s != draft_id)
                .map(str::to_string)
        });
    let duration_seconds = serde_json::from_str::<usage_extractor::ExtractedFeatures>(&bf_str)
        .ok()
        .and_then(|f| f.duration_seconds)
        .filter(|d| d.is_finite() && *d > 0.0);
    Ok(DraftPin {
        pinned_channel: Some(ch),
        real_id,
        has_video: hv != 0,
        duration_seconds,
    })
}

/// 将上游请求体内的样片任务号替换为阶段一真实上游任务号
pub(super) fn rewrite_draft_task_id(upstream_body: &mut serde_json::Value, real_id: Option<&str>) {
    let Some(real_id) = real_id else { return };
    for key in ["draft_task_id", "draft_id"] {
        if upstream_body.get(key).is_some() {
            upstream_body[key] = serde_json::json!(real_id);
        }
    }
    if let Some(arr) = upstream_body["content"].as_array_mut() {
        for item in arr.iter_mut().filter(|x| x["type"] == "draft_task") {
            item["draft_task"]["id"] = serde_json::json!(real_id);
        }
    }
}

/// 组装 plugin_tag（快返标记、级联上下文、客户端回调地址）
pub(super) fn build_plugin_tag(
    client_task_id: &str,
    cascade_tag_json: Option<serde_json::Value>,
    client_cb: Option<&str>,
    headers: &axum::http::HeaderMap,
) -> Option<String> {
    (!client_task_id.is_empty() || client_cb.is_some()).then(|| {
        let mut tag = serde_json::json!({});
        if !client_task_id.is_empty() {
            tag["la"] = serde_json::json!(1);
        }
        if let Some(c) = cascade_tag_json {
            tag["cascade"] = c;
        }
        if let Some(u) = client_cb {
            super::super::vendor_callback::stash_cb_in_plugin_tag(&mut tag, u, headers);
        }
        tag.to_string()
    })
}

/// 素材转换：上游渠道转换优先；否则走插件凭证转换
pub(super) async fn run_asset_convert(
    state: &Arc<AppState>,
    user_id: &str,
    resolved: &forward::ResolvedForward,
    upstream_body: &mut serde_json::Value,
) -> Result<Option<String>, (u16, String, String, Option<String>)> {
    let convert_out = if resolved.upstream_asset_convert {
        if let Some(binding_id) = resolved.upstream_asset_binding_id {
            let (logs, errs) = super::super::asset_convert::convert_content_urls_via_upstream(
                state, user_id, binding_id, upstream_body,
            )
            .await;
            Some(("上游素材转换", false, logs, errs))
        } else {
            None
        }
    } else if resolved.asset_convert {
        let (logs, errs) = super::super::asset_convert::convert_content_urls(
            state,
            user_id,
            &resolved.asset_convert_ns,
            upstream_body,
            resolved.asset_moderation,
        )
        .await;
        Some(("素材转换", true, logs, errs))
    } else {
        None
    };

    let Some((label, prefix_err, convert_logs, convert_errors)) = convert_out else {
        return Ok(None);
    };
    let asset_convert_log =
        (!convert_logs.is_empty()).then(|| format!("{}: {}", label, convert_logs.join(" | ")));
    if !convert_errors.is_empty() {
        let full_err = convert_errors.join("; ");
        let user_msg = convert_errors
            .iter()
            .map(|e| proxy::extract_error_message(e))
            .collect::<Vec<_>>()
            .join("; ");
        let status_code = match proxy::infer_error_status_code_from_str(&full_err) {
            s if !prefix_err || (400..500).contains(&s) => s,
            _ => 400,
        };
        let client_err = if prefix_err { format!("素材转换失败: {}", user_msg) } else { user_msg };
        return Err((status_code, full_err, client_err, asset_convert_log));
    }
    Ok(asset_convert_log)
}
