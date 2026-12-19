/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::super::media;

// ── 阿里百炼 DashScope 图像请求体构建器 ─────────────────────────
//
// 将 OpenAI 风格的参数转换为 DashScope /api/v1/services/aigc/text2image/image-synthesis 格式。
// 参考文档：https://help.aliyun.com/zh/model-studio/user-guide/wanx-v2-text-to-image-api-reference

#[inline]
fn clone_obj(
    body: &serde_json::Value,
    key: &str,
) -> serde_json::Map<String, serde_json::Value> {
    body.get(key)
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default()
}

#[inline]
fn non_empty_str(v: Option<&serde_json::Value>) -> Option<&str> {
    v?.as_str().map(str::trim).filter(|s| !s.is_empty())
}

#[inline]
fn is_missing(m: &serde_json::Map<String, serde_json::Value>, k: &str) -> bool {
    m.get(k).is_none_or(serde_json::Value::is_null)
}

#[inline]
fn fill_missing(
    dst: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    val: serde_json::Value,
) {
    if is_missing(dst, key) {
        dst.insert(key.to_string(), val);
    }
}

#[inline]
fn finish_dashscope_body(
    model: &str,
    input: serde_json::Map<String, serde_json::Value>,
    params: serde_json::Map<String, serde_json::Value>,
) -> serde_json::Value {
    let mut result = serde_json::json!({
        "model": model,
        "input": serde_json::Value::Object(input),
    });
    if !params.is_empty() {
        result["parameters"] = serde_json::Value::Object(params);
    }
    result
}

pub(crate) fn build_dashscope_image_body(
    model: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    let mut input = clone_obj(body, "input");

    let has_native_input = input
        .get("messages")
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty())
        || non_empty_str(input.get("prompt")).is_some();

    // 原生 input 缺少 messages 与旧版 prompt 时，从顶层 messages / images+prompt 构建
    if !has_native_input {
        if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
            let mut dashscope_msgs = Vec::new();
            for msg in msgs {
                let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
                let mut dash_content = Vec::new();

                if let Some(content) = msg.get("content") {
                    if let Some(text) = content.as_str() {
                        dash_content.push(serde_json::json!({ "text": text }));
                    } else if let Some(arr) = content.as_array() {
                        for item in arr {
                            if let Some(t) = item.get("type").and_then(|v| v.as_str()) {
                                if t == "text" {
                                    if let Some(txt) = item.get("text").and_then(|v| v.as_str()) {
                                        dash_content.push(serde_json::json!({ "text": txt }));
                                    }
                                } else if t == "image_url" {
                                    if let Some(url) = item
                                        .get("image_url")
                                        .and_then(|v| v.get("url"))
                                        .and_then(|v| v.as_str())
                                    {
                                        dash_content.push(serde_json::json!({ "image": url }));
                                    }
                                }
                            } else if item.get("image").and_then(|v| v.as_str()).is_some()
                                || item.get("text").and_then(|v| v.as_str()).is_some()
                            {
                                // 兼容阿里原生传入的 {"image": "..."} / {"text": "..."}
                                dash_content.push(item.clone());
                            }
                        }
                    }
                }
                dashscope_msgs.push(serde_json::json!({
                    "role": role,
                    "content": dash_content
                }));
            }
            input.insert("messages".to_string(), serde_json::json!(dashscope_msgs));
        } else {
            // 强制包装为 messages 结构，不使用快捷 prompt 字段
            let mut dash_content = Vec::new();

            // 支持顶层 image / image_urls / image_url / images 参数，确保图片先于文本内容
            for url in &media::collect_urls(body, &["image", "image_urls", "image_url", "images"]) {
                dash_content.push(serde_json::json!({ "image": url }));
            }

            if let Some(prompt) = body
                .get("prompt")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
            {
                dash_content.push(serde_json::json!({ "text": prompt }));
            }

            if !dash_content.is_empty() || input.is_empty() {
                input.insert(
                    "messages".to_string(),
                    serde_json::json!([{ "role": "user", "content": dash_content }]),
                );
            }
        }
    }

    let mut params = clone_obj(body, "parameters");
    for key in ["negative_prompt", "size"] {
        if let Some(s) = non_empty_str(body.get(key)) {
            fill_missing(&mut params, key, serde_json::json!(s));
        }
    }
    if let Some(n) = body.get("n").and_then(|v| v.as_i64()) {
        fill_missing(&mut params, "n", serde_json::json!(n));
    }
    for key in ["style", "quality", "prompt_extend", "watermark", "seed"] {
        if is_missing(&params, key) {
            if let Some(val) = body.get(key).filter(|v| !v.is_null()) {
                params.insert(key.to_string(), val.clone());
            }
        }
    }
    if let Some(raw) = params.get("size").and_then(|v| v.as_str()) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && (trimmed.len() != raw.len() || trimmed.contains(['x', 'X', '×']))
        {
            params.insert(
                "size".to_string(),
                serde_json::json!(trimmed.replace(['x', 'X', '×'], "*")),
            );
        }
    }

    finish_dashscope_body(model, input, params)
}

// ── 阿里百炼 DashScope 视频请求体构建器 ─────────────────────────
//
// 将 OpenAI 风格的扁平参数转换为 DashScope /api/v1/services/aigc/video-generation/video-synthesis 格式。
// 兼容 HappyWan、万相 3.0（wan3.0）与快乐小马（happyhorse）系列。
// 参考文档：https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference
//
// DashScope 请求格式：
//   { "model": "...", "input": { "prompt": "...", "media": [...] }, "parameters": { "resolution": "1080P", ... } }
// media.type：first_frame / last_frame / reference_image / reference_video / video（happyhorse）/ reference_audio / file / link

/// DashScope parameters 内的合法参数白名单
const DASHSCOPE_PARAM_KEYS: &[&str] = &[
    "reference_task_type",
    "resolution",
    "ratio",
    "duration",
    "audio",
    "return_last_frame",
    "output_format",
    "watermark",
    "prompt_extend",
    "seed",
];

/// 构建阿里百炼 DashScope 视频生成请求体（原生优先、扁平补齐、顶层净化）
pub(crate) fn build_dashscope_video_body(
    model: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    let mut input = clone_obj(body, "input");
    for key in ["prompt", "negative_prompt"] {
        if non_empty_str(input.get(key)).is_none() {
            if let Some(s) = non_empty_str(body.get(key)) {
                input.insert(key.to_string(), serde_json::json!(s));
            }
        }
    }

    // ── media 组装（原生 media / 旧版图视频键优先，避免混传重复媒体） ──
    let has_native_media = input
        .get("media")
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty())
        || ["img_url", "first_frame_url", "last_frame_url", "reference_urls", "video_url"]
            .iter()
            .any(|k| input.get(*k).is_some_and(|v| !v.is_null()));

    if !has_native_media {
        if let Some(media) = body.get("media").filter(|v| v.is_array()) {
            input.insert("media".to_string(), media.clone());
        } else {
            let model_lower = model.to_ascii_lowercase();
            // 快乐小马（happyhorse）视频编辑使用 "video"，HappyWan / 万相 3.0 使用 "reference_video"
            let video_type = if model_lower.contains("happyhorse") {
                "video"
            } else {
                "reference_video"
            };
            let arr_images =
                media::collect_media_values(body, &["images", "image_urls", "image_url", "image"]);
            let arr_videos =
                media::collect_media_values(body, &["videos", "video_urls", "video_url"]);
            let arr_audios =
                media::collect_media_values(body, &["audios", "audio_urls", "audio_url"]);
            let arr_files = media::collect_media_values(body, &["files"]);
            let arr_links = media::collect_media_values(body, &["links"]);
            let ref_task_type = body
                .pointer("/parameters/reference_task_type")
                .or_else(|| body.get("reference_task_type"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            // 含参考视/音/文件/链接、专用 r2v/video-edit 模型或显式参考模式时，单图默认归入 reference_image，避免 first_frame 互斥报错
            let has_ref_mode = !arr_videos.is_empty()
                || !arr_audios.is_empty()
                || !arr_files.is_empty()
                || !arr_links.is_empty()
                || model_lower.contains("-r2v")
                || model_lower.contains("video-edit")
                || matches!(ref_task_type, "reference" | "edit" | "extend");
            let img_role = if has_ref_mode {
                "reference_image"
            } else {
                media::default_image_role(arr_images.len())
            };

            let cap = arr_images.len()
                + arr_videos.len()
                + arr_audios.len()
                + arr_files.len()
                + arr_links.len();
            let mut media = Vec::with_capacity(cap);
            for (items, default_role) in [
                (&arr_images[..], img_role),
                (&arr_videos[..], video_type),
                (&arr_audios[..], "reference_audio"),
                (&arr_files[..], "file"),
                (&arr_links[..], "link"),
            ] {
                for item in items {
                    let (url, role) = media::parse_media_item(item, default_role);
                    if let Some(u) = url.filter(|u| !u.is_empty()) {
                        media.push(serde_json::json!({ "type": role, "url": u }));
                    }
                }
            }
            if !media.is_empty() {
                input.insert("media".to_string(), serde_json::Value::Array(media));
            }
        }
    }

    let mut params = clone_obj(body, "parameters");
    for &key in DASHSCOPE_PARAM_KEYS {
        if is_missing(&params, key) {
            if let Some(v) = body.get(key).filter(|v| !v.is_null()) {
                params.insert(key.to_string(), v.clone());
            }
        }
    }
    if let Some(r) = non_empty_str(body.get("aspect_ratio")) {
        fill_missing(&mut params, "ratio", serde_json::json!(r));
    }
    if is_missing(&params, "size") {
        if let Some(size) = non_empty_str(body.get("size")) {
            fill_missing(&mut params, "resolution", serde_json::json!(size));
        }
    }
    if let Some(ga) = body.get("generate_audio") {
        fill_missing(&mut params, "audio", serde_json::json!(media::json_truthy(ga)));
    }

    // resolution 统一大写（DashScope 接受 480P/720P/1080P；已规整则零分配跳过）
    if let Some(raw) = params.get("resolution").and_then(|v| v.as_str()) {
        let trimmed = raw.trim();
        if !trimmed.is_empty()
            && (trimmed.len() != raw.len() || trimmed.bytes().any(|b| b.is_ascii_lowercase()))
        {
            params.insert("resolution".to_string(), serde_json::json!(trimmed.to_uppercase()));
        }
    }

    finish_dashscope_body(model, input, params)
}

/// 103Token 阿里百炼渠道：从 `input.media[]` 提取 `type == "reference_video"` 的 HTTP(S) 链接
pub(crate) fn token103_dashscope_ref_video_urls(body: &serde_json::Value) -> Vec<String> {
    body.pointer("/input/media")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter(|item| item.get("type").and_then(|v| v.as_str()) == Some("reference_video"))
        .filter_map(|item| {
            item.get("url")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
                .map(str::to_string)
        })
        .collect()
}

/// 103Token 阿里百炼渠道：含 `type == "reference_video"` 时流式探测时长（向上取整整秒，供写入 `video_ref_seconds`）；
/// 若同时为 `edit` 模式且 `duration == -1`，回写 `[2, 45]` 正整数秒进 `parameters.duration`；探测失败直接返回错误结束任务
pub async fn probe_token103_dashscope_ref_video(
    client: &reqwest::Client,
    upstream_body: &mut serde_json::Value,
) -> Result<Option<f64>, String> {
    let urls = token103_dashscope_ref_video_urls(upstream_body);
    if urls.is_empty() {
        return Ok(None);
    }
    let dur = crate::relay::proxy::sum_remote_media_duration(client, &urls, true).await?;
    let ref_secs = crate::relay::pricing::ceil_billable_seconds(dur);
    let is_edit_auto = upstream_body.get("parameters").is_some_and(|p| {
        p.get("reference_task_type")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("edit"))
            && p.get("duration").and_then(|v| v.as_f64()) == Some(-1.0)
    });
    if is_edit_auto {
        let secs = (ref_secs as i64).clamp(2, 45);
        upstream_body["parameters"]["duration"] = serde_json::json!(secs);
    }
    Ok(Some(ref_secs))
}
