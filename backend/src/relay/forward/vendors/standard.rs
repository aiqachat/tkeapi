/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::super::media;

// ── ATP Token 视频请求体构建器 ─────────────────────────────────
//
// 将 OpenAI 扁平参数 或 阿里百炼 DashScope input/parameters 参数
// 转换为 ATP Token /omni/media/v1/contents/generations/tasks 所需格式。
// 参考文档：https://atptoken.ai/zh-cn/docs/media-video
//
// 兼容策略（三级）：
//   Level 3 — body 已有符合规范的 content[] → 直通
//   Level 2 — DashScope input/parameters 格式 → 提取标准字段
//   Level 1 — OpenAI 扁平格式 → 按字段语义映射

/// 构建 ATP Token 视频生成 API 请求体（omni media task 格式）
/// 兼容 OpenAI 和 阿里百炼 DashScope，复用已有公共媒体工具函数
/// 参考文档：https://atptoken.ai/zh-cn/docs/media-video
pub(crate) fn build_atp_video_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    let mut result = serde_json::Map::new();
    result.insert("model".to_string(), serde_json::json!(model));

    // 检测 DashScope 格式（body 含 input/parameters 字段）
    let ds_input = body.get("input").and_then(|v| v.as_object());
    let ds_params = body.get("parameters").and_then(|v| v.as_object());

    // ── 构建 content[] ──
    let content_items: Vec<serde_json::Value> =
        if let Some(arr) = body.get("content").and_then(|v| v.as_array()) {
            // Level 3：已有 content 数组直通（ATP 原生格式）
            arr.iter().filter(|v| v.is_object()).cloned().collect()
        } else {
            let mut items = Vec::new();

            // prompt：DashScope: input.prompt；OpenAI: 顶层 prompt
            let prompt = ds_input
                .and_then(|i| i.get("prompt"))
                .or_else(|| body.get("prompt"))
                .and_then(|v| v.as_str())
                .unwrap_or("");

            // 文本 prompt
            if !prompt.is_empty() {
                items.push(serde_json::json!({ "type": "text", "text": prompt }));
            }

            // DashScope 格式：input 和 input.media[] 同时存在才走此路径
            // OpenAI 格式：顶层 images/image_urls/video_url 字段
            if let Some(media_arr) = ds_input
                .and_then(|i| i.get("media"))
                .and_then(|v| v.as_array())
            {
                // DashScope input.media = [{type, url}, ...]
                // type：first_frame / last_frame / reference_image / video / reference_video
                for item in media_arr {
                    let media_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    let url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
                    if url.is_empty() {
                        continue;
                    }
                    match media_type {
                        "first_frame" | "last_frame" | "reference_image" => {
                            items.push(serde_json::json!({
                                "type": "image_url",
                                "image_url": { "url": url },
                                "role": media_type
                            }));
                        }
                        "video" | "reference_video" => {
                            items.push(serde_json::json!({
                                "type": "video_url",
                                "video_url": { "url": url }
                            }));
                        }
                        _ => items.push(item.clone()),
                    }
                }
            } else {
                // OpenAI 格式：图片（视频模型优先级：images > image_urls > image_url > image），按数量推断 role
                let arr_images = media::collect_media_values(body, &["images", "image_urls", "image_url", "image"]);
                if !arr_images.is_empty() {
                    let default_role = media::default_image_role(arr_images.len());
                    for item in arr_images.iter() {
                        let (url, role) = media::parse_media_item(item, default_role);
                        if let Some(u) = url.filter(|u| !u.is_empty()) {
                            items.push(serde_json::json!({
                                "type": "image_url",
                                "image_url": { "url": u },
                                "role": role
                            }));
                        }
                    }
                }

                // OpenAI 格式：视频（videos），不带 role
                for item in &media::collect_media_values(body, &["videos", "video_urls", "video_url"]) {
                    let (url, _) = media::parse_media_item(item, "");
                    if let Some(u) = url.filter(|u| !u.is_empty()) {
                        items.push(
                            serde_json::json!({ "type": "video_url", "video_url": { "url": u } }),
                        );
                    }
                }
            }

            items
        };

    result.insert("content".to_string(), serde_json::json!(content_items));

    // ── 分辨率与比例（原值透传） ──
    if let Some(res) = ds_params
        .and_then(|p| p.get("resolution"))
        .or_else(|| body.get("resolution"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        result.insert("resolution".to_string(), serde_json::json!(res));
    }
    if let Some(rat) = ds_params
        .and_then(|p| p.get("ratio").or_else(|| p.get("aspect_ratio")))
        .or_else(|| body.get("ratio"))
        .or_else(|| body.get("aspect_ratio"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        result.insert("ratio".to_string(), serde_json::json!(rat));
    }

    // ── 控场参数（duration 必须存在，缺省兜底 5 保证计费正常） ──
    let duration = ds_params
        .and_then(|p| p.get("duration"))
        .or_else(|| body.get("duration"))
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
        .unwrap_or(5);
    result.insert("duration".to_string(), serde_json::json!(duration));

    if let Some(wm) = ds_params
        .and_then(|p| p.get("watermark"))
        .or_else(|| body.get("watermark"))
        .and_then(|v| v.as_bool())
    {
        result.insert("watermark".to_string(), serde_json::json!(wm));
    }
    if let Some(s) = ds_params
        .and_then(|p| p.get("seed"))
        .or_else(|| body.get("seed"))
        .and_then(|v| v.as_i64())
    {
        result.insert("seed".to_string(), serde_json::json!(s));
    }
    if let Some(ga) = ds_params
        .and_then(|p| p.get("generate_audio"))
        .or_else(|| body.get("generate_audio"))
        .and_then(|v| v.as_bool())
    {
        result.insert("generate_audio".to_string(), serde_json::json!(ga));
    }

    serde_json::Value::Object(result)
}

// ── 火山方舟视频/图片请求体构建器 ──────────────────────────────
//

// 将 OpenAI 风格的扁平参数转换为火山方舟 /api/v3/contents/generations/tasks 所需的结构化格式。
// 参考文档：https://www.volcengine.com/docs/82379/1520757
//
// 设计原则（三级兼容）：
//   Level 3 — body 中已有 content 数组 → 原样直通，仅替换 model
//   Level 2 — images/videos/audios 元素为 {url, role} 对象 → 复用 role
//   Level 1 — images/videos/audios 元素为纯 URL 字符串 → 按数量智能推断 role
//
// 控制参数（resolution, duration, watermark 等）→ 顶层 key 数据驱动直通
// 新增参数只需在 PASSTHROUGH_KEYS 中追加，零侵入式扩展

/// 火山方舟视频/图片接口的「控制参数白名单」
/// 在用户请求体中出现即原样透传到火山上游请求体，扩展时追加一行即可。
const VOLCENGINE_CONTENT_PASSTHROUGH_KEYS: &[&str] = &[
    // 画面控制
    "ratio",      // 宽高比，如 "16:9", "4:3"
    "resolution", // 分辨率，如 "480p", "720p", "1080p"
    // 视频控制
    "duration",     // 视频时长（秒），如 5, 10
    "camera_fixed", // 是否固定摄像头
    "seed",         // 随机种子
    // 音频/水印/末帧
    "generate_audio",    // 是否生成音频 (bool)
    "return_last_frame", // 是否返回末帧 (bool)
    "watermark",         // 是否添加水印 (bool)
    // 流式/回调
    "stream",                   // 是否流式返回
    "callback_url",             // 回调地址
    "service_tier",             // 服务等级（如 flex 离线减半）
    "execution_expires_after",  // 任务超时失效时间 (秒)
    "draft",                    // 是否开启样片模式
    "tools",                    // 调用的工具
    "safety_identifier",        // 终端用户的唯一标识符
    "priority",                 // 请求的执行优先级
    "frames",                   // 生成视频的帧数
    "omni_reference_task_type", // auto / edit / extend
    "output_format",            // mp4 / mov
    "bitrate_mode",             // 控制输出视频的编码码率，文档不体现的内部参数
];

/// 构建火山方舟 /api/v3/contents/generations/tasks 请求体。
///
/// 支持三种输入格式，系统自动识别：
///
/// **简单模式** — images/videos/audios 为纯 URL 字符串数组：
/// ```json
/// {"model": "...", "prompt": "...", "images": ["url1"], "resolution": "720p"}
/// ```
///
/// **高级模式** — 带 role 的结构化对象数组：
/// ```json
/// {"model": "...", "prompt": "...", "images": [{"url": "url1", "role": "first_frame"}]}
/// ```
///
/// **直通模式** — 直接传入火山官方 content 数组：
/// ```json
/// {"model": "...", "content": [{"type": "text", "text": "..."}, ...]}
/// ```
// ── 提取出的公共方法：构建多模态 content 数组 ──
pub(crate) fn build_content_array(body: &serde_json::Value) -> serde_json::Value {
    // ── Level 3：直通模式 ──
    // body 中已包含 content 数组，原样使用
    let content = if let Some(c) = body.get("content").filter(|v| v.is_array()) {
        c.clone()
    } else if let Some(draft_id) = super::super::extract_draft_task_id(body) {
        // 样片模式二阶段：仅允许包含 draft_task 节点，自动短路忽略多余 prompt/images 等生成参数（官方约束）
        serde_json::json!([{
            "type": "draft_task",
            "draft_task": { "id": draft_id }
        }])
    } else if let Some(contents) = body.get("contents").and_then(|v| v.as_array()) {
        // 可灵官方 contents 数组转换：prompt / 首尾帧与参考图 / 视频 / 音频
        let mut parts = Vec::new();
        for item in contents {
            let ty = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(ty, "prompt" | "text") {
                if let Some(t) = item.get("text").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
                {
                    parts.push(serde_json::json!({"type": "text", "text": t}));
                }
                continue;
            }
            let (out_ty, role) = match ty {
                "first_frame" | "last_frame" => ("image_url", ty),
                "refer_image" | "middle_frame" | "middle_image" | "reference_image" => {
                    ("image_url", "reference_image")
                }
                "feature_video" | "base_video" | "reference_video" => ("video_url", "reference_video"),
                "audio" | "reference_audio" => ("audio_url", "reference_audio"),
                _ => continue,
            };
            if let Some(u) = item.get("url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                parts.push(serde_json::json!({ "type": out_ty, out_ty: { "url": u }, "role": role }));
            }
        }
        serde_json::json!(parts)
    } else {
        // ── Level 1 & 2：从 prompt + images/videos/audios 构建 content ──
        let mut parts: Vec<serde_json::Value> = Vec::new();

        // 有 prompt 才写 text，不伪造默认文案（空则交上游处理）
        if let Some(prompt) = body
            .get("prompt")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            parts.push(serde_json::json!({"type": "text", "text": prompt}));
        }

        // 图片：media::collect_media_values 统一收集；视频模型优先级：images > image_urls > image_url > image
        // 1 张 → first_frame，2+ 张 → reference_image（显式 role 可指定首尾帧）
        let arr_images = media::collect_media_values(body, &["images", "image_urls", "image_url", "image"]);
        if !arr_images.is_empty() {
            let default_role = media::default_image_role(arr_images.len());
            for item in arr_images.iter() {
                let (url, role) = media::parse_media_item(item, default_role);
                if let Some(u) = url {
                    let mut entry = serde_json::json!({
                        "type": "image_url",
                        "image_url": {"url": u}
                    });
                    entry["role"] = serde_json::json!(role);
                    parts.push(entry);
                }
            }
        }

        // 视频：默认 role = reference_video
        let arr_videos = media::collect_media_values(body, &["videos", "video_urls", "video_url"]);
        if !arr_videos.is_empty() {
            for item in &arr_videos {
                let (url, role) = media::parse_media_item(item, "reference_video");
                if let Some(u) = url {
                    let mut entry = serde_json::json!({
                        "type": "video_url",
                        "video_url": {"url": u}
                    });
                    entry["role"] = serde_json::json!(role);
                    parts.push(entry);
                }
            }
        }

        // 音频：默认 role = reference_audio
        let arr_audios = media::collect_media_values(body, &["audios", "audio_urls", "audio_url"]);
        if !arr_audios.is_empty() {
            for item in &arr_audios {
                let (url, role) = media::parse_media_item(item, "reference_audio");
                if let Some(u) = url {
                    let mut entry = serde_json::json!({
                        "type": "audio_url",
                        "audio_url": {"url": u}
                    });
                    entry["role"] = serde_json::json!(role);
                    parts.push(entry);
                }
            }
        }

        serde_json::json!(parts)
    };

    content
}

pub(crate) fn build_volcengine_content_body(
    model: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    // 火山方舟 API 要求：当 content 中同时包含 video_url 或 audio_url 时，
    // 所有 image_url 元素必须携带 role 字段（如 reference_image），否则提交任务会被拒绝。
    let content = media::ensure_image_roles_for_multimodal(build_content_array(body));

    // ── 组装请求体 ──
    let mut result = serde_json::json!({
        "model": model,
        "content": content,
    });

    let has_draft_task = body.get("draft_task_id").is_some()
        || content.as_array().is_some_and(|arr| arr.iter().any(|x| x["type"] == "draft_task"));

    // ── 数据驱动直通：遍历白名单，存在即透传 ──
    for key in VOLCENGINE_CONTENT_PASSTHROUGH_KEYS {
        // 样片正式版阶段：严禁传入 duration, ratio, seed, camera_fixed, frames, draft 等生成参数（官方约束）
        if has_draft_task && matches!(*key, "duration" | "ratio" | "seed" | "camera_fixed" | "frames" | "draft" | "tools" | "omni_reference_task_type") {
            continue;
        }
        if let Some(v) = body.get(*key) {
            result[*key] = v.clone();
        }
    }

    // ── 任务失效时间默认兜底 ──
    // 若用户未指定 execution_expires_after，则默认设为 1小时（3600 秒），防止队列任务长时间积压或一直处于排队中
    if result.get("execution_expires_after").is_none() {
        result["execution_expires_after"] = serde_json::json!(3600);
    }

    // ── 分辨率默认兜底 ──
    // 若用户未指定顶层 resolution，优先尝试提取文本指令（如 --rs 1080p）或嵌套 resolution，
    // 若开启样片模式(draft=true)默认设为 "480p"，否则默认设为 "720p"
    if result.get("resolution").and_then(|v| v.as_str()).is_none_or(|s| s.trim().is_empty()) {
        let default_res = if result["draft"].as_bool().unwrap_or(false) { "480p" } else { "720p" };
        let inferred_res = crate::relay::usage_extractor::extract_resolution(body)
            .unwrap_or_else(|| default_res.to_string());
        result["resolution"] = serde_json::json!(inferred_res);
    }

    result
}

// ── MiniMax V2 视频请求体构建器 ─────────────────────────────────

const MINIMAX_VIDEO_PASSTHROUGH_KEYS: &[&str] =
    &["resolution", "ratio", "duration", "callback_url"];

pub(crate) fn build_minimax_video_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    let content = build_content_array(body);
    let mut result = serde_json::json!({
        "model": model,
        "content": content,
    });
    for key in MINIMAX_VIDEO_PASSTHROUGH_KEYS {
        if let Some(v) = body.get(*key) {
            result[*key] = v.clone();
        }
    }
    // OpenAI watermark → MiniMax aigc_watermark（原生字段优先）
    if let Some(wm) = body.get("aigc_watermark").or_else(|| body.get("watermark")) {
        result["aigc_watermark"] = wm.clone();
    }
    result
}

// ── MiniMax 图片生成请求体构建器（文生图 / 图生图）────────────────
// 官方参数大多与 OpenAI 同名；仅少数需映射：size/ratio→aspect_ratio、
// watermark→aigc_watermark、b64_json→base64、image→subject_reference。

const MINIMAX_IMAGE_PASSTHROUGH_KEYS: &[&str] = &[
    "prompt",
    "aspect_ratio",
    "width",
    "height",
    "n",
    "seed",
    "style",
    "prompt_optimizer",
    "aigc_watermark",
    "subject_reference",
    "response_format",
];

pub(crate) fn build_minimax_image_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    let mut result = serde_json::json!({ "model": model });

    // 1. 官方字段透传（原生优先，支持官方参数直调）
    for key in MINIMAX_IMAGE_PASSTHROUGH_KEYS {
        if let Some(v) = body.get(*key) {
            if !v.is_null() {
                result[*key] = v.clone();
            }
        }
    }

    // 2. OpenAI size / ratio → aspect_ratio（官方 aspect_ratio 或 width+height 优先）
    let has_wh = result.get("width").is_some() && result.get("height").is_some();
    if result.get("aspect_ratio").is_none() && !has_wh {
        if let Some(r) = body
            .get("ratio")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        {
            result["aspect_ratio"] = serde_json::json!(r);
        } else if let Some(size) = body.get("size").and_then(|v| v.as_str()) {
            if let Some(ar) = media::size_to_ratio(size) {
                result["aspect_ratio"] = serde_json::json!(ar);
            }
        }
    }

    // 3. OpenAI watermark → aigc_watermark（官方字段优先）
    if result.get("aigc_watermark").is_none() {
        if let Some(wm) = body.get("watermark") {
            result["aigc_watermark"] = wm.clone();
        }
    }

    // 4. response_format: OpenAI b64_json → MiniMax base64
    if result
        .get("response_format")
        .and_then(|v| v.as_str())
        .is_some_and(|rf| rf == "b64_json")
    {
        result["response_format"] = serde_json::json!("base64");
    }

    // 5. OpenAI image/image_urls → subject_reference（官方 subject_reference 优先）
    if result.get("subject_reference").is_none() {
        let urls = media::collect_urls(body, &["image", "image_urls", "image_url", "images", "image[]"]);
        if !urls.is_empty() {
            let refs: Vec<serde_json::Value> = urls
                .into_iter()
                .map(|u| {
                    serde_json::json!({
                        "type": "character",
                        "image_file": u
                    })
                })
                .collect();
            result["subject_reference"] = serde_json::Value::Array(refs);
        }
    }

    result
}

// ── Image Studio 自部署生图请求体构建器（POST /api/generate 纯同步）────
pub(crate) fn build_image_studio_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    let str_of = |k: &str| body.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    let images = media::collect_urls(body, &["image", "image_urls", "image_url", "images", "image[]"]);
    let mode = str_of("mode").unwrap_or(if images.is_empty() { "t2i" } else { "edit" });

    let mut map = serde_json::Map::with_capacity(8);
    map.insert("mode".into(), mode.into());
    map.insert("model".into(), model.into());
    if let Some(p) = body.get("prompt").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        map.insert("prompt".into(), p.into());
    }
    if !images.is_empty() {
        map.insert("images".into(), serde_json::Value::Array(images.into_iter().map(Into::into).collect()));
    }
    if let Some(size) = str_of("size") {
        map.insert("size".into(), size.replace(['X', '*', '×'], "x").into());
    }
    if let Some(fmt) = str_of("format").or_else(|| str_of("output_format")) {
        let norm: serde_json::Value = if fmt.eq_ignore_ascii_case("jpg") {
            "jpeg".into()
        } else {
            fmt.to_ascii_lowercase().into()
        };
        map.insert("format".into(), norm);
    }
    if let Some(np) = str_of("negativePrompt").or_else(|| str_of("negative_prompt")) {
        map.insert("negativePrompt".into(), np.into());
    }
    if let Some(seed) = body.get("seed").filter(|v| !v.is_null()) {
        map.insert("seed".into(), seed.clone());
    }
    serde_json::Value::Object(map)
}

pub(crate) fn build_bytefor_video_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    let mut fwd = body.clone();

    // model 字段
    fwd["model"] = serde_json::json!(model);

    // duration 字段
    if let Some(dur_val) = body.get("duration") {
        if let Some(d_str) = dur_val.as_str() {
            let d_clean = d_str.to_lowercase();
            if d_clean.ends_with('s') {
                fwd["duration"] = serde_json::json!(d_clean);
            } else {
                fwd["duration"] = serde_json::json!(format!("{}s", d_clean));
            }
        } else if let Some(d_num) = dur_val.as_i64() {
            fwd["duration"] = serde_json::json!(format!("{}s", d_num));
        } else if let Some(d_f64) = dur_val.as_f64() {
            fwd["duration"] = serde_json::json!(format!("{}s", d_f64));
        }
    } else {
        fwd["duration"] = serde_json::json!("5s");
    }

    // aspectRatio 字段
    if fwd.get("aspectRatio").is_none() {
        let ratio = body
            .get("aspect_ratio")
            .and_then(|v| v.as_str())
            .or_else(|| body.get("size").and_then(|v| v.as_str()));
        if let Some(r) = ratio {
            fwd["aspectRatio"] = serde_json::json!(r);
        } else {
            fwd["aspectRatio"] = serde_json::json!("16:9");
        }
    }
    if let Some(obj) = fwd.as_object_mut() {
        obj.remove("aspect_ratio");
        obj.remove("size");
    }

    // resolution 字段
    if fwd.get("resolution").is_none() {
        let res = if let Some(q) = body.get("quality").and_then(|v| v.as_str()) {
            let q_lower = q.to_lowercase();
            if q_lower == "hd" || q_lower == "high" {
                Some("1080P".to_string())
            } else if q_lower == "standard" || q_lower == "fast" {
                Some("720P".to_string())
            } else {
                None
            }
        } else {
            None
        };
        if let Some(r) = res {
            fwd["resolution"] = serde_json::json!(r);
        } else {
            fwd["resolution"] = serde_json::json!("720P");
        }
    }
    if let Some(obj) = fwd.as_object_mut() {
        obj.remove("quality");
    }

    // referenceMode 字段：优先取 fwd 已有值，fallback 取 body.reference_mode，统一归一化为中文
    let raw_rm = fwd
        .get("referenceMode")
        .and_then(|v| v.as_str())
        .or_else(|| body.get("reference_mode").and_then(|v| v.as_str()));
    if let Some(rm) = raw_rm {
        let final_rm = match rm {
            "all" | "全能" | "全能参考" => "全能参考",
            "subject" | "主体" | "主体参考" => "主体参考",
            other => other,
        };
        fwd["referenceMode"] = serde_json::json!(final_rm);
    }
    if let Some(obj) = fwd.as_object_mut() {
        obj.remove("reference_mode");
    }

    // images 字段 (合并图片、视频、音频 URL；视频模型图片优先级：images > image_urls > image_url > image)
    let mut images = Vec::new();
    images.extend(media::collect_urls(body, &["images", "image_urls", "image_url", "image"]));
    images.extend(media::collect_urls(body, &["videos", "video_urls", "video_url"]));
    images.extend(media::collect_urls(body, &["audios", "audio_urls", "audio_url"]));
    if !images.is_empty() {
        fwd["images"] = serde_json::json!(images);
    }
    if let Some(obj) = fwd.as_object_mut() {
        obj.remove("image_urls");
        obj.remove("videos");
        obj.remove("video_urls");
        obj.remove("video_url");
        obj.remove("audios");
        obj.remove("audio_urls");
        obj.remove("audio_url");
    }

    // 清理 OpenAI 特有且 Bytefor 不支持的参数
    if let Some(obj) = fwd.as_object_mut() {
        media::remove_openai_compat_fields(obj);
        obj.remove("n");
    }

    fwd
}

// ── ArkLin DetailX 生成式视频超清修复（超分+插帧） ─────────────────
//
// 官方接口：
//   提交任务：POST /v1/generate
//   查询状态：GET  /v1/task/{task_id}
//   获取链接：GET  /v1/download/{task_id}
//
// 平台将 Standard 与 Pro 拆分为两个独立模型：
//   - ark-video-sr-standard (mid: 310009) -> 强制锁定 params.mode = "standard"
//   - ark-video-sr-pro      (mid: 310010) -> 强制锁定 params.mode = "professional"
// 上游真实模型名统一重写为 "Ark-Video-SuperResolution-With-FrameInterpolate"。
pub(crate) fn build_arklin_video_body(
    model: &str,
    mid: Option<&str>,
    body: &serde_json::Value,
) -> serde_json::Value {
    let model_lower = model.trim().to_ascii_lowercase();
    let req_model_lower = body
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();

    let name_has = |f: fn(&str) -> bool| f(&model_lower) || f(&req_model_lower);
    let forced_mode = if mid == Some("310010")
        || name_has(|s| s.ends_with("-pro") || s.contains("professional"))
    {
        Some("professional")
    } else if mid == Some("310009") || name_has(|s| s.contains("standard")) {
        Some("standard")
    } else {
        None
    };

    let video_url = [body.get("input"), Some(body)]
        .into_iter()
        .flatten()
        .flat_map(|v| media::collect_urls(v, &["video_url", "video_urls", "videos", "url"]))
        .find(|s| !s.trim().is_empty())
        .unwrap_or_default();

    let raw_res = body
        .pointer("/params/resolution")
        .or_else(|| body.get("resolution"))
        .or_else(|| body.pointer("/parameters/resolution"))
        .or_else(|| body.get("size"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("1080p");
    let (norm_res, _) = crate::relay::pricing::duration::normalize_video_quality_res(raw_res);
    let resolution = if norm_res != "unknown" {
        norm_res.to_string()
    } else {
        raw_res.to_ascii_lowercase()
    };

    let mode = if let Some(m) = forced_mode {
        m.to_string()
    } else {
        let raw_mode = body
            .pointer("/params/mode")
            .and_then(|v| v.as_str())
            .or_else(|| body.get("mode").and_then(|v| v.as_str()))
            .or_else(|| body.pointer("/parameters/mode").and_then(|v| v.as_str()))
            .unwrap_or("standard");
        match raw_mode.trim().to_ascii_lowercase().as_str() {
            "pro" | "professional" => "professional".to_string(),
            _ => "standard".to_string(),
        }
    };

    let tarfps = crate::relay::usage_extractor::extract_request_fps(body)
        .map(|f| (f.round() as i64).clamp(1, 240))
        .unwrap_or(24);

    let mut input_map = body
        .get("input")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    input_map.insert("video_url".to_string(), serde_json::json!(video_url));

    let mut params_map = body
        .get("params")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    params_map.insert("resolution".to_string(), serde_json::json!(resolution));
    params_map.insert("mode".to_string(), serde_json::json!(mode));
    params_map.insert("tarfps".to_string(), serde_json::json!(tarfps));

    serde_json::json!({
        "model": "Ark-Video-SuperResolution-With-FrameInterpolate",
        "input": serde_json::Value::Object(input_map),
        "params": serde_json::Value::Object(params_map),
    })
}

/// ArkLin 轮询后处理：当 `GET /v1/task/{task_id}` 返回 `status == "completed"` 且
/// `result.download_url` 为相对路径（如 `/v1/download/{task_id}`）时，网关自动携带渠道鉴权请求该端点，
/// 将返回的真实带签名 OSS/CDN 链接回填至 `result.download_url` 与 `result.video_url`。
pub(crate) async fn arklin_enrich_video_poll(
    http_client: &reqwest::Client,
    auth_headers: Vec<(String, String)>,
    poll_url: &str,
    body: String,
) -> Result<(String, String), super::super::poll_enrich::PollEnrichErr> {
    let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&body) else {
        return Ok((poll_url.to_string(), body));
    };

    let status = val
        .get("status")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if status != "completed" && status != "succeeded" && status != "success" {
        return Ok((poll_url.to_string(), body));
    }

    let Some(dl_raw) = val
        .pointer("/result/download_url")
        .and_then(|v| v.as_str())
        .or_else(|| val.pointer("/result/content/video_url").and_then(|v| v.as_str()))
        .or_else(|| val.pointer("/result/videos/0/url").and_then(|v| v.as_str()))
        .or_else(|| val.pointer("/result/videos/0/video_url").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    else {
        return Ok((poll_url.to_string(), body));
    };

    let resolved_url = if dl_raw.starts_with("http://") || dl_raw.starts_with("https://") {
        Some(dl_raw)
    } else if let Some(full_dl_url) = reqwest::Url::parse(poll_url).ok().and_then(|base| {
        // 仅放行同域相对路径，防止 `//other.host/x` 等协议相对路径把渠道鉴权头带到外域
        base.join(&dl_raw)
            .ok()
            .filter(|u| u.host_str() == base.host_str())
    }) {
        let req = auth_headers.into_iter().fold(
            http_client
                .get(full_dl_url)
                .timeout(std::time::Duration::from_secs(15)),
            |b, (k, v)| b.header(k, v),
        );
        match req.send().await {
            Ok(resp) if resp.status().is_success() => resp
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|dl_json| {
                    dl_json
                        .get("download_url")
                        .or_else(|| dl_json.pointer("/data/download_url"))
                        .or_else(|| dl_json.get("url"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                        .map(str::to_string)
                }),
            _ => None,
        }
    } else {
        None
    };

    if let Some(url) = resolved_url {
        val["result"]["download_url"] = serde_json::json!(url);
        if val.pointer("/result/video_url").is_none() {
            val["result"]["video_url"] = serde_json::json!(url);
        }
        if let Ok(updated) = serde_json::to_string(&val) {
            return Ok((poll_url.to_string(), updated));
        }
    }

    Ok((poll_url.to_string(), body))
}
