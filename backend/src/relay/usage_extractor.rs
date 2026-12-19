/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 商户请求在预扣前锁定的价格；异步结算不得读取之后变更的商户配置。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LockedMerchantPricing {
    pub merchant_id: i64,
    pub ratio: f64,
    pub cost_discount: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MerchantSettlementPrice {
    pub charge: f64,
    pub base_cost: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_snapshot: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ExtractedFeatures {
    pub has_video: bool,
    pub has_audio: bool,
    /// 请求是否包含参考图（用于区分文生图/图生图计费，如可灵）
    pub has_image_ref: bool,
    /// 生成输出的视频时长（秒），用于按输出时长或视频分辨率阶梯计费
    pub duration_seconds: Option<f64>,
    pub resolution: Option<String>,
    /// 图片数量（用于按张计费）：请求阶段取 n，响应阶段取实际返回数量
    pub image_count: Option<i32>,
    /// 服务等级（用于离线推理等特定计费，如 flex）
    pub service_tier: Option<String>,
    /// 提示词扩写（DashScope 等图片模型，可能影响计费）
    pub prompt_extend: bool,
    /// 可灵 4.0 等 HDR 输出标记（`dynamic_range == "hdr"`）
    #[serde(default)]
    pub hdr: bool,
    /// 火山 Seedream 图层拆分（请求 layer_decomposition=true）
    pub layer_decomposition: bool,
    /// 可灵视频有声/无声（on/off），影响计费倍率，默认 off
    pub sound: Option<String>,
    /// 参考图数量（用于腾讯云 Vidu 图片计费区分 ref_1_3 / ref_4_7）
    pub image_ref_count: Option<i32>,
    /// 原始 size 参数（如 "1024x1024"），用于按分辨率像素计费
    pub size: Option<String>,
    /// 响应各成功输出图片的像素尺寸列表（如火山 Seedream 图层拆分每张图各自归属不同像素档位）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_image_sizes: Vec<String>,
    /// 画质等级（如 "low"、"medium"、"high"），用于画质倍率计费
    pub quality: Option<String>,
    /// 文本字符数（语音合成按万字符计费）
    pub text_characters: Option<i32>,
    /// 音频生成任务类型（火山方舟 Seed Audio 1.5：`text` / `ref_no_video` / `ref_video` / `dubbing` / `separate`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_task: Option<String>,
    /// 视频帧率（用于画质计费等按分辨率+帧率计费场景）
    pub fps: Option<f64>,
    /// 级联画质增强计费档位（fast|standard，由级联模型 Id 推导），与可灵 mode 解耦
    pub version: Option<String>,
    /// 火山 MediaKit 工具版本档位（如图像画质增强 `standard` / `professional` / `max`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_version: Option<String>,
    /// 联网搜索次数（Responses API 联网搜索计费）
    pub web_search: Option<i32>,
    /// 峰谷时段倍率快照（请求开始/冻结时锁定；异步结算优先使用，避免跨时段变价）
    pub time_multiplier: Option<f64>,
    /// 请求计费时锁定的折扣限价（仅时段规划开启时写入）
    pub locked_site_discount: Option<f64>,
    /// 请求计费时锁定的全站折扣（仅时段规划开启时写入）
    pub locked_global_discount: Option<f64>,
    /// 请求计费时锁定的 Seedance 2 全分辨率限时折扣快照（终态按单价命中档位取值，不随结算时刻漂移）
    pub locked_resolution_discounts: Option<crate::models::LockedResolutionDiscounts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked_merchant: Option<LockedMerchantPricing>,
    #[serde(skip)]
    pub merchant_settlement_price: Option<MerchantSettlementPrice>,
    /// 用户专属折扣有效期判定时刻（仅内存透传不落库；异步终态结算填入 `logs.created_at`，`None` 按当前时刻）
    #[serde(skip)]
    pub discount_at: Option<chrono::DateTime<chrono::Utc>>,
    /// 输入/参考视频总时长（秒），用于输入参考视频计费、双向秒价或按总时长计费
    pub video_ref_seconds: Option<f64>,
    /// 参考音频总时长（秒），用于 fal 等模型参考音频 Token 计费
    pub audio_ref_seconds: Option<f64>,
    /// 商户 fal 终态由上游结果提供的参考 Token，仅序列化留痕，不从输入反序列化
    #[serde(skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub fal_reference_tokens: Option<i64>,
    /// 缓存时效时长档位（如 "1h"，用于 Kimi / Claude 1小时长效缓存写入/创建计费；未指定或 "5m" 默认为空或 "5m"）
    pub cache_ttl: Option<String>,
    /// 聊天缓存命中控制压低读缓时的上游真实读缓 tokens（仅管理端可见；未触发时不落库）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub real_cached: Option<i32>,
    /// 聊天缓存命中控制触发时的上游真实用量（仅内存透传不落库，供供站托管真实成本结算使用）
    #[serde(skip)]
    pub real_usage: Option<UsageTokens>,
}

#[cfg(any(feature = "commercial_plugins", feature = "plugin_comfyui"))]
pub(crate) fn has_merchant_snapshot_evidence(raw: Option<&str>) -> bool {
    let Some(raw) = raw else { return false; };
    match serde_json::from_str::<Value>(raw) {
        Ok(value) => value.get("locked_merchant").is_some_and(|snapshot| !snapshot.is_null()),
        Err(_) => raw.contains("\"locked_merchant\""),
    }
}

/// content[].type 是否包含指定关键字
#[inline]
fn type_contains(item: &Value, needle: &str) -> bool {
    item.get("type")
        .and_then(|v| v.as_str())
        .is_some_and(|t| t.contains(needle))
}

#[inline]
fn nonempty_str_field(obj: &Value, key: &str) -> bool {
    obj.get(key)
        .and_then(|v| v.as_str())
        .is_some_and(|s| !s.is_empty())
}

#[inline]
fn nonempty_array_field(obj: &Value, key: &str) -> bool {
    obj.get(key)
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty())
}


fn set_opt_if_none<T>(dst: &mut Option<T>, src: Option<T>) {
    if dst.is_none() {
        *dst = src;
    }
}

fn overwrite_if_some<T>(dst: &mut Option<T>, src: Option<T>) {
    if src.is_some() {
        *dst = src;
    }
}

/// SSE 行 → JSON 载荷；空行 / [DONE] 返回 None
#[inline]
fn sse_json_payload(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.is_empty() || line.ends_with("[DONE]") {
        return None;
    }
    Some(if let Some(rest) = line.strip_prefix("data: ") {
        rest
    } else if let Some(rest) = line.strip_prefix("data:") {
        rest
    } else {
        line
    })
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_stream_image_reference_count(response: &str) -> Option<i32> {
    response.lines().filter_map(sse_json_payload).filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|body| merchant_explicit_image_reference_count(&body)).max()
}

#[cfg(feature = "commercial_plugins")]
fn merchant_explicit_image_reference_count(body: &Value) -> Option<i32> {
    let usage = body.get("usage").or_else(|| body.pointer("/task/usage"))
        .or_else(|| body.pointer("/data/usage")).or_else(|| body.pointer("/data/0/usage"))
        .or_else(|| tencent_output_usage(body));
    usage.and_then(|value| value.get("input_images").or_else(|| value.get("input_image_count"))
        .or_else(|| value.get("InputImageCount")))
        .or_else(|| body.get("input_images")).or_else(|| body.get("input_image_count"))
        .or_else(|| body.pointer("/parameters/input_images"))
        .and_then(|value| value.as_i64().or_else(|| value.as_str().and_then(|text| text.trim().parse::<i64>().ok())))
        .and_then(|count| i32::try_from(count).ok()).filter(|count| *count >= 0)
}

/// 仅返回可能携带用量或联网搜索元数据的 SSE 行：用量键（usage / tokenhub_usage / usageMetadata / Output.Usage）
/// 或 Gemini `groundingMetadata` 必含对应子串，其余增量帧跳过 JSON 反序列化（结果与逐行全解析一致）
#[inline]
fn sse_usage_payload(line: &str) -> Option<&str> {
    sse_json_payload(line).filter(|s| {
        s.contains("usage") || s.contains("Usage") || s.contains("groundingMetadata")
    })
}

#[inline]
fn json_i32(v: &Value) -> i32 {
    v.as_i64()
        .unwrap_or(0)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

#[inline]
fn json_field_i32(obj: &Value, key: &str) -> i32 {
    obj.get(key).map(json_i32).unwrap_or(0)
}

/// on/off：true→on，false→off
#[inline]
fn on_off(enabled: bool) -> String {
    if enabled { "on" } else { "off" }.to_string()
}

/// 扫描 content 数组：可分别开关 video/audio（Responses input 仅检 audio）
fn scan_typed_content(
    content: Option<&Value>,
    video: bool,
    audio: bool,
    has_video: &mut bool,
    has_audio: &mut bool,
) {
    if (!video || *has_video) && (!audio || *has_audio) {
        return;
    }
    let Some(arr) = content.and_then(|v| v.as_array()) else {
        return;
    };
    for item in arr {
        if video && !*has_video && type_contains(item, "video") {
            *has_video = true;
        }
        if audio && !*has_audio && type_contains(item, "audio") {
            *has_audio = true;
        }
        if (!video || *has_video) && (!audio || *has_audio) {
            break;
        }
    }
}

/// 扫描 contents、Interactions input 或 MiniMax content 中的参考视频与输入图数量
fn scan_content_references(arr: &[Value]) -> (bool, i32) {
    let mut has_video = false;
    let mut image_n = 0i32;
    for c in arr {
        match c.get("type").and_then(|t| t.as_str()) {
            Some("base_video" | "feature_video" | "video_url" | "video" | "reference_video") => {
                has_video = true
            }
            Some(
                "first_frame" | "last_frame" | "refer_image" | "reference_image" | "image_url"
                | "image",
            ) => image_n += 1,
            _ => {}
        }
        if let Some(sub) = c.get("content").and_then(|v| v.as_array()) {
            let (sv, si) = scan_content_references(sub);
            has_video |= sv;
            image_n += si;
        }
    }
    (has_video, image_n)
}


fn extract_request_cache_ttl(body: &Value) -> Option<String> {
    if let Some(root) = body
        .pointer("/prompt_cache_options/ttl")
        .or_else(|| body.pointer("/cache_control/ttl"))
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
    {
        return Some(root);
    }
    let is_1h = |v: &Value| {
        v.pointer("/cache_control/ttl")
            .and_then(Value::as_str)
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("1h"))
    };
    let arr_iter = |k| body.get(k).and_then(Value::as_array).into_iter().flatten();
    let msg_parts = arr_iter("messages")
        .filter_map(|m| m.get("content").and_then(Value::as_array))
        .flatten();
    arr_iter("system")
        .chain(arr_iter("tools"))
        .chain(msg_parts)
        .any(is_1h)
        .then(|| "1h".to_string())
}

pub fn extract_request_features(body: &Value) -> ExtractedFeatures {
    extract_features_inner(body, false, true)
}

fn extract_response_features(body: &Value) -> ExtractedFeatures {
    extract_features_inner(body, true, true)
}

fn extract_is_hdr(body: &Value) -> bool {
    let is_hdr = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .is_some_and(|s| s.trim().eq_ignore_ascii_case("hdr"))
    };
    if is_hdr(body.pointer("/settings/dynamic_range")) || is_hdr(body.get("dynamic_range")) {
        return true;
    }
    body.get("ExtInfo")
        .and_then(Value::as_str)
        .filter(|s| s.contains("dynamic_range"))
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .and_then(|ext| {
            ext.get("AdditionalParameters")
                .and_then(Value::as_str)
                .and_then(|ap| serde_json::from_str::<Value>(ap).ok())
        })
        .is_some_and(|ap| is_hdr(ap.get("dynamic_range")))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_image_io_response_features(body: &Value) -> ExtractedFeatures {
    let mut features = extract_features_inner(body, true, false);
    if let Some(count) = merchant_explicit_image_reference_count(body) {
        features.image_ref_count = Some(count);
        features.has_image_ref = count > 0;
    }
    features
}

fn extract_features_inner(body: &Value, is_response: bool, allow_ambiguous_image_count: bool) -> ExtractedFeatures {
    let mut has_video = false;
    let mut has_audio = false;

    // service_tier：根 / parameters；腾讯云 OffPeak=Enabled → flex；Vidu off_peak=true → flex
    let service_tier = body
        .get("service_tier")
        .or_else(|| body.get("parameters").and_then(|p| p.get("service_tier")))
        .and_then(|v| v.as_str().map(|s| s.trim().to_ascii_lowercase()))
        .or_else(|| {
            body.get("OutputConfig")
                .and_then(|oc| oc.get("OffPeak"))
                .and_then(|v| v.as_str())
                .filter(|s| s.eq_ignore_ascii_case("Enabled"))
                .map(|_| "flex".to_string())
        })
        .or_else(|| {
            let is_off_peak = body.get("off_peak").is_some_and(|v| {
                v.as_bool() == Some(true) || v.as_str() == Some("true")
            });
            is_off_peak.then(|| "flex".to_string())
        });

    has_audio |= body
        .get("modalities")
        .and_then(|m| m.as_array())
        .is_some_and(|mods| mods.iter().any(|m| m.as_str() == Some("audio")));
    let gen_audio = body
        .get("generate_audio")
        .or_else(|| body.get("generateAudio"));
    has_audio |= gen_audio.and_then(|v| v.as_bool()) == Some(true);

    // 响应体里的 video_url/videos/audio_url/images 等属生成产物而非输入参考媒体，仅在请求侧提取；
    // 响应侧的参考图/视频仍由下方 usage.input_images / usage.input_video_duration 等权威字段提取。
    let mut extracted_image_count = 0i32;
    if !is_response {
        if let Some(msgs) = body.get("messages").and_then(|m| m.as_array()) {
            for msg in msgs {
                scan_typed_content(
                    msg.get("content"),
                    true,
                    true,
                    &mut has_video,
                    &mut has_audio,
                );
                if has_video && has_audio {
                    break;
                }
            }
        }
        has_video |= nonempty_array_field(body, "videos")
            || nonempty_array_field(body, "video_urls")
            || nonempty_array_field(body, "reference_video_urls")
            || nonempty_str_field(body, "video_url")
            || body.get("input").is_some_and(|inp| {
                nonempty_str_field(inp, "video_url")
                    || nonempty_array_field(inp, "videos")
                    || nonempty_array_field(inp, "video_urls")
            });
        has_audio |= nonempty_array_field(body, "audios")
            || nonempty_array_field(body, "audio_urls")
            || nonempty_array_field(body, "reference_audio_urls")
            || nonempty_array_field(body, "sounds")
            || nonempty_str_field(body, "audio_url");

        let (content_video, content_images) = body
            .get("content")
            .or_else(|| body.get("contents"))
            .or_else(|| body.get("input"))
            .or_else(|| body.get("parts"))
            .and_then(|v| v.as_array().or_else(|| v.get("media").and_then(|m| m.as_array())))
            .map(|a| scan_content_references(a))
            .unwrap_or((false, 0));
        has_video |= content_video;

        for k in ["content", "parts"] {
            scan_typed_content(body.get(k), true, true, &mut has_video, &mut has_audio);
        }
        // Responses / 方舟 response：input[].content 仅检 audio（保持原语义）
        if let Some(input_arr) = body.get("input").and_then(|i| i.as_array()) {
            for item in input_arr {
                scan_typed_content(
                    item.get("content"),
                    false,
                    true,
                    &mut has_video,
                    &mut has_audio,
                );
                if has_audio {
                    break;
                }
            }
        }
        // DashScope input.media：补充扫描 reference_audio
        scan_typed_content(
            body.pointer("/input/media"),
            false,
            true,
            &mut has_video,
            &mut has_audio,
        );

        let (tencent_refs, tencent_video) = {
            let mut refs = 0i32;
            let mut vid = false;
            if let Some(arr) = body.get("FileInfos").and_then(|v| v.as_array()) {
                for item in arr {
                    let usage = item.get("Usage").and_then(|u| u.as_str()).unwrap_or("");
                    let cat = item.get("Category").and_then(|c| c.as_str()).unwrap_or("");
                    if cat.eq_ignore_ascii_case("Video") {
                        if usage.eq_ignore_ascii_case("Reference") {
                            vid = true;
                        }
                    } else if !cat.eq_ignore_ascii_case("Audio")
                        && (usage.eq_ignore_ascii_case("FirstFrame")
                            || usage.eq_ignore_ascii_case("LastFrame")
                            || usage.eq_ignore_ascii_case("Reference"))
                    {
                        refs += 1;
                    }
                }
            }
            (refs, vid)
        };
        has_video |= tencent_video;

        // 统一通过 collect_media_values 提取顶层输入图片列表（按全系统统一优先级短路 First-Hit-Wins：image => image_urls => image_url => images）
        const CANDIDATE_IMAGE_FIELDS: &[&str] = &[
            "image",
            "image_urls",
            "image_url",
            "images",
            "image[]",
            "image_list",
            "subject_image_list",
            "reference_image_urls",
            "image_reference",
        ];
        let media_images = crate::relay::forward::collect_media_values(body, CANDIDATE_IMAGE_FIELDS);
        extracted_image_count = media_images.len() as i32;

        // 顶层均无匹配时，依次回退到多模态上下文 content 与腾讯云 FileInfos
        if extracted_image_count == 0 {
            if content_images > 0 {
                extracted_image_count = content_images;
            } else if tencent_refs > 0 {
                extracted_image_count = tencent_refs;
            }
        }
    }

    let mut video_ref_seconds = None;

    // duration：嵌套官方路径（parameters、OutputConfig、settings、task）优先于顶层 duration；
    // 响应侧补充 MAGI-2 原生官方 `/output/duration`（仅信任响应防客户端伪造）
    let mut duration_seconds = [
        body.pointer("/parameters/duration"),
        body.pointer("/OutputConfig/Duration"),
        body.pointer("/settings/duration"),
        body.pointer("/task/duration"),
        body.get("duration"),
        if is_response { body.pointer("/output/duration") } else { None },
    ]
    .into_iter()
    .flatten()
    .find_map(|v| {
        parse_json_f64(v).filter(|&d| d > 0.0 || (!is_response && (d - (-1.0)).abs() < 1e-6))
    })
    .or_else(|| extract_prompt_duration(body));

    let prompt_extend = body
        .get("prompt_extend")
        .or_else(|| body.pointer("/parameters/prompt_extend"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let layer_decomposition =
        body.get("layer_decomposition").and_then(|v| v.as_bool()) == Some(true);

    // generate_audio（OpenAI 兼容 / Ark）或 generateAudio（MAGI-2 原生）优先于 settings.audio（可灵 3.0 规范，native→on）
    let sound = if let Some(ga) = gen_audio {
        let enabled = ga.as_bool().unwrap_or(false) || ga.as_str() == Some("true");
        Some(on_off(enabled))
    } else {
        body.pointer("/settings/audio")
            .and_then(|v| v.as_str())
            .map(|a| {
                let a = a.to_ascii_lowercase();
                on_off(!(a == "off" || a == "false"))
            })
    };


    let mut has_image_ref = extracted_image_count > 0;
    let mut image_ref_count = (extracted_image_count > 0).then_some(extracted_image_count);

    // usage / task.usage / tencent Output.Usage 覆盖时长、输入图数（仅信任上游响应体，防止客户端请求体伪造 usage/input_images 逃逸计费）
    let mut input_images = None;
    let usage_candidate = if is_response {
        body.pointer("/data/0/usage")
            .filter(|u| u.get("input_duration").is_some() || u.get("output_duration").is_some())
            .or_else(|| body.get("usage"))
            .or_else(|| body.pointer("/result/usage"))
            .or_else(|| body.get("task").and_then(|t| t.get("usage")))
            .or_else(|| body.pointer("/data/usage"))
            .or_else(|| body.pointer("/data/0/usage"))
            .or_else(|| tencent_output_usage(body))
    } else {
        None
    };
    if let Some(usage) = usage_candidate {
        if let Some(in_sec) = usage
            .get("input_video_duration")
            .or_else(|| usage.get("input_seconds"))
            .or_else(|| usage.get("InputSeconds"))
            .or_else(|| usage.get("input_duration"))
            .and_then(parse_json_f64)
            .filter(|&d| d > 0.0)
        {
            video_ref_seconds = Some(in_sec);
        }
        // 输出生成视频时长：
        // 1. 优先提取明确的纯输出时长（阿里 output_video_duration / MiniMax output_seconds / 腾讯 OutputSeconds）
        // 2. 次选通用时长或总时长（duration / video_duration / total_seconds / TotalSeconds）：
        //    若已识别输入时长且总时长大于等于输入时长，扣除输入时长得出纯输出时长，避免将总时长误当成纯输出时长
        let explicit_out = usage
            .get("output_video_duration")
            .or_else(|| usage.get("output_seconds"))
            .or_else(|| usage.get("OutputSeconds"))
            .or_else(|| usage.get("output_duration"))
            .and_then(parse_json_f64)
            .filter(|&d| d > 0.0);

        if let Some(out_sec) = explicit_out {
            duration_seconds = Some(out_sec);
        } else if let Some(total_dur) = usage
            .get("duration")
            .or_else(|| usage.get("video_duration"))
            .or_else(|| usage.get("total_seconds"))
            .or_else(|| usage.get("TotalSeconds"))
            .and_then(parse_json_f64)
            .filter(|&d| d > 0.0)
        {
            let in_dur = video_ref_seconds.unwrap_or(0.0);
            let net_out = if in_dur > 0.0 && total_dur >= in_dur {
                total_dur - in_dur
            } else {
                total_dur
            };
            if net_out > 0.0 {
                duration_seconds = Some(net_out);
            }
        }
        if let Some(ii) = usage
            .get("input_images")
            .or_else(|| usage.get("input_image_count"))
            .or_else(|| usage.get("InputImageCount"))
            .or_else(|| allow_ambiguous_image_count.then(|| usage.get("image_count")).flatten())
            .and_then(|v| v.as_i64())
            .filter(|&c| c > 0)
        {
            input_images = Some(ii as i32);
        }
    }
    if is_response && video_ref_seconds.is_none() {
        video_ref_seconds = body
            .get("reference_video_seconds")
            .and_then(parse_json_f64)
            .filter(|&d| d > 0.0);
    }
    if input_images.is_none() {
        input_images = body
            .get("input_images")
            .or_else(|| body.get("input_image_count"))
            .or_else(|| body.get("parameters").and_then(|p| p.get("input_images")))
            .and_then(|v| v.as_i64())
            .filter(|&ii| ii > 0)
            .map(|ii| ii as i32);
    }

    // 即梦等：frames → 时长
    if duration_seconds.is_none() {
        if let Some(frames) = body
            .get("frames")
            .and_then(|f| f.as_f64().or_else(|| f.as_i64().map(|i| i as f64)))
        {
            if frames > 0.0 {
                duration_seconds = Some(if (frames - 121.0).abs() < 1e-3 {
                    5.0
                } else if (frames - 241.0).abs() < 1e-3 {
                    10.0
                } else {
                    (frames - 1.0) / 24.0
                });
            }
        }
    }

    let output_image_sizes = if is_response {
        extract_response_image_sizes(body)
    } else {
        Vec::new()
    };
    let size = body
        .get("size")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .or_else(|| output_image_sizes.iter().find(|s| !s.is_empty()).cloned())
        .or_else(|| extract_response_image_size(body));
    let quality = body
        .get("quality")
        .or_else(|| body.pointer("/parameters/quality"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_lowercase());
    let text_characters = body
        .get("input")
        .or_else(|| body.pointer("/req_params/text"))
        .or_else(|| body.pointer("/request/text"))
        .and_then(|v| v.as_str())
        .map(|s| s.chars().count().min(i32::MAX as usize) as i32);
    let image_count = body
        .get("n")
        .or_else(|| body.pointer("/OutputConfig/OutputImageCount"))
        .and_then(|v| v.as_i64())
        .map(|v| v.clamp(1, 100) as i32);
    let fps = extract_request_fps(body).or_else(|| {
        usage_candidate
            .and_then(|u| u.get("video_fps").or_else(|| u.get("fps")))
            .and_then(parse_json_f64)
    });
    let version = body
        .get("version")
        .and_then(|v| v.as_str())
        .map(|s| s.to_lowercase());
    let tool_version = if is_response {
        None
    } else {
        body.get("tool_version")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
    };

    let resolution = extract_explicit_resolution(body)
        .or_else(|| size.as_deref().and_then(parse_pixel_resolution))
        .or_else(|| {
            if !is_response {
                return None;
            }
            let s = normalize_resolution_label(&json_res_string(body.pointer("/output/resolution")?)?);
            (!s.is_empty()).then_some(s)
        });
    if let Some(ii) = input_images.filter(|&c| c > 0) {
        image_ref_count = Some(image_ref_count.unwrap_or(0).max(ii));
        has_image_ref = true;
    }

    // 嗅探上下文缓存时长 TTL（兼容根级 prompt_cache_options.ttl / cache_control.ttl 及 system/messages/tools 块级 cache_control.ttl）
    let cache_ttl = extract_request_cache_ttl(body);
    let hdr = !is_response && extract_is_hdr(body);

    ExtractedFeatures {
        has_video,
        has_audio,
        has_image_ref,
        duration_seconds,
        resolution,
        image_count,
        service_tier,
        prompt_extend,
        hdr,
        layer_decomposition,
        sound,
        image_ref_count,
        size,
        output_image_sizes,
        quality,
        text_characters,
        audio_task: None,
        fps,
        version,
        tool_version,
        web_search: None,
        time_multiplier: None,
        locked_site_discount: None,
        locked_global_discount: None,
        locked_resolution_discounts: None,
        locked_merchant: None,
        merchant_settlement_price: None,
        discount_at: None,
        video_ref_seconds,
        audio_ref_seconds: None,
        fal_reference_tokens: None,
        cache_ttl,
        real_cached: None,
        real_usage: None,
    }
}

impl ExtractedFeatures {
    /// 路由模型映射场景键：含参考视频 -> "video"，含参考图/首尾帧 -> "image"，纯文本 -> "text"
    #[inline]
    pub fn mapping_scene(&self) -> &'static str {
        if self.has_video {
            "video"
        } else if self.has_image_ref {
            "image"
        } else {
            "text"
        }
    }

    /// 在线同步/流式链路清除客户端请求自报的 flex/闲时标记，仅信任上游响应显式回传的真实离线标识
    pub fn clear_unverified_flex(&mut self) {
        if self.service_tier.as_deref() == Some("flex") {
            self.service_tier = None;
        }
    }

    /// 严谨合并另外一个特征结构体中的字段（用于出参特征与入参特征融合，保障计费一致性）
    pub fn merge(&mut self, other: ExtractedFeatures) {
        if let Some(d) = other.duration_seconds {
            if d > 0.0 || self.duration_seconds.is_none_or(|cur| cur <= 0.0) {
                self.duration_seconds = Some(d);
            }
        }
        set_opt_if_none(&mut self.resolution, other.resolution);
        set_opt_if_none(&mut self.fps, other.fps);
        set_opt_if_none(&mut self.sound, other.sound);
        set_opt_if_none(&mut self.version, other.version);
        set_opt_if_none(&mut self.tool_version, other.tool_version);
        set_opt_if_none(&mut self.cache_ttl, other.cache_ttl);
        if let Some(st) = other.service_tier.filter(|s| !s.is_empty() && s != "auto") {
            self.service_tier = Some(st);
        }
        self.has_video |= other.has_video;
        self.has_audio |= other.has_audio;
        self.has_image_ref |= other.has_image_ref;
        self.prompt_extend |= other.prompt_extend;
        self.hdr |= other.hdr;
        self.layer_decomposition |= other.layer_decomposition;
        overwrite_if_some(&mut self.web_search, other.web_search);
        overwrite_if_some(&mut self.image_ref_count, other.image_ref_count);
        if let Some(res) = other
            .size
            .as_deref()
            .filter(|s| !s.ends_with(['k', 'K']))
            .and_then(parse_pixel_resolution)
        {
            self.resolution = Some(res);
        }
        overwrite_if_some(&mut self.size, other.size);
        if !other.output_image_sizes.is_empty() {
            self.output_image_sizes = other.output_image_sizes;
        }
        overwrite_if_some(&mut self.image_count, other.image_count);
        // 峰谷快照：已锁定的值不被后续 merge 冲掉
        set_opt_if_none(&mut self.time_multiplier, other.time_multiplier);
        set_opt_if_none(&mut self.locked_site_discount, other.locked_site_discount);
        set_opt_if_none(
            &mut self.locked_global_discount,
            other.locked_global_discount,
        );
        set_opt_if_none(
            &mut self.locked_resolution_discounts,
            other.locked_resolution_discounts,
        );
        set_opt_if_none(&mut self.locked_merchant, other.locked_merchant);
        set_opt_if_none(&mut self.merchant_settlement_price, other.merchant_settlement_price);
        overwrite_if_some(&mut self.video_ref_seconds, other.video_ref_seconds);
        overwrite_if_some(&mut self.audio_ref_seconds, other.audio_ref_seconds);
    }

    /// 轮询结算：叠加终态响应特征，并应用厂商覆盖（顺序与历史一致，不可打乱；返回是否由自适应 `-1` 触发了 5s 保底）
    pub fn merge_settlement_response(
        &mut self,
        resp_json: &Value,
        store_body: &str,
        category: &str,
        allow_default_duration: bool,
    ) -> bool {
        if !allow_default_duration {
            // Output-duration billing needs the provider's measurement.
            self.duration_seconds = None;
        }
        // 合并终态通用特征（如 input_images / size）；已有 resolution 不被覆盖
        self.merge(extract_response_features(resp_json));
        // 火山 MediaKit 终态 result（时长/分辨率/帧率）与厂商终态覆盖放在 merge 之后，确保不被冲掉
        if let Some(result) = resp_json.get("result") {
            if let Some(duration) = result
                .get("duration")
                .and_then(parse_json_f64)
                .filter(|&d| d > 0.0)
            {
                self.duration_seconds = Some(duration);
            }
            if let Some(res) = result.get("resolution").and_then(|v| v.as_str()) {
                self.resolution = Some(res.to_string());
            } else if let (Some(w), Some(h)) = (
                result.get("width").and_then(|v| v.as_i64()).filter(|&n| n > 0),
                result.get("height").and_then(|v| v.as_i64()).filter(|&n| n > 0),
            ) {
                self.resolution = Some(format!("{}x{}", w, h));
            }
        }
        if let Some(fps) = resp_json
            .pointer("/usage/video_fps")
            .or_else(|| resp_json.pointer("/usage/fps"))
            .or_else(|| resp_json.pointer("/result/fps"))
            .or_else(|| resp_json.pointer("/result/usage/video_fps"))
            .or_else(|| resp_json.pointer("/result/usage/fps"))
            .and_then(parse_json_f64)
            .filter(|&f| f > 0.0)
        {
            self.fps = Some(fps);
        }
        if let Some(d) = extract_kling_video_duration(resp_json) {
            self.duration_seconds = Some(d);
        }
        let (tc_dur, tc_res) = extract_tencent_vod_video_settlement(resp_json);
        if let Some(d) = tc_dur {
            self.duration_seconds = Some(d);
        }
        overwrite_if_some(&mut self.resolution, tc_res);
        // 阿里百炼终态权威输出分辨率（仅认官方大写 /usage/SR 整数如 480/720/1080）
        if let Some(sr) = resp_json
            .pointer("/usage/SR")
            .and_then(json_res_string)
            .map(|s| normalize_resolution_label(&s))
            .filter(|s| !s.is_empty())
        {
            self.resolution = Some(sr);
        }
        let mut adaptive_fallback = false;
        if allow_default_duration && (category.contains("视频") || category == "媒体工具")
            && self.duration_seconds.is_none_or(|d| d <= 0.0)
        {
            adaptive_fallback = self.duration_seconds.is_some_and(|d| d < 0.0);
            self.duration_seconds = Some(5.0);
        }
        if let Some(n) =
            count_images_from_value(resp_json).or_else(|| count_response_images(store_body))
        {
            self.image_count = Some(n);
        }
        adaptive_fallback
    }
}

/// 从接口响应中提取实际返回的图片数量。
/// 支持 OpenAI/火山方舟 `data` 数组、Google Gemini `candidates.content.parts` 中的图片，
/// 以及 SSE 流式缓冲后的文本（逐行解析 `data: {...}` 提取图片数组）。
/// 返回 None 表示响应中无法识别图片数组（非图片类接口）。
pub fn count_response_images(response: &str) -> Option<i32> {
    // 尝试整体 JSON 解析（非流式响应）
    if let Ok(v) = serde_json::from_str::<Value>(response) {
        if let Some(count) = count_images_from_value(&v) {
            return Some(count);
        }
    }

    // SSE 流式缓冲回落：逐行解析 data: {...} 中的图片数量
    let mut accumulated_from_arrays = 0i32;
    let mut usage_total: Option<i32> = None;

    for line in response.lines() {
        let Some(json_str) = sse_json_payload(line) else {
            continue;
        };

        if let Ok(v) = serde_json::from_str::<Value>(json_str) {
            // 优先官方总计（MiniMax metadata.success_count / 火山 usage.*）
            if let Some(c) = official_image_count(&v) {
                usage_total = Some(c);
            }

            // 累加数组中的实体数
            if let Some(count) = count_images_from_arrays(&v) {
                accumulated_from_arrays += count;
            }
        }
    }

    // 如果流式数据中包含 usage 统计总数，则优先使用该总数（通常流的最后一条包含准确总计）
    if usage_total.is_some() {
        return usage_total;
    }

    if accumulated_from_arrays > 0 {
        Some(accumulated_from_arrays)
    } else {
        None
    }
}

/// 从单个 JSON Value 中提取图片数量（兼容顶层 JSON 数组流 `[{...}]`）
pub fn count_images_from_value(v: &Value) -> Option<i32> {
    if let Some(arr) = v.as_array() {
        let sum: i32 = arr.iter().filter_map(count_images_from_value).sum();
        return (sum > 0).then_some(sum);
    }
    // 标准 data 数组响应优先以有效媒体（url / b64_json / image）计数，自动过滤因审核拦截未输出的图片项
    if let Some(data) = v.get("data").and_then(Value::as_array).filter(|a| !a.is_empty()) {
        let media_n: i32 = data.iter().map(item_media_count).sum();
        if media_n > 0 {
            return Some(media_n);
        }
        if data.iter().any(|item| item.get("error").is_some()) {
            return Some(0);
        }
    }
    // 官方计数字段优先（MiniMax metadata.success_count / 火山 usage.*）
    if let Some(c) = official_image_count(v) {
        return Some(c);
    }
    count_images_from_arrays(v)
}

#[inline]
fn count_url_val(url: &Value) -> i32 {
    if let Some(arr) = url.as_array() {
        arr.iter()
            .filter(|u| u.as_str().is_some_and(|s| !s.is_empty()))
            .count() as i32
    } else if url.as_str().is_some_and(|s| !s.is_empty()) {
        1
    } else {
        0
    }
}

#[inline]
fn item_media_count(item: &Value) -> i32 {
    let from_url = item.get("url").map(count_url_val).unwrap_or(0);
    if from_url > 0 {
        from_url
    } else if nonempty_str_field(item, "b64_json") || nonempty_str_field(item, "image") {
        1
    } else {
        0
    }
}

/// 解析 JSON 中的非负计数值（兼容整数与数字字符串，如 MiniMax 示例 `"3"`）
#[inline]
fn json_nonneg_count(v: &Value) -> Option<i32> {
    v.as_i64()
        .or_else(|| v.as_u64().map(|n| n as i64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        .filter(|&n| n >= 0)
        .map(|n| n as i32)
}

/// 上游官方成功张数：MiniMax `metadata.success_count` → usage.generated_images / output_image_count / image_count
fn official_image_count(v: &Value) -> Option<i32> {
    v.pointer("/metadata/success_count")
        .and_then(json_nonneg_count)
        .or_else(|| {
            let usage = v.get("usage")?;
            usage
                .get("generated_images")
                .or_else(|| usage.get("output_image_count"))
                .or_else(|| usage.get("image_count"))
                .and_then(json_nonneg_count)
        })
}

/// 内部辅助函数：深度遍历各种嵌套的 data/results 数组结构提取数量
fn count_images_from_arrays(v: &Value) -> Option<i32> {
    let mut total_count = 0i32;

    #[inline]
    fn has_media(item: &Value) -> bool {
        nonempty_str_field(item, "b64_json")
            || nonempty_str_field(item, "image")
            || nonempty_str_field(item, "url")
    }

    // 1. OpenAI / 火山方舟: { "data": [{"url"|"b64_json"|"image": "..."}, ...] }
    if let Some(data) = v.get("data").and_then(|d| d.as_array()) {
        for item in data {
            total_count += item_media_count(item);
        }
    }

    // 2. 异步终态: data.result.images / data.task_result.images / result.images / images
    if total_count == 0 {
        let images_node = v
            .pointer("/data/result/images")
            .or_else(|| v.pointer("/data/task_result/images"))
            .or_else(|| v.pointer("/result/images"))
            .or_else(|| v.pointer("/task_result/images"))
            .or_else(|| v.get("images"));
        if let Some(images) = images_node.and_then(|i| i.as_array()) {
            for img in images {
                total_count += item_media_count(img);
            }
        }
    }

    // 2b. 火山 MediaKit 同步图像: { "result": { "image_url": "..." } }
    // image.rs 同步闸口用本函数，不能只靠 find_urls 认这个字段
    if total_count == 0
        && v.pointer("/result/image_url")
            .and_then(|u| u.as_str())
            .is_some_and(|s| !s.is_empty())
    {
        total_count = 1;
    }

    // 3. Google Gemini: candidates[].content.parts[]
    if total_count == 0 {
        if let Some(candidates) = v.get("candidates").and_then(|c| c.as_array()) {
            for candidate in candidates {
                if let Some(parts) = candidate
                    .get("content")
                    .and_then(|c| c.get("parts"))
                    .and_then(|p| p.as_array())
                {
                    for part in parts {
                        if part.get("inline_data").is_some() || part.get("inlineData").is_some() {
                            total_count += 1;
                        } else if let Some(text) = part.get("text").and_then(|t| t.as_str()) {
                            if text.contains("](data:") {
                                total_count += text.matches("](data:").count() as i32;
                            } else if text.contains("http://") || text.contains("https://") {
                                for word in text.split_whitespace() {
                                    if word.starts_with("http://") || word.starts_with("https://") {
                                        total_count += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 3b. Google Gemini Interactions: 非流式 steps[].content[] 与流式 step.delta (delta)
    if total_count == 0 {
        let is_interaction_image = |item: &Value| {
            item.get("type")
                .and_then(|t| t.as_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("image"))
                && (nonempty_str_field(item, "data") || nonempty_str_field(item, "uri"))
        };
        if let Some(steps) = v.get("steps").and_then(|s| s.as_array()) {
            total_count += steps
                .iter()
                .filter_map(|s| s.get("content").and_then(|c| c.as_array()))
                .flatten()
                .filter(|item| is_interaction_image(item))
                .count() as i32;
        } else if v.get("delta").is_some_and(is_interaction_image) {
            total_count += 1;
        }
    }

    // 4. DashScope: output.results[]（须含有效媒体字段）
    if total_count == 0 {
        if let Some(results) = v.pointer("/output/results").and_then(|r| r.as_array()) {
            total_count = results.iter().filter(|item| has_media(item)).count() as i32;
        }
    }

    // 4b. DashScope multimodal: output.choices[].message.content[].image
    if total_count == 0 {
        if let Some(choices) = v.pointer("/output/choices").and_then(|c| c.as_array()) {
            for choice in choices {
                if let Some(parts) = choice
                    .pointer("/message/content")
                    .and_then(|c| c.as_array())
                {
                    total_count += parts
                        .iter()
                        .filter(|p| nonempty_str_field(p, "image"))
                        .count() as i32;
                }
            }
        }
    }

    // 5. 即梦 / MiniMax: data.image_urls[] / data.binary_data_base64[] / data.image_base64[]
    if total_count == 0 {
        for path in [
            "/data/image_urls",
            "/data/binary_data_base64",
            "/data/image_base64",
        ] {
            if let Some(arr) = v.pointer(path).and_then(|a| a.as_array()) {
                let n = arr
                    .iter()
                    .filter(|item| item.as_str().is_some_and(|s| !s.is_empty()))
                    .count() as i32;
                if n > 0 {
                    total_count = n;
                    break;
                }
            }
        }
    }

    // 6. 腾讯云 TokenHub 混元生图 3.5: choices[].delta.image.url
    if total_count == 0 {
        if let Some(choices) = v.get("choices").and_then(|c| c.as_array()) {
            for choice in choices {
                if choice
                    .pointer("/delta/image/url")
                    .and_then(|u| u.as_str())
                    .is_some_and(|s| !s.is_empty())
                {
                    total_count += 1;
                }
            }
        }
    }

    (total_count > 0).then_some(total_count)
}

/// 可灵组图终态张数。只认 `series_images`，不改变直属图片数组解析。
#[cfg(feature = "commercial_plugins")]
pub(crate) fn kling_series_result_count(value: &Value) -> Option<i32> {
    let items = value.pointer("/data/task_result/series_images").or_else(|| value.pointer("/task_result/series_images")).and_then(|value| value.as_array())?;
    let count = items.iter().filter(|item| {
        item.as_str().is_some_and(|text| !text.trim().is_empty())
            || item.get("url").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty())
            || item.get("image").and_then(|value| value.as_str()).is_some_and(|text| !text.trim().is_empty())
    }).fold(0i32, |count, _| count.saturating_add(1));
    (count > 0).then_some(count)
}

/// 商户 Gemini 候选结果里，标明 `image/` 且没有内联数据的文件图。不改直属出图计数。
#[cfg(feature = "commercial_plugins")]
fn file_data_image_extra(value: &Value) -> i32 {
    let mut extra = 0i32;
    let Some(candidates) = value.get("candidates").and_then(|item| item.as_array()) else { return 0 };
    for candidate in candidates {
        let Some(parts) = candidate.pointer("/content/parts").and_then(|item| item.as_array()) else { continue };
        for part in parts {
            if part.get("inline_data").is_some() || part.get("inlineData").is_some() { continue; }
            let Some(file) = part.get("file_data").or_else(|| part.get("fileData")) else { continue };
            let mime = file.get("mime_type").or_else(|| file.get("mimeType")).and_then(|item| item.as_str()).unwrap_or("");
            let present = file.get("file_uri").or_else(|| file.get("fileUri")).and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty())
                || file.get("data").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty());
            if present && mime.to_ascii_lowercase().starts_with("image/") {
                extra = extra.saturating_add(1);
            }
        }
    }
    extra
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_file_data_output_images(value: &Value) -> Option<i32> {
    let extra = file_data_image_extra(value);
    let total = count_images_from_value(value).unwrap_or(0).saturating_add(extra);
    (extra > 0 && total > 0).then_some(total)
}

/// 图片流把带文件地址的图片跨帧去重合并；没有地址的仍取单帧最大数量，避免重复帧被累加。
#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_response_file_image_extra(response: &str) -> i32 {
    if let Ok(value) = serde_json::from_str::<Value>(response) {
        return file_data_image_extra(&value);
    }
    let mut uris = Vec::<String>::new();
    let mut max_data_only = 0i32;
    let mut max_parts = 0i32;
    for line in response.lines() {
        let Some(json_str) = sse_json_payload(line) else { continue };
        let Ok(value) = serde_json::from_str::<Value>(json_str) else { continue };
        max_parts = max_parts.max(file_data_image_extra(&value));
        max_data_only = max_data_only.max(file_data_images_without_uri(&value, &mut uris));
    }
    let unique = i32::try_from(uris.len()).unwrap_or(i32::MAX).saturating_add(max_data_only);
    max_parts.max(unique)
}

#[cfg(feature = "commercial_plugins")]
fn file_data_images_without_uri(value: &Value, uris: &mut Vec<String>) -> i32 {
    let mut data_only = 0i32;
    let Some(candidates) = value.get("candidates").and_then(|item| item.as_array()) else { return 0 };
    for candidate in candidates {
        let Some(parts) = candidate.pointer("/content/parts").and_then(|item| item.as_array()) else { continue };
        for part in parts {
            if part.get("inline_data").is_some() || part.get("inlineData").is_some() { continue; }
            let Some(file) = part.get("file_data").or_else(|| part.get("fileData")) else { continue };
            let mime = file.get("mime_type").or_else(|| file.get("mimeType")).and_then(|item| item.as_str()).unwrap_or("");
            if !mime.to_ascii_lowercase().starts_with("image/") { continue; }
            if let Some(uri) = file.get("file_uri").or_else(|| file.get("fileUri")).and_then(|item| item.as_str()).map(str::trim).filter(|text| !text.is_empty()) {
                if !uris.iter().any(|item| item == uri) { uris.push(uri.to_string()); }
            } else if file.get("data").and_then(|item| item.as_str()).is_some_and(|text| !text.is_empty()) {
                data_only = data_only.saturating_add(1);
            }
        }
    }
    data_only
}

#[derive(Debug, Clone, Default)]
pub struct UsageTokens {
    pub prompt: i32,
    pub completion: i32,
    pub total: i32,
    /// 上游是否显式返回了 total_tokens（parse_usage 回填的不算；供 is_openai_format 判定）
    pub has_total_tokens: bool,
    /// 缓存命中 Token（OpenAI：prompt 子集；Anthropic：独立于 input_tokens）
    pub cached: i32,
    /// 缓存写入 Token（OpenAI GPT-5.6+；Chat: prompt_tokens_details / Responses: input_tokens_details）
    pub cache_write: i32,
    /// 30m 缓存写入 Token（OpenAI cache_write_tokens_details.ttl_30m_tokens）
    pub cache_write_30m: i32,
    /// 12h 缓存写入 Token（OpenAI cache_write_tokens_details.ttl_12h_tokens）
    pub cache_write_12h: i32,
    /// Claude 缓存创建 Token 数量（5m+1h 合并，不属于 prompt 子集）
    pub cache_creation: i32,
    /// Claude 1小时长效缓存创建 Token 数量（如 APImart 拆分返回的 1h 缓存写入）
    pub cache_creation_1h: i32,
    /// 音频输入 Token 数量（属于 prompt 的子集，用于豆包聊天分离计价）
    pub audio_tokens: i32,
    /// 音频缓存命中 Token 数量（属于 cached 的子集）
    pub audio_cached_tokens: i32,
    /// 图片输入 Token 数量（用于多模态 tokens 分类计价）
    pub image_tokens: i32,
    /// 图片输出 Token 数量（用于多模态/生图模型输出图片分类计价）
    pub output_image_tokens: i32,
    /// 思考/推理 Token 数量（OpenAI completion_tokens_details / Gemini thoughtsTokenCount）
    pub reasoning_tokens: i32,
    /// 联网搜索次数
    pub web_search: i32,
    /// 响应实际生效的服务档位（如 priority / flex / default）
    pub service_tier: Option<String>,
}

impl UsageTokens {
    /// 供日志记录与用量报表展示的“总输入上下文”（包含缓存）
    /// - Claude 等独立缓存语义（上游未回显式 total_tokens 且有缓存读写）：返回 input + cache_read + cache_creation
    /// - OpenAI / DeepSeek 等原生包含缓存语义：直接返回 prompt
    #[inline]
    pub fn context_input_tokens(&self) -> i32 {
        if !self.has_total_tokens && (self.cached > 0 || self.cache_creation > 0) {
            self.prompt
                .saturating_add(self.cached)
                .saturating_add(self.cache_creation)
        } else {
            self.prompt
        }
    }

    /// 转换为标准 OpenAI `usage` 对象（同步 `chat.rs`、流式 `stream.rs` 与 `response_formatter.rs` 共用，
    /// 保留模态/缓存/写缓/思考/联网搜索细节，确保下游（含本系统级联）100% 无损还原计费）
    pub fn to_openai_usage(&self, is_anthropic: bool, response: &str) -> Value {
        let total_input = self.context_input_tokens();
        let mut usage = json!({
            "prompt_tokens": if is_anthropic { self.prompt } else { total_input },
            "completion_tokens": self.completion,
            "total_tokens": total_input + self.completion,
        });
        let mut prompt_details = serde_json::Map::new();
        if is_anthropic && (self.cached > 0 || self.cache_creation > 0) {
            prompt_details.insert("cached_tokens".to_string(), json!(self.cached));
            prompt_details.insert("cache_creation_tokens".to_string(), json!(self.cache_creation));
        } else if self.cached > 0 {
            prompt_details.insert("cached_tokens".to_string(), json!(self.cached));
        }
        if !is_anthropic && self.cache_write > 0 {
            prompt_details.insert("cache_write_tokens".to_string(), json!(self.cache_write));
        }
        if self.audio_tokens > 0 {
            prompt_details.insert("audio_tokens".to_string(), json!(self.audio_tokens));
        }
        if self.audio_cached_tokens > 0 {
            prompt_details.insert("audio_cached_tokens".to_string(), json!(self.audio_cached_tokens));
        }
        if self.image_tokens > 0 {
            prompt_details.insert("image_tokens".to_string(), json!(self.image_tokens));
            usage["image_tokens"] = json!(self.image_tokens);
        }
        if !prompt_details.is_empty() {
            usage["prompt_tokens_details"] = Value::Object(prompt_details);
        }

        let mut comp_details = serde_json::Map::new();
        if self.reasoning_tokens > 0 {
            comp_details.insert("reasoning_tokens".to_string(), json!(self.reasoning_tokens));
        }
        if self.output_image_tokens > 0 {
            comp_details.insert("image_tokens".to_string(), json!(self.output_image_tokens));
            usage["output_image_tokens"] = json!(self.output_image_tokens);
        }
        if !comp_details.is_empty() {
            usage["completion_tokens_details"] = Value::Object(comp_details);
        }

        if !is_anthropic && self.web_search > 0 {
            usage["tool_usage"] = json!({
                "web_search": { "num_requests": self.web_search }
            });
        }
        if is_anthropic && ["cache_creation", "speed", "server_tool_use"].iter().any(|k| response.contains(k)) {
            for s in std::iter::once(response).chain(response.lines().filter_map(sse_usage_payload)) {
                let Ok(v) = serde_json::from_str::<Value>(s) else { continue };
                for u in [v.get("usage"), v.pointer("/message/usage")].into_iter().flatten() {
                    for k in ["cache_creation", "speed", "server_tool_use"] {
                        if let Some(val) = u.get(k).filter(|v| !v.is_null()) {
                            usage[k] = val.clone();
                        }
                    }
                }
                if s.len() == response.len() {
                    break;
                }
            }
        }
        usage
    }
}

/// Chat Completions 与 Responses 的 input/prompt details 双路径取较大值
fn max_usage_detail_i32(usage: &Value, key: &str) -> i32 {
    let from = |obj: &str| {
        usage
            .get(obj)
            .and_then(|d| d.get(key))
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32
    };
    from("prompt_tokens_details").max(from("input_tokens_details"))
}

/// Chat Completions 与 Responses 的 output/completion details 双路径取较大值
fn max_completion_detail_i32(usage: &Value, key: &str) -> i32 {
    let from = |obj: &str| {
        usage
            .get(obj)
            .and_then(|d| d.get(key))
            .and_then(|v| v.as_i64())
            .unwrap_or(0) as i32
    };
    from("completion_tokens_details").max(from("output_tokens_details"))
}

#[inline]
fn assign_max(dst: &mut i32, v: i32) {
    if v > *dst {
        *dst = v;
    }
}

/// 记录上游显式 total（回填不算）；供计费 is_openai_format 判定
#[inline]
fn assign_upstream_total(u: &mut UsageTokens, total: i32) {
    if total > 0 {
        assign_max(&mut u.total, total);
        u.has_total_tokens = true;
    }
}

/// 将 usage 中需持久到 billing_features 的附加项写回（流式/非流式共用）
pub fn enrich_features_from_usage(features: &mut ExtractedFeatures, usage: &UsageTokens) {
    if usage.web_search > 0 {
        features.web_search = Some(usage.web_search);
    }
    if let Some(st) = usage.service_tier.as_deref() {
        features.service_tier = Some(st.to_string());
    }
}

/// 统一构建计费特征（落库与计费同源）。
/// - `billed`：调用方已用于 `calculate_relay_cost` 的特征 → 直接复用，保证库表与扣费一致
/// - 未传：从请求/上游/响应抽取，并补响应真实张数与 usage 附加项
pub fn build_billing_features(
    request: Option<&str>,
    upstream: Option<&str>,
    response: Option<&str>,
    billed: Option<ExtractedFeatures>,
    time_multiplier: Option<f64>,
) -> ExtractedFeatures {
    let mut feat = match billed {
        Some(b) => b,
        None => features_from_exchange(request, upstream, response),
    };
    set_opt_if_none(&mut feat.time_multiplier, time_multiplier);
    feat
}

/// 复用已提取的请求特征合并上游转换体与响应特征（消除路由映射与计费阶段对请求 body 的重复扫描）
pub fn features_from_pre_extracted(
    mut f: ExtractedFeatures,
    upstream: Option<&Value>,
    response: Option<&str>,
) -> ExtractedFeatures {
    if let Some(v) = upstream {
        f.clear_unverified_flex();
        f.merge(extract_request_features(v));
    }
    if let Some(resp) = response {
        let _ = enrich_features_from_response(&mut f, resp);
    }
    f
}

/// 已解析 JSON 的请求体场景（同步图片等）：与落库同一套抽取
pub fn features_from_values(
    request: Option<&Value>,
    upstream: Option<&Value>,
    response: Option<&str>,
) -> ExtractedFeatures {
    let f = request.map(extract_request_features).unwrap_or_default();
    features_from_pre_extracted(f, upstream, response)
}

/// 响应侧特征（用量与真实出图张数）并入 `f` 并返回解析出的 `UsageTokens`（避免同步/流式结算二次 `parse_usage`）
pub fn enrich_features_from_response(f: &mut ExtractedFeatures, resp: &str) -> UsageTokens {
    if let Ok(v) = serde_json::from_str::<Value>(resp) {
        // 快速路径：标准单对象 JSON，单次解析共享使用（减少 66%~75% JSON 反序列化开销）
        f.merge(extract_response_features(&v));
        let mut u = UsageTokens::default();
        parse_usage_from_value(&mut u, &v);
        finalize_usage_total(&mut u);
        enrich_features_from_usage(f, &u);
        if let Some(n) = count_images_from_value(&v) {
            f.image_count = Some(n);
        }
        u
    } else {
        // 回落路径：SSE 流式响应等逐行解析
        let u = parse_usage(resp);
        enrich_features_from_usage(f, &u);
        if let Some(n) = count_response_images(resp) {
            f.image_count = Some(n);
        }
        u
    }
}

/// 从请求/上游 body + 响应文本抽取特征（含响应真实图片张数）
pub fn features_from_exchange(
    request: Option<&str>,
    upstream: Option<&str>,
    response: Option<&str>,
) -> ExtractedFeatures {
    let req = request.and_then(|s| serde_json::from_str(s).ok());
    let up = upstream.and_then(|s| serde_json::from_str(s).ok());
    features_from_values(req.as_ref(), up.as_ref(), response)
}

/// 直接从 Google 原生 `usageMetadata` 提取并合并至 `UsageTokens`（SSE 逐帧零临时 JSON 分配）
/// - `toolUsePromptTokenCount` 按 Google 官方计费口径独立于 `promptTokenCount`，并入总输入 `prompt`
/// - `AUDIO` 模态按系统统一语义拆分非缓存音频（`audio_tokens`）与音频读缓（`audio_cached_tokens`）
fn apply_gemini_usage_metadata(u: &mut UsageTokens, meta: &Value) {
    let n = |k: &str| meta.get(k).and_then(Value::as_i64).unwrap_or(0);
    let prompt = n("promptTokenCount") + n("toolUsePromptTokenCount");
    let thoughts = n("thoughtsTokenCount").max(n("thoughtTokenCount"));
    let completion = n("candidatesTokenCount") + thoughts;

    let modality_sum = |field: &str, target: &str| -> i64 {
        meta.get(field)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter(|item| {
                        item.get("modality")
                            .and_then(Value::as_str)
                            .is_some_and(|m| m.eq_ignore_ascii_case(target))
                    })
                    .map(|item| item.get("tokenCount").and_then(Value::as_i64).unwrap_or(0))
                    .sum()
            })
            .unwrap_or(0)
    };

    let output_image_tokens = modality_sum("candidatesTokensDetails", "IMAGE");
    let input_image_tokens = modality_sum("promptTokensDetails", "IMAGE")
        + modality_sum("toolUsePromptTokensDetails", "IMAGE");
    let input_audio_total = modality_sum("promptTokensDetails", "AUDIO")
        + modality_sum("toolUsePromptTokensDetails", "AUDIO");
    let cached_audio_tokens = modality_sum("cacheTokensDetails", "AUDIO");
    let input_audio_tokens = (input_audio_total - cached_audio_tokens).max(0);

    // TODO(2027-01-12): Google 原生 `usageMetadata` 目前尚无缓存写入 Token 字段
    // （Gemini 4 写缓定价将于 2027-01-12 生效）。待官方正式公布原生字段名后，
    // 在此补齐提取写入 `u.cache_write` 并删除本备注。

    assign_max(&mut u.prompt, prompt as i32);
    assign_max(&mut u.completion, completion as i32);
    assign_upstream_total(u, (prompt + completion) as i32);
    assign_max(&mut u.cached, n("cachedContentTokenCount") as i32);
    assign_max(&mut u.reasoning_tokens, thoughts as i32);
    assign_max(&mut u.image_tokens, input_image_tokens as i32);
    assign_max(&mut u.output_image_tokens, output_image_tokens as i32);
    assign_max(&mut u.audio_tokens, input_audio_tokens as i32);
    assign_max(&mut u.audio_cached_tokens, cached_audio_tokens as i32);
    if let Some(st) = extract_gemini_service_tier(meta) {
        if u.service_tier.as_deref() != Some(st) {
            u.service_tier = Some(st.to_string());
        }
    }
}

/// 从 Google 原生 `usageMetadata` 提取权威服务档位（Vertex AI `trafficType` / AI Studio `serviceTier`）
/// `ON_DEMAND` / `standard` 映射为 `"default"`，用于覆盖未被上游履约的客户端 `flex` 请求
#[inline]
fn extract_gemini_service_tier(u: &Value) -> Option<&'static str> {
    if let Some(tt) = u.get("trafficType").and_then(Value::as_str).map(str::trim) {
        if tt.eq_ignore_ascii_case("ON_DEMAND_PRIORITY") { return Some("priority"); }
        if tt.eq_ignore_ascii_case("ON_DEMAND_FLEX") { return Some("flex"); }
        if tt.eq_ignore_ascii_case("ON_DEMAND") { return Some("default"); }
    }
    if let Some(st) = u.get("serviceTier").and_then(Value::as_str).map(str::trim) {
        if st.eq_ignore_ascii_case("priority") { return Some("priority"); }
        if st.eq_ignore_ascii_case("flex") { return Some("flex"); }
        if st.eq_ignore_ascii_case("standard") { return Some("default"); }
    }
    None
}

/// 收集 Gemini `candidates[].groundingMetadata` 中的真实联网搜索查询（去重）与来源标志
fn collect_gemini_grounding(v: &Value, seen_queries: &mut Vec<String>, has_source: &mut bool) {
    let Some(cands) = v.get("candidates").and_then(Value::as_array) else {
        return;
    };
    for cand in cands {
        let Some(gm) = cand.get("groundingMetadata") else {
            continue;
        };
        if let Some(queries) = gm.get("webSearchQueries").and_then(Value::as_array) {
            for q in queries.iter().filter_map(Value::as_str) {
                let trimmed = q.trim();
                if !trimmed.is_empty() && !seen_queries.iter().any(|s| s == trimmed) {
                    seen_queries.push(trimmed.to_string());
                }
            }
        }
        if !*has_source {
            if let Some(chunks) = gm.get("groundingChunks").and_then(Value::as_array) {
                if chunks.iter().any(|c| {
                    c.get("web").is_some_and(|w| !w.is_null())
                        || c.get("maps").is_some_and(|m| !m.is_null())
                }) {
                    *has_source = true;
                }
            }
        }
    }
}

#[inline]
fn gemini_grounding_count(seen_queries: &[String], has_source: bool) -> i32 {
    if !seen_queries.is_empty() {
        seen_queries.len() as i32
    } else if has_source {
        1
    } else {
        0
    }
}

/// 腾讯云 AIGC 任务节点（TaskType 动态键优先，AigcVideoTask / AigcImageTask 兜底）
pub fn tencent_aigc_task(resp: &Value) -> Option<&Value> {
    let r = resp.get("Response").unwrap_or(resp);
    r.get("TaskType")
        .and_then(|t| t.as_str())
        .and_then(|tt| r.get(tt))
        .or_else(|| r.get("AigcVideoTask").or_else(|| r.get("AigcImageTask")))
}

/// 腾讯云任务 Output.Usage 提取节点（高复用，直接从任务节点提取）
#[inline]
pub fn tencent_output_usage(resp: &Value) -> Option<&Value> {
    tencent_aigc_task(resp).and_then(|t| t.pointer("/Output/Usage"))
}

/// 腾讯云 Usage 转换为标准 OpenAI `usage` 格式（兼容 Token、时长与图片数量等计量特征）
pub fn tencent_usage_to_openai(u: &Value) -> Value {
    let n_i64 = |k: &str| u.get(k).and_then(Value::as_i64).unwrap_or(0);
    let prompt_tokens = n_i64("InputTokens");
    let completion_tokens = n_i64("ThoughtTokens");

    let in_sec = u
        .get("InputSeconds")
        .and_then(parse_json_f64)
        .unwrap_or(0.0);
    let out_sec = u
        .get("OutputSeconds")
        .and_then(parse_json_f64)
        .unwrap_or(0.0);
    let sec_total = in_sec + out_sec;

    let mut usage = json!({
        "prompt_tokens": prompt_tokens,
        "completion_tokens": completion_tokens,
        "total_tokens": prompt_tokens + completion_tokens,
    });

    if completion_tokens > 0 {
        usage["completion_tokens_details"] = json!({ "reasoning_tokens": completion_tokens });
    }
    if u.get("InputSeconds").is_some() || u.get("OutputSeconds").is_some() || sec_total > 0.0 {
        let total_sec = if sec_total.fract() == 0.0 {
            json!(sec_total as i64)
        } else {
            json!(sec_total)
        };
        usage["input_seconds"] = u.get("InputSeconds").cloned().unwrap_or(json!(0));
        usage["output_seconds"] = u.get("OutputSeconds").cloned().unwrap_or(json!(0));
        usage["total_seconds"] = total_sec;
    }
    if let Some(c) = u
        .get("InputImageCount")
        .and_then(Value::as_i64)
        .filter(|&c| c > 0)
    {
        usage["input_images"] = json!(c);
    }

    usage
}

fn sum_modality_tokens(usage: &Value, field: &str, modality: &str) -> i32 {
    usage
        .get(field)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter(|m| {
                    m.get("modality")
                        .and_then(Value::as_str)
                        .is_some_and(|s| s.eq_ignore_ascii_case(modality))
                })
                .map(|m| json_field_i32(m, "tokens"))
                .sum()
        })
        .unwrap_or(0)
}

/// 从 usage JSON 对象提取 token 字段，取大值写入 UsageTokens（初始 0 时等同赋值，
/// SSE 多事件场景防止后续缺失字段覆盖已提取值，如 Anthropic message_start 提供
/// input_tokens、message_delta 提供 output_tokens）
fn apply_usage_max(u: &mut UsageTokens, usage: &Value) {
    // 独立提取两组字段名后取较大值，避免上游同时返回 prompt_tokens=0 和 input_tokens>0
    // 时 or_else 回退链不触发导致漏取（如 gpt-image-2 上游返回 prompt_tokens:0 + input_tokens:1136）
    let p = json_field_i32(usage, "prompt_tokens")
        .max(json_field_i32(usage, "input_tokens"))
        .max(json_field_i32(usage, "total_input_tokens"));
    let img_tokens = json_field_i32(usage, "image_tokens")
        .max(max_usage_detail_i32(usage, "image_tokens"))
        .max(sum_modality_tokens(usage, "input_tokens_by_modality", "image"));
    let out_img_tokens = json_field_i32(usage, "output_image_tokens")
        .max(max_completion_detail_i32(usage, "image_tokens"))
        .max(sum_modality_tokens(usage, "output_tokens_by_modality", "image"));
    let c = json_field_i32(usage, "completion_tokens")
        .max(json_field_i32(usage, "output_tokens"))
        .max(
            json_field_i32(usage, "total_output_tokens")
                + json_field_i32(usage, "total_thought_tokens"),
        );
    assign_max(&mut u.prompt, p);
    assign_max(&mut u.completion, c);
    assign_max(&mut u.image_tokens, img_tokens);
    assign_max(&mut u.output_image_tokens, out_img_tokens);
    assign_max(
        &mut u.reasoning_tokens,
        max_completion_detail_i32(usage, "reasoning_tokens")
            .max(json_field_i32(usage, "reasoning_tokens"))
            .max(json_field_i32(usage, "total_thought_tokens")),
    );
    assign_upstream_total(u, json_field_i32(usage, "total_tokens"));
    // Chat Completions: prompt_tokens_details；Responses: input_tokens_details；Interactions: total_cached_tokens
    assign_max(
        &mut u.cached,
        max_usage_detail_i32(usage, "cached_tokens")
            .max(json_field_i32(usage, "total_cached_tokens")),
    );
    let cw_details = usage.pointer("/input_tokens_details/cache_write_tokens_details");
    let w_30m = cw_details.map_or(0, |d| json_field_i32(d, "ttl_30m_tokens"));
    let w_12h = cw_details.map_or(0, |d| json_field_i32(d, "ttl_12h_tokens"));
    assign_max(&mut u.cache_write_30m, w_30m);
    assign_max(&mut u.cache_write_12h, w_12h);
    assign_max(
        &mut u.cache_write,
        max_usage_detail_i32(usage, "cache_write_tokens").max(w_30m + w_12h),
    );
    assign_max(
        &mut u.audio_tokens,
        max_usage_detail_i32(usage, "audio_tokens"),
    );
    assign_max(
        &mut u.audio_cached_tokens,
        max_usage_detail_i32(usage, "audio_cached_tokens"),
    );
    // Claude 缓存创建（APImart: 5m+1h 合并，兜底: Claude 原生 cache_creation_input_tokens）
    let cc_5m = json_field_i32(usage, "claude_cache_creation_5_m_tokens");
    let cc_1h = json_field_i32(usage, "claude_cache_creation_1_h_tokens");
    let cc = if cc_5m + cc_1h > 0 {
        cc_5m + cc_1h
    } else {
        json_field_i32(usage, "cache_creation_input_tokens")
    };
    assign_max(&mut u.cache_creation, cc);
    // 1h 长效缓存写入量：APImart 拆分字段 / Anthropic 原生 cache_creation.ephemeral_1h_input_tokens（定价引擎按 5m 与 1h 拆分计费）
    assign_max(
        &mut u.cache_creation_1h,
        cc_1h.max(
            usage
                .pointer("/cache_creation/ephemeral_1h_input_tokens")
                .map(json_i32)
                .unwrap_or(0),
        ),
    );
    // GLM 差异 usage：输入含缓存 = hit + miss。其余根级命中：Claude cache_read / DeepSeek hit
    if usage.get("prompt_cache_miss_tokens").is_some() {
        let hit = json_field_i32(usage, "prompt_cache_hit_tokens");
        let miss = json_field_i32(usage, "prompt_cache_miss_tokens");
        assign_max(&mut u.cached, hit);
        assign_max(&mut u.prompt, hit + miss);
    } else if u.cached == 0 {
        u.cached = json_field_i32(usage, "cache_read_input_tokens")
            .max(json_field_i32(usage, "prompt_cache_hit_tokens"));
    }
    // 联网搜索次数提取（兼容火山 usage.tool_usage.web_search、OpenAI {"num_requests": N} 与 Anthropic server_tool_use.web_search_requests）
    assign_max(&mut u.web_search, extract_web_search_count(usage));
    // Anthropic Fast Mode 实际生效标识（usage.speed == "fast"；"standard" 不覆盖 service_tier）
    if usage
        .get("speed")
        .and_then(Value::as_str)
        .is_some_and(|s| s.trim().eq_ignore_ascii_case("fast"))
    {
        u.service_tier = Some("fast".to_string());
    }
}

#[inline]
fn extract_web_search_count(v: &Value) -> i32 {
    v.get("tool_usage")
        .and_then(|t| t.get("web_search"))
        .map(|ws| {
            ws.get("num_requests")
                .map_or_else(|| json_i32(ws), json_i32)
        })
        .or_else(|| {
            v.pointer("/server_tool_use/web_search_requests")
                .map(json_i32)
        })
        .unwrap_or(0)
}

#[inline]
fn assign_service_tier(dst: &mut Option<String>, obj: &Value) {
    if let Some(st) = obj
        .get("service_tier")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty() && s != "auto")
    {
        *dst = Some(st);
    }
}

/// 从已解析的 JSON Value 直接提取并收口 `UsageTokens`（避免同步转换链路二次 JSON 反序列化）
pub fn parse_usage_value(v: &Value) -> UsageTokens {
    let mut u = UsageTokens::default();
    parse_usage_from_value(&mut u, v);
    finalize_usage_total(&mut u);
    u
}

/// 从已解析的 JSON Value 中提取 usage，累加更新到 u 中（兼容顶层 JSON 数组流 `[{...}]`）
pub fn parse_usage_from_value(u: &mut UsageTokens, v: &Value) -> bool {
    let mut g_queries = Vec::new();
    let mut g_source = false;
    let found = parse_usage_value_inner(u, v, &mut g_queries, &mut g_source);
    assign_max(&mut u.web_search, gemini_grounding_count(&g_queries, g_source));
    found
}

fn parse_usage_value_inner(
    u: &mut UsageTokens,
    v: &Value,
    g_queries: &mut Vec<String>,
    g_source: &mut bool,
) -> bool {
    if let Some(arr) = v.as_array() {
        return arr
            .iter()
            .fold(false, |acc, item| parse_usage_value_inner(u, item, g_queries, g_source) || acc);
    }
    let mut found = false;
    assign_service_tier(&mut u.service_tier, v);
    let apply_resp = |u: &mut UsageTokens, obj: &Value, usage: &Value| {
        apply_usage_max(u, usage);
        if usage.is_object() {
            assign_service_tier(&mut u.service_tier, obj);
            assign_max(&mut u.web_search, extract_web_search_count(obj));
        }
    };
    // 1. OpenAI / Volcengine / Anthropic / TokenHub（根级 usage 或 tokenhub_usage；OpenAI SVG 同级附带 svg_usage 双阶段累加）
    if let Some(usage) = v.get("usage").or_else(|| v.get("tokenhub_usage")) {
        apply_resp(u, v, usage);
        if let Some(su) = v.get("svg_usage").filter(|x| x.is_object()) {
            let (mut b, mut s) = (UsageTokens::default(), UsageTokens::default());
            apply_usage_max(&mut b, usage);
            apply_usage_max(&mut s, su);
            assign_max(&mut u.prompt, b.prompt + s.prompt);
            assign_max(&mut u.completion, b.completion + s.completion);
            assign_max(&mut u.cached, b.cached + s.cached);
            assign_max(&mut u.image_tokens, b.image_tokens + s.image_tokens);
            assign_max(
                &mut u.reasoning_tokens,
                b.reasoning_tokens + s.reasoning_tokens,
            );
            let st = s.total.max(s.prompt + s.completion);
            if b.has_total_tokens && st > 0 {
                assign_upstream_total(u, b.total + st);
            }
        }
        found = true;
    }
    // 1b. Anthropic message_start：usage 嵌套在 message 对象内
    if let Some(usage) = v.get("message").and_then(|m| m.get("usage")) {
        apply_usage_max(u, usage);
        found = true;
    }
    // 1c. Responses API (response.completed) / Gemini Interactions (interaction.completed)
    if let Some(resp_obj) = v.get("response").or_else(|| v.get("interaction")) {
        assign_service_tier(&mut u.service_tier, resp_obj);
        if let Some(usage) = resp_obj.get("usage") {
            apply_resp(u, resp_obj, usage);
            found = true;
        }
    }
    // Google Gemini（usageMetadata 零临时 JSON 分配提取 + groundingMetadata 联网搜索）
    if let Some(usage) = v.get("usageMetadata") {
        apply_gemini_usage_metadata(u, usage);
        found = true;
    }
    collect_gemini_grounding(v, g_queries, g_source);
    // 腾讯云任务 Output.Usage
    if !found {
        if let Some(usage) = tencent_output_usage(v) {
            apply_usage_max(u, &tencent_usage_to_openai(usage));
            found = true;
        }
    }
    // 3. 包裹格式: { code, data: { usage: {...} } }
    if !found {
        if let Some(usage) = v.get("data").and_then(|d| d.get("usage")) {
            apply_usage_max(u, usage);
            found = true;
        }
    }
    found
}

#[inline]
fn finalize_usage_total(u: &mut UsageTokens) {
    // 下游仍依赖 total 与 completion：缺省 total 时由输入输出正向汇总；若仅有 total（如混元生图/视频等），总量归入 completion
    if u.total == 0 {
        u.total = u.prompt + u.completion;
    } else if u.prompt == 0 && u.completion == 0 {
        u.completion = u.total;
    }
}

pub fn parse_usage(response: &str) -> UsageTokens {
    let mut u = UsageTokens::default();
    let mut g_queries = Vec::new();
    let mut g_source = false;

    if let Ok(v) = serde_json::from_str::<Value>(response) {
        parse_usage_value_inner(&mut u, &v, &mut g_queries, &mut g_source);
    } else {
        // SSE流的情况下按行解析（兼容有无 data: 前缀的情况）
        for line in response.lines() {
            let Some(json_str) = sse_usage_payload(line) else {
                continue;
            };
            if let Ok(v) = serde_json::from_str::<Value>(json_str) {
                parse_usage_value_inner(&mut u, &v, &mut g_queries, &mut g_source);
            }
        }
        // 若流被提前截断未收到 usage 帧（或未开启 include_usage），倒序单次提取最新一帧真实 service_tier（跳过 "auto"）
        if u.service_tier.is_none() {
            for payload in response.lines().rev().filter(|l| l.contains("service_tier")).filter_map(sse_json_payload) {
                if let Ok(v) = serde_json::from_str::<Value>(payload) {
                    parse_usage_value_inner(&mut u, &v, &mut g_queries, &mut g_source);
                    if u.service_tier.is_some() {
                        break;
                    }
                }
            }
        }
    }

    assign_max(&mut u.web_search, gemini_grounding_count(&g_queries, g_source));
    finalize_usage_total(&mut u);
    u
}

/// 校验响应中的参考图数及官方出图数，避免转换或数组求和溢出。
pub(crate) fn merchant_response_image_counts_valid(value: &Value) -> bool {
    if let Some(items) = value.as_array() {
        let mut total = 0_i64;
        for item in items {
            if !merchant_response_image_counts_valid(item) { return false; }
            total += i64::from(count_images_from_value(item).unwrap_or(0));
            if total > i64::from(i32::MAX) { return false; }
        }
        return true;
    }
    let valid = |number: &Value| number.as_i64().is_some_and(|n| (0..=i32::MAX as i64).contains(&n));
    let valid_official = |number: &Value| number.as_i64().or_else(|| number.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        .is_some_and(|n| (0..=i32::MAX as i64).contains(&n));
    let usage = value.get("usage")
        .or_else(|| value.get("task").and_then(|task| task.get("usage")))
        .or_else(|| value.pointer("/data/usage"))
        .or_else(|| value.pointer("/data/0/usage"))
        .or_else(|| tencent_output_usage(value));
    let usage_count = usage.and_then(|usage| usage.get("input_images")
        .or_else(|| usage.get("input_image_count"))
        .or_else(|| usage.get("InputImageCount")));
    let usage_image_count = usage.filter(|_| usage_count.is_none()).and_then(|usage| usage.get("image_count"));
    let root_count = value.get("input_images")
        .or_else(|| value.get("input_image_count"))
        .or_else(|| value.get("parameters").and_then(|p| p.get("input_images")));
    let official_count = value.pointer("/metadata/success_count").or_else(|| value.get("usage").and_then(|usage| usage.get("generated_images").or_else(|| usage.get("output_image_count")).or_else(|| usage.get("image_count"))));
    usage_count.is_none_or(&valid) && root_count.is_none_or(valid) && usage_image_count.is_none_or(&valid_official) && official_count.is_none_or(valid_official)
}

/// 累计原始用量边界，供完整响应及逐帧流共用。
#[derive(Default)]
pub(crate) struct MerchantUsageGuard {
    maxima: (i64, i64, i64, i64, i64, i64, i64, i64, i64),
    priced_extra: (i64, i64, i64, i64),
    image_refs: Option<i32>,
    output_images: Option<i32>,
    invalid: bool,
}

impl MerchantUsageGuard {
    pub(crate) fn invalidate(&mut self) { self.invalid = true; }
    pub(crate) fn is_valid(&self) -> bool { !self.invalid }
    pub(crate) fn image_refs(&self) -> Option<i32> { self.image_refs }
    pub(crate) fn output_images(&self) -> Option<i32> { self.output_images }
    pub(crate) fn observed_priced_usage(&self) -> (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) {
        (self.maxima.0, self.maxima.1, self.maxima.2, self.maxima.6, self.maxima.7, self.maxima.8, self.priced_extra.0, self.priced_extra.1, self.priced_extra.2, self.priced_extra.3, self.maxima.5)
    }
}

pub(crate) fn observe_merchant_usage(guard: &mut MerchantUsageGuard, response: &str) -> bool {
    const FIELDS: &[&str] = &[
        "prompt_tokens", "input_tokens", "total_input_tokens", "completion_tokens", "output_tokens", "total_output_tokens",
        "total_thought_tokens", "total_tokens", "image_tokens", "output_image_tokens", "reasoning_tokens", "cached_tokens",
        "total_cached_tokens", "cache_write_tokens", "audio_tokens", "audio_cached_tokens", "claude_cache_creation_5_m_tokens",
        "claude_cache_creation_1_h_tokens", "cache_creation_input_tokens", "prompt_cache_hit_tokens", "prompt_cache_miss_tokens",
        "cache_read_input_tokens", "tokens", "web_search", "num_requests", "promptTokenCount", "candidatesTokenCount", "thoughtsTokenCount",
        "thoughtTokenCount", "totalTokenCount", "cachedContentTokenCount", "tokenCount", "InputTokens", "ThoughtTokens",
        "ttl_30m_tokens", "ttl_12h_tokens", "ephemeral_1h_input_tokens",
    ];
    fn values_valid(value: &Value) -> bool {
        match value {
            Value::Object(map) => map.iter().all(|(key, value)| {
                if FIELDS.contains(&key.as_str()) {
                    value.as_i64().is_some_and(|number| (0..=i32::MAX as i64).contains(&number))
                } else { values_valid(value) }
            }),
            Value::Array(items) => items.iter().all(values_valid),
            _ => true,
        }
    }
    fn number(value: &Value, key: &str) -> i64 { value.get(key).and_then(Value::as_i64).unwrap_or(0) }
    fn priced_parts(value: &Value) -> (i64, i64, i64, i64, i64, i64) {
        let detail = |obj: &str, key: &str| value.get(obj).and_then(|item| item.get(key)).and_then(Value::as_i64).unwrap_or(0);
        let prompt = number(value, "prompt_tokens").max(number(value, "input_tokens")).max(number(value, "total_input_tokens"))
            .max(number(value, "prompt_cache_hit_tokens") + number(value, "prompt_cache_miss_tokens"))
            .max(number(value, "promptTokenCount")).max(number(value, "InputTokens"));
        let completion = number(value, "completion_tokens").max(number(value, "output_tokens"))
            .max(number(value, "total_output_tokens") + number(value, "total_thought_tokens"))
            .max(number(value, "candidatesTokenCount") + number(value, "thoughtsTokenCount").max(number(value, "thoughtTokenCount")))
            .max(number(value, "ThoughtTokens"));
        let mut image = number(value, "image_tokens").max(detail("prompt_tokens_details", "image_tokens")).max(detail("input_tokens_details", "image_tokens"));
        for field in ["input_tokens_by_modality", "promptTokensDetails"] {
            if let Some(items) = value.get(field).and_then(Value::as_array) {
                image = image.max(items.iter().filter(|item| item.get("modality").and_then(Value::as_str).is_some_and(|v| v.eq_ignore_ascii_case("image")))
                    .map(|item| number(item, "tokens").max(number(item, "tokenCount"))).sum());
            }
        }
        let cached = number(value, "total_cached_tokens").max(detail("prompt_tokens_details", "cached_tokens")).max(detail("input_tokens_details", "cached_tokens"))
            .max(number(value, "cache_read_input_tokens")).max(number(value, "prompt_cache_hit_tokens"));
        let reasoning = detail("completion_tokens_details", "reasoning_tokens").max(detail("output_tokens_details", "reasoning_tokens"))
            .max(number(value, "reasoning_tokens")).max(number(value, "total_thought_tokens"));
        (prompt, completion, image, cached, reasoning, number(value, "total_tokens"))
    }
    fn svg_omits_priced_fields(svg: &Value) -> bool {
        let detail = |obj: &str, key: &str| svg.get(obj).and_then(|item| item.get(key)).and_then(Value::as_i64).unwrap_or(0) > 0;
        number(svg, "output_image_tokens") > 0 || number(svg, "cache_write_tokens") > 0 || number(svg, "audio_tokens") > 0 || number(svg, "audio_cached_tokens") > 0
            || number(svg, "claude_cache_creation_5_m_tokens") > 0 || number(svg, "claude_cache_creation_1_h_tokens") > 0 || number(svg, "cache_creation_input_tokens") > 0
            || number(svg, "web_search") > 0 || number(svg, "num_requests") > 0
            || svg.pointer("/tool_usage/web_search").and_then(Value::as_i64).unwrap_or(0) > 0
            || svg.pointer("/tool_usage/web_search/num_requests").and_then(Value::as_i64).unwrap_or(0) > 0
            || detail("completion_tokens_details", "image_tokens") || detail("output_tokens_details", "image_tokens")
            || detail("prompt_tokens_details", "cache_write_tokens") || detail("input_tokens_details", "cache_write_tokens")
            || detail("prompt_tokens_details", "audio_tokens") || detail("input_tokens_details", "audio_tokens")
            || detail("prompt_tokens_details", "audio_cached_tokens") || detail("input_tokens_details", "audio_cached_tokens")
            || svg.pointer("/input_tokens_details/cache_write_tokens_details/ttl_30m_tokens").and_then(Value::as_i64).unwrap_or(0) > 0
            || svg.pointer("/input_tokens_details/cache_write_tokens_details/ttl_12h_tokens").and_then(Value::as_i64).unwrap_or(0) > 0
            || svg.pointer("/cache_creation/ephemeral_1h_input_tokens").and_then(Value::as_i64).unwrap_or(0) > 0
            || svg.get("output_tokens_by_modality").and_then(Value::as_array).is_some_and(|items| items.iter().any(|item| item.get("modality").and_then(Value::as_str).is_some_and(|v| v.eq_ignore_ascii_case("image")) && number(item, "tokens") > 0))
    }
    fn block_valid(value: &Value, maxima: &mut (i64, i64, i64, i64, i64, i64, i64, i64, i64), extra: &mut (i64, i64, i64, i64)) -> bool {
        if !value.is_object() || !values_valid(value) { return false; }
        let sum_ok = |a: &str, b: &str| number(value, a) + number(value, b) <= i32::MAX as i64;
        if !sum_ok("total_output_tokens", "total_thought_tokens") || !sum_ok("claude_cache_creation_5_m_tokens", "claude_cache_creation_1_h_tokens")
            || !sum_ok("prompt_cache_hit_tokens", "prompt_cache_miss_tokens") || !sum_ok("InputTokens", "ThoughtTokens") { return false; }
        let ttl_sum = value.pointer("/input_tokens_details/cache_write_tokens_details").map(|details| {
            details.get("ttl_30m_tokens").and_then(Value::as_i64).unwrap_or(0) + details.get("ttl_12h_tokens").and_then(Value::as_i64).unwrap_or(0)
        }).unwrap_or(0);
        if ttl_sum > i64::from(i32::MAX) { return false; }
        let detail = |obj: &str, key: &str| value.get(obj).and_then(|item| item.get(key)).and_then(Value::as_i64).unwrap_or(0);
        let cached = number(value, "total_cached_tokens").max(detail("prompt_tokens_details", "cached_tokens")).max(detail("input_tokens_details", "cached_tokens"))
            .max(number(value, "cache_read_input_tokens")).max(number(value, "prompt_cache_hit_tokens"));
        let write = number(value, "cache_write_tokens").max(detail("prompt_tokens_details", "cache_write_tokens")).max(detail("input_tokens_details", "cache_write_tokens")).max(ttl_sum);
        let creation_parts = number(value, "claude_cache_creation_5_m_tokens") + number(value, "claude_cache_creation_1_h_tokens");
        let creation = if creation_parts > 0 { creation_parts } else { number(value, "cache_creation_input_tokens") };
        let prompt = number(value, "prompt_tokens").max(number(value, "input_tokens")).max(number(value, "total_input_tokens"))
            .max(number(value, "prompt_cache_hit_tokens") + number(value, "prompt_cache_miss_tokens"))
            .max(number(value, "promptTokenCount")).max(number(value, "InputTokens"));
        let completion = number(value, "completion_tokens").max(number(value, "output_tokens"))
            .max(number(value, "total_output_tokens") + number(value, "total_thought_tokens"))
            .max(number(value, "candidatesTokenCount") + number(value, "thoughtsTokenCount").max(number(value, "thoughtTokenCount")))
            .max(number(value, "ThoughtTokens"));
        let mut image = number(value, "image_tokens")
            .max(value.get("prompt_tokens_details").map_or(0, |details| number(details, "image_tokens")))
            .max(value.get("input_tokens_details").map_or(0, |details| number(details, "image_tokens")));
        let mut output_image = number(value, "output_image_tokens")
            .max(detail("completion_tokens_details", "image_tokens"))
            .max(detail("output_tokens_details", "image_tokens"));
        for field in ["input_tokens_by_modality", "output_tokens_by_modality", "promptTokensDetails", "candidatesTokensDetails"] {
            if let Some(items) = value.get(field).and_then(Value::as_array) {
                let sum: i64 = items.iter().filter(|item| item.get("modality").and_then(Value::as_str).is_some_and(|v| v.eq_ignore_ascii_case("image")))
                    .map(|item| number(item, "tokens").max(number(item, "tokenCount"))).sum();
                if sum > i32::MAX as i64 { return false; }
                if matches!(field, "input_tokens_by_modality" | "promptTokensDetails") { image = image.max(sum); }
                if field == "output_tokens_by_modality" { output_image = output_image.max(sum); }
            }
        }
        extra.0 = extra.0.max(output_image);
        extra.1 = extra.1.max(number(value, "audio_tokens").max(detail("prompt_tokens_details", "audio_tokens")).max(detail("input_tokens_details", "audio_tokens")));
        extra.2 = extra.2.max(number(value, "audio_cached_tokens").max(detail("prompt_tokens_details", "audio_cached_tokens")).max(detail("input_tokens_details", "audio_cached_tokens")));
        extra.3 = extra.3.max(i64::from(extract_web_search_count(value)));
        maxima.0 = maxima.0.max(prompt); maxima.1 = maxima.1.max(completion); maxima.2 = maxima.2.max(image);
        maxima.3 = maxima.3.max(number(value, "total_tokens"));
        maxima.4 = maxima.4.max(cached); maxima.5 = maxima.5.max(write); maxima.6 = maxima.6.max(creation);
        maxima.7 = maxima.7.max(value.pointer("/input_tokens_details/cache_write_tokens_details/ttl_30m_tokens").and_then(Value::as_i64).unwrap_or(0));
        maxima.8 = maxima.8.max(value.pointer("/input_tokens_details/cache_write_tokens_details/ttl_12h_tokens").and_then(Value::as_i64).unwrap_or(0));
        maxima.0 + maxima.1 <= i32::MAX as i64 && maxima.2 + maxima.1 <= i32::MAX as i64 && maxima.4 + maxima.5 <= i32::MAX as i64 && maxima.4 + maxima.6 <= i32::MAX as i64 && maxima.7 + maxima.8 <= i32::MAX as i64
    }
    fn event_valid(value: &Value, maxima: &mut (i64, i64, i64, i64, i64, i64, i64, i64, i64), extra: &mut (i64, i64, i64, i64)) -> bool {
        if !merchant_response_image_counts_valid(value) { return false; }
        if let Some(items) = value.as_array() { return items.iter().all(|item| event_valid(item, maxima, extra)); }
        extra.3 = extra.3.max(i64::from(extract_web_search_count(value)));
        for usage in [value.get("usage"), value.get("tokenhub_usage"), value.pointer("/message/usage"), value.pointer("/response/usage"), value.pointer("/interaction/usage"), value.pointer("/data/usage"), value.pointer("/task/usage"), value.pointer("/data/0/usage"), value.get("usageMetadata"), tencent_output_usage(value)].into_iter().flatten() {
            if !block_valid(usage, maxima, extra) { return false; }
        }
        if let Some(primary) = value.get("usage").filter(|item| item.is_object()).or_else(|| value.get("tokenhub_usage").filter(|item| item.is_object())) {
            if let Some(svg) = value.get("svg_usage").filter(|item| item.is_object()) {
                if !block_valid(svg, maxima, extra) || svg_omits_priced_fields(svg) { return false; }
                let (bp, bc, bi, bk, br, bt) = priced_parts(primary);
                let (sp, sc, si, sk, sr, st) = priced_parts(svg);
                let (prompt, completion, image, cached, reasoning) = (bp + sp, bc + sc, bi + si, bk + sk, br + sr);
                let svg_total = st.max(sp + sc);
                if [prompt, completion, image, cached, reasoning].into_iter().any(|part| part > i64::from(i32::MAX)) || (bt > 0 && svg_total > 0 && bt + svg_total > i64::from(i32::MAX)) {
                    return false;
                }
                maxima.0 = maxima.0.max(prompt); maxima.1 = maxima.1.max(completion); maxima.2 = maxima.2.max(image); maxima.4 = maxima.4.max(cached);
                if maxima.0 + maxima.1 > i64::from(i32::MAX) || maxima.2 + maxima.1 > i64::from(i32::MAX) || maxima.4 + maxima.5 > i64::from(i32::MAX) || maxima.4 + maxima.6 > i64::from(i32::MAX) {
                    return false;
                }
            }
        }
        true
    }
    if guard.invalid { return false; }
    if let Ok(value) = serde_json::from_str::<Value>(response) {
        if !event_valid(&value, &mut guard.maxima, &mut guard.priced_extra) { guard.invalid = true; return false; }
        note_merchant_image_refs(guard, &value);
    } else {
        for line in response.lines().filter_map(sse_json_payload).filter(|line| line.contains("usage") || line.contains("Usage") || line.contains("success_count") || line.contains("input_images") || line.contains("input_image_count") || line.contains("InputImageCount")) {
            let Ok(value) = serde_json::from_str::<Value>(line) else { guard.invalid = true; return false; };
            if !event_valid(&value, &mut guard.maxima, &mut guard.priced_extra) { guard.invalid = true; return false; }
            note_merchant_image_refs(guard, &value);
        }
    }
    if guard.invalid || (guard.maxima.0 == 0 && guard.maxima.1 == 0 && guard.maxima.2 + guard.maxima.3 > i32::MAX as i64) { guard.invalid = true; return false; }
    true
}

fn note_merchant_image_refs(guard: &mut MerchantUsageGuard, value: &Value) {
    #[cfg(feature = "commercial_plugins")]
    {
        if let Some(count) = merchant_explicit_image_reference_count(value) {
            guard.image_refs = Some(guard.image_refs.map_or(count, |current| current.max(count)));
        }
        if !merchant_response_image_counts_valid(value) {
            guard.invalid = true;
            return;
        }
        if let Some(count) = official_image_count(value) {
            guard.output_images = Some(count);
        }
    }
    #[cfg(not(feature = "commercial_plugins"))]
    {
        let _ = value;
        guard.image_refs = guard.image_refs;
        guard.output_images = guard.output_images;
    }
}

/// 商户定价不得把上游大整数截断为 i32 后当作有效用量。
pub(crate) fn parsed_below_observed(usage: &UsageTokens, observed: Option<(i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64)>) -> bool {
    observed.is_some_and(|(prompt, completion, image, creation, write_30m, write_12h, output_image, audio, audio_cached, web_search, cache_write)| i64::from(usage.prompt) < prompt || i64::from(usage.completion) < completion || i64::from(usage.image_tokens) < image || i64::from(usage.cache_creation) < creation || i64::from(usage.cache_write_30m) < write_30m || i64::from(usage.cache_write_12h) < write_12h || i64::from(usage.output_image_tokens) < output_image || i64::from(usage.audio_tokens) < audio || i64::from(usage.audio_cached_tokens) < audio_cached || i64::from(usage.web_search) < web_search || i64::from(usage.cache_write) < cache_write)
}

pub(crate) fn merchant_total_exceeds_parts(usage: &UsageTokens) -> bool {
    if !usage.has_total_tokens { return false; }
    let write = i64::from(usage.cache_write).max(i64::from(usage.cache_write_30m) + i64::from(usage.cache_write_12h));
    let parts = i64::from(usage.prompt) + i64::from(usage.completion) + i64::from(usage.cached) + i64::from(usage.cache_creation) + write + i64::from(usage.image_tokens) + i64::from(usage.output_image_tokens) + i64::from(usage.audio_tokens);
    i64::from(usage.total) > parts
}

pub(crate) fn has_priced_usage_beside_prompt(usage: &UsageTokens) -> bool {
    usage.total > 0 || has_priced_usage_details(usage)
}

fn has_priced_usage_details(usage: &UsageTokens) -> bool {
    usage.cached > 0 || usage.cache_write > 0 || usage.cache_write_30m > 0 || usage.cache_write_12h > 0
        || usage.cache_creation > 0 || usage.cache_creation_1h > 0 || usage.image_tokens > 0 || usage.output_image_tokens > 0
        || usage.audio_tokens > 0 || usage.audio_cached_tokens > 0 || usage.reasoning_tokens > 0 || usage.web_search > 0
}

/// 输入总量缺失时，文本估算与媒体或缓存明细的包含关系不能由响应推断。
pub(crate) fn merchant_estimated_prompt_overlaps_input(usage: &UsageTokens, prompt: i32) -> bool {
    prompt > 0 && [usage.image_tokens, usage.audio_tokens, usage.audio_cached_tokens, usage.cached, usage.cache_write, usage.cache_write_30m, usage.cache_write_12h, usage.cache_creation, usage.cache_creation_1h].iter().any(|count| *count > 0)
}

pub(crate) fn apply_merchant_usage_roots(usage: &mut UsageTokens, body: &str) {
    fn raise(usage: &mut UsageTokens, value: &Value) {
        let Some(obj) = value.as_object() else { return; };
        let apply = |dst: &mut i32, key: &str| {
            if let Some(number) = obj.get(key).and_then(Value::as_i64).and_then(|number| i32::try_from(number).ok()) {
                if number > *dst { *dst = number; }
            }
        };
        apply(&mut usage.cache_write, "cache_write_tokens");
        apply(&mut usage.audio_tokens, "audio_tokens");
        apply(&mut usage.audio_cached_tokens, "audio_cached_tokens");
    }
    fn visit(usage: &mut UsageTokens, value: &Value) {
        if let Some(items) = value.as_array() {
            for item in items { visit(usage, item); }
            return;
        }
        for inner in [value.get("usage"), value.get("tokenhub_usage"), value.pointer("/message/usage"), value.pointer("/response/usage"), value.pointer("/interaction/usage"), value.pointer("/data/usage"), value.pointer("/task/usage"), value.pointer("/data/0/usage"), value.get("usageMetadata"), tencent_output_usage(value)].into_iter().flatten() {
            raise(usage, inner);
        }
    }
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        visit(usage, &value);
    } else {
        for line in body.lines().filter_map(sse_json_payload) {
            if let Ok(value) = serde_json::from_str::<Value>(line) { visit(usage, &value); }
        }
    }
}

pub(crate) fn parse_merchant_usage(response: &str) -> Option<UsageTokens> {
    parse_merchant_usage_with_input_total(response, false)
}

/// Embeddings and rerank can use a bare total as input. Keep any explicit
/// split and leave totals with separately priced details for reconciliation.
pub(crate) fn parse_merchant_usage_with_input_total(response: &str, total_is_input: bool) -> Option<UsageTokens> {
    if !observe_merchant_usage(&mut MerchantUsageGuard::default(), response) { return None; }
    if let Ok(value) = serde_json::from_str::<Value>(response) {
        fn parse_event(usage: &mut UsageTokens, value: &Value) {
            if let Some(items) = value.as_array() {
                for item in items { parse_event(usage, item); }
            } else if !parse_usage_from_value(usage, value) {
                if let Some(nested) = value.pointer("/task/usage").or_else(|| value.pointer("/data/0/usage")) {
                    parse_usage_from_value(usage, &serde_json::json!({"usage": nested}));
                }
            }
        }
        let mut usage = UsageTokens::default();
        parse_event(&mut usage, &value);
        if !total_is_input {
            finalize_usage_total(&mut usage);
        }
        apply_merchant_usage_roots(&mut usage, response);
        if total_is_input {
            if usage.prompt == 0 && usage.completion == 0 && !has_priced_usage_details(&usage) {
                usage.prompt = usage.total;
            }
            if usage.total == 0 {
                usage.total = usage.prompt.checked_add(usage.completion)?;
            }
        }
        return Some(usage);
    }
    if total_is_input { return None; }
    let mut usage = parse_usage(response);
    apply_merchant_usage_roots(&mut usage, response);
    Some(usage)
}

fn usage_json_from_value(v: &Value) -> Option<String> {
    if let Some(arr) = v.as_array() {
        return arr.iter().rev().find_map(usage_json_from_value);
    }
    if let Some(usage) = v
        .get("usage")
        .or_else(|| v.get("tokenhub_usage"))
        .or_else(|| {
            v.get("response")
                .or_else(|| v.get("interaction"))
                .and_then(|r| r.get("usage"))
        })
        .or_else(|| v.get("data").and_then(|d| d.get("usage")))
        .filter(|u| u.is_object())
    {
        return Some(serde_json::json!({ "usage": usage }).to_string());
    }
    if let Some(usage) = v.get("usageMetadata").filter(|u| u.is_object()) {
        return Some(serde_json::json!({ "usageMetadata": usage }).to_string());
    }
    tencent_output_usage(v)
        .map(|u| serde_json::json!({ "usage": tencent_usage_to_openai(u) }).to_string())
}

pub fn extract_usage_json_string(response: &str) -> Option<String> {
    if let Ok(v) = serde_json::from_str::<Value>(response) {
        return usage_json_from_value(&v);
    }
    // SSE 模式：从尾部逆序查找最后一条含 usage 的 chunk，命中即短路返回
    response
        .lines()
        .rev()
        .filter_map(sse_usage_payload)
        .find_map(|s| serde_json::from_str::<Value>(s).ok().and_then(|v| usage_json_from_value(&v)))
}

/// 从可灵官方 3.0/4.0 视频终态响应中提取计费输出时长（秒）：
/// 优先 `data[0].usage.output_duration`（官方计费时长），缺失时回退 `data[0].outputs[0].duration`
fn extract_kling_video_duration(resp: &Value) -> Option<f64> {
    resp.pointer("/data/0/usage/output_duration")
        .or_else(|| resp.pointer("/data/0/outputs/0/duration"))
        .and_then(parse_json_f64)
        .filter(|&d| d > 0.0)
}

/// 从腾讯云指定 AIGC 任务节点 `Output.FileInfos[0].MetaData` 提取媒体宽高 (Width, Height)
fn tencent_aigc_dimensions(resp: &Value, task_key: &str) -> Option<(u64, u64)> {
    let meta = resp
        .get("Response")
        .unwrap_or(resp)
        .get(task_key)?
        .pointer("/Output/FileInfos/0/MetaData")?;
    let w = meta.get("Width").and_then(parse_json_u64).filter(|&n| n > 0)?;
    let h = meta.get("Height").and_then(parse_json_u64).filter(|&n| n > 0)?;
    Some((w, h))
}

/// 从响应 JSON 中提取实际生成图片的像素尺寸（火山 `/data/0/size` 或腾讯云 `AigcImageTask` 宽高）
pub fn extract_response_image_size(resp: &Value) -> Option<String> {
    resp.pointer("/data/0/size")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            tencent_aigc_dimensions(resp, "AigcImageTask").map(|(w, h)| format!("{}x{}", w, h))
        })
        .or_else(|| {
            resp.get("size")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| parse_pixel_resolution(s).is_some())
                .map(str::to_string)
        })
}

/// 从响应 `data[]` 提取每张成功输出图（含有效 url / b64_json / image）对应的像素尺寸列表。
/// 若无任何有效输出图携带 size，则返回空 Vec 交由上层单值 `features.size` 兼容回退。
fn extract_response_image_sizes(resp: &Value) -> Vec<String> {
    let Some(data) = resp.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut sizes = Vec::new();
    for item in data {
        let n = item_media_count(item);
        if n > 0 {
            let sz = item.get("size").and_then(Value::as_str).map(str::trim).unwrap_or("");
            sizes.resize(sizes.len() + n as usize, sz.to_string());
        }
    }
    if sizes.iter().any(|s| !s.is_empty()) { sizes } else { Vec::new() }
}

/// 腾讯 VOD 生视频终态结算：直接从 Output.Usage.OutputSeconds 提取权威计费时长，并将分辨率收敛至通用标准档位
fn extract_tencent_vod_video_settlement(resp: &Value) -> (Option<f64>, Option<String>) {
    let usage = tencent_output_usage(resp);
    let duration = usage
        .and_then(|u| u.get("OutputSeconds"))
        .and_then(parse_json_f64)
        .filter(|&d| d > 0.0);
    let resolution = usage
        .and_then(|u| u.pointer("/SpecificationUsages/0/Category"))
        .and_then(Value::as_str)
        .and_then(|s| s.rsplit('_').next())
        .map(normalize_resolution_label)
        .filter(|r| {
            matches!(
                r.as_str(),
                "480p" | "540p" | "720p" | "768p" | "1080p" | "2k" | "4k"
            )
        })
        .or_else(|| {
            tencent_aigc_dimensions(resp, "AigcVideoTask").map(|(w, h)| {
                match w * h {
                    ..=450_000 => "480p",
                    ..=620_000 => "540p",
                    ..=1_000_000 => "720p",
                    ..=1_350_000 => "768p",
                    ..=2_800_000 => "1080p",
                    ..=5_500_000 => "2k",
                    _ => "4k",
                }
                .to_string()
            })
        });
    (duration, resolution)
}

fn parse_json_u64(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_i64().filter(|&i| i >= 0).map(|i| i as u64))
        .or_else(|| {
            v.as_f64()
                .filter(|&f| f.is_finite() && f >= 0.0)
                .map(|f| f as u64)
        })
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

fn parse_json_f64(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_i64().map(|i| i as f64))
        .or_else(|| {
            v.as_str().and_then(|s| {
                s.trim()
                    .trim_end_matches(['s', 'S'])
                    .trim()
                    .parse::<f64>()
                    .ok()
            })
        })
        .filter(|f| f.is_finite())
}

fn parse_duration_flag_from_text(text: &str) -> Option<f64> {
    let mut iter = text.split_whitespace().peekable();
    let mut found = None;
    while let Some(tok) = iter.next() {
        let raw_val = if tok == "--dur" || tok == "--duration" {
            iter.next()
        } else {
            tok.strip_prefix("--dur=")
                .or_else(|| tok.strip_prefix("--duration="))
        };
        if let Some(v) = raw_val {
            let trimmed = v.trim().trim_end_matches(['s', 'S']).trim();
            if let Ok(num) = trimmed.parse::<f64>() {
                if num.is_finite() && (num > 0.0 || (num - (-1.0)).abs() < 1e-6) {
                    found = Some(num);
                }
            }
        }
    }
    found
}

fn extract_prompt_duration(body: &Value) -> Option<f64> {
    if let Some(s) = body
        .get("prompt")
        .or_else(|| body.pointer("/input/prompt"))
        .and_then(|v| v.as_str())
    {
        if let Some(d) = parse_duration_flag_from_text(s) {
            return Some(d);
        }
    }
    if let Some(arr) = body
        .get("content")
        .or_else(|| body.pointer("/input/content"))
        .and_then(|v| v.as_array())
    {
        for item in arr {
            if let Some(s) = item.get("text").and_then(|v| v.as_str()) {
                if let Some(d) = parse_duration_flag_from_text(s) {
                    return Some(d);
                }
            }
        }
    }
    None
}

fn parse_resolution_flag_from_text(text: &str) -> Option<String> {
    let mut iter = text.split_whitespace().peekable();
    let mut found = None;
    while let Some(tok) = iter.next() {
        let raw_val = if tok == "--rs" || tok == "--resolution" {
            iter.next()
        } else {
            tok.strip_prefix("--rs=")
                .or_else(|| tok.strip_prefix("--resolution="))
        };
        if let Some(v) = raw_val {
            let norm = normalize_resolution_label(v);
            if !norm.is_empty() {
                found = Some(norm);
            }
        }
    }
    found
}

fn extract_prompt_resolution(body: &Value) -> Option<String> {
    if let Some(s) = body
        .get("prompt")
        .or_else(|| body.pointer("/input/prompt"))
        .and_then(|v| v.as_str())
    {
        if let Some(r) = parse_resolution_flag_from_text(s) {
            return Some(r);
        }
    }
    if let Some(arr) = body
        .get("content")
        .or_else(|| body.pointer("/input/content"))
        .and_then(|v| v.as_array())
    {
        for item in arr {
            if let Some(s) = item.get("text").and_then(|v| v.as_str()) {
                if let Some(r) = parse_resolution_flag_from_text(s) {
                    return Some(r);
                }
            }
        }
    }
    None
}

/// 分辨率标签规范化：`720P`→`720p`，`1K`→`1k`，纯数字 `720`→`720p`，分场景复合键 `720P:image`→`720p:image`。
pub fn normalize_resolution_label(raw: &str) -> String {
    let s = raw.trim().to_lowercase().replace('*', "x");
    let (base, scene) = match s.split_once(':') {
        Some((b, sc)) if matches!(sc.trim(), "text" | "image" | "video") => {
            (b.trim(), Some(sc.trim()))
        }
        _ => (s.as_str(), None),
    };
    if base.is_empty() {
        return String::new();
    }
    let norm_base = if base.chars().all(|c| c.is_ascii_digit()) {
        format!("{}p", base)
    } else {
        base.to_string()
    };
    match scene {
        Some(sc) => format!("{}:{}", norm_base, sc),
        None => norm_base,
    }
}

#[inline]
fn json_res_string(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s.to_string())
    } else {
        v.as_i64()
            .or_else(|| v.as_u64().map(|n| n as i64))
            .filter(|&n| n > 0)
            .map(|n| n.to_string())
    }
}

/// 从请求体提取目标帧率（兼容顶层与 params / parameters 下的 tarfps / fps / frame_rate）
pub(crate) fn extract_request_fps(body: &Value) -> Option<f64> {
    body.pointer("/params/tarfps")
        .or_else(|| body.get("tarfps"))
        .or_else(|| body.get("fps"))
        .or_else(|| body.get("frame_rate"))
        .or_else(|| body.pointer("/params/fps"))
        .or_else(|| body.pointer("/params/frame_rate"))
        .or_else(|| body.pointer("/parameters/fps"))
        .or_else(|| body.pointer("/parameters/tarfps"))
        .or_else(|| body.pointer("/parameters/frame_rate"))
        .and_then(parse_json_f64)
}

/// 从请求体提取显式声明的规范化分辨率（不含 `size` 图片像素分档，供视频门禁与级联安全复用）。
/// 优先嵌套官方路径（params/parameters/settings、OutputConfig、AiTryOnConfig、谷歌 imageConfig/response_format），
/// 其次根级 resolution / resolution_limit，最后文本指令 --rs/--resolution。
pub fn extract_explicit_resolution(body: &Value) -> Option<String> {
    let raw = [
        body.pointer("/params/resolution"),
        body.pointer("/parameters/resolution"),
        body.pointer("/settings/resolution"),
        body.pointer("/OutputConfig/Resolution"),
        body.pointer("/ImageTask/AiTryOnConfig/Resolution"),
        body.pointer("/generationConfig/imageConfig/imageSize"),
        body.pointer("/generation_config/image_config/image_size"),
        body.pointer("/response_format/image_size"),
        body.get("resolution"),
        body.get("resolution_limit"),
    ]
    .into_iter()
    .flatten()
    .find_map(json_res_string)
    .or_else(|| extract_prompt_resolution(body))?;

    let normalized = normalize_resolution_label(&raw);
    (!normalized.is_empty()).then_some(normalized)
}

/// 从请求体提取规范化分辨率（模型别名路由与请求特征提取共用；显式字段优先，兜底图片 `size` 像素分档）。
pub fn extract_resolution(body: &Value) -> Option<String> {
    extract_explicit_resolution(body).or_else(|| {
        body.get("size")
            .and_then(Value::as_str)
            .and_then(parse_pixel_resolution)
    })
}

/// 从像素尺寸字符串识别分辨率等级（从 forward.rs 移入本特征提取模块）。
/// 支持像素格式（如 "1024x1024"、"2048×1536"）和已有的等级格式（如 "1k"、"2k"、"4k"）。
/// 按最小边长严格判定区间（图片质量由短边决定）：
///   - ≤1024  → "1k"（标准，如 512x512, 1024x1024, 2048x1024）
///   - ≤2048  → "2k"（高清，如 2048x1536, 2048x2048）
///   - >2048  → "4k"（超高清，如 3840x2160, 4096x2304）
///
/// 比例格式（如 "1:1"）和无法解析的输入返回 None。
pub fn parse_pixel_resolution(size: &str) -> Option<String> {
    let s = size.trim().to_lowercase();
    // 已经是分辨率等级格式，直接返回其小写
    if s.ends_with('k') {
        return Some(s);
    }
    // 比例格式（含 ':'）不属于像素分辨率，返回 None
    if s.contains(':') {
        return None;
    }
    // 解析像素尺寸：支持 x、*、× (Unicode 乘号) 分隔符
    let (w_str, h_str) = s
        .split_once('x')
        .or_else(|| s.split_once('*'))
        .or_else(|| s.split_once('×'))?;
    let w = w_str.trim().parse::<u32>().ok()?;
    let h = h_str.trim().parse::<u32>().ok()?;
    let min_edge = w.min(h);
    // 按最小边长判定分辨率等级区间
    Some(if min_edge <= 1024 {
        "1k".to_string()
    } else if min_edge <= 2048 {
        "2k".to_string()
    } else {
        "4k".to_string() // >2048 统一归为 4k
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimated_prompt_does_not_guess_input_detail_overlap() {
        let input_details = [
            UsageTokens { image_tokens: 1, ..Default::default() },
            UsageTokens { audio_tokens: 1, ..Default::default() },
            UsageTokens { audio_cached_tokens: 1, ..Default::default() },
            UsageTokens { cached: 1, ..Default::default() },
            UsageTokens { cache_write: 1, ..Default::default() },
            UsageTokens { cache_write_30m: 1, ..Default::default() },
            UsageTokens { cache_write_12h: 1, ..Default::default() },
            UsageTokens { cache_creation: 1, ..Default::default() },
            UsageTokens { cache_creation_1h: 1, ..Default::default() },
        ];
        for usage in input_details {
            assert!(merchant_estimated_prompt_overlaps_input(&usage, 1));
            assert!(!merchant_estimated_prompt_overlaps_input(&usage, 0));
        }
        let output_only = UsageTokens { completion: 20, output_image_tokens: 10, reasoning_tokens: 5, ..Default::default() };
        assert!(!merchant_estimated_prompt_overlaps_input(&output_only, 10));
    }

    #[cfg(feature = "commercial_plugins")]
    #[test]
    fn merchant_stream_reference_count_uses_reported_maximum() {
        assert_eq!(merchant_stream_image_reference_count("data: {\"usage\":{\"input_images\":1}}\n\ndata: {\"usage\":{\"input_images\":3}}\n\ndata: [DONE]\n"), Some(3));
        assert_eq!(merchant_stream_image_reference_count("data: {\"usage\":{\"input_images\":0}}\n"), Some(0));
        assert_eq!(merchant_stream_image_reference_count("data: {\"usage\":{\"image_count\":\"3\"}}\n"), None);
        assert_eq!(merchant_stream_image_reference_count("data: {\"data\":[{\"url\":\"https://example.test/image\"}]}\n"), None);
        let output = merchant_image_io_response_features(&serde_json::json!({"usage":{"image_count":4}, "images":["https://example.test/output"]}));
        assert_eq!(output.image_ref_count, None);
        assert!(!output.has_image_ref);
        let explicit = merchant_image_io_response_features(&serde_json::json!({"usage":{"input_images":0,"image_count":4}}));
        assert_eq!(explicit.image_ref_count, Some(0));
    }

    #[cfg(feature = "commercial_plugins")]
    #[test]
    fn merchant_snapshot_evidence_keeps_corrupt_named_fields() {
        assert!(!has_merchant_snapshot_evidence(None));
        assert!(!has_merchant_snapshot_evidence(Some(r#"{"locked_merchant":null}"#)));
        assert!(!has_merchant_snapshot_evidence(Some(r#"{"text":"locked_merchant"}"#)));
        assert!(has_merchant_snapshot_evidence(Some(r#"{"locked_merchant":{"merchant_id":7}}"#)));
        assert!(has_merchant_snapshot_evidence(Some(r#"{"locked_merchant":{"merchant_id":7"#)));
        assert!(has_merchant_snapshot_evidence(Some(r#"{"locked_\u006derchant":{"merchant_id":7}}"#)));
        assert!(!has_merchant_snapshot_evidence(Some("invalid other data")));
    }

    #[test]
    fn merchant_pricing_snapshot_survives_roundtrip_and_response_merge() {
        let locked = LockedMerchantPricing { merchant_id: 7, ratio: 1.5, cost_discount: 1.0 };
        let features = ExtractedFeatures { locked_merchant: Some(locked.clone()), ..Default::default() };
        let mut restored: ExtractedFeatures = serde_json::from_str(&serde_json::to_string(&features).unwrap()).unwrap();
        restored.merge(ExtractedFeatures {
            locked_merchant: Some(LockedMerchantPricing { merchant_id: 7, ratio: 2.0, cost_discount: 1.0 }),
            ..Default::default()
        });
        assert_eq!(restored.locked_merchant, Some(locked));
        let old: ExtractedFeatures = serde_json::from_str("{}").unwrap();
        assert!(old.locked_merchant.is_none());
    }

    #[test]
    fn merchant_settlement_amounts_are_not_serialized() {
        let features = ExtractedFeatures {
            merchant_settlement_price: Some(MerchantSettlementPrice { charge: 3.0, base_cost: 2.0, rule_snapshot: None }),
            ..Default::default()
        };
        let value = serde_json::to_value(features).unwrap();
        assert!(value.get("merchant_settlement_price").is_none());
    }

    #[test]
    fn merchant_raw_usage_rejects_overflow_before_i32_parsing() {
        assert!(parse_merchant_usage(r#"{"usage":{"prompt_tokens":12,"completion_tokens":34}}"#).is_some());
        for raw in [
            r#"{"task":{"usage":{"total_tokens":2147483648}}}"#,
            r#"{"data":[{"usage":{"completion_tokens":2147483648}}]}"#,
            r#"{"usage":{"input_images":4294967297}}"#,
            r#"{"task":{"usage":{"InputImageCount":2147483648}}}"#,
            r#"{"data":[{"usage":{"image_count":-1}}]}"#,
            r#"{"parameters":{"input_images":"1"}}"#,
            r#"{"metadata":{"success_count":"4294967297"}}"#,
            r#"{"usage":{"generated_images":4294967297}}"#,
            r#"{"usage":{"output_image_count":"2147483648"}}"#,
            r#"[{"metadata":{"success_count":2147483647}},{"metadata":{"success_count":1}}]"#,
            r#"[[{"metadata":{"success_count":2147483647}}],{"metadata":{"success_count":1}}]"#,
            "data: {\"metadata\":{\"success_count\":\"4294967297\"}}\n",
            r#"{"usage":{"prompt_tokens":2147483648}}"#,
            r#"{"usage":{"prompt_tokens":-1}}"#,
            r#"{"usage":{"prompt_tokens":"100"}}"#,
            r#"{"usage":{"total_output_tokens":2147483647,"total_thought_tokens":1}}"#,
            r#"{"usage":{"prompt_cache_hit_tokens":2147483647,"prompt_cache_miss_tokens":1}}"#,
            r#"{"usageMetadata":{"promptTokenCount":2147483647,"candidatesTokenCount":1}}"#,
            "data: {\"usage\":{\"input_tokens\":2147483647}}\n\ndata: {\"usage\":{\"output_tokens\":1}}\n",
            r#"{"usage":{"input_tokens_by_modality":[{"modality":"image","tokens":2147483647},{"modality":"image","tokens":1}]}}"#,
            r#"{"usage":{"prompt_tokens_details":{"image_tokens":2147483647},"completion_tokens":1}}"#,
            "data: {\"usage\":{\"input_tokens_details\":{\"image_tokens\":2147483647}}}\n\ndata: {\"usage\":{\"output_tokens\":1}}\n",
            r#"{"usage":{"image_tokens":2147483647,"total_tokens":1}}"#,
            r#"{"usage":{"input_tokens_details":{"cache_write_tokens_details":{"ttl_30m_tokens":2147483647,"ttl_12h_tokens":1}}}}"#,
            r#"{"usage":{"cache_creation":{"ephemeral_1h_input_tokens":2147483648}}}"#,
            r#"{"usage":{"tool_usage":{"web_search":{"num_requests":2147483648}}}}"#,
            r#"{"usage":{"prompt_tokens_details":{"cached_tokens":2147483647,"cache_write_tokens":1}}}"#,
            r#"{"usage":{"claude_cache_creation_5_m_tokens":2147483647,"cache_read_input_tokens":1}}"#,
            "data: {\"usage\":{\"total_cached_tokens\":2147483647}}\n\ndata: {\"usage\":{\"cache_write_tokens\":1}}\n",
            "data: {\"usage\":{\"input_tokens_details\":{\"cache_write_tokens_details\":{\"ttl_30m_tokens\":2147483647}}}}\n\ndata: {\"usage\":{\"input_tokens_details\":{\"cache_write_tokens_details\":{\"ttl_12h_tokens\":1}}}}\n",
            r#"{"usage":{"input_tokens":2147483647},"svg_usage":{"input_tokens":1}}"#,
            r#"{"usage":{"output_tokens":1},"svg_usage":{"output_tokens":2147483647}}"#,
            r#"{"usage":{"total_tokens":2147483647},"svg_usage":{"input_tokens":1,"output_tokens":1}}"#,
            r#"{"usage":{"input_tokens":1},"svg_usage":{"output_image_tokens":2}}"#,
            r#"{"usage":{"input_tokens":1},"svg_usage":{"cache_write_tokens":2}}"#,
            "data: {\"input_images\":2147483648}\n",
            "data: {\"usage\":{\"image_tokens\":2147483647}}\n\ndata: {\"usage\":{\"total_tokens\":1}}\n",
        ] { assert!(parse_merchant_usage(raw).is_none(), "{raw}"); }
        assert!(parse_merchant_usage(r#"{"usage":{"input_images":2147483647}}"#).is_some());
        let split_cache = parse_merchant_usage("data: {\"usage\":{\"input_tokens_details\":{\"cache_write_tokens_details\":{\"ttl_30m_tokens\":512}}}}\n\ndata: {\"usage\":{\"input_tokens_details\":{\"cache_write_tokens_details\":{\"ttl_12h_tokens\":1536}}}}\n").unwrap();
        assert_eq!((split_cache.cache_write_30m, split_cache.cache_write_12h), (512, 1536));
        let svg = parse_merchant_usage(r#"{"usage":{"input_tokens":42,"output_tokens":1250,"total_tokens":1292},"svg_usage":{"input_tokens":1180,"output_tokens":3400,"total_tokens":4580}}"#).unwrap();
        assert_eq!((svg.prompt, svg.completion, svg.total), (1222, 4650, 5872));
        assert!(parse_merchant_usage(r#"{"metadata":{"success_count":"3"}}"#).is_some());
        assert!(parse_merchant_usage(r#"{"usage":{"image_count":"3"}}"#).is_some());
        assert!(parse_merchant_usage("data: {\"usage\":{\"image_count\":\"3\"}}\n").is_some());
        assert!(parse_merchant_usage("data: {\"input_images\":2}\n").is_some());
        let task = parse_merchant_usage(r#"{"task":{"usage":{"total_tokens":123}}}"#).unwrap();
        assert_eq!((task.total, task.completion), (123, 123));
        let data = parse_merchant_usage(r#"{"data":[{"usage":{"prompt_tokens":5,"completion_tokens":7}}]}"#).unwrap();
        assert_eq!((data.prompt, data.completion, data.total), (5, 7, 12));
        let preferred = parse_merchant_usage(r#"{"usage":{"total_tokens":10},"task":{"usage":{"total_tokens":20}}}"#).unwrap();
        assert_eq!(preferred.total, 10);
        let mixed = parse_merchant_usage(r#"[{"usage":{"prompt_tokens":5}},{"task":{"usage":{"completion_tokens":7}}}]"#).unwrap();
        assert_eq!((mixed.prompt, mixed.completion, mixed.total), (5, 7, 12));
        assert!(parse_merchant_usage(r#"[{"usage":{"prompt_tokens":2147483647}},{"task":{"usage":{"completion_tokens":1}}}]"#).is_none());
        let mut guard = MerchantUsageGuard::default();
        assert!(observe_merchant_usage(&mut guard, "data: {\"usage\":{\"input_tokens\":2147483647}}\n"));
        assert!(!observe_merchant_usage(&mut guard, "data: {\"usage\":{\"output_tokens\":1}}\n"));
        assert!(!observe_merchant_usage(&mut guard, "data: {\"usage\":{\"input_tokens\":1}}\n"));
    }

    #[test]
    fn merchant_input_endpoints_preserve_the_upstream_split() {
        for (raw, expected) in [
            (r#"{"data":[{"usage":{"total_tokens":123}}]}"#, (123, 0, 123)),
            (r#"{"usage":{"completion_tokens":123}}"#, (0, 123, 123)),
            (r#"{"usage":{"total_tokens":123,"audio_tokens":12}}"#, (0, 0, 123)),
        ] {
            let usage = parse_merchant_usage_with_input_total(raw, true).unwrap();
            assert_eq!((usage.prompt, usage.completion, usage.total), expected);
        }
        assert!(parse_merchant_usage_with_input_total(r#"{"usage":{"total_tokens":2147483648}}"#, true).is_none());
    }

    #[test]
    fn test_anthropic_native_ephemeral_1h_cache_creation() {
        let sse = "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":44,\"cache_creation_input_tokens\":3000,\"cache_read_input_tokens\":0,\"cache_creation\":{\"ephemeral_5m_input_tokens\":1000,\"ephemeral_1h_input_tokens\":2000},\"output_tokens\":2}}}\n\
                   data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":663}}\n";
        let u = parse_usage(sse);
        // 总创建量取 cache_creation_input_tokens，1h 量独立记录供定价引擎按 5m 与 1h 拆分计费
        assert_eq!(u.cache_creation, 3000);
        assert_eq!(u.cache_creation_1h, 2000);
        assert_eq!(u.prompt, 44);
        assert_eq!(u.completion, 663);
        // 无 1h 写入：保持 0
        let u = parse_usage("data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":1,\"cache_creation_input_tokens\":5,\"cache_creation\":{\"ephemeral_5m_input_tokens\":5,\"ephemeral_1h_input_tokens\":0}}}}\n");
        assert_eq!(u.cache_creation, 5);
        assert_eq!(u.cache_creation_1h, 0);
    }

    #[test]
    fn test_context_input_tokens_claude() {
        let u = UsageTokens {
            prompt: 100,
            completion: 50,
            cached: 200,
            cache_creation: 300,
            has_total_tokens: false,
            ..Default::default()
        };
        // Claude 独立缓存语义：上下文总输入 = prompt + cached + cache_creation
        assert_eq!(u.context_input_tokens(), 600);
    }

    #[test]
    fn test_context_input_tokens_openai() {
        let u = UsageTokens {
            prompt: 500,
            completion: 50,
            cached: 200,
            cache_creation: 0,
            has_total_tokens: true,
            ..Default::default()
        };
        // OpenAI 原生包含缓存语义：返回 prompt 自身
        assert_eq!(u.context_input_tokens(), 500);
    }

    #[test]
    fn test_gemini_nano_banana_usage_and_billing() {
        let raw_gemini_usage = serde_json::json!({
            "promptTokenCount": 257,
            "candidatesTokenCount": 2388,
            "totalTokenCount": 3955,
            "promptTokensDetails": [
                { "modality": "TEXT", "tokenCount": 257 }
            ],
            "candidatesTokensDetails": [
                { "modality": "IMAGE", "tokenCount": 1680 }
            ],
            "thoughtsTokenCount": 1310,
            "serviceTier": "standard"
        });

        let openai_usage =
            super::parse_usage_value(&serde_json::json!({ "usageMetadata": raw_gemini_usage }))
                .to_openai_usage(false, "");
        assert_eq!(openai_usage["prompt_tokens"], 257);
        assert_eq!(openai_usage["completion_tokens"], 3698);
        assert_eq!(openai_usage["completion_tokens_details"]["reasoning_tokens"], 1310);
        assert_eq!(openai_usage["completion_tokens_details"]["image_tokens"], 1680);
        assert_eq!(openai_usage["output_image_tokens"], 1680);

        let mut u = UsageTokens::default();
        super::apply_usage_max(&mut u, &openai_usage);
        assert_eq!(u.prompt, 257);
        assert_eq!(u.completion, 3698);
        assert_eq!(u.output_image_tokens, 1680);
        assert_eq!(u.reasoning_tokens, 1310);

        // 验证全双工多模态计费公式计算结果
        let text_prompt = (u.prompt - u.image_tokens).max(0);
        let thoughts = u.reasoning_tokens;
        let text_completion = (u.completion - u.output_image_tokens - thoughts).max(0);
        let p_rate = 1.5;
        let c_rate = 7.5;
        let img_comp_rate = 30.0;
        let cost_raw = (text_prompt as f64 * p_rate
            + (text_completion + thoughts) as f64 * c_rate
            + u.output_image_tokens as f64 * img_comp_rate)
            / 1_000_000.0;
        assert!((cost_raw - 0.0659205).abs() < 1e-6);
    }

    #[test]
    fn test_gemini_multimodal_billing_with_thoughts_and_image() {
        let raw_gemini_usage = serde_json::json!({
            "promptTokenCount": 6,
            "candidatesTokenCount": 1209,
            "totalTokenCount": 1354,
            "promptTokensDetails": [
                { "modality": "TEXT", "tokenCount": 6 }
            ],
            "candidatesTokensDetails": [
                { "modality": "IMAGE", "tokenCount": 1120 }
            ],
            "thoughtsTokenCount": 139,
            "serviceTier": "standard"
        });

        let openai_usage =
            super::parse_usage_value(&serde_json::json!({ "usageMetadata": raw_gemini_usage }))
                .to_openai_usage(false, "");
        let mut u = UsageTokens::default();
        super::apply_usage_max(&mut u, &openai_usage);

        assert_eq!(u.prompt, 6);
        assert_eq!(u.output_image_tokens, 1120);
        assert_eq!(u.reasoning_tokens, 139);

        let text_prompt = (u.prompt - u.image_tokens).max(0);
        let text_completion = (u.completion - u.output_image_tokens).max(0);
        let thoughts = u.reasoning_tokens.min(text_completion);
        let pure_text = text_completion - thoughts;
        assert_eq!(text_prompt, 6);
        assert_eq!(pure_text, 89);
        assert_eq!(thoughts, 139);
        assert_eq!(text_prompt + pure_text + thoughts + u.output_image_tokens, 1354);

        let p_rate = 0.1;
        let c_rate = 0.05;
        let img_comp_rate = 0.4;
        let cost_raw = (text_prompt as f64 * p_rate
            + text_completion as f64 * c_rate
            + u.output_image_tokens as f64 * img_comp_rate)
            / 1_000_000.0;
        assert!((cost_raw - 0.00046).abs() < 1e-8);
    }

    #[test]
    fn test_extract_resolution_comprehensive() {
        use super::extract_resolution;

        // 1. 根级字符串与数字型 resolution
        assert_eq!(
            extract_resolution(&serde_json::json!({ "resolution": "1080p" })),
            Some("1080p".into())
        );
        assert_eq!(
            extract_resolution(&serde_json::json!({ "resolution": 720 })),
            Some("720p".into())
        );

        // 2. 阿里 DashScope parameters & 快手可灵 settings
        assert_eq!(
            extract_resolution(&serde_json::json!({ "parameters": { "resolution": "720P" } })),
            Some("720p".into())
        );
        assert_eq!(
            extract_resolution(&serde_json::json!({ "settings": { "resolution": "1080p" } })),
            Some("1080p".into())
        );

        // 3. MiniMax OutputConfig 与腾讯云 AiTryOnConfig
        assert_eq!(
            extract_resolution(&serde_json::json!({ "OutputConfig": { "Resolution": "1080P" } })),
            Some("1080p".into())
        );
        assert_eq!(
            extract_resolution(
                &serde_json::json!({ "ImageTask": { "AiTryOnConfig": { "Resolution": "1K" } } })
            ),
            Some("1k".into())
        );

        // 4. 谷歌官方 imageConfig（同时支持驼峰与下划线）
        assert_eq!(
            extract_resolution(&serde_json::json!({
                "generationConfig": { "imageConfig": { "imageSize": "2K" } }
            })),
            Some("2k".into())
        );
        assert_eq!(
            extract_resolution(&serde_json::json!({
                "generation_config": { "image_config": { "image_size": "2K" } }
            })),
            Some("2k".into())
        );

        // 5. OpenAI 根级 size（仅 extract_resolution 兜底；extract_explicit_resolution 必须隔离 size 防止视频被误判为 1k）
        assert_eq!(
            extract_resolution(&serde_json::json!({ "size": "1024x1024" })),
            Some("1k".into())
        );
        assert_eq!(
            extract_resolution(&serde_json::json!({ "size": "3840x2160" })),
            Some("4k".into())
        );
        assert_eq!(
            super::extract_explicit_resolution(&serde_json::json!({ "size": "1280x720" })),
            None
        );
        assert_eq!(
            super::extract_explicit_resolution(&serde_json::json!({ "resolution_limit": 2160 })),
            Some("2160p".into())
        );
    }

    #[test]
    fn test_tokenhub_hunyuan_image_count_and_usage() {
        let v3_resp = r#"{
            "created": 1785125529,
            "data": [{ "url": "https://example.com/v3.png" }],
            "tokenhub_usage": { "total_tokens": 1024 }
        }"#;
        assert_eq!(count_response_images(v3_resp), Some(1));
        let u3 = parse_usage(v3_resp);
        assert_eq!(u3.total, 1024);
        assert_eq!(u3.completion, 1024);
        assert_eq!(u3.prompt, 0);

        let v35_resp = r#"{
            "choices": [{
                "delta": {
                    "type": "image",
                    "image": { "url": "https://example.com/v35.png" }
                }
            }],
            "usage": { "total_tokens": 20000 }
        }"#;
        assert_eq!(count_response_images(v35_resp), Some(1));
        let u35 = parse_usage(v35_resp);
        assert_eq!(u35.total, 20000);
        assert_eq!(u35.completion, 20000);
        assert_eq!(u35.prompt, 0);
    }

    #[test]
    fn test_google_interactions_usage_and_images() {
        let resp = r#"{
            "id": "v1_inter_123",
            "object": "interaction",
            "status": "completed",
            "steps": [{
                "type": "model_output",
                "content": [
                    { "type": "text", "text": "Here is your image" },
                    { "type": "image", "data": "iVBORw0KGgoAAAANSUhEUg==", "mime_type": "image/png" }
                ]
            }],
            "usage": {
                "total_input_tokens": 300,
                "total_output_tokens": 1290,
                "total_thought_tokens": 110,
                "total_cached_tokens": 50,
                "total_tokens": 1700,
                "input_tokens_by_modality": [{ "modality": "image", "tokens": 258 }],
                "output_tokens_by_modality": [{ "modality": "image", "tokens": 1290 }]
            }
        }"#;
        assert_eq!(count_response_images(resp), Some(1));
        let u = parse_usage(resp);
        assert_eq!(u.prompt, 300);
        assert_eq!(u.completion, 1400);
        assert_eq!(u.reasoning_tokens, 110);
        assert_eq!(u.cached, 50);
        assert_eq!(u.image_tokens, 258);
        assert_eq!(u.output_image_tokens, 1290);
        assert_eq!(u.total, 1700);

        let req = serde_json::json!({
            "model": "gemini-3.1-flash-image-preview",
            "input": [
                { "type": "text", "text": "Edit this image" },
                { "type": "image", "data": "abc", "mime_type": "image/png" }
            ],
            "response_format": { "type": "image", "image_size": "2K" }
        });
        let feats = extract_request_features(&req);
        assert_eq!(feats.image_ref_count, Some(1));
        assert_eq!(extract_resolution(&req), Some("2k".into()));

        // 验证 SSE 流式下 step.delta 图片计数与 interaction.completed 用量提取
        let sse_resp = concat!(
            "event: step.start\n",
            "data: {\"index\":1,\"step\":{\"type\":\"model_output\"},\"event_type\":\"step.start\"}\n\n",
            "event: step.delta\n",
            "data: {\"index\":1,\"delta\":{\"mime_type\":\"image/jpeg\",\"data\":\"/9j/4AAQSkZJRg==\",\"type\":\"image\"},\"event_type\":\"step.delta\"}\n\n",
            "event: step.stop\n",
            "data: {\"index\":1,\"event_type\":\"step.stop\"}\n\n",
            "event: interaction.completed\n",
            "data: {\"interaction\":{\"id\":\"v1_inter_sse\",\"status\":\"completed\",\"usage\":{\"total_tokens\":1401,\"total_input_tokens\":3,\"total_output_tokens\":1398,\"output_tokens_by_modality\":[{\"modality\":\"image\",\"tokens\":1290}]}}}\n\n",
            "data: [DONE]\n\n"
        );
        assert_eq!(count_response_images(sse_resp), Some(1));
        let sse_u = parse_usage(sse_resp);
        assert_eq!(sse_u.prompt, 3);
        assert_eq!(sse_u.completion, 1398);
        assert_eq!(sse_u.output_image_tokens, 1290);
        assert_eq!(sse_u.total, 1401);
    }

    #[test]
    fn test_video_duration_extraction_and_prompt_flags() {
        let f_str = extract_request_features(&serde_json::json!({ "duration": "10s" }));
        assert_eq!(f_str.duration_seconds, Some(10.0));

        let f_prompt = extract_request_features(&serde_json::json!({
            "prompt": "一只猫在奔跑 --ratio 16:9 --dur 12"
        }));
        assert_eq!(f_prompt.duration_seconds, Some(12.0));

        let f_content = extract_request_features(&serde_json::json!({
            "content": [
                { "type": "text", "text": "a dog swimming --duration=10s" }
            ]
        }));
        assert_eq!(f_content.duration_seconds, Some(10.0));

        let f_auto = extract_request_features(&serde_json::json!({
            "content": [
                { "type": "text", "text": "auto length --dur -1" }
            ]
        }));
        assert_eq!(f_auto.duration_seconds, Some(-1.0));

        let mut f_settle = f_auto;
        let resp = serde_json::json!({
            "content": [
                { "type": "text", "text": "auto length --dur -1" }
            ],
            "result": {
                "duration": 8.0,
                "resolution": "1080p"
            }
        });
        f_settle.merge_settlement_response(&resp, "{}", "视频", true);
        assert_eq!(f_settle.duration_seconds, Some(8.0));

        // 腾讯云优先提取 Output.Usage.OutputSeconds 权威计费时长，不受 MetaData.Duration 微小物理偏差干扰
        let tc_resp = serde_json::json!({
            "Response": {
                "AigcVideoTask": {
                    "Output": {
                        "Usage": {
                            "OutputSeconds": 3.0
                        },
                        "FileInfos": [
                            {
                                "MetaData": {
                                    "Duration": 3.041667,
                                    "Width": 1280,
                                    "Height": 720
                                }
                            }
                        ]
                    }
                }
            }
        });
        let mut f_tc = ExtractedFeatures::default();
        f_tc.merge_settlement_response(&tc_resp, "{}", "视频", true);
        assert_eq!(f_tc.duration_seconds, Some(3.0));

        // 可灵 4.0 终态优先采信 data[0].usage.{input_duration,output_duration}，不被 outputs[].duration 覆写且不被顶层网关 usage.total_tokens 遮蔽
        let kling4_resp = serde_json::json!({
            "code": 0,
            "data": [{
                "id": "kling4-task-1",
                "status": "succeeded",
                "outputs": [{ "type": "video", "url": "https://kling.mp4", "duration": "5.04" }],
                "usage": { "input_duration": "8.03", "output_duration": "5" }
            }],
            "tokenhub_usage": { "total_tokens": 945000 },
            "usage": { "total_tokens": 945000 }
        });
        let mut f_k4 = ExtractedFeatures::default();
        f_k4.merge_settlement_response(&kling4_resp, "{}", "视频", true);
        assert_eq!(f_k4.duration_seconds, Some(5.0));
        assert_eq!(f_k4.video_ref_seconds, Some(8.03));

        // 无 usage.output_duration 时仍回退读取 outputs[0].duration
        let kling3_resp = serde_json::json!({
            "code": 0,
            "data": [{
                "id": "kling3-task-1",
                "status": "succeeded",
                "outputs": [{ "type": "video", "url": "https://kling.mp4", "duration": "10" }]
            }]
        });
        let mut f_k3 = ExtractedFeatures::default();
        f_k3.merge_settlement_response(&kling3_resp, "{}", "视频", true);
        assert_eq!(f_k3.duration_seconds, Some(10.0));
    }

    #[test]
    fn test_extract_request_features_image_ref_count() {
        // 1. 厂商统一优先级匹配（First-Hit-Wins: image => image_urls => image_url => images）
        let f_first = extract_request_features(&serde_json::json!({
            "image": "https://ex.com/single.png",
            "image_urls": ["https://ex.com/1.png", "https://ex.com/2.png"]
        }));
        assert_eq!(f_first.image_ref_count, Some(1));
        assert!(f_first.has_image_ref);

        let f_multi = extract_request_features(&serde_json::json!({
            "image_urls": ["https://ex.com/1.png", "https://ex.com/2.png"]
        }));
        assert_eq!(f_multi.image_ref_count, Some(2));
        assert!(f_multi.has_image_ref);

        // 2. 单图字段正常提取
        let f_single = extract_request_features(&serde_json::json!({
            "image": "https://ex.com/single.png"
        }));
        assert_eq!(f_single.image_ref_count, Some(1));
        assert!(f_single.has_image_ref);

        // 3. 穿透回退：null / 空字符串不阻塞后续低优先级有效参数
        let f_penetrate = extract_request_features(&serde_json::json!({
            "images": null,
            "image_urls": "",
            "image_url": "https://ex.com/fallback.png"
        }));
        assert_eq!(f_penetrate.image_ref_count, Some(1));
        assert!(f_penetrate.has_image_ref);

        // 4. 媒体对象格式（{"url": "..."}）支持
        let f_obj = extract_request_features(&serde_json::json!({
            "image": { "url": "https://ex.com/obj.png" }
        }));
        assert_eq!(f_obj.image_ref_count, Some(1));
        assert!(f_obj.has_image_ref);

        // 5. 混合类型数组（对象与字符串）及空项过滤
        let f_mixed = extract_request_features(&serde_json::json!({
            "images": [
                { "url": "https://ex.com/1.png" },
                "",
                null,
                "https://ex.com/2.png"
            ]
        }));
        assert_eq!(f_mixed.image_ref_count, Some(2));
        assert!(f_mixed.has_image_ref);

        // 6. 无图片参考时状态自洽（None 与 false）
        let f_none = extract_request_features(&serde_json::json!({
            "prompt": "generate a cat"
        }));
        assert_eq!(f_none.image_ref_count, None);
        assert!(!f_none.has_image_ref);

        // 7. 腾讯云 FileInfos 中的 FirstFrame 与 LastFrame 首尾帧特征提取（且排除 Audio 音频）
        let f_tc_file_infos = extract_request_features(&serde_json::json!({
            "FileInfos": [
                { "Category": "Image", "Usage": "FirstFrame", "Url": "https://ex.com/first.png" },
                { "Category": "Image", "Usage": "LastFrame", "Url": "https://ex.com/last.png" },
                { "Category": "Audio", "Usage": "Reference", "Url": "https://ex.com/bgm.mp3" }
            ]
        }));
        assert_eq!(f_tc_file_infos.image_ref_count, Some(2));
        assert!(f_tc_file_infos.has_image_ref);
    }

    #[test]
    fn test_tencent_image_fallback_resolution_and_size_billing() {
        // 真实数据复现：用户请求传入非法 size="12k"，腾讯云 VOD 回退默认生成 1360x768 (1k)
        let user_req = serde_json::json!({
            "prompt": "中华狗子",
            "size": "12k",
            "watermark": true
        });
        let upstream_req = serde_json::json!({
            "ExtInfo": "{\"AdditionalParameters\":\"{\\\"watermark\\\":true}\"}",
            "ModelName": "Kling",
            "ModelVersion": "3.0",
            "OutputConfig": {
                "LogoAdd": "Enabled",
                "Resolution": "12K"
            },
            "Prompt": "中华狗子",
            "SubAppId": 1250000000
        });
        let task_id = "1250000000-AigcImageTask-00000000000000000000000000000001t";
        let tc_raw_resp = serde_json::json!({
            "Response": {
                "Status": "FINISH",
                "TaskType": "AigcImageTask",
                "AigcImageTask": {
                    "TaskId": task_id,
                    "Status": "FINISH",
                    "ErrCode": 0,
                    "Output": {
                        "FileInfos": [{
                            "FileUrl": "https://cdn.example.com/vod/demo/aigcImageGenFile.png",
                            "MetaData": {
                                "AudioDuration": 0,
                                "AudioStreamSet": [],
                                "Bitrate": 0,
                                "Container": "png_pipe",
                                "Duration": 0,
                                "Height": 768,
                                "Md5": "",
                                "Rotate": 0,
                                "Size": 1377367,
                                "VideoDuration": 0,
                                "VideoStreamSet": [{
                                    "Bitrate": 0,
                                    "Codec": "png",
                                    "Fps": 25,
                                    "Height": 768,
                                    "Width": 1360
                                }],
                                "Width": 1360
                            }
                        }]
                    }
                }
            }
        });

        // 1. 同步轮询经 format_openai 转换后，data[0].size 保持与火山图片一致写入 "1360x768"
        let formatted_resp = crate::relay::response_formatter::format_openai(
            "图片",
            &tc_raw_resp.to_string(),
            true,
            Some(task_id),
        );
        let formatted_val: Value = serde_json::from_str(&formatted_resp).unwrap();
        assert_eq!(formatted_val["data"][0]["size"], "1360x768");

        // 2. features_from_values 提取计费特征：size 更新为 "1360x768"，resolution 从 "12k" 修正为 "1k"
        let feats = features_from_values(
            Some(&user_req),
            Some(&upstream_req),
            Some(&formatted_resp),
        );
        assert_eq!(feats.size.as_deref(), Some("1360x768"));
        assert_eq!(feats.resolution.as_deref(), Some("1k"));
        assert_eq!(feats.image_count, Some(1));

        // 3. 计费规则验证：命中 1k 阶梯（0.1），不再因 "12k" 兜底最高阶梯（4k=0.4）
        let rule = serde_json::from_value::<crate::models::BillingRule>(serde_json::json!({
            "id": 1, "name": "腾讯云可灵生图计费", "billing_type": "requests",
            "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
            "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
            "fixed_rate": 0.0, "duration_rate": 0.0, "billing_rule": "image_resolution",
            "pricing_tiers": serde_json::json!([
                { "resolution": "1k", "rate": 0.1, "enabled": true },
                { "resolution": "2k", "rate": 0.2, "enabled": true },
                { "resolution": "4k", "rate": 0.4, "enabled": true }
            ]).to_string(),
            "extended_config": "{}",
            "is_active": 1, "is_system": 1, "pid": "1", "pricing_type": "requests",
            "sort_order": 0, "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
            "applied_multiplier": 1.0,
        }))
        .unwrap();
        let (cost, detail) = crate::relay::pricing::compute_cost(
            None,
            Some(&rule),
            &UsageTokens::default(),
            1.0,
            &feats,
        );
        assert!((cost - 0.1).abs() < 1e-6);
        assert!(detail.contains("命中分辨率阶梯 1k"), "unexpected detail: {}", detail);

        // 4. 异步轮询结算 merge_settlement_response 同样支持从原生响应修正 size 与 resolution
        let mut async_feats = extract_request_features(&user_req);
        assert_eq!(async_feats.resolution.as_deref(), Some("12k"));
        async_feats.merge_settlement_response(&tc_raw_resp, &formatted_resp, "图片", true);
        assert_eq!(async_feats.size.as_deref(), Some("1360x768"));
        assert_eq!(async_feats.resolution.as_deref(), Some("1k"));

        // 5. 腾讯云视频 AigcVideoTask：Category 优先提取（如 540p/768p），缺省按宽高面积收敛（如 816x1088 -> 720p, 2560x1440 -> 2k）
        let make_tc_video = |cat: Option<&str>, w: u64, h: u64| {
            serde_json::json!({
                "Response": {
                    "TaskType": "AigcVideoTask",
                    "AigcVideoTask": {
                        "Output": {
                            "Usage": {
                                "OutputSeconds": 5.0,
                                "SpecificationUsages": cat.map(|c| vec![serde_json::json!({ "Category": c })]).unwrap_or_default()
                            },
                            "FileInfos": [{ "MetaData": { "Width": w, "Height": h, "Duration": 5.02 } }]
                        }
                    }
                }
            })
        };
        for (req_res, cat, w, h, expected) in [
            ("12k", None, 2560, 1440, "2k"),
            ("2309p", Some("aigc_video_viduq3_refer_540"), 960, 528, "540p"),
            ("768p", Some("aigc_video_hailuoh3_768"), 1360, 768, "768p"),
            ("720p", None, 816, 1088, "720p"),
        ] {
            let mut video_feats = extract_request_features(&serde_json::json!({ "resolution": req_res }));
            video_feats.merge_settlement_response(&make_tc_video(cat, w, h), "{}", "视频", true);
            assert_eq!(video_feats.duration_seconds, Some(5.0));
            assert_eq!(video_feats.resolution.as_deref(), Some(expected));
        }

        // 6. 火山方舟图片原有行为零影响验证（data[0].size = "2048x2048" -> size="2048x2048", resolution="2k"）
        let volc_resp = serde_json::json!({
            "created": 1793182938,
            "data": [{ "url": "https://ark-content.tos.volces.com/img.png", "size": "2048x2048" }],
            "usage": { "generated_images": 1, "total_tokens": 1024 }
        })
        .to_string();
        let volc_feats = features_from_values(
            Some(&serde_json::json!({ "prompt": "cat", "size": "2K" })),
            None,
            Some(&volc_resp),
        );
        assert_eq!(volc_feats.size.as_deref(), Some("2048x2048"));
        assert_eq!(volc_feats.resolution.as_deref(), Some("2k"));
        assert_eq!(volc_feats.image_count, Some(1));
    }

    #[test]
    fn test_sanitize_base64_keep_prefix_preserves_image_counting_and_usage() {
        let big_b64 = "A".repeat(2048);
        let gemini_md_line = format!(
            "data: {}",
            serde_json::json!({
                "candidates": [{
                    "content": {
                        "parts": [{ "text": format!("![image](data:image/png;base64,{})", big_b64) }]
                    }
                }]
            })
        );
        let inline_line = format!(
            "data: {}",
            serde_json::json!({
                "candidates": [{
                    "content": {
                        "parts": [{ "inlineData": { "mimeType": "image/png", "data": big_b64 } }]
                    }
                }]
            })
        );
        let usage_line = r#"data: {"usageMetadata":{"promptTokenCount":18,"candidatesTokenCount":1290,"totalTokenCount":1308}}"#;

        let s_md = crate::relay::proxy::sanitize_base64_keep_prefix(&gemini_md_line);
        let s_inline = crate::relay::proxy::sanitize_base64_keep_prefix(&inline_line);
        assert!(s_md.len() < 200, "sanitized markdown line should be compact");
        assert!(s_inline.len() < 200, "sanitized inline line should be compact");
        assert!(s_md.contains("](data:image/png;base64,base64数据"));

        let combined_md = format!("{}\n{}\n", s_md, usage_line);
        assert_eq!(count_response_images(&combined_md), Some(1));
        let u = parse_usage(&combined_md);
        assert_eq!(u.prompt, 18);
        assert_eq!(u.completion, 1290);

        let combined_inline = format!("{}\n{}\n", s_inline, usage_line);
        assert_eq!(count_response_images(&combined_inline), Some(1));
    }

    #[test]
    fn test_gemini_json_array_stream_usage_and_image_count() {
        let resp = r#"[
  {
    "candidates": [
      {
        "content": {
          "parts": [
            {
              "inlineData": {
                "mimeType": "image/jpeg",
                "data": "base64数据"
              },
              "thoughtSignature": "base64数据"
            }
          ],
          "role": "model"
        },
        "finishReason": "STOP",
        "index": 0
      }
    ],
    "usageMetadata": {
      "promptTokenCount": 19,
      "candidatesTokenCount": 1210,
      "totalTokenCount": 1381,
      "promptTokensDetails": [{ "modality": "TEXT", "tokenCount": 19 }],
      "candidatesTokensDetails": [{ "modality": "IMAGE", "tokenCount": 1120 }],
      "thoughtsTokenCount": 152,
      "serviceTier": "standard"
    },
    "modelVersion": "gemini-3-pro-image",
    "responseId": "uSfmavebFJGhrfcPvZb5-AU"
  }
]"#;
        let mut features = ExtractedFeatures::default();
        let u = enrich_features_from_response(&mut features, resp);
        assert_eq!(features.image_count, Some(1));
        assert_eq!(u.prompt, 19);
        assert_eq!(u.completion, 1210 + 152);
        assert_eq!(u.total, 19 + 1210 + 152);
        assert_eq!(u.output_image_tokens, 1120);
        assert_eq!(u.reasoning_tokens, 152);
        assert!(extract_usage_json_string(resp).is_some());
    }

    #[test]
    fn test_request_features_ignore_spoofed_usage_and_negative_duration() {
        let spoofed_req = serde_json::json!({
            "model": "seedance-1-0",
            "duration": -10000,
            "image": ["https://example.com/1.png", "https://example.com/2.png"],
            "input_images": 1,
            "usage": {
                "input_images": 0,
                "generated_images": 0,
                "output_seconds": 0.01
            }
        });
        let req_f = extract_request_features(&spoofed_req);
        assert_eq!(req_f.image_ref_count, Some(2));
        assert_eq!(req_f.image_count, None);
        assert_eq!(req_f.duration_seconds, None);

        let adaptive_req = serde_json::json!({
            "model": "seedance-1-0",
            "duration": -1
        });
        let adaptive_f = extract_request_features(&adaptive_req);
        assert_eq!(adaptive_f.duration_seconds, Some(-1.0));
    }

    #[test]
    fn test_arklin_nested_features_and_merge_fps() {
        let req = serde_json::json!({
            "model": "ark-video-sr-standard",
            "video_url": "https://example.com/demo.mp4"
        });
        let upstream = serde_json::json!({
            "model": "Ark-Video-SuperResolution-With-FrameInterpolate",
            "input": {
                "video_url": "https://example.com/demo.mp4"
            },
            "params": {
                "resolution": "2K",
                "mode": "standard",
                "tarfps": 60
            }
        });
        let merged = features_from_values(Some(&req), Some(&upstream), None);
        assert!(merged.has_video);
        assert_eq!(merged.resolution.as_deref(), Some("2k"));
        assert_eq!(merged.fps, Some(60.0));
    }

    #[test]
    fn test_gpt_chat_and_responses_dual_protocol_usage_and_features() {
        // 1. Responses API 请求（prompt_cache_options.ttl="12h" 与 service_tier="auto"）
        //    + response.completed SSE 事件（含 cache_write_tokens_details、response.service_tier="priority"、response.tool_usage.web_search.num_requests）
        let req_json = serde_json::json!({
            "model": "gpt-5.6",
            "service_tier": "auto",
            "prompt_cache_options": { "ttl": "12h" },
            "input": "长文档前缀..."
        });
        let sse_resp = r#"event: response.created
data: {"type":"response.created","response":{"id":"resp_1","service_tier":"auto"}}

event: response.completed
data: {"type":"response.completed","response":{"id":"resp_1","service_tier":"priority","output":[{"type":"web_search_call","id":"ws_1","action":{"type":"search"}},{"type":"web_search_call","id":"ws_2","action":{"type":"open_page"}}],"usage":{"input_tokens":4096,"output_tokens":256,"total_tokens":4352,"input_tokens_details":{"cached_tokens":1024,"cache_write_tokens":2048,"cache_write_tokens_details":{"ttl_30m_tokens":512,"ttl_12h_tokens":1536}}},"tool_usage":{"web_search":{"num_requests":1}}}}
"#;
        let mut feat = extract_request_features(&req_json);
        assert_eq!(feat.cache_ttl.as_deref(), Some("12h"));
        assert_eq!(feat.service_tier.as_deref(), Some("auto"));

        // 流式路径直接通过 parse_usage + enrich_features_from_usage 合并响应侧 service_tier 与 web_search
        let u = parse_usage(sse_resp);
        enrich_features_from_usage(&mut feat, &u);
        assert_eq!(feat.service_tier.as_deref(), Some("priority"));
        assert_eq!(feat.web_search, Some(1));
        assert_eq!(u.prompt, 4096);
        assert_eq!(u.completion, 256);
        assert_eq!(u.cached, 1024);
        assert_eq!(u.cache_write, 2048);
        assert_eq!(u.cache_write_30m, 512);
        assert_eq!(u.cache_write_12h, 1536);
        assert_eq!(u.web_search, 1);

        // 2. 非计费的 output[].web_search_call（如 open_page）且无 tool_usage 时，绝不误计搜索次数
        let resp_no_billable_ws = serde_json::json!({
            "id": "resp_2",
            "service_tier": "flex",
            "output": [
                { "type": "web_search_call", "id": "ws_open", "action": { "type": "open_page" } }
            ],
            "usage": {
                "input_tokens": 1000,
                "output_tokens": 100,
                "total_tokens": 1100
            }
        })
        .to_string();
        let mut feat2 = ExtractedFeatures::default();
        let u2 = enrich_features_from_response(&mut feat2, &resp_no_billable_ws);
        assert_eq!(feat2.service_tier.as_deref(), Some("flex"));
        assert_eq!(u2.web_search, 0);
        assert_eq!(feat2.web_search, None);
    }

    #[test]
    fn test_gpt_image_svg_dual_stage_usage_accumulation() {
        let resp = serde_json::json!({
            "created": 1730764800,
            "output_format": "svg",
            "data": [{ "b64_json": "PHN2Zy8+" }],
            "usage": {
                "input_tokens": 42,
                "input_tokens_details": { "image_tokens": 0, "text_tokens": 42 },
                "output_tokens": 1250,
                "output_tokens_details": {
                    "image_tokens": 0,
                    "text_tokens": 1250,
                    "reasoning_tokens": 128
                },
                "total_tokens": 1292
            },
            "svg_usage": {
                "model": "gpt-5.6-terra",
                "input_tokens": 1180,
                "output_tokens": 3400,
                "reasoning_tokens": 256,
                "total_tokens": 4580
            }
        })
        .to_string();
        let u = parse_usage(&resp);
        assert_eq!(u.prompt, 1222);
        assert_eq!(u.completion, 4650);
        assert_eq!(u.reasoning_tokens, 384);
        assert_eq!(u.total, 5872);
        assert!(u.has_total_tokens);
    }

    #[test]
    fn test_image_count_overflow_clamp_and_response_service_tier_override() {
        // n = 2^32 (4294967296) 不得因 i32 截断归零
        let overflow_req = serde_json::json!({
            "model": "gpt-image-1",
            "n": 4_294_967_296_i64,
            "off_peak": true
        });
        let mut feat = extract_request_features(&overflow_req);
        assert_eq!(feat.image_count, Some(100));
        assert_eq!(feat.service_tier.as_deref(), Some("flex"));

        // 在线同步/流式清除客户端自报 flex，仅信任上游响应显式回传
        feat.clear_unverified_flex();
        assert_eq!(feat.service_tier, None);

        let _ = enrich_features_from_response(
            &mut feat,
            r#"{"id":"chatcmpl-1","usage":{"prompt_tokens":10,"completion_tokens":5}}"#,
        );
        assert_eq!(feat.service_tier, None);

        let _ = enrich_features_from_response(
            &mut feat,
            "data: {\"id\":\"1\",\"service_tier\":\"flex\",\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":5}}\n\n",
        );
        assert_eq!(feat.service_tier.as_deref(), Some("flex"));

        let _ = enrich_features_from_response(
            &mut feat,
            r#"{"id":"chatcmpl-2","service_tier":"default","usage":{"prompt_tokens":10,"completion_tokens":5}}"#,
        );
        assert_eq!(feat.service_tier.as_deref(), Some("default"));

        // Responses 首帧 service_tier="auto" 断流时，绝不冲掉请求侧高速加价档位 "priority"，且大写档位自动归一化小写
        let mut prio_feat = extract_request_features(&serde_json::json!({
            "model": "gpt-5.6",
            "service_tier": "Priority"
        }));
        assert_eq!(prio_feat.service_tier.as_deref(), Some("priority"));
        let _ = enrich_features_from_response(
            &mut prio_feat,
            "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"r1\",\"service_tier\":\"auto\"}}\n\n",
        );
        assert_eq!(prio_feat.service_tier.as_deref(), Some("priority"));
        let _ = enrich_features_from_response(
            &mut prio_feat,
            "data: {\"id\":\"r2\",\"service_tier\":\"FLEX\"}\n\n",
        );
        assert_eq!(prio_feat.service_tier.as_deref(), Some("flex"));

        // Anthropic Fast Mode 仅认上游响应 usage.speed="fast"，不信客户端请求 speed；块级 1h TTL 正常识别
        let mut anth_fast = extract_request_features(&serde_json::json!({
            "model": "claude-opus-4-6",
            "speed": "fast",
            "messages": [{"role": "user", "content": [{"type": "text", "text": "hi", "cache_control": {"type": "ephemeral", "ttl": "1h"}}]}]
        }));
        assert_eq!(anth_fast.service_tier, None);
        assert_eq!(anth_fast.cache_ttl.as_deref(), Some("1h"));
        let _ = enrich_features_from_response(
            &mut anth_fast,
            "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":100,\"output_tokens\":1,\"speed\":\"fast\"}}}\n\n",
        );
        assert_eq!(anth_fast.service_tier.as_deref(), Some("fast"));

        // features_from_values 先清除客户端 request 未验证的异构 flex，仅当实际发往上游的 upstream 开启时才保留
        let spoofed_async = features_from_values(
            Some(&serde_json::json!({ "OutputConfig": {"OffPeak": "Enabled"} })),
            Some(&serde_json::json!({ "resolution": "1080p" })),
            None,
        );
        assert_eq!(spoofed_async.service_tier, None);
    }

    #[test]
    fn test_volc_seedream_layer_decomposition_merge_and_per_image_sizes() {
        let client_req = serde_json::json!({
            "model": "doubao-seedream-5-0-pro-260628",
            "prompt": "拆分海报图层"
        });
        let upstream_req = serde_json::json!({
            "model": "doubao-seedream-5-0-pro-260628",
            "prompt": "拆分海报图层",
            "image": "https://example.com/ref.png",
            "layer_decomposition": true
        });
        // 含 1 张底图 + 2 张子图层 + 1 个审核未通过无 URL 项
        let resp = serde_json::json!({
            "model": "doubao-seedream-5-0-pro-260628",
            "data": [
                { "url": "https://tos.volces.com/base.jpeg", "size": "2048x2048", "z_index": 0 },
                { "url": "https://tos.volces.com/layer_1.png", "size": "844x171", "z_index": 1 },
                { "url": "https://tos.volces.com/layer_2.png", "size": "420x48", "z_index": 2 },
                { "error": { "code": "OutputImageSensitiveContentDetected", "message": "blocked" } }
            ],
            "usage": { "input_images": 1, "generated_images": 3, "output_tokens": 16000, "total_tokens": 16000 }
        })
        .to_string();

        let feat = features_from_values(Some(&client_req), Some(&upstream_req), Some(&resp));
        assert!(feat.layer_decomposition);
        assert_eq!(feat.image_ref_count, Some(1));
        assert_eq!(feat.image_count, Some(3));
        assert_eq!(
            feat.output_image_sizes,
            vec!["2048x2048", "844x171", "420x48"]
        );
    }

    #[test]
    fn test_gemini_full_metadata_and_openai_cascade_roundtrip() {
        // 1. Vertex AI 流式响应：分离帧 groundingMetadata（含重复查询词去重）+ toolUsePromptTokenCount
        //    + AUDIO/IMAGE 模态与缓存拆分 + ON_DEMAND_PRIORITY
        let sse = concat!(
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"查一下\"}]},\"groundingMetadata\":{\"webSearchQueries\":[\"rust async\",\"  \",\"gemini pricing\"]}}]}\n",
            "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"结果\"}]},\"groundingMetadata\":{\"webSearchQueries\":[\"gemini pricing\",\"vertex trafficType\"]}}],\"usageMetadata\":{\"promptTokenCount\":250000,\"toolUsePromptTokenCount\":10000,\"cachedContentTokenCount\":100000,\"candidatesTokenCount\":3000,\"thoughtsTokenCount\":500,\"totalTokenCount\":263500,\"trafficType\":\"ON_DEMAND_PRIORITY\",\"promptTokensDetails\":[{\"modality\":\"TEXT\",\"tokenCount\":200000},{\"modality\":\"AUDIO\",\"tokenCount\":50000}],\"cacheTokensDetails\":[{\"modality\":\"TEXT\",\"tokenCount\":80000},{\"modality\":\"AUDIO\",\"tokenCount\":20000}],\"candidatesTokensDetails\":[{\"modality\":\"TEXT\",\"tokenCount\":1880},{\"modality\":\"IMAGE\",\"tokenCount\":1120}]}}\n"
        );
        let u_a = parse_usage(sse);
        assert_eq!(u_a.prompt, 260_000);
        assert_eq!(u_a.completion, 3_500);
        assert_eq!(u_a.cached, 100_000);
        assert_eq!(u_a.audio_tokens, 30_000);
        assert_eq!(u_a.audio_cached_tokens, 20_000);
        assert_eq!(u_a.reasoning_tokens, 500);
        assert_eq!(u_a.output_image_tokens, 1_120);
        assert_eq!(u_a.service_tier.as_deref(), Some("priority"));
        assert_eq!(u_a.web_search, 3);

        // 2. A 站转 OpenAI 响应 → B 站（同为本系统）反解析回环 100% 无损一致
        let mut oai_resp = serde_json::json!({
            "id": "chatcmpl-test",
            "object": "chat.completion",
            "usage": u_a.to_openai_usage(false, sse),
        });
        if let Some(st) = u_a.service_tier.as_deref() {
            oai_resp["service_tier"] = serde_json::json!(st);
        }
        let u_b = parse_usage(&oai_resp.to_string());
        assert_eq!(u_b.prompt, u_a.prompt);
        assert_eq!(u_b.completion, u_a.completion);
        assert_eq!(u_b.total, u_a.prompt + u_a.completion);
        assert!(u_b.has_total_tokens);
        assert_eq!(u_b.cached, u_a.cached);
        assert_eq!(u_b.audio_tokens, u_a.audio_tokens);
        assert_eq!(u_b.audio_cached_tokens, u_a.audio_cached_tokens);
        assert_eq!(u_b.reasoning_tokens, u_a.reasoning_tokens);
        assert_eq!(u_b.output_image_tokens, u_a.output_image_tokens);
        assert_eq!(u_b.service_tier, u_a.service_tier);
        assert_eq!(u_b.web_search, u_a.web_search);

        // 3. 客户端请求 flex 但上游降级按 ON_DEMAND 结算 → 响应权威 default 覆盖客户端 flex 防少扣；
        //    Maps grounding 无 webSearchQueries 时通过 groundingChunks[].maps 兜底计 1 次
        let mut feat = extract_request_features(&serde_json::json!({ "service_tier": "flex" }));
        assert_eq!(feat.service_tier.as_deref(), Some("flex"));
        let maps_resp = serde_json::json!({
            "candidates": [{
                "groundingMetadata": {
                    "groundingChunks": [{ "maps": { "uri": "https://maps.google.com/?cid=1" } }]
                }
            }],
            "usageMetadata": {
                "promptTokenCount": 500,
                "candidatesTokenCount": 100,
                "trafficType": "ON_DEMAND"
            }
        })
        .to_string();
        let u_maps = enrich_features_from_response(&mut feat, &maps_resp);
        assert_eq!(u_maps.web_search, 1);
        assert_eq!(feat.web_search, Some(1));
        assert_eq!(feat.service_tier.as_deref(), Some("default"));
    }

    #[test]
    fn test_extract_usage_json_string_skips_null() {
        let sse = "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":3}}\n\
                   data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":null}\n\
                   data: [DONE]\n";
        let extracted: Value =
            serde_json::from_str(&extract_usage_json_string(sse).unwrap()).unwrap();
        assert_eq!(extracted["usage"]["prompt_tokens"], 12);
        assert_eq!(extracted["usage"]["completion_tokens"], 3);

        let only_null = "data: {\"choices\":[],\"usage\":null}\n\
                         data: {\"candidates\":[],\"usageMetadata\":null}\n";
        assert!(extract_usage_json_string(only_null).is_none());
    }

    #[test]
    fn test_magi_native_parts_and_generate_audio_features() {
        let req = serde_json::json!({
            "model": "magi-2",
            "parts": [
                { "type": "text", "text": "多模态参考" },
                { "type": "reference_image", "image": { "url": "https://example.com/1.png" } },
                { "type": "reference_image", "image": { "url": "https://example.com/2.png" } },
                { "type": "reference_video", "video": { "url": "https://example.com/v.mp4" } },
                { "type": "reference_audio", "audio": { "url": "https://example.com/a.mp3" } }
            ],
            "duration": 12,
            "resolution": "1080p",
            "generateAudio": true
        });
        let feat = extract_request_features(&req);
        assert_eq!(feat.duration_seconds, Some(12.0));
        assert_eq!(feat.resolution.as_deref(), Some("1080p"));
        assert_eq!(feat.image_ref_count, Some(2));
        assert!(feat.has_video);
        assert!(feat.has_audio);
        assert_eq!(feat.sound.as_deref(), Some("on"));

        let muted = extract_request_features(&serde_json::json!({
            "model": "magi-2",
            "parts": [{ "type": "text", "text": "静音" }],
            "generateAudio": false
        }));
        assert!(!muted.has_audio);
        assert_eq!(muted.sound.as_deref(), Some("off"));

        // 请求伪造 output.duration 不采信；计费仅认终态 /output/duration（忽略 mediaDuration 防 5.04s 误进位）
        let mut only_media = extract_request_features(&serde_json::json!({
            "model": "magi-2", "duration": -1, "output": { "duration": 2 },
            "parts": [{ "type": "text", "text": "自适应时长" }]
        }));
        assert_eq!((only_media.duration_seconds, only_media.resolution.as_deref()), (Some(-1.0), None));
        assert!(only_media.merge_settlement_response(
            &serde_json::json!({ "status": "succeeded", "output": { "videoUrl": "https://cdn.example.com/v.mp4", "mediaDuration": 5.04 } }),
            "", "视频", true,
        ));
        assert_eq!(only_media.duration_seconds, Some(5.0));

        let mut adaptive = extract_request_features(&serde_json::json!({ "model": "magi-2", "duration": -1 }));
        assert!(!adaptive.merge_settlement_response(
            &serde_json::json!({ "status": "succeeded", "output": { "videoUrl": "https://cdn.example.com/v.mp4", "duration": 12, "mediaDuration": 12.04, "resolution": "1080p" } }),
            "", "视频", true,
        ));
        assert_eq!(adaptive.duration_seconds, Some(12.0));
        assert_eq!(adaptive.resolution.as_deref(), Some("1080p"));
    }

    #[test]
    fn test_happywan_native_media_features_and_usage_sr_settlement() {
        let req = serde_json::json!({
            "model": "happywan-prime",
            "input": {
                "prompt": "参考视频1与图1图2，配合音频1生成",
                "media": [
                    { "type": "reference_image", "url": "https://example.com/1.png" },
                    { "type": "reference_image", "url": "https://example.com/2.png" },
                    { "type": "reference_video", "url": "https://example.com/v.mp4" },
                    { "type": "reference_audio", "url": "https://example.com/a.mp3" }
                ]
            },
            "parameters": {
                "reference_task_type": "reference",
                "duration": -1
            }
        });
        let mut feat = extract_request_features(&req);
        assert!(feat.has_video);
        assert!(feat.has_audio);
        assert!(feat.has_image_ref);
        assert_eq!(feat.image_ref_count, Some(2));
        assert_eq!(feat.duration_seconds, Some(-1.0));
        assert_eq!(feat.mapping_scene(), "video");

        // 终态响应仅认 /usage/SR，且能覆盖缺省/旧分辨率
        let resp = serde_json::json!({
            "output": {
                "task_id": "task-123",
                "task_status": "SUCCEEDED",
                "video_url": "https://example.com/out.mp4"
            },
            "usage": {
                "video_count": 1,
                "duration": 10.6,
                "input_video_duration": 3.2,
                "output_video_duration": 7.4,
                "fps": 24,
                "SR": 1080,
                "ratio": "16:9"
            }
        });
        feat.merge_settlement_response(&resp, &resp.to_string(), "视频", true);
        assert_eq!(feat.resolution.as_deref(), Some("1080p"));
        assert_eq!(feat.duration_seconds, Some(7.4));
        assert_eq!(feat.video_ref_seconds, Some(3.2));
        assert_eq!(feat.fps, Some(24.0));

        // 小写 /usage/sr 不会被误识别
        let mut feat_lower = ExtractedFeatures::default();
        let lower_resp = serde_json::json!({
            "output": { "task_status": "SUCCEEDED" },
            "usage": { "output_video_duration": 5.0, "sr": 1080 }
        });
        feat_lower.merge_settlement_response(&lower_resp, &lower_resp.to_string(), "视频", true);
        assert_eq!(feat_lower.resolution, None);
    }

    #[test]
    fn test_response_output_media_does_not_pollute_input_ref_features() {
        // 1. 复现日志 tsk_01m9d7a7wjfj2rq47by4c0ndty：仅传 1 张首帧图，响应顶层含输出 video_url / jm_video_url 不应污染 has_video
        let i2v_req = serde_json::json!({
            "model": "doubao-seedance-2-5-260628",
            "prompt": "A red fox walks past a mossy log.",
            "images": ["https://cdn.example.com/images/image/first.webp"],
            "resolution": "480p",
            "duration": 4,
            "generate_audio": true
        });
        let i2v_resp = serde_json::json!({
            "task_id": "vt_1",
            "status": "succeeded",
            "duration": 4,
            "resolution": "480p",
            "video_url": "https://cdn.example.com/result.mp4",
            "jm_video_url": "https://v26-dreamina.example.com/orig.mp4",
            "usage": { "SR": 480, "duration": 4, "ratio": "16:9" }
        });
        let mut i2v_feat = extract_request_features(&i2v_req);
        i2v_feat.merge_settlement_response(&i2v_resp, &i2v_resp.to_string(), "视频", true);
        assert!(!i2v_feat.has_video);
        assert!(i2v_feat.has_image_ref);
        assert_eq!(i2v_feat.image_ref_count, Some(1));
        assert_eq!(i2v_feat.duration_seconds, Some(4.0));
        assert_eq!(i2v_feat.resolution.as_deref(), Some("480p"));

        // 2. 纯文生请求 + 响应顶层含 video_url/videos/audio_url/images 时，不应污染输入参考特征
        let t2v_req = serde_json::json!({
            "model": "seedance-2-0",
            "prompt": "Sunlit forest"
        });
        let dirty_resp = serde_json::json!({
            "status": "succeeded",
            "video_url": "https://cdn.example.com/out.mp4",
            "videos": ["https://cdn.example.com/out.mp4"],
            "audio_url": "https://cdn.example.com/out.mp3",
            "images": ["https://cdn.example.com/cover.png"]
        });
        let feat_val = features_from_values(Some(&t2v_req), None, Some(&dirty_resp.to_string()));
        assert!(!feat_val.has_video);
        assert!(!feat_val.has_audio);
        assert!(!feat_val.has_image_ref);
        assert_eq!(feat_val.image_ref_count, None);

        let mut feat_settle = extract_request_features(&t2v_req);
        feat_settle.merge_settlement_response(&dirty_resp, &dirty_resp.to_string(), "视频", true);
        assert!(!feat_settle.has_video);
        assert!(!feat_settle.has_audio);
        assert!(!feat_settle.has_image_ref);
        assert_eq!(feat_settle.image_ref_count, None);

        // 3. 响应权威回传 generate_audio 与 usage.input_images 仍正常保留
        let auth_resp = serde_json::json!({
            "status": "succeeded",
            "generate_audio": true,
            "usage": { "input_images": 2, "output_video_duration": 5 }
        });
        let mut feat_auth = extract_request_features(&t2v_req);
        feat_auth.merge_settlement_response(&auth_resp, &auth_resp.to_string(), "视频", true);
        assert!(feat_auth.has_audio);
        assert_eq!(feat_auth.sound.as_deref(), Some("on"));
        assert!(feat_auth.has_image_ref);
        assert_eq!(feat_auth.image_ref_count, Some(2));
        assert_eq!(feat_auth.duration_seconds, Some(5.0));
    }

    #[test]
    fn test_response_root_reference_video_seconds() {
        let req = serde_json::json!({
            "model": "pixverse-v7-jm",
            "duration": 8,
            "resolution": "720p",
            "reference_video_seconds": 20
        });
        let mut feat = extract_request_features(&req);
        assert_eq!(feat.video_ref_seconds, None);

        let resp_zero = serde_json::json!({
            "status": "succeeded",
            "duration": 8,
            "resolution": "720p",
            "reference_video_seconds": 0
        });
        let mut feat_zero = extract_request_features(&req);
        feat_zero.merge_settlement_response(&resp_zero, &resp_zero.to_string(), "视频", true);
        assert_eq!(feat_zero.video_ref_seconds, None);

        let resp = serde_json::json!({
            "status": "succeeded",
            "duration": 8,
            "resolution": "720p",
            "reference_video_seconds": 12,
            "usage": { "duration": 8 }
        });
        feat.merge_settlement_response(&resp, &resp.to_string(), "视频", true);
        assert_eq!(feat.duration_seconds, Some(8.0));
        assert_eq!(feat.video_ref_seconds, Some(12.0));

        let rule: crate::models::BillingRule = serde_json::from_value(serde_json::json!({
            "id": 99201, "name": "pixverse-v7", "billing_type": "duration",
            "prompt_rate": 0.0, "completion_rate": 0.0, "cached_rate": 0.0,
            "claude_cache_creation_rate": 0.0, "claude_cache_read_rate": 0.0,
            "fixed_rate": 0.0, "duration_rate": 0.707, "billing_rule": "video_resolution",
            "pricing_tiers": r#"[{"resolution":"720p","rate":0.218,"enabled":true}]"#,
            "extended_config": "{}", "is_active": 1, "is_system": 1, "pid": "99201",
            "pricing_type": "duration", "sort_order": 0,
            "created_at": "2026-01-01T00:00:00Z", "updated_at": "2026-01-01T00:00:00Z",
            "applied_multiplier": 1.0
        }))
        .unwrap();
        let (cost, _) = crate::relay::pricing::compute_cost(
            None,
            Some(&rule),
            &UsageTokens::default(),
            1.0,
            &feat,
        );
        assert!((cost - 4.36).abs() < 1e-6, "expected 4.36, got {cost}");
    }

    #[test]
    fn test_nested_official_precedence() {
        let req_conflict = serde_json::json!({
            "model": "wan3.0-video",
            "resolution": "480P",
            "duration": 5,
            "parameters": {
                "resolution": "1080P",
                "duration": 10
            }
        });
        let feat = extract_request_features(&req_conflict);
        assert_eq!(feat.resolution.as_deref(), Some("1080p"));
        assert_eq!(feat.duration_seconds, Some(10.0));
        assert_eq!(
            extract_explicit_resolution(&req_conflict).as_deref(),
            Some("1080p")
        );
    }
}
