/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use super::super::media;
use hmac::Mac;
use sha2::{Digest, Sha256};
// ── 腾讯云 TC3 / VOD AIGC / MPS AI 换装 ─────────────────────────
//
// VOD 密钥：{SecretId}:{SecretKey}:{SubAppId}；模型：{ModelName}@{ModelVersion}
// MPS 密钥：{SecretId}:{SecretKey}

/// 腾讯云媒体转发
pub fn is_tencent_target(target_type: &str) -> bool {
    target_type.starts_with("tencent_vod") || target_type.starts_with("tencent_mps")
}

/// TC3-HMAC-SHA256；必须在完整 body 序列化后调用。VOD 签名字段保持原样（无 charset）。
pub fn build_tencent_tc3_headers(
    secret_id: &str,
    secret_key: &str,
    service: &str,
    host: &str,
    version: &str,
    action: &str,
    body: &str,
) -> Vec<(reqwest::header::HeaderName, reqwest::header::HeaderValue)> {
    let secret_id = secret_id.trim();
    let secret_key = secret_key.trim();
    let now = chrono::Utc::now();
    let timestamp = now.timestamp();
    let date = now.format("%Y-%m-%d").to_string();

    let hashed_payload = format!("{:x}", Sha256::digest(body.as_bytes()));
    let canonical_request = format!(
        "POST\n/\n\ncontent-type:application/json\nhost:{}\n\ncontent-type;host\n{}",
        host, hashed_payload
    );

    let credential_scope = format!("{}/{}/tc3_request", date, service);
    let hashed_canonical = format!("{:x}", Sha256::digest(canonical_request.as_bytes()));
    let string_to_sign = format!(
        "TC3-HMAC-SHA256\n{}\n{}\n{}",
        timestamp, credential_scope, hashed_canonical
    );

    let secret_date = hmac_sha256(format!("TC3{}", secret_key).as_bytes(), date.as_bytes());
    let secret_service = hmac_sha256(&secret_date, service.as_bytes());
    let secret_signing = hmac_sha256(&secret_service, b"tc3_request");
    let signature = hex::encode(hmac_sha256(&secret_signing, string_to_sign.as_bytes()));

    let authorization = format!(
        "TC3-HMAC-SHA256 Credential={}/{}, SignedHeaders=content-type;host, Signature={}",
        secret_id, credential_scope, signature
    );

    [
        (
            reqwest::header::CONTENT_TYPE,
            Ok(reqwest::header::HeaderValue::from_static("application/json")),
        ),
        (
            reqwest::header::HeaderName::from_static("x-tc-action"),
            reqwest::header::HeaderValue::from_str(action),
        ),
        (
            reqwest::header::HeaderName::from_static("x-tc-version"),
            reqwest::header::HeaderValue::from_str(version),
        ),
        (
            reqwest::header::HeaderName::from_static("x-tc-timestamp"),
            reqwest::header::HeaderValue::from_str(&timestamp.to_string()),
        ),
        (
            reqwest::header::AUTHORIZATION,
            reqwest::header::HeaderValue::from_str(&authorization),
        ),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.ok().map(|hv| (k, hv)))
    .collect()
}

/// 从渠道 base_url 提取腾讯云签名 Host；为空时回退默认官方域名（兼容国内站、国际站 *.intl.tencentcloudapi.com 及地域域名）。
#[inline]
pub fn extract_tencent_host<'a>(base_url: &'a str, default_host: &'static str) -> &'a str {
    base_url
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split(['/', '?', '#'])
        .next()
        .map(str::trim)
        .filter(|h| !h.is_empty())
        .unwrap_or(default_host)
}

pub fn build_tencent_vod_headers(
    secret_id: &str,
    secret_key: &str,
    action: &str,
    body: &str,
    base_url: &str,
) -> Vec<(reqwest::header::HeaderName, reqwest::header::HeaderValue)> {
    build_tencent_tc3_headers(
        secret_id,
        secret_key,
        "vod",
        extract_tencent_host(base_url, "vod.tencentcloudapi.com"),
        "2018-07-17",
        action,
        body,
    )
}

pub fn build_tencent_mps_headers(
    secret_id: &str,
    secret_key: &str,
    action: &str,
    body: &str,
    base_url: &str,
) -> Vec<(reqwest::header::HeaderName, reqwest::header::HeaderValue)> {
    build_tencent_tc3_headers(
        secret_id,
        secret_key,
        "mps",
        extract_tencent_host(base_url, "mps.tencentcloudapi.com"),
        "2019-06-12",
        action,
        body,
    )
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key).expect("HMAC key");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}

/// 解析三段式密钥 SecretId:SecretKey:SubAppId
pub fn parse_tencent_vod_key(api_key: &str) -> (&str, &str, u64) {
    let parts: Vec<&str> = api_key.splitn(3, ':').collect();
    if parts.len() >= 3 {
        (parts[0], parts[1], parts[2].parse().unwrap_or(0))
    } else {
        ("", "", 0)
    }
}

/// MPS：SecretId:SecretKey（第三段若有则忽略）
pub fn parse_tencent_mps_key(api_key: &str) -> (&str, &str) {
    let Some((ak, rest)) = api_key.split_once(':') else {
        return ("", "");
    };
    (ak, rest.split_once(':').map(|(s, _)| s).unwrap_or(rest))
}

/// 拆分 ModelName@ModelVersion
fn split_model(model_str: &str) -> (&str, &str) {
    model_str.split_once('@').unwrap_or((model_str, ""))
}

/// settings.key，否则顶层 key（兼容可灵官方 settings）
fn tc_setting<'a>(body: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    body.get("settings")
        .and_then(|s| s.get(key))
        .or_else(|| body.get(key))
}

fn tc_prompt_str(v: Option<&serde_json::Value>) -> Option<&str> {
    v.and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn tc_en_dis(enabled: bool) -> &'static str {
    if enabled {
        "Enabled"
    } else {
        "Disabled"
    }
}

fn tc_push_unique(dst: &mut Vec<String>, url: &str) {
    if !url.is_empty() && !dst.iter().any(|e| e == url) {
        dst.push(url.to_string());
    }
}

fn tc_push_media(dst: &mut Vec<(String, &'static str)>, url: &str, role: &'static str) {
    if !url.is_empty() && !dst.iter().any(|(e, r)| e == url && *r == role) {
        dst.push((url.to_string(), role));
    }
}

fn tc_video_role(role_or_type: &str) -> &'static str {
    match role_or_type.to_ascii_lowercase().as_str() {
        "feature" | "feature_video" => "feature",
        "base" | "base_video" => "base",
        "asset" => "asset",
        "style" => "style",
        "subject" => "subject",
        "background" => "background",
        _ => "",
    }
}

fn tc_list_image_role(role: &str) -> &'static str {
    match role {
        "first_frame" => "first_frame",
        "last_frame" => "last_frame",
        "middle_frame" | "middle_image" => "middle_image",
        "refer_image" => "refer_image",
        _ => "reference_image",
    }
}

fn tc_content_media_url(item: &serde_json::Value) -> Option<&str> {
    item.get("url")
        .or_else(|| item.get("image_url"))
        .or_else(|| item.get("video_url"))
        .or_else(|| item.get("audio_url"))
        .and_then(media::as_media_url)
}

/// 视频输入源：顶层标准参数 + contents/content 多模态数组
#[allow(clippy::type_complexity)]
fn tc_collect_video_src(
    body: &serde_json::Value,
) -> (
    Option<&str>,
    Vec<(String, &'static str)>,
    Vec<(String, &'static str)>,
    Vec<String>,
) {
    let mut prompt = tc_prompt_str(body.get("prompt").or_else(|| body.get("Prompt")));
    let mut images: Vec<(String, &'static str)> = Vec::new();
    let mut videos: Vec<(String, &'static str)> = Vec::new();
    let mut audios: Vec<String> = Vec::new();

    // 1. 视频与音频输入（OpenAI 兼容参数: videos, audios, video_urls, audio_urls, video_url, audio_url）
    for item in media::collect_media_values(body, &["videos", "video_urls", "video_url"]) {
        let (url_opt, role) = media::parse_media_item(&item, "");
        if let Some(u) = url_opt.filter(|s| !s.is_empty()) {
            tc_push_media(&mut videos, u, tc_video_role(role));
        }
    }
    for u in media::collect_urls(body, &["audios", "audio_urls", "audio_url", "sounds"]) {
        tc_push_unique(&mut audios, &u);
    }

    // 2. 图片输入：OpenAI 兼容列表 (视频模型图片输入: images, image_urls, image_url, image)
    let list_images = media::collect_media_values(body, &["images", "image_urls", "image_url", "image"]);
    if !list_images.is_empty() {
        let default_role = media::default_image_role(list_images.len());
        for item in list_images.iter() {
            let (url, role) = media::parse_media_item(item, default_role);
            if let Some(u) = url.filter(|s| !s.is_empty()) {
                tc_push_media(&mut images, u, tc_list_image_role(role));
            }
        }
    }

    // 3. 可灵官方 / OpenAI 多模态 contents/content 数组
    for key in ["contents", "content"] {
        if let Some(arr) = body.get(key).and_then(|v| v.as_array()) {
            for item in arr {
                let ty = item.get("type").and_then(|t| t.as_str()).unwrap_or("");
                match ty {
                    "prompt" | "text" if prompt.is_none() => {
                        prompt = tc_prompt_str(item.get("text"));
                    }
                    "first_frame" | "last_frame" | "refer_image" | "middle_frame" | "middle_image" | "image_url" => {
                        if let Some(u) = tc_content_media_url(item) {
                            let role = item.get("role").and_then(|r| r.as_str()).unwrap_or(ty);
                            tc_push_media(&mut images, u, tc_list_image_role(role));
                        }
                    }
                    "feature_video" | "base_video" | "video_url" => {
                        if let Some(u) = tc_content_media_url(item) {
                            let role = item.get("role").and_then(|r| r.as_str()).unwrap_or(ty);
                            tc_push_media(&mut videos, u, tc_video_role(role));
                        }
                    }
                    "audio_url" => {
                        if let Some(u) = tc_content_media_url(item) {
                            tc_push_unique(&mut audios, u);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    (prompt, images, videos, audios)
}

fn tc_video_usage(role: &str, has_video: bool) -> &'static str {
    match role {
        "last_frame" => "LastFrame",
        "middle_image" | "refer_image" | "reference_image" => "Reference",
        _ if has_video => "Reference",
        _ => "FirstFrame",
    }
}

/// 组装 FileInfos；首尾帧与参考图/音视频统一进 FileInfos（Usage: FirstFrame / LastFrame / Reference）
fn tc_build_video_file_infos(
    images: Vec<(String, &'static str)>,
    videos: Vec<(String, &'static str)>,
    audios: &[String],
) -> Vec<serde_json::Value> {
    let has_video = !videos.is_empty();
    let mut fi_arr = Vec::new();
    for (u, role) in images {
        let mut extra = vec![
            ("Category", serde_json::json!("Image")),
            ("Usage", serde_json::json!(tc_video_usage(role, has_video))),
        ];
        if matches!(role, "middle_image" | "refer_image") {
            extra.push(("ReferenceType", serde_json::json!(role)));
        }
        fi_arr.push(media::tc_file(&u, &extra));
    }
    for (vu, ref_type) in videos {
        let mut extra = vec![
            ("Category", serde_json::json!("Video")),
            ("Usage", serde_json::json!("Reference")),
        ];
        // 腾讯云生视频：有参考类型时（适用 Kling/GV/PixVerse 等）按需写入 ReferenceType
        if !ref_type.is_empty() {
            extra.push(("ReferenceType", serde_json::json!(ref_type)));
        }
        fi_arr.push(media::tc_file(&vu, &extra));
    }
    for au in audios {
        fi_arr.push(media::tc_file(
            au,
            &[
                ("Category", serde_json::json!("Audio")),
                ("Usage", serde_json::json!("Reference")),
            ],
        ));
    }
    fi_arr
}

fn tc_build_video_output_config(
    body: &serde_json::Value,
) -> serde_json::Map<String, serde_json::Value> {
    let mut oc = serde_json::Map::new();
    if let Some(r) = tc_setting(body, "resolution").and_then(|v| v.as_str()) {
        oc.insert("Resolution".into(), serde_json::json!(r.to_uppercase()));
    }
    if let Some(r) = tc_setting(body, "aspect_ratio")
        .or_else(|| body.get("ratio"))
        .and_then(|v| v.as_str())
    {
        oc.insert("AspectRatio".into(), serde_json::json!(r));
    }
    if let Some(d) = tc_setting(body, "duration") {
        if let Some(n) = d
            .as_f64()
            .or_else(|| d.as_str().and_then(|s| s.parse::<f64>().ok()))
        {
            oc.insert("Duration".into(), serde_json::json!(n));
        }
    }
    if let Some(op) = body.get("OffPeak").and_then(|v| v.as_str()) {
        oc.insert("OffPeak".into(), serde_json::json!(op));
    } else if body.get("service_tier").and_then(|v| v.as_str()) == Some("flex")
        || body.get("off_peak").map(media::json_truthy).unwrap_or(false)
    {
        oc.insert("OffPeak".into(), serde_json::json!("Enabled"));
    }
    if let Some(wm) = body
        .get("watermark")
        .or_else(|| body.pointer("/options/watermark_info/enabled"))
    {
        oc.insert(
            "LogoAdd".into(),
            serde_json::json!(tc_en_dis(media::json_truthy(wm))),
        );
    }
    let audio = body.get("generate_audio").map(media::json_truthy).or_else(|| {
        tc_setting(body, "audio").map(|v| {
            if let Some(b) = v.as_bool() {
                b
            } else if let Some(s) = v.as_str() {
                !matches!(s.to_ascii_lowercase().as_str(), "off" | "false" | "0" | "disabled")
            } else {
                media::json_truthy(v)
            }
        })
    });
    if let Some(enabled) = audio {
        oc.insert(
            "AudioGeneration".into(),
            serde_json::json!(tc_en_dis(enabled)),
        );
    }
    if !oc.contains_key("Resolution") {
        oc.insert("Resolution".into(), serde_json::json!("720P"));
    }
    oc.insert("InputComplianceCheck".into(), serde_json::json!("Disabled"));
    oc.insert(
        "OutputComplianceCheck".into(),
        serde_json::json!("Disabled"),
    );
    oc
}

fn tc_apply_enhance_prompt(tb: &mut serde_json::Value, body: &serde_json::Value) {
    if let Some(v) = body.get("EnhancePrompt").and_then(|v| v.as_str()) {
        tb["EnhancePrompt"] = serde_json::json!(v);
    } else if let Some(v) = body
        .get("prompt_extend")
        .or_else(|| body.get("enhance_prompt"))
    {
        let enabled = media::json_truthy(v)
            || v.as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("enabled"));
        tb["EnhancePrompt"] = serde_json::json!(tc_en_dis(enabled));
    }
}

/// 提取图片分辨率档位：OpenAI resolution 或含 k/K 的 size 转大写（如 1K/2K/4K），缺省 1K
fn tc_extract_resolution(body: &serde_json::Value) -> String {
    body.get("resolution")
        .or_else(|| {
            body.get("size")
                .filter(|v| v.as_str().is_some_and(|s| s.contains(['k', 'K'])))
        })
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "1K".into())
}

/// 提取图片宽高比：仅当存在明确比例格式（如 16:9 等包含冒号）时返回，具体像素尺寸不转为比例
fn tc_extract_aspect_ratio(body: &serde_json::Value) -> Option<&str> {
    body.get("ratio")
        .or_else(|| body.get("aspect_ratio"))
        .or_else(|| body.get("size"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.contains(':'))
}

// ── 图片请求体构建 ──────────────────────────────────────
// OpenAI snake_case → 腾讯云 PascalCase
// AigcImageOutputConfig：Resolution / AspectRatio / OutputImageCount / OutputFormat / LogoAdd

pub fn build_tencent_vod_image_body(
    model_str: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    let (model_name, model_version) = split_model(model_str);
    let mut tb = serde_json::json!({ "ModelName": model_name });
    if !model_version.is_empty() {
        tb["ModelVersion"] = serde_json::json!(model_version);
    }

    // Prompt / NegativePrompt
    if let Some(v) = body.get("prompt").and_then(|v| v.as_str()) {
        tb["Prompt"] = serde_json::json!(v);
    }
    if let Some(v) = body.get("negative_prompt").and_then(|v| v.as_str()) {
        tb["NegativePrompt"] = serde_json::json!(v);
    }

    // FileInfos：用户已传直接透传；否则从 image / image_urls 构建（图片模型无需 Category，仅视频模型需要）
    if let Some(fi) = body.get("FileInfos") {
        tb["FileInfos"] = fi.clone();
    } else {
        let urls = media::collect_urls(body, &["image", "image_urls", "image_url", "images", "image[]"]);
        if !urls.is_empty() {
            let fi: Vec<_> = urls.iter().map(|u| media::tc_file(u, &[])).collect();
            tb["FileInfos"] = serde_json::json!(fi);
        }
    }

    // OutputConfig：已有则原样透传；否则仅从 OpenAI 扁平参数构建
    if let Some(oc) = body.get("OutputConfig") {
        tb["OutputConfig"] = oc.clone();
    } else {
        let mut oc = serde_json::Map::new();
        if let Some(n) = body.get("n").and_then(|v| v.as_i64()) {
            oc.insert("OutputImageCount".into(), serde_json::json!(n));
        }

        if let Some(ar) = tc_extract_aspect_ratio(body) {
            oc.insert("AspectRatio".into(), serde_json::json!(ar));
        }
        oc.insert(
            "Resolution".into(),
            serde_json::json!(tc_extract_resolution(body)),
        );

        // output_format → OutputFormat（勿用 response_format，那是投递方式）
        if let Some(f) = body.get("output_format").and_then(|v| v.as_str()) {
            oc.insert("OutputFormat".into(), serde_json::json!(f));
        }
        if let Some(wm) = body
            .get("watermark")
            .or_else(|| body.pointer("/options/watermark_info/enabled"))
        {
            oc.insert(
                "LogoAdd".into(),
                serde_json::json!(tc_en_dis(media::json_truthy(wm))),
            );
        }
        tb["OutputConfig"] = serde_json::Value::Object(oc);
    }

    if let Some(s) = body.get("seed") {
        tb["Seed"] = s.clone();
    }

    // ExtInfo 透传：用户未被转换的业务参数（如像素 size, background 等）单流向注入 AdditionalParameters
    let mut ext_map = tc_parse_sub_map(body.get("ExtInfo"));
    let mut add_params = tc_parse_sub_map(ext_map.get("AdditionalParameters"));
    if let Some(obj) = body.as_object() {
        for (k, v) in obj {
            if !matches!(
                k.as_str(),
                "model"
                    | "prompt"
                    | "negative_prompt"
                    | "seed"
                    | "images"
                    | "image"
                    | "image_urls"
                    | "image[]"
                    | "FileInfos"
                    | "OutputConfig"
                    | "ExtInfo"
                    | "ratio"
                    | "aspect_ratio"
                    | "resolution"
            ) && !v.is_null()
            {
                if k == "size"
                    && v.as_str()
                        .is_some_and(|s| s.contains(':') || s.contains('k') || s.contains('K'))
                {
                    continue;
                }
                add_params.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
    }
    if !add_params.is_empty() {
        if let Ok(s) = serde_json::to_string(&add_params) {
            ext_map.insert("AdditionalParameters".into(), serde_json::json!(s));
        }
    }
    if !ext_map.is_empty() {
        if let Ok(s) = serde_json::to_string(&ext_map) {
            tb["ExtInfo"] = serde_json::json!(s);
        }
    }
    tc_apply_enhance_prompt(&mut tb, body);
    tb
}

// ── MPS AI 换装 ProcessImage ──────────────────────────────────────
// 有 InputInfo → 官方字段透传；否则 OpenAI → AiTryOnConfig（resolution 缺省 1K）

const MPS_TRYON_PASSTHROUGH: &[&str] = &[
    "InputInfo",
    "OutputStorage",
    "OutputDir",
    "OutputPath",
    "Definition",
    "ResourceId",
    "ImageTask",
    "ScheduleId",
    "AddOnParameter",
    "StdExtInfo",
];

fn mps_media_input(url: &str) -> serde_json::Value {
    serde_json::json!({
        "Type": "URL",
        "UrlInputInfo": { "Url": url.trim() }
    })
}

fn mps_collect_tryon_images(body: &serde_json::Value) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for field in ["image", "image_urls"] {
        let Some(val) = body.get(field) else {
            continue;
        };
        let push = |out: &mut Vec<(String, String)>, item: &serde_json::Value| {
            let (url, ty) = media::parse_media_item(item, "garment");
            if let Some(u) = url.filter(|s| !s.is_empty()) {
                out.push((u.to_string(), ty.to_ascii_lowercase()));
            }
        };
        if let Some(arr) = val.as_array() {
            for item in arr {
                push(&mut out, item);
            }
        } else {
            push(&mut out, val);
        }
    }
    out
}

pub fn build_tencent_mps_tryon_body(
    model_str: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    if body.get("InputInfo").is_some() {
        let mut tb = serde_json::json!({});
        for k in MPS_TRYON_PASSTHROUGH {
            if let Some(v) = body.get(*k) {
                tb[*k] = v.clone();
            }
        }
        return tb;
    }

    let mut tb = serde_json::json!({ "OutputStorage": {"Type": "RMS"} });
    let images = mps_collect_tryon_images(body);
    if let Some((model_url, _)) = images.first() {
        tb["InputInfo"] = mps_media_input(model_url);
    }
    // 1 张：同一张进 ImageSet（上游要求至少 1 张参考）；2+ 张：首张模特，其余参考
    let refs = match images.len() {
        0 => &[][..],
        1 => images.as_slice(),
        _ => &images[1..],
    };
    if !refs.is_empty() {
        tb["AddOnParameter"] = serde_json::json!({
            "ImageSet": refs.iter().map(|(url, ty)| serde_json::json!({
                "Type": ty,
                "Image": mps_media_input(url)
            })).collect::<Vec<_>>()
        });
    }

    let resolution = body
        .get("resolution")
        .or_else(|| body.get("Resolution"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_uppercase())
        .unwrap_or_else(|| "1K".into());
    let mut cfg = serde_json::json!({
        "Model": model_str,
        "Resolution": resolution
    });
    if let Some(p) = tc_prompt_str(body.get("prompt").or_else(|| body.get("Prompt"))) {
        cfg["Prompt"] = serde_json::json!(p);
    }
    tb["ImageTask"] = serde_json::json!({ "AiTryOnConfig": cfg });
    tb
}

// ── MPS 场景生图 ProcessImage ──────────────────────────────────────
// 官方 CreateImageConfig 字段：Model, Prompt, Resolution, AspectRatio, AdditionalParameters
// 文生图不传图片；图生图通过 AddOnParameter.ImageSet 传参（无 garment/主体图限制）

fn mps_collect_create_images(body: &serde_json::Value) -> Vec<String> {
    let mut out = Vec::new();
    for field in ["image", "image_urls"] {
        let Some(val) = body.get(field) else {
            continue;
        };
        let push = |out: &mut Vec<String>, item: &serde_json::Value| {
            let (url, _) = media::parse_media_item(item, "");
            if let Some(u) = url.filter(|s| !s.is_empty()) {
                out.push(u.to_string());
            }
        };
        if let Some(arr) = val.as_array() {
            for item in arr {
                push(&mut out, item);
            }
        } else {
            push(&mut out, val);
        }
    }
    out
}

pub fn build_tencent_mps_create_image_body(
    model_str: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    if body.get("InputInfo").is_some() || body.get("ImageTask").is_some() {
        let mut tb = serde_json::json!({});
        for k in MPS_TRYON_PASSTHROUGH {
            if let Some(v) = body.get(*k) {
                tb[*k] = v.clone();
            }
        }
        return tb;
    }

    let mut tb = serde_json::json!({ "OutputStorage": {"Type": "RMS"} });
    let images = mps_collect_create_images(body);
    if !images.is_empty() {
        tb["AddOnParameter"] = serde_json::json!({
            "ImageSet": images.iter().map(|url| serde_json::json!({
                "Image": mps_media_input(url)
            })).collect::<Vec<_>>()
        });
    }

    let mut cfg = serde_json::json!({ "Model": model_str });
    if let Some(p) = tc_prompt_str(body.get("prompt")) {
        cfg["Prompt"] = serde_json::json!(p);
    }
    if let Some(s) = body
        .get("size")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(':') && !s.contains(['k', 'K']))
    {
        cfg["AdditionalParameters"] =
            serde_json::json!(serde_json::json!({ "size": s }).to_string());
    } else {
        cfg["Resolution"] = serde_json::json!(tc_extract_resolution(body));
        if let Some(ar) = tc_extract_aspect_ratio(body) {
            cfg["AspectRatio"] = serde_json::json!(ar);
        }
    }
    tb["ImageTask"] = serde_json::json!({ "CreateImageConfig": cfg });
    tb
}

// ── 视频请求体构建 ──────────────────────────────────────
// AigcVideoOutputConfig：Duration / Resolution / AspectRatio
// FileInfos Usage：有视频时图片=Reference；无视频时 1 张=FirstFrame，2+ 张=Reference（显式 role 除外）
// 可灵官方 contents/settings 经此转换为腾讯云 PascalCase

pub fn build_tencent_vod_video_body(
    model_str: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    let (model_name, model_version) = split_model(model_str);
    let mut tb = serde_json::json!({ "ModelName": model_name });
    if !model_version.is_empty() {
        tb["ModelVersion"] = serde_json::json!(model_version);
    }

    if let Some(v) = body
        .get("negative_prompt")
        .or_else(|| body.get("NegativePrompt"))
        .and_then(|v| v.as_str())
    {
        tb["NegativePrompt"] = serde_json::json!(v);
    }

    if let Some(p) = tc_prompt_str(body.get("prompt").or_else(|| body.get("Prompt"))) {
        tb["Prompt"] = serde_json::json!(p);
    }

    if let Some(fi) = body.get("FileInfos") {
        tb["FileInfos"] = fi.clone();
    } else {
        let (prompt_opt, images, videos, audios) = tc_collect_video_src(body);
        if tb.get("Prompt").is_none() {
            if let Some(v) = prompt_opt {
                tb["Prompt"] = serde_json::json!(v);
            }
        }
        let fi_arr = tc_build_video_file_infos(images, videos, &audios);
        if !fi_arr.is_empty() {
            tb["FileInfos"] = serde_json::json!(fi_arr);
        }
    }

    if let Some(oc) = body.get("OutputConfig") {
        tb["OutputConfig"] = oc.clone();
    } else {
        tb["OutputConfig"] = serde_json::Value::Object(tc_build_video_output_config(body));
    }

    if let Some(s) = body.get("seed").or_else(|| body.get("Seed")) {
        tb["Seed"] = s.clone();
    }
    if let Some(v) = body.get("SubjectInfos").or_else(|| body.get("subject_infos")) {
        tb["SubjectInfos"] = v.clone();
    } else {
        let elements = kling_content_ids(body, "element", "element_id");
        if !elements.is_empty() {
            let subjects: Vec<serde_json::Value> = elements
                .into_iter()
                .map(|id| serde_json::json!({ "Id": id }))
                .collect();
            tb["SubjectInfos"] = serde_json::json!(subjects);
        }
    }
    if let Some(ext) = tc_build_ext_info(body) {
        tb["ExtInfo"] = serde_json::json!(ext);
    }
    tc_apply_enhance_prompt(&mut tb, body);
    tb
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn tencent_vod_video_built_image_count(body: &serde_json::Value) -> Option<i32> {
    if body.get("FileInfos").is_some() {
        return None;
    }
    let (_, images, _, _) = tc_collect_video_src(body);
    i32::try_from(images.len()).ok()
}

fn tc_parse_sub_map(v: Option<&serde_json::Value>) -> serde_json::Map<String, serde_json::Value> {
    v.and_then(|v| {
        v.as_str()
            .and_then(|s| serde_json::from_str(s).ok())
            .or_else(|| v.as_object().cloned())
    })
    .unwrap_or_default()
}

fn tc_build_ext_info(body: &serde_json::Value) -> Option<String> {
    let mut ext_map = tc_parse_sub_map(body.get("ExtInfo"));

    // 1. AdditionalParameters（如 return_last_frame, omni_reference_task_type 等透传参数）
    let mut add_params = tc_parse_sub_map(
        ext_map
            .get("AdditionalParameters")
            .or_else(|| body.get("AdditionalParameters")),
    );
    for key in ["return_last_frame", "omni_reference_task_type"] {
        if let Some(v) = body.get(key) {
            add_params.insert(key.to_string(), v.clone());
        }
    }
    if !add_params.contains_key("dynamic_range")
        && tc_setting(body, "dynamic_range")
            .and_then(|v| v.as_str())
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("hdr"))
    {
        add_params.insert("dynamic_range".to_string(), serde_json::json!("hdr"));
    }
    if body
        .pointer("/settings/multi_shot")
        .and_then(|v| v.as_bool())
        == Some(true)
        && !add_params.contains_key("multi_shot")
    {
        add_params.insert("multi_shot".to_string(), serde_json::json!(true));
        add_params
            .entry("shot_type".to_string())
            .or_insert_with(|| serde_json::json!("intelligence"));
    }
    let voices = kling_content_ids(body, "voice", "voice_id");
    if !voices.is_empty() {
        let list: Vec<serde_json::Value> = voices
            .into_iter()
            .map(|voice_id| {
                if let Ok(n) = voice_id.parse::<i64>() {
                    serde_json::json!({ "voice_id": n })
                } else {
                    serde_json::json!({ "voice_id": voice_id })
                }
            })
            .collect();
        add_params.insert("voice_list".to_string(), serde_json::json!(list));
    }
    if !add_params.is_empty() {
        if let Ok(s) = serde_json::to_string(&add_params) {
            ext_map.insert("AdditionalParameters".to_string(), serde_json::json!(s));
        }
    }

    // 2. WandVegaParameters（提示词优化：EnhancePromptMode，兼容 OpenAI 参数）
    let mut wand_params = tc_parse_sub_map(
        ext_map
            .get("WandVegaParameters")
            .or_else(|| body.get("WandVegaParameters")),
    );
    if let Some(v) = body.get("EnhancePromptMode") {
        wand_params.insert("EnhancePromptMode".to_string(), v.clone());
    } else if let Some(v) = body
        .get("enhance_prompt")
        .or_else(|| body.get("prompt_extend"))
        .or_else(|| body.get("EnhancePrompt"))
    {
        let mode = if media::json_truthy(v)
            || v.as_str().is_some_and(|s| {
                matches!(s.to_ascii_lowercase().as_str(), "enabled" | "enable" | "on")
            }) {
            "enable"
        } else {
            "disable"
        };
        wand_params.insert("EnhancePromptMode".to_string(), serde_json::json!(mode));
    }
    if !wand_params.is_empty() {
        if let Ok(s) = serde_json::to_string(&wand_params) {
            ext_map.insert("WandVegaParameters".to_string(), serde_json::json!(s));
        }
    }

    if ext_map.is_empty() {
        None
    } else {
        serde_json::to_string(&ext_map).ok()
    }
}

/// 腾讯云 TokenHub 混元生图 3.0 请求体构建
/// 官方端点：/v1/wand/hunyuan-image/v3-generation
/// 入参：model, prompt, images, size, seed, footnote, revise
pub fn build_tokenhub_image_v3_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    let mut fwd = body.clone();
    fwd["model"] = serde_json::json!(model);
    let mut img_urls = media::collect_urls(body, &["image", "image_urls", "image_url", "images"]);
    if let Some(obj) = fwd.as_object_mut() {
        obj.remove("image");
        obj.remove("image_url");
        obj.remove("image_urls");
        if !img_urls.is_empty() {
            img_urls.truncate(3);
            obj.insert("images".to_string(), serde_json::json!(img_urls));
        } else {
            obj.remove("images");
        }
        obj.remove("n");
        obj.remove("response_format");
    }
    fwd
}

/// 腾讯云 TokenHub 混元生图 3.5 预览版请求体构建
/// 官方端点：/v1/wand/hunyuan-image/v35-generation
/// 入参：model, messages, size, seed, generate_max_pixels, resize_max_pixels, session, footnote, use_search_tool
pub fn build_tokenhub_image_v35_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    let mut fwd = body.clone();
    fwd["model"] = serde_json::json!(model);

    // 原生 messages 透传；若为 OpenAI 兼容 prompt 则组装为 messages 格式
    if fwd.get("messages").and_then(|m| m.as_array()).is_none() {
        let mut contents = Vec::new();
        if let Some(prompt) = body.get("prompt").and_then(|p| p.as_str()) {
            if !prompt.is_empty() {
                contents.push(serde_json::json!({
                    "type": "text",
                    "text": prompt
                }));
            }
        }
        let img_urls = media::collect_urls(body, &["image", "image_urls", "image_url", "images"]);
        for url in img_urls {
            contents.push(serde_json::json!({
                "type": "image_url",
                "image_url": { "url": url }
            }));
        }
        fwd["messages"] = serde_json::json!([
            {
                "role": "user",
                "content": contents
            }
        ]);
    }

    if let Some(obj) = fwd.as_object_mut() {
        obj.remove("prompt");
        obj.remove("image");
        obj.remove("image_urls");
        obj.remove("n");
        obj.remove("response_format");
    }
    if fwd
        .pointer("/extra/dialect")
        .and_then(|v| v.as_str())
        .is_none_or(|s| s.trim().is_empty())
    {
        fwd["extra"]["dialect"] = serde_json::json!("hy-image-3.5-api");
    }
    fwd
}

fn kling_id_str(v: Option<&serde_json::Value>) -> Option<String> {
    let v = v?;
    if let Some(s) = v.as_str() {
        let s = s.trim();
        (!s.is_empty()).then(|| s.to_string())
    } else {
        v.as_i64().map(|n| n.to_string())
    }
}

fn kling_content_ids(body: &serde_json::Value, item_type: &str, id_field: &str) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["contents", "content"] {
        let Some(arr) = body.get(key).and_then(|v| v.as_array()) else {
            continue;
        };
        for item in arr {
            if item.get("type").and_then(|v| v.as_str()) != Some(item_type) {
                continue;
            }
            if let Some(id) = kling_id_str(item.get(id_field)) {
                out.push(id);
            }
        }
    }
    out
}


