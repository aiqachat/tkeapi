/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! MAGI-2 视频生成协议适配器（Sand.ai 官方路由 + OpenAI 兼容路由 → 上游原生 / Ark 路由）。
//! - 原生协议：POST/GET {prefix}/v2/generations（文生视频、多素材参考）
//! - Ark 兼容协议：POST/GET {prefix}/compatible/ark/api/v3/contents/generations/tasks（首帧、首尾帧；官直连时亦支持全模态）
//! - 轮询后处理：当上游返回相对成片路径（如 `/v1/tasks/{id}/artifacts/video/content`）时，
//!   校验同域后携渠道鉴权请求 `/v1/tasks/{id}/artifacts` 换取免鉴权直链 `content_url`。

use super::super::media;
use super::super::poll_enrich::PollEnrichErr;
use crate::relay::forward::ResolvedForward;
use crate::relay::response_formatter::extract_error_message_from_value;
use serde_json::{json, Map, Value};

const MAGI_NATIVE_PATH: &str = "/v2/generations";
const MAGI_ARK_PATH: &str = "/compatible/ark/api/v3/contents/generations/tasks";

const IMAGE_KEYS: &[&str] = &[
    "images",
    "image_urls",
    "image_url",
    "image",
    "reference_image_urls",
];
const VIDEO_KEYS: &[&str] = &["videos", "video_urls", "video_url", "reference_video_urls"];
const AUDIO_KEYS: &[&str] = &["audios", "audio_urls", "audio_url", "reference_audio_urls"];
const REF_MEDIA: &[(&str, &str, &str, &[&str])] = &[
    ("image_url", "reference_image", "image", IMAGE_KEYS),
    ("video_url", "reference_video", "video", VIDEO_KEYS),
    ("audio_url", "reference_audio", "audio", AUDIO_KEYS),
];

#[inline]
fn frame_role(role: &str) -> Option<&'static str> {
    ["first_frame", "last_frame"]
        .into_iter()
        .find(|f| role.trim().eq_ignore_ascii_case(f))
}

#[inline]
fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// 若扁平载荷符合「仅首帧或显式首尾帧」（无视/音、无其他 role），返回 `(first_frame, last_frame)`。
fn extract_ark_frames(body: &Value) -> Option<(Option<String>, Option<String>)> {
    if !media::collect_urls(body, VIDEO_KEYS).is_empty()
        || !media::collect_urls(body, AUDIO_KEYS).is_empty()
    {
        return None;
    }
    let imgs = media::collect_media_values(body, IMAGE_KEYS);
    let (mut first, mut last, mut has_frame) = (None, None, false);
    let mut unmarked = Vec::new();
    for item in &imgs {
        let (url, role) = media::parse_media_item(item, "");
        let r = role.trim();
        if !r.is_empty() {
            has_frame = true;
            match (frame_role(r)?, url) {
                ("first_frame", Some(u)) if first.is_none() => first = Some(u.to_string()),
                ("last_frame", Some(u)) if last.is_none() => last = Some(u.to_string()),
                (_, Some(u)) => unmarked.push(u.to_string()),
                _ => {}
            }
        } else if let Some(u) = url {
            unmarked.push(u.to_string());
        }
    }
    if !(imgs.len() == 1 || (imgs.len() == 2 && has_frame)) {
        return None;
    }
    let mut rest = unmarked.into_iter();
    Some((first.or_else(|| rest.next()), last.or_else(|| rest.next())))
}

/// 判定载荷是否属于「仅首帧或显式首尾帧」（走 Ark）；纯文生、多图无 role、含参考图/视/音或已有 `parts[]` 走原生。
fn magi_payload_uses_ark(body: &Value) -> bool {
    if body.get("parts").is_some_and(Value::is_array) {
        return false;
    }
    if let Some(arr) = body.get("content").and_then(Value::as_array) {
        let (mut img_n, mut has_frame) = (0usize, false);
        for item in arr {
            match item.get("type").and_then(Value::as_str).unwrap_or("") {
                "video_url" | "audio_url" => return false,
                "image_url" => {
                    img_n += 1;
                    if let Some(role) = get_str(item, "role") {
                        if frame_role(role).is_none() {
                            return false;
                        }
                        has_frame = true;
                    }
                }
                _ => {}
            }
        }
        return img_n == 1 || (img_n == 2 && has_frame);
    }
    extract_ark_frames(body).is_some()
}

/// MAGI-2 前置选路（须在 `transform_request_body` 前调用，保证路径与请求体 Schema 一致）：
/// 以规则 `path_rewrites` 为准，仅非原生入口落在 `/v2/generations` 且为首帧/首尾帧时切至规则 Ark 路径；`/miga/` DMC 按载荷双向分流。
pub fn resolve_magi_dynamic_path(resolved: &mut ResolvedForward, body: &Value, raw_path: &str) {
    if resolved.target_type != "magi_video" {
        return;
    }
    let to_ark = || {
        crate::relay::forward::trim_route_path(raw_path) != MAGI_NATIVE_PATH
            && magi_payload_uses_ark(body)
    };
    if resolved.upstream_path.trim_start_matches('/').starts_with("miga/") {
        let suffix = if to_ark() { MAGI_ARK_PATH } else { MAGI_NATIVE_PATH };
        resolved.upstream_path = format!("/miga{suffix}");
    } else if resolved.upstream_path.trim_end_matches('/').ends_with(MAGI_NATIVE_PATH) && to_ark() {
        if let Some(ark) = resolved.magi_ark_path.clone() {
            resolved.upstream_path = ark;
        }
    }
}

fn build_magi_native_parts(body: &Value) -> Vec<Value> {
    if let Some(arr) = body.get("parts").and_then(Value::as_array) {
        let mut parts = arr.clone();
        let has_text = parts
            .iter()
            .any(|p| p.get("type").and_then(Value::as_str) == Some("text"));
        if !has_text {
            if let Some(prompt) = get_str(body, "prompt") {
                parts.insert(0, json!({"type": "text", "text": prompt}));
            }
        }
        return parts;
    }
    let mut parts = Vec::new();
    if let Some(content) = body.get("content").and_then(Value::as_array) {
        let mut texts = Vec::new();
        let mut media_parts = Vec::new();
        for item in content {
            let ty = item.get("type").and_then(Value::as_str).unwrap_or("");
            if ty == "text" {
                if let Some(t) = get_str(item, "text") {
                    texts.push(t);
                }
            } else if let Some(&(_, part_ty, field, _)) =
                REF_MEDIA.iter().find(|&&(k, _, _, _)| k == ty)
            {
                if let Some(u) = item.get(ty).and_then(media::as_media_url) {
                    media_parts.push(json!({"type": part_ty, field: {"url": u}}));
                }
            }
        }
        if !texts.is_empty() {
            parts.push(json!({"type": "text", "text": texts.join("\n")}));
        }
        parts.extend(media_parts);
        return parts;
    }

    if let Some(prompt) = get_str(body, "prompt") {
        parts.push(json!({"type": "text", "text": prompt}));
    }
    for &(_, part_ty, field, keys) in REF_MEDIA {
        for u in media::collect_urls(body, keys) {
            parts.push(json!({"type": part_ty, field: {"url": u}}));
        }
    }
    parts
}

fn build_magi_ark_content(body: &Value) -> Vec<Value> {
    if let Some(arr) = body.get("content").and_then(Value::as_array) {
        let mut items = arr.clone();
        let has_other = items.iter().any(|x| {
            matches!(
                x.get("type").and_then(Value::as_str),
                Some("video_url" | "audio_url")
            )
        });
        // 官方 Ark 语义：单图且无其他媒体省略 role 等价于 first_frame；显式补全以兼容上游校验
        if !has_other {
            let mut imgs = items
                .iter_mut()
                .filter(|x| x.get("type").and_then(Value::as_str) == Some("image_url"));
            if let (Some(only), None) = (imgs.next(), imgs.next()) {
                if get_str(only, "role").is_none() {
                    only["role"] = json!("first_frame");
                }
            }
        }
        return items;
    }

    if let Some((first, last)) = extract_ark_frames(body) {
        let mut items = Vec::new();
        if let Some(prompt) = get_str(body, "prompt") {
            items.push(json!({"type": "text", "text": prompt}));
        }
        for (role, url) in [("first_frame", first), ("last_frame", last)] {
            if let Some(u) = url {
                items.push(json!({"type": "image_url", "role": role, "image_url": {"url": u}}));
            }
        }
        return items;
    }

    let owned;
    let parts = match body.get("parts").and_then(Value::as_array) {
        Some(arr) => arr.as_slice(),
        None => {
            owned = build_magi_native_parts(body);
            owned.as_slice()
        }
    };
    let mut items = Vec::new();
    for p in parts {
        let ty = p.get("type").and_then(Value::as_str).unwrap_or("");
        if ty == "text" {
            if let Some(t) = get_str(p, "text") {
                items.push(json!({"type": "text", "text": t}));
            }
        } else if let Some(&(ark_ty, role, src_k, _)) =
            REF_MEDIA.iter().find(|&&(_, r, _, _)| r == ty)
        {
            if let Some(u) = p.get(src_k).and_then(media::as_media_url) {
                items.push(json!({"type": ark_ty, "role": role, ark_ty: {"url": u}}));
            }
        }
    }
    items
}

/// 103Token MAGI-2 专属构建器（固定走 103Token `/v1/videos`，与火山 `volcengine` 及 DMC `magi_video` 解耦）：
/// 共享 `build_magi_video_body` Ark 转换底座（传入 `MAGI_ARK_PATH` 触发 `content[]` 构造），默认分辨率 `1080p`，并放行 103Token 支持的 `watermark` 开关。
pub(crate) fn build_token103_magi_body(model: &str, body: &Value) -> Value {
    let mut out = build_magi_video_body(model, body, MAGI_ARK_PATH);
    if let Some(obj) = out.as_object_mut() {
        obj.entry("resolution").or_insert_with(|| json!("1080p"));
        if let Some(v) = body.get("watermark").filter(|v| !v.is_null()) {
            obj.insert("watermark".into(), v.clone());
        }
    }
    out
}

/// 按最终上游路径构建 MAGI-2 请求体（原生 `parts[]` 或 Ark `content[]`，白名单过滤 `watermark` 等禁传字段）。
pub(crate) fn build_magi_video_body(model: &str, body: &Value, upstream_path: &str) -> Value {
    let is_ark = upstream_path
        .trim_end_matches('/')
        .ends_with("/contents/generations/tasks");

    let duration = body
        .get("duration")
        .and_then(|v| v.as_i64().or_else(|| v.as_str()?.trim().trim_end_matches('s').parse().ok()))
        .unwrap_or(5);
    let ratio_keys = if is_ark {
        ["ratio", "aspectRatio", "aspect_ratio"]
    } else {
        ["aspectRatio", "ratio", "aspect_ratio"]
    };
    let ratio = ratio_keys
        .into_iter()
        .find_map(|k| get_str(body, k))
        .unwrap_or("16:9");

    let mut out = Map::new();
    out.insert("model".into(), json!(model));
    out.insert("duration".into(), json!(duration));
    if is_ark {
        out.insert("content".into(), Value::Array(build_magi_ark_content(body)));
        out.insert("ratio".into(), json!(ratio));
        if let Some(v) = body
            .get("omni_reference_task_type")
            .filter(|v| !v.is_null())
        {
            out.insert("omni_reference_task_type".into(), v.clone());
        }
    } else {
        out.insert("parts".into(), Value::Array(build_magi_native_parts(body)));
        out.insert("aspectRatio".into(), json!(ratio));
    }
    for k in ["resolution", "seed"] {
        if let Some(v) = body.get(k).filter(|v| !v.is_null()) {
            out.insert(k.into(), v.clone());
        }
    }
    for (ark_k, native_k) in [
        ("generate_audio", "generateAudio"),
        ("enhance_prompt", "enhancePrompt"),
        ("safety_identifier", "safetyIdentifier"),
    ] {
        let val = if is_ark {
            body.get(ark_k).or_else(|| body.get(native_k))
        } else {
            body.get(native_k).or_else(|| body.get(ark_k))
        };
        if let Some(v) = val.filter(|v| !v.is_null()) {
            out.insert(if is_ark { ark_k } else { native_k }.into(), v.clone());
        }
    }
    Value::Object(out)
}

/// MAGI-2 轮询后处理：当 `status == "succeeded"` 且成片字段为相对路径（如 `/v1/tasks/{id}/artifacts/video/content`）时，
/// 校验同域后携渠道鉴权请求 `/v1/tasks/{id}/artifacts` 换取免鉴权直链 `content_url`；失败一律返回可重试 5xx/网络错防误退费。
pub(crate) async fn magi_enrich_video_poll(
    http_client: &reqwest::Client,
    auth_headers: Vec<(String, String)>,
    poll_url: &str,
    body: String,
) -> Result<(String, String), PollEnrichErr> {
    let Ok(mut val) = serde_json::from_str::<Value>(&body) else {
        return Ok((poll_url.to_string(), body));
    };
    if val.get("status").and_then(Value::as_str) != Some("succeeded") {
        return Ok((poll_url.to_string(), body));
    }

    let Some((ptr, rel_url)) = ["/output/videoUrl", "/content/video_url"]
        .into_iter()
        .find_map(|p| {
            let u = val.pointer(p)?.as_str()?.trim();
            (!u.is_empty()).then_some((p, u))
        })
    else {
        return Ok((poll_url.to_string(), body));
    };
    if rel_url.starts_with("http://") || rel_url.starts_with("https://") {
        return Ok((poll_url.to_string(), body));
    }

    let err502 = |message: String| PollEnrichErr {
        http_status: Some(502),
        message,
    };
    let artifacts_path = rel_url
        .find("/artifacts/")
        .map(|i| rel_url[..i + "/artifacts".len()].to_string())
        .or_else(|| get_str(&val, "id").map(|id| format!("/v1/tasks/{id}/artifacts")))
        .ok_or_else(|| err502("MAGI-2 成片相对路径缺少任务 ID，无法换取直链".into()))?;

    // 仅放行同域相对路径，防止 `//evil.host/...` 泄露渠道鉴权头
    let base =
        reqwest::Url::parse(poll_url).map_err(|e| err502(format!("解析轮询地址失败: {e}")))?;
    let artifacts_url = base
        .join(&artifacts_path)
        .ok()
        .filter(|u| u.host_str() == base.host_str())
        .ok_or_else(|| err502("拒绝跨域名换取 MAGI-2 成片链接".into()))?;

    let resp = auth_headers
        .into_iter()
        .fold(
            http_client
                .get(artifacts_url)
                .timeout(std::time::Duration::from_secs(15)),
            |b, (k, v)| b.header(k, v),
        )
        .send()
        .await
        .map_err(|e| PollEnrichErr {
            http_status: None,
            message: format!("请求 MAGI-2 成片直链失败: {e}"),
        })?;

    if !resp.status().is_success() {
        let http = resp.status().as_u16();
        let err_body = resp.text().await.unwrap_or_default();
        let message = serde_json::from_str::<Value>(&err_body)
            .ok()
            .and_then(|v| extract_error_message_from_value(&v))
            .unwrap_or_else(|| format!("换取 MAGI-2 成片直链返回状态码: {http}"));
        let status = (500..600).contains(&http).then_some(http).unwrap_or(502);
        return Err(PollEnrichErr {
            http_status: Some(status),
            message,
        });
    }

    let artifacts_json = resp
        .json::<Value>()
        .await
        .map_err(|e| err502(format!("解析 MAGI-2 artifacts 响应失败: {e}")))?;
    let direct_url = artifacts_json
        .get("artifacts")
        .and_then(Value::as_array)
        .and_then(|arr| {
            arr.iter()
                .find(|x| {
                    x.get("key")
                        .and_then(Value::as_str)
                        .is_some_and(|k| k.trim().eq_ignore_ascii_case("video"))
                })
                .or_else(|| arr.first())
        })
        .and_then(|x| get_str(x, "content_url").or_else(|| get_str(x, "url")))
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .ok_or_else(|| err502("MAGI-2 artifacts 响应缺少可用视频直链".into()))?;

    if let (Ok(old_lit), Ok(new_lit)) =
        (serde_json::to_string(rel_url), serde_json::to_string(direct_url))
    {
        if body.contains(&old_lit) {
            return Ok((poll_url.to_string(), body.replacen(&old_lit, &new_lit, 1)));
        }
    }
    if let Some(slot) = val.pointer_mut(ptr) {
        *slot = json!(direct_url);
    }
    Ok((poll_url.to_string(), serde_json::to_string(&val).unwrap_or(body)))
}
