/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 级联对外视图合成与脱敏：处理中状态包装、S2 URL 叠回 S1 骨架、用户侧日志脱敏与凭证擦除。

use super::super::task::normalize_task_status;
use super::{
    cascade_json_str, cascade_s1_raw_from_log, cascade_stage2_err_text, s2_first_video_url,
};
use crate::relay::{proxy, response_formatter};

#[inline]
fn cascade_target_res(plugin_tag: &str) -> String {
    cascade_json_str(plugin_tag, "/cascade/resolution").unwrap_or_else(|| "720p".into())
}

/// 级联成功对外：S1 原文骨架叠 S2 产物 URL / 分辨率 / 帧率 / 尾帧；原位改字符串
fn cascade_s1_with_s2_url(
    s1_raw: &str,
    s2: &serde_json::Value,
    new_url: &str,
    target_res: &str,
) -> String {
    let s1: serde_json::Value = serde_json::from_str(s1_raw).unwrap_or(serde_json::json!({}));
    let mut out = s1_raw.to_string();
    let old_url = s2_first_video_url(&s1).unwrap_or_default();
    let res_lit = serde_json::json!(target_res).to_string();
    let fps_lit = s2
        .pointer("/result/fps")
        .or_else(|| s2.get("fps"))
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_u64().map(|u| u as i64))
                .or_else(|| v.as_f64().map(|f| f as i64))
        })
        .filter(|&f| f > 0)
        .unwrap_or(24)
        .to_string();
    let url_lit = serde_json::json!(new_url).to_string();
    if !old_url.is_empty() {
        response_formatter::json_replace_str(&mut out, &old_url, new_url);
    }
    let mut field_replacements = vec![
        ("video_url", url_lit.as_str()),
        ("resolution", res_lit.as_str()),
        ("framespersecond", fps_lit.as_str()),
        ("fps", fps_lit.as_str()),
    ];
    let frame_lit =
        response_formatter::find_last_frame_url(s2).map(|f| serde_json::json!(f).to_string());
    if let Some(ref fl) = frame_lit {
        field_replacements.push(("last_frame_url", fl.as_str()));
    }
    response_formatter::json_replace_fields(&mut out, &field_replacements);
    out
}

/// 列表/仪表盘/终态落库：去掉 plugin_tag.cascade 中的密钥、上游渠道细节与内部握手 `s2_ready`。
/// 返回是否发生了字段删除（无变更则不改写字符串）。
pub(crate) fn cascade_scrub_plugin_tag_for_user(plugin_tag: &mut Option<String>) -> bool {
    let Some(raw) = plugin_tag.as_deref() else {
        return false;
    };
    if !raw.contains("\"cascade\"") {
        return false;
    }
    let Ok(mut v) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };
    let Some(obj) = v.get_mut("cascade").and_then(|c| c.as_object_mut()) else {
        return false;
    };
    let mut changed = false;
    for key in [
        "api_key",
        "base_url",
        "ch_name",
        "ch_id",
        "group_aid",
        "cfg_id",
        "mid",
        "s2_ready",
        "mc_s1_observed",
        "mc_s1_save_conflict",
        "crop",
    ] {
        if obj.remove(key).is_some() {
            changed = true;
        }
    }
    if changed {
        *plugin_tag = Some(v.to_string());
    }
    changed
}

/// 用户日志级联脱敏（仅 response/post）：
/// 未完成→处理中；成功叠 S2 URL；失败不露 S1；非级联仅在有 cascade 时补 resolution
pub(crate) fn cascade_sanitize_for_user(
    response: &mut Option<String>,
    post_resp: &mut Option<String>,
    plugin_tag: Option<&str>,
    is_completed: bool,
    task_id: &str,
    log_model: &str,
    status_code: i64,
) {
    fn fold_post(raw: String) -> String {
        response_formatter::json_root_raw_value(&raw, "stage1")
            .map(str::to_string)
            .unwrap_or(raw)
    }
    fn take_map(slot: &mut Option<String>, f: impl FnOnce(String) -> String) {
        if let Some(raw) = slot.take() {
            *slot = Some(f(raw));
        }
    }

    let has_cascade = plugin_tag
        .map(|t| t.contains("\"cascade\""))
        .unwrap_or(false);
    let combined = |s: &str| response_formatter::json_root_raw_value(s, "stage1").is_some();
    let cascade_inflight = !is_completed
        && (has_cascade
            || post_resp.as_deref().is_some_and(combined)
            || response.as_deref().is_some_and(combined));
    let target_res = (has_cascade || cascade_inflight).then(|| cascade_target_res(plugin_tag.unwrap_or("")));
    let tr = target_res.as_deref().unwrap_or("720p");

    if cascade_inflight {
        let s1_ack = [response.as_deref(), post_resp.as_deref()]
            .into_iter()
            .flatten()
            .map(cascade_s1_raw_from_log)
            .find(|s| s.contains('"'))
            .unwrap_or("{}");
        let tid_buf = task_id.is_empty().then(|| {
            response_formatter::json_root_raw_value(s1_ack, "id")
                .and_then(|v| serde_json::from_str::<String>(v).ok())
                .unwrap_or_default()
        });
        let tid = tid_buf.as_deref().unwrap_or(task_id);
        let mut user_resp = s1_ack.to_string();
        cascade_apply_processing_status(&mut user_resp, tid, false);
        cascade_overlay_client_identity_res(&mut user_resp, tr, log_model);
        *response = Some(user_resp);
        take_map(post_resp, |raw| {
            let mut folded = fold_post(raw);
            response_formatter::force_json_task_id(&mut folded, tid);
            cascade_overlay_client_identity_res(&mut folded, tr, log_model);
            folded
        });
        return;
    }

    if is_completed {
        take_map(response, |raw| {
            let mut out = if let (Some(s1), Some(s2_raw)) = (
                response_formatter::json_root_raw_value(&raw, "stage1"),
                response_formatter::json_root_raw_value(&raw, "stage2"),
            ) {
                let s2: serde_json::Value =
                    serde_json::from_str(s2_raw).unwrap_or(serde_json::json!({}));
                let s2_url = (status_code == 200)
                    .then(|| s2_first_video_url(&s2))
                    .flatten();
                if let Some(new_url) = s2_url {
                    let mut merged = cascade_s1_with_s2_url(s1, &s2, &new_url, tr);
                    cascade_overlay_client_identity_res(&mut merged, tr, log_model);
                    merged
                } else {
                    let mut sc = status_code;
                    let err = proxy::format_user_error_text(
                        &cascade_stage2_err_text(&s2, "生成失败"),
                        false,
                        log_model,
                        None,
                        &mut sc,
                    );
                    serde_json::json!({
                        "id": task_id,
                        "status": "failed",
                        "error": { "message": err }
                    })
                    .to_string()
                }
            } else if status_code != 200 && has_cascade {
                serde_json::json!({
                    "id": task_id,
                    "status": "failed",
                    "error": { "message": "生成失败" }
                })
                .to_string()
            } else if has_cascade {
                let mut out = raw;
                cascade_overlay_client_identity_res(&mut out, tr, log_model);
                out
            } else {
                raw
            };
            if has_cascade {
                response_formatter::force_json_task_id(&mut out, task_id);
            }
            out
        });
    }
    take_map(post_resp, |raw| {
        let mut folded = fold_post(raw);
        if has_cascade {
            response_formatter::force_json_task_id(&mut folded, task_id);
            cascade_overlay_client_identity_res(&mut folded, tr, log_model);
        }
        folded
    });
}

/// 官方路径：S1 已有字段才替换（不追加）。model=logs.model，resolution=级联目标
fn cascade_overlay_client_identity_res(s: &mut String, target_res: &str, log_model: &str) {
    response_formatter::json_root_set(s, "model", &serde_json::json!(log_model).to_string());
    response_formatter::json_root_set(s, "resolution", &serde_json::json!(target_res).to_string());
}

/// 写入对外任务号，进行中统一为 in_progress/running；无成片则去掉 content/usage
fn cascade_apply_processing_status(s: &mut String, task_id: &str, openai_compatible: bool) {
    response_formatter::force_json_task_id(s, task_id);
    let st = response_formatter::json_root_raw_value(s, "status")
        .and_then(|raw| serde_json::from_str::<String>(raw).ok())
        .unwrap_or_default();
    let norm = normalize_task_status(&st);
    let processing = if openai_compatible {
        "in_progress"
    } else {
        "running"
    };
    if st.is_empty() || matches!(norm, "succeeded" | "failed") || norm == "pending" {
        response_formatter::json_root_set(s, "status", &serde_json::json!(processing).to_string());
    }
    response_formatter::json_root_remove(s, "content");
    response_formatter::json_root_remove(s, "usage");
    if openai_compatible {
        response_formatter::json_root_remove(s, "data");
    }
}

/// 级联处理中对外：OpenAI 只保留进度字段；官方路径覆盖 logs.model 与目标分辨率
pub(crate) fn cascade_s2_client_processing(
    raw_path: &str,
    category: &str,
    stage1_raw: &str,
    task_id: &str,
    plugin_tag: &str,
    log_model: &str,
) -> String {
    let openai = response_formatter::is_openai_compatible_path(raw_path);
    let mut s =
        response_formatter::apply_format(raw_path, category, stage1_raw, openai, Some(task_id));
    cascade_apply_processing_status(&mut s, task_id, openai);
    if !openai {
        cascade_overlay_client_identity_res(&mut s, &cascade_target_res(plugin_tag), log_model);
    }
    s
}

/// 级联终态对外格式化：有成片 URL 则替换原 stage1；否则返回失败 JSON
#[allow(clippy::too_many_arguments)]
pub(crate) fn cascade_format_completed_resp(
    raw_path: &str,
    category: &str,
    combined_body: &str,
    plugin_tag: &str,
    task_id: &str,
    log_model: &str,
    fallback_err: &str,
    status_code: Option<u16>,
) -> String {
    let s1_raw = response_formatter::json_root_raw_value(combined_body, "stage1").unwrap_or("{}");
    let s2: serde_json::Value = response_formatter::json_root_raw_value(combined_body, "stage2")
        .and_then(|x| serde_json::from_str(x).ok())
        .unwrap_or(serde_json::json!({}));
    if let Some(new_url) = s2_first_video_url(&s2) {
        let target_res = cascade_target_res(plugin_tag);
        let new_stage1 = cascade_s1_with_s2_url(s1_raw, &s2, &new_url, &target_res);
        let mut formatted =
            response_formatter::apply_format(raw_path, category, &new_stage1, true, Some(task_id));
        response_formatter::force_json_task_id(&mut formatted, task_id);
        if !response_formatter::is_openai_compatible_path(raw_path) {
            cascade_overlay_client_identity_res(&mut formatted, &target_res, log_model);
        }
        formatted
    } else {
        let raw_err = cascade_stage2_err_text(&s2, fallback_err);
        response_formatter::format_async_task_failed(raw_path, category, task_id, &raw_err, status_code)
    }
}
