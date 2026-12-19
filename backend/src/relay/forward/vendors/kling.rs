/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::super::media;

// ── 可灵 AI 请求体构建器 ──────────────────────────────────────
//
// 将 OpenAI 兼容格式转换为可灵官方 API 格式。
// - model → model_name（可灵官方图片字段名，始终使用路由/渠道映射后的最终模型名）
// - 白名单驱动参数透传，扩展时追加一行即可
// 参考文档：https://klingai.com/document-api/apiReference

/// 可灵图片接口透传参数白名单
const KLING_IMAGE_PASSTHROUGH_KEYS: &[&str] = &[
    "prompt",
    "negative_prompt",
    "n",
    "aspect_ratio",
    "resolution",
    "image",
    "image_list",
    "element_list",
    "subject_image_list",
    "image_fidelity",
    "series_amount",
    "callback_url",
    "external_task_id",
    "image_reference",
    "result_type",
    "watermark_info",
];

pub(crate) fn build_kling_body(
    model: &str,
    body: &serde_json::Value,
    upstream_path: &str,
) -> serde_json::Value {
    let mut result = serde_json::Map::new();

    // model_name：始终写入路由/渠道映射后的最终模型名，防止客户端自定义别名透传至可灵官方报错
    result.insert("model_name".to_string(), serde_json::json!(model));

    // 白名单驱动透传
    for &key in KLING_IMAGE_PASSTHROUGH_KEYS {
        if let Some(val) = body.get(key) {
            result.insert(key.to_string(), val.clone());
        }
    }

    // 兼容 OpenAI 的 ratio -> aspect_ratio (可灵官方参数名为 aspect_ratio)
    if !result.contains_key("aspect_ratio") {
        if let Some(ratio) = body.get("ratio") {
            result.insert("aspect_ratio".to_string(), ratio.clone());
        }
    }

    // 图片 resolution：优先可灵官方 resolution → OpenAI size → 兜底 1k
    result.entry("resolution").or_insert_with(|| {
        serde_json::json!(body.get("size").and_then(|v| v.as_str()).unwrap_or("1k"))
    });

    // OpenAI 兼容：media::collect_urls 统一收集 images/image_urls/image_url/image
    // omni-image：多图 → image_list[].image
    // 非 omni：单图 → image，多图 → subject_image_list[].subject_image
    if !result.contains_key("subject_image_list") && !result.contains_key("image_list") {
        result.remove("image");
        let mut urls = media::collect_urls(body, &["image", "image_urls", "image_url", "images"]);
        if !urls.is_empty() {
            if upstream_path.contains("omni-image") {
                let list = urls
                    .into_iter()
                    .map(|u| serde_json::json!({ "image": u }))
                    .collect();
                result.insert("image_list".to_string(), serde_json::Value::Array(list));
            } else if urls.len() == 1 {
                result.insert("image".to_string(), serde_json::Value::String(urls.remove(0)));
            } else {
                let list = urls
                    .into_iter()
                    .map(|u| serde_json::json!({ "subject_image": u }))
                    .collect();
                result.insert("subject_image_list".to_string(), serde_json::Value::Array(list));
            }
        }
    }

    serde_json::Value::Object(result)
}

fn kling_v3_content_item(type_name: &str, url: &str) -> serde_json::Value {
    serde_json::json!({ "type": type_name, "url": url })
}

fn kling_v3_image_type(role: &str, idx: usize, total: usize) -> &'static str {
    match role.to_ascii_lowercase().as_str() {
        "first_frame" => "first_frame",
        "last_frame" => "last_frame",
        "middle_frame" => "middle_frame",
        "refer_image" | "reference_image" => "refer_image",
        // 无显式 role：单张/3+ 张首张为首帧，其余（含 2 张）一律参考生
        _ if idx == 0 && total != 2 => "first_frame",
        _ => "refer_image",
    }
}

fn kling_v3_build_settings(body: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    let mut settings = body
        .get("settings")
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let resolution = body
        .pointer("/settings/resolution")
        .or_else(|| body.get("resolution"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("720p");
    settings.insert("resolution".into(), serde_json::json!(resolution));
    if let Some(d) = body
        .pointer("/settings/duration")
        .or_else(|| body.get("duration"))
    {
        settings.insert("duration".into(), d.clone());
    }
    // settings.audio / audio / OpenAI generate_audio → off|native|original
    let audio = if let Some(a) = body
        .pointer("/settings/audio")
        .or_else(|| body.get("audio"))
        .and_then(|v| v.as_str())
    {
        match a.to_ascii_lowercase().as_str() {
            "off" | "false" => "off",
            "original" => "original",
            _ => "native",
        }
    } else if let Some(ga) = body.get("generate_audio") {
        let on = media::json_truthy(ga);
        if on {
            "native"
        } else {
            "off"
        }
    } else {
        "off"
    };
    settings.insert("audio".into(), serde_json::json!(audio));
    if let Some(r) = body
        .pointer("/settings/aspect_ratio")
        .or_else(|| body.get("aspect_ratio"))
        .or_else(|| body.get("ratio"))
    {
        settings.insert("aspect_ratio".into(), r.clone());
    }
    if let Some(ms) = body
        .pointer("/settings/multi_shot")
        .or_else(|| body.get("multi_shot"))
    {
        settings.insert("multi_shot".into(), ms.clone());
    }
    if let Some(dr) = body
        .pointer("/settings/dynamic_range")
        .or_else(|| body.get("dynamic_range"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        settings.insert(
            "dynamic_range".into(),
            serde_json::json!(dr.to_ascii_lowercase()),
        );
    }
    settings
}

fn kling_v3_build_options(body: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    let mut options = body
        .get("options")
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    for key in ["callback_url", "external_task_id", "watermark_info"] {
        if !options.contains_key(key) {
            if let Some(v) = body.get(key) {
                options.insert(key.into(), v.clone());
            }
        }
    }
    options
}

/// 可灵 3.0：contents / settings / options（模型在 URL）
/// - 文生：顶层 `prompt`，无 contents
/// - 图生 / Omni：`contents`（含 prompt 条目 + 媒体；Omni 的 prompt 一律在 contents）
pub(crate) fn build_kling_v3_body(
    body: &serde_json::Value,
    upstream_path: &str,
) -> serde_json::Value {
    if let Some(draft_id) = super::super::extract_draft_task_id(body) {
        let res = body
            .pointer("/settings/resolution")
            .or_else(|| body.get("resolution"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("1080p");
        let mut result = serde_json::Map::new();
        result.insert("draft_id".into(), serde_json::json!(draft_id));
        result.insert("settings".into(), serde_json::json!({ "resolution": res }));
        let options = kling_v3_build_options(body);
        if !options.is_empty() {
            result.insert("options".into(), serde_json::Value::Object(options));
        }
        return serde_json::Value::Object(result);
    }

    let is_omni = upstream_path.contains("omni-video");

    // 已含 contents 原生透传：洁净组装 contents / settings / options，顶层 prompt 迁入 contents，杜绝残留 OpenAI 键
    if let Some(src_contents) = body.get("contents").and_then(|v| v.as_array()) {
        let mut contents = src_contents.clone();
        if let Some(text) = body
            .get("prompt")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let has_prompt = contents
                .iter()
                .any(|c| c.get("type").and_then(|t| t.as_str()) == Some("prompt"));
            if !has_prompt {
                contents.insert(0, serde_json::json!({ "type": "prompt", "text": text }));
            }
        }
        let mut out = serde_json::Map::new();
        out.insert("contents".into(), serde_json::Value::Array(contents));
        out.insert(
            "settings".into(),
            serde_json::Value::Object(kling_v3_build_settings(body)),
        );
        let options = kling_v3_build_options(body);
        if !options.is_empty() {
            out.insert("options".into(), serde_json::Value::Object(options));
        }
        return serde_json::Value::Object(out);
    }

    // 媒体 → contents（prompt 稍后按文/非文分流）；仅新协议 images/image_urls/videos，不读旧 image/image_tail
    let mut media: Vec<serde_json::Value> = Vec::new();

    let images = media::collect_media_values(body, &["images", "image_urls", "image_url", "image"]);
    let parsed_imgs: Vec<(String, String)> = images
        .iter()
        .filter_map(|item| {
            let (url_opt, role) = media::parse_media_item(item, "");
            url_opt
                .filter(|u| !u.is_empty())
                .map(|u| (u.to_string(), role.to_string()))
        })
        .collect();
    let img_total = parsed_imgs.len();
    for (idx, (url, role)) in parsed_imgs.into_iter().enumerate() {
        media.push(kling_v3_content_item(
            kling_v3_image_type(&role, idx, img_total),
            &url,
        ));
    }

    for item in media::collect_media_values(body, &["videos", "video_urls", "video_url"]) {
        let (url_opt, role) = media::parse_media_item(&item, "");
        let Some(url) = url_opt.filter(|u| !u.is_empty()) else {
            continue;
        };
        let ty = match role.to_ascii_lowercase().as_str() {
            "feature" | "feature_video" => "feature_video",
            _ => "base_video",
        };
        media.push(kling_v3_content_item(ty, url));
    }

    // 文生：顶层 prompt；图生 / Omni：prompt 进 contents
    let is_text = !is_omni && media.is_empty();
    let mut result = serde_json::Map::new();

    if is_text {
        if let Some(p) = body.get("prompt") {
            result.insert("prompt".into(), p.clone());
        }
    } else {
        let mut contents = Vec::with_capacity(media.len() + 1);
        if let Some(p) = body
            .get("prompt")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            contents.push(serde_json::json!({ "type": "prompt", "text": p }));
        }
        contents.extend(media);
        result.insert("contents".into(), serde_json::Value::Array(contents));
    }

    result.insert(
        "settings".into(),
        serde_json::Value::Object(kling_v3_build_settings(body)),
    );
    let options = kling_v3_build_options(body);
    if !options.is_empty() {
        result.insert("options".into(), serde_json::Value::Object(options));
    }

    serde_json::Value::Object(result)
}

/// 103Token 可灵 V4（`/v1/wand/kling/{text-to-video,image-to-video,omni-video}`）：
/// 复用 `build_kling_v3_body` 底座，补顶层 `model`、默认 `1080p` 与整数 `duration`，并剔除 V4 禁传键。
pub(crate) fn build_token103_video_body(
    model: &str,
    body: &serde_json::Value,
    upstream_path: &str,
) -> serde_json::Value {
    let mut out = build_kling_v3_body(body, upstream_path);
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    obj.insert("model".into(), serde_json::json!(model));

    let mut has_omni = upstream_path.contains("omni-video");
    if let Some(arr) = obj.get_mut("contents").and_then(|v| v.as_array_mut()) {
        for item in arr.iter_mut() {
            let ty = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let norm = match ty {
                "base_video" => "feature_video",
                "middle_frame" | "middle_image" | "reference_image" => "refer_image",
                _ => ty,
            };
            has_omni |= matches!(norm, "refer_image" | "feature_video" | "element" | "voice");
            if norm != ty {
                item["type"] = serde_json::json!(norm);
            }
        }
    }
    let is_img2vid =
        !has_omni && (obj.contains_key("contents") || upstream_path.contains("image-to-video"));
    if let Some(s) = obj.get_mut("settings").and_then(|v| v.as_object_mut()) {
        s.remove("audio");
        s.remove("multi_shot");
        if is_img2vid {
            s.remove("aspect_ratio");
        }
        let res = body
            .pointer("/settings/resolution")
            .or_else(|| body.get("resolution"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .unwrap_or("1080p")
            .to_ascii_lowercase();
        let dur = s
            .get("duration")
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.trim().trim_end_matches('s').parse().ok()))
            .unwrap_or(5);
        s.insert("resolution".into(), serde_json::json!(res));
        s.insert("duration".into(), serde_json::json!(dur));
    }
    if let Some(opts) = obj.get_mut("options").and_then(|v| v.as_object_mut()) {
        opts.remove("callback_url");
        if opts.is_empty() {
            obj.remove("options");
        }
    }
    if let Some(wm) = body.get("watermark").filter(|_| {
        obj.get("options")
            .and_then(|o| o.get("watermark_info"))
            .is_none()
    }) {
        obj.entry("options")
            .or_insert_with(|| serde_json::json!({}))["watermark_info"] =
            serde_json::json!({ "enabled": media::json_truthy(wm) });
    }
    out
}

/// LoopToken 可灵 4.5（`/v1/videos/generations`，轮询 `/v1/tasks/${task_id}`）：
/// 兼容可灵官方 `contents/settings/options`、OpenAI 扁平参数及样片转正。
pub(crate) fn build_looptoken_kling_body(
    model: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    #[inline]
    fn non_empty(v: &serde_json::Value) -> Option<&str> {
        v.as_str().map(str::trim).filter(|s| !s.is_empty())
    }
    let mut content = super::standard::build_content_array(body);
    if let Some(arr) = content.as_array_mut() {
        if body.get("contents").is_some_and(|v| v.is_array())
            && !arr.iter().any(|x| x["type"] == "text")
        {
            if let Some(p) = body.get("prompt").and_then(non_empty) {
                arr.insert(0, serde_json::json!({ "type": "text", "text": p }));
            }
        }
        let mut imgs = arr.iter_mut().filter(|x| x["type"] == "image_url");
        match (imgs.next(), imgs.next(), imgs.next()) {
            (Some(first), None, None) if non_empty(&first["role"]).is_none() => {
                first["role"] = serde_json::json!("first_frame");
            }
            (Some(first), Some(last), None)
                if body.get("content").is_none() && body.get("contents").is_none() =>
            {
                let has_role = |it: &serde_json::Value| {
                    it.get("role")
                        .or_else(|| it.get("type"))
                        .and_then(non_empty)
                        .is_some()
                };
                let explicit = ["images", "image_urls", "image_url", "image"]
                    .into_iter()
                    .filter_map(|k| body.get(k))
                    .any(|v| v.as_array().map_or_else(|| has_role(v), |a| a.iter().any(has_role)));
                if !explicit {
                    first["role"] = serde_json::json!("first_frame");
                    last["role"] = serde_json::json!("last_frame");
                }
            }
            _ => {}
        }
    }

    let has_draft_task = content
        .as_array()
        .is_some_and(|arr| arr.iter().any(|x| x["type"] == "draft_task"));
    let explicit_res = body
        .pointer("/settings/resolution")
        .or_else(|| body.get("resolution"))
        .and_then(non_empty)
        .map(str::to_ascii_lowercase);
    let is_draft = !has_draft_task
        && (body.get("draft").and_then(|v| v.as_bool()) == Some(true)
            || explicit_res.as_deref() == Some("480p"));
    let res = explicit_res
        .unwrap_or_else(|| if is_draft { "480p" } else { "1080p" }.to_string());

    let mut out = serde_json::Map::new();
    out.insert("model".into(), serde_json::json!(model));
    out.insert("content".into(), content);
    out.insert("resolution".into(), serde_json::json!(res));
    if !has_draft_task {
        if is_draft {
            out.insert("draft".into(), serde_json::json!(true));
        }
        if let Some(ratio) = body
            .pointer("/settings/aspect_ratio")
            .or_else(|| body.get("ratio"))
            .or_else(|| body.get("aspect_ratio"))
            .and_then(non_empty)
            .filter(|s| !s.eq_ignore_ascii_case("adaptive"))
        {
            out.insert("ratio".into(), serde_json::json!(ratio));
        }
        if let Some(dur) = body
            .pointer("/settings/duration")
            .or_else(|| body.get("duration"))
            .and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_f64().filter(|d| d.is_finite()).map(|d| d.round() as i64))
                    .or_else(|| v.as_str()?.trim().trim_end_matches('s').parse().ok())
            })
        {
            out.insert("duration".into(), serde_json::json!(dur));
        }
    }
    if let Some(cb) = body
        .pointer("/options/callback_url")
        .or_else(|| body.get("callback_url"))
        .and_then(non_empty)
    {
        out.insert("callback_url".into(), serde_json::json!(cb));
    }
    serde_json::Value::Object(out)
}
