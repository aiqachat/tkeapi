/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 音频协议请求体转换与前置校验（火山 TTS 2.0/3.0 / 豆包音频生成 / 阿里百炼语音合成与音频生成）。
//! 后续接入新音频厂商统一在此扩展，保持 `transform.rs` 仅做薄分发。

/// 阿里百炼语音合成默认音色（龙安欢 v3.1）
const DEFAULT_DASHSCOPE_TTS_VOICE: &str = "longanhuan_v3.1";

/// 火山豆包语音合成 3.0 默认音色（团子 3.0，官方接口文档默认示例音色）
const DEFAULT_VOLC_TTS_V3_VOICE: &str = "multi_female_tuanzi_v3_uranus_bigtts";

#[inline]
fn opt_i64(body: &serde_json::Value, key: &str) -> Option<i64> {
    body.get(key)
        .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|n| n as i64)))
}

#[inline]
fn json_i64(body: &serde_json::Value, key: &str, default: i64) -> i64 {
    opt_i64(body, key).unwrap_or(default)
}

#[inline]
fn non_empty_str<'a>(body: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    body.get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

#[inline]
fn clip_chars(s: &str, max: usize) -> &str {
    s.char_indices().nth(max).map_or(s, |(i, _)| &s[..i])
}

#[inline]
fn is_openai_default_voice(v: &str) -> bool {
    matches!(
        v,
        "alloy" | "echo" | "fable" | "onyx" | "nova" | "shimmer" | "ash" | "coral" | "sage"
    )
}

// ── 火山语音合成 TTS V3 ────────────────────────────────────────

/// OpenAI `/v1/audio/speech` → 火山 TTS V3 SSE/Chunked 请求体。
/// 官方格式（含 `req_params`）原样透传，仅补齐缺省 `user.uid`。
/// 参考文档：https://www.volcengine.com/docs/6561/1598757
pub(crate) fn build_volcengine_tts_body(body: &serde_json::Value) -> serde_json::Value {
    if body.get("req_params").is_some() {
        let mut fwd = body.clone();
        if fwd.get("user").is_none() {
            fwd["user"] = serde_json::json!({ "uid": "tokensbyte" });
        }
        return fwd;
    }

    let text = body.get("input").and_then(|v| v.as_str()).unwrap_or("");
    let speaker = body.get("voice").and_then(|v| v.as_str()).unwrap_or("");
    let format = body
        .get("response_format")
        .and_then(|v| v.as_str())
        .unwrap_or("mp3");
    let sample_rate = json_i64(body, "sample_rate", 24000);
    let speed = body
        .get("speed")
        .filter(|v| v.is_number())
        .cloned()
        .unwrap_or_else(|| serde_json::json!(0));

    let mut req_params = serde_json::json!({
        "text": text,
        "speaker": speaker,
        "audio_params": {
            "format": format,
            "sample_rate": sample_rate,
            "speech_rate": speed
        }
    });
    if let Some(mix) = body.get("mix_speaker") {
        req_params["mix_speaker"] = mix.clone();
    }

    serde_json::json!({
        "user": { "uid": "tokensbyte" },
        "req_params": req_params
    })
}

// ── 火山豆包语音合成 3.0（doubao-seed-tts-3.0）──────────────────

/// 校验并归一化火山 TTS 3.0 音色 ID：
/// 过滤空值、OpenAI 默认音色及明确不兼容的旧版 1.0/2.0 音色（`saturn_` 及非 3.0 的 `_bigtts`），回退默认 3.0 音色。
pub(crate) fn normalize_volc_tts_v3_voice(raw: Option<&str>) -> &str {
    let Some(v) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return DEFAULT_VOLC_TTS_V3_VOICE;
    };
    let is_legacy_bigtts =
        v.ends_with("_bigtts") && !v.starts_with("multi_") && !v.contains("_v3_");
    if is_openai_default_voice(v) || v.starts_with("saturn_") || is_legacy_bigtts {
        return DEFAULT_VOLC_TTS_V3_VOICE;
    }
    v
}

/// OpenAI `/v1/audio/speech` → 火山豆包语音合成 3.0 `POST /api/v3/text-to-speech/{voice_id}/streaming`。
/// 官方原生正文（含 `text` 或 `ssml`）整包透传并覆写 `model_id`；兼容正文映射为平铺 3.0 结构，范围校验交官方上游。
/// 参考文档：https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh
pub(crate) fn build_volcengine_tts_v3_body(
    model: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    if body.get("text").is_some() || body.get("ssml").is_some() {
        let mut fwd = body.clone();
        fwd["model_id"] = serde_json::json!(model);
        return fwd;
    }

    let text = body
        .get("input")
        .or_else(|| body.get("prompt"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let format = body
        .get("response_format")
        .or_else(|| body.get("format"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| matches!(*s, "mp3" | "pcm" | "ogg_opus"))
        .unwrap_or("mp3");
    let sample_rate = if format == "ogg_opus" {
        48000
    } else {
        json_i64(body, "sample_rate", 24000)
    };
    let mut output_format = serde_json::json!({ "format": format, "sample_rate": sample_rate });
    if format != "pcm" {
        if let Some(br) = body.get("bit_rate").filter(|v| v.is_number()) {
            output_format["bit_rate"] = br.clone();
        }
    }

    let mut fwd = serde_json::json!({
        "text": text,
        "model_id": model,
        "output_format": output_format
    });

    // 按需映射 voice_settings（范围合法性交上游校验，避免网关越界篡改）
    let mut vs = serde_json::Map::new();
    for key in ["speed", "volume", "pitch", "similarity_boost", "dialect_boost"] {
        if let Some(val) = body.get(key).filter(|v| !v.is_null()) {
            vs.insert(key.into(), val.clone());
        }
    }
    if let Some(ins) = body.get("instructions") {
        let list: Vec<&str> = match ins {
            serde_json::Value::String(s) => [s.trim()].into_iter().filter(|s| !s.is_empty()).collect(),
            serde_json::Value::Array(arr) => arr
                .iter()
                .filter_map(|v| v.as_str().map(str::trim))
                .filter(|s| !s.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        if !list.is_empty() {
            vs.insert("instructions".into(), serde_json::json!(list));
        }
    }
    if !vs.is_empty() {
        fwd["voice_settings"] = serde_json::Value::Object(vs);
    }

    for key in [
        "language_code",
        "enable_subtitle",
        "session_id",
        "pronunciation_dictionary",
        "watermark",
        "text_normalization",
        "enable_markdown_filter",
        "silence_duration",
    ] {
        if let Some(val) = body.get(key) {
            fwd[key] = val.clone();
        }
    }

    fwd
}

// ── 火山豆包音频生成（seed-audio-1.0）────────────────────────────

fn seed_audio_sample_rate(format: &str, requested: i64) -> i64 {
    let (allowed, default): (&[i64], i64) = match format {
        "ogg_opus" => (&[48000], 48000),
        "wav" | "pcm" => (&[8000, 16000, 24000, 32000, 40000, 44100, 48000], 40000),
        _ => (&[8000, 16000, 24000, 32000, 44100, 48000], 44100),
    };
    if allowed.contains(&requested) { requested } else { default }
}

/// OpenAI `/v1/audio/speech` → 豆包音频生成 `POST /api/v3/tts/create`。
/// 已是官方正文（含 `text_prompt`）时只补模型号。空音色不传 `references`。
pub(crate) fn volcengine_audio_gen_body(
    model: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    if let Some(text) = body.get("text_prompt").and_then(|v| v.as_str()) {
        let mut fwd = body.clone();
        fwd["model"] = serde_json::json!(model);
        let clipped = clip_chars(text, 3000);
        if clipped.len() < text.len() {
            fwd["text_prompt"] = serde_json::json!(clipped);
        }
        if let Some(cfg) = fwd.get_mut("audio_config").and_then(|v| v.as_object_mut()) {
            let rate = seed_audio_sample_rate(
                cfg.get("format").and_then(|v| v.as_str()).unwrap_or("mp3"),
                cfg.get("sample_rate").and_then(|v| v.as_i64()).unwrap_or(44100),
            );
            cfg.insert("sample_rate".to_string(), serde_json::json!(rate));
        }
        return fwd;
    }

    let text = clip_chars(body.get("input").and_then(|v| v.as_str()).unwrap_or(""), 3000);
    let format = body
        .get("response_format")
        .and_then(|v| v.as_str())
        .unwrap_or("mp3");
    let sample_rate = seed_audio_sample_rate(format, json_i64(body, "sample_rate", 44100));
    let speech_rate = opt_i64(body, "speech_rate")
        .or_else(|| opt_i64(body, "speed"))
        .unwrap_or(0);
    let mut fwd = serde_json::json!({
        "model": model,
        "text_prompt": text,
        "audio_config": {
            "format": format,
            "sample_rate": sample_rate,
            "speech_rate": speech_rate,
            "loudness_rate": json_i64(body, "loudness_rate", 0),
            "pitch_rate": json_i64(body, "pitch_rate", 0)
        }
    });
    attach_seed_audio_refs(&mut fwd, body);
    fwd
}

fn attach_seed_audio_refs(fwd: &mut serde_json::Value, body: &serde_json::Value) {
    let mut refs = Vec::new();
    if let Some(voice) = non_empty_str(body, "voice") {
        refs.push(serde_json::json!({ "speaker": voice }));
    }
    if let Some(url) = non_empty_str(body, "image_url") {
        refs.push(serde_json::json!({ "image_url": url }));
    }
    if let Some(arr) = body.get("audio_urls").and_then(|v| v.as_array()) {
        for url in arr.iter().filter_map(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            refs.push(serde_json::json!({ "audio_url": url }));
        }
    }
    if !refs.is_empty() {
        fwd["references"] = serde_json::json!(refs);
    }
}

/// 参考图不能和参考音频、音色出现在同一次音频生成请求里。
pub(crate) fn seed_audio_ref_block_reason(body: &serde_json::Value) -> Option<String> {
    let refs = body.get("references")?.as_array()?;
    let has_any = |keys: &[&str]| {
        refs.iter().any(|r| {
            keys.iter()
                .find_map(|k| r.get(*k).and_then(|v| v.as_str()))
                .is_some_and(|s| !s.trim().is_empty())
        })
    };
    if !has_any(&["image_url", "image_bytes"]) {
        return None;
    }
    if has_any(&["audio_url", "audio_data"]) {
        return Some("参考图和参考音频不能一起使用".to_string());
    }
    if has_any(&["speaker"]) {
        return Some("参考图和音色不能一起使用".to_string());
    }
    None
}

// ── 火山方舟音频生成 1.5（doubao-seed-audio-1-5-261128）───────────

/// OpenAI `/v1/audio/speech` → 火山方舟音频生成 1.5 `POST /api/v3/contents/generations`。
/// 原生正文（含 `content` 数组，覆盖文生/多模态参考/音频分轨/视频翻配）仅覆写 `model` 原样透传，业务校验交上游；
/// 兼容入口仅做最简平铺映射（`voice` 自动补 `speaker://`，支持 `audio_urls`/`image_url`/`video_url`/`watermark`）。
pub(crate) fn volcengine_ark_audio_body(
    model: &str,
    body: &serde_json::Value,
) -> serde_json::Value {
    if body.get("content").is_some_and(|v| v.is_array()) {
        let mut fwd = body.clone();
        fwd["model"] = serde_json::json!(model);
        return fwd;
    }

    let mut content = Vec::new();
    if let Some(text) = non_empty_str(body, "input")
        .or_else(|| non_empty_str(body, "text_prompt"))
        .or_else(|| non_empty_str(body, "prompt"))
    {
        content.push(serde_json::json!({ "type": "text", "text": text }));
    }
    let mut push_media = |kind: &str, role: &str, url: &str| {
        content.push(serde_json::json!({ "type": kind, kind: { "url": url }, "role": role }));
    };
    if let Some(voice) = non_empty_str(body, "voice") {
        let url = if voice.contains("://") || voice.starts_with("data:") {
            std::borrow::Cow::Borrowed(voice)
        } else {
            std::borrow::Cow::Owned(format!("speaker://{voice}"))
        };
        push_media("audio_url", "reference_audio", &url);
    }
    if let Some(arr) = body.get("audio_urls").and_then(|v| v.as_array()) {
        for aurl in arr.iter().filter_map(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty()) {
            push_media("audio_url", "reference_audio", aurl);
        }
    }
    if let Some(iurl) = non_empty_str(body, "image_url") {
        push_media("image_url", "reference_image", iurl);
    }
    if let Some(vurl) = non_empty_str(body, "video_url") {
        push_media("video_url", "reference_video", vurl);
    }

    let output_format = non_empty_str(body, "output_format")
        .or_else(|| non_empty_str(body, "response_format"))
        .or_else(|| non_empty_str(body, "format"))
        .unwrap_or("wav");

    let mut fwd = serde_json::json!({
        "model": model,
        "content": content,
        "output_format": output_format,
    });

    let mut cfg = serde_json::Map::new();
    for (k, v) in [
        ("sample_rate", opt_i64(body, "sample_rate")),
        ("speech_rate", opt_i64(body, "speech_rate").or_else(|| opt_i64(body, "speed"))),
        ("loudness_rate", opt_i64(body, "loudness_rate")),
        ("pitch_rate", opt_i64(body, "pitch_rate")),
    ] {
        if let Some(n) = v {
            cfg.insert(k.into(), n.into());
        }
    }
    if !cfg.is_empty() {
        fwd["audio_config"] = serde_json::Value::Object(cfg);
    }
    if let Some(wm) = body.get("watermark").filter(|v| !v.is_null()) {
        fwd["watermark"] = wm.clone();
    }

    fwd
}

/// 识别火山方舟音频生成 1.5 计费任务键（`dubbing` / `separate` / `ref_video` / `ref_no_video` / `text`）。
/// 优先扫 `content[].role`，无 `content` 时（`tkeapi` 模型源兼容直通）回退平铺媒体字段。
pub(crate) fn detect_volc_ark_audio_task(body: &serde_json::Value) -> &'static str {
    if body.get("dubbing_config").is_some_and(|v| v.is_object()) {
        return "dubbing";
    }
    if let Some(arr) = body.get("content").and_then(|v| v.as_array()) {
        let (mut has_video, mut has_ref) = (false, false);
        for item in arr {
            match item.get("role").and_then(|v| v.as_str()).unwrap_or("") {
                "dubbing_video" => return "dubbing",
                "separate_audio" => return "separate",
                "reference_video" => has_video = true,
                "reference_audio" | "reference_image" => has_ref = true,
                _ => match item.get("type").and_then(|v| v.as_str()).unwrap_or("") {
                    "video_url" => has_video = true,
                    "audio_url" | "image_url" => has_ref = true,
                    _ => {}
                },
            }
        }
        return if has_video {
            "ref_video"
        } else if has_ref {
            "ref_no_video"
        } else {
            "text"
        };
    }

    if non_empty_str(body, "video_url").is_some() {
        return "ref_video";
    }
    let has_audios = body
        .get("audio_urls")
        .and_then(|v| v.as_array())
        .is_some_and(|a| a.iter().any(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())));
    if non_empty_str(body, "voice").is_some() || non_empty_str(body, "image_url").is_some() || has_audios {
        return "ref_no_video";
    }
    "text"
}

// ── 阿里百炼 DashScope 语音合成 & 音频生成 ──────────────────────

fn normalize_dashscope_tts_voice(raw: Option<&str>) -> &str {
    let Some(v) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return DEFAULT_DASHSCOPE_TTS_VOICE;
    };
    // 过滤 OpenAI 默认音色或火山豆包 bigtts 音色，自动回退为百炼默认音色
    if is_openai_default_voice(v) || v.ends_with("_bigtts") {
        return DEFAULT_DASHSCOPE_TTS_VOICE;
    }
    v
}

/// OpenAI `/v1/audio/speech` → 阿里百炼语音合成 `POST /api/v1/services/audio/tts/SpeechSynthesizer`
pub(crate) fn dashscope_tts_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    if body.get("input").is_some_and(|v| v.is_object()) {
        let mut fwd = body.clone();
        fwd["model"] = serde_json::json!(model);
        if let Some(inp) = fwd.get_mut("input").and_then(|v| v.as_object_mut()) {
            let voice = serde_json::json!(normalize_dashscope_tts_voice(
                inp.get("voice").and_then(|v| v.as_str())
            ));
            inp.insert("voice".to_string(), voice);
            inp.entry("format").or_insert_with(|| serde_json::json!("mp3"));
            inp.entry("sample_rate").or_insert_with(|| serde_json::json!(24000));
        }
        return fwd;
    }

    let text = body
        .get("input")
        .or_else(|| body.get("prompt"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let voice = normalize_dashscope_tts_voice(body.get("voice").and_then(|v| v.as_str()));
    // 格式与采样率透传调用方合法值（缺省补默认），范围校验交百炼上游以自然兼容后续新规格
    let format = non_empty_str(body, "response_format")
        .or_else(|| non_empty_str(body, "format"))
        .unwrap_or("mp3");
    let sample_rate = opt_i64(body, "sample_rate").filter(|&r| r > 0).unwrap_or(24000);

    let mut input_obj = serde_json::json!({
        "text": text,
        "voice": voice,
        "format": format,
        "sample_rate": sample_rate
    });
    if let Some(ins) = non_empty_str(body, "instructions") {
        input_obj["instructions"] = serde_json::json!(ins);
    }

    serde_json::json!({
        "model": model,
        "input": input_obj
    })
}

fn rewrite_qwen_audio_gen_mentions<'a>(prompt: &'a str, ref_count: usize) -> std::borrow::Cow<'a, str> {
    let has_cn = prompt.contains("@音频");
    if !has_cn && (ref_count == 0 || prompt.contains("@voice1") || prompt.contains("@voice2") || prompt.contains("@voice3")) {
        return std::borrow::Cow::Borrowed(prompt);
    }
    let out = if has_cn {
        prompt.replace("@音频1", "@voice1").replace("@音频2", "@voice2").replace("@音频3", "@voice3")
    } else {
        prompt.to_string()
    };
    if ref_count == 0 || out.contains("@voice1") || out.contains("@voice2") || out.contains("@voice3") {
        return std::borrow::Cow::Owned(out);
    }
    let prefix = (1..=ref_count.min(3)).map(|i| format!("@voice{i}")).collect::<Vec<_>>().join(" ");
    std::borrow::Cow::Owned(if out.trim().is_empty() { prefix } else { format!("{prefix} {out}") })
}

/// OpenAI `/v1/audio/speech` → 阿里百炼音频生成 `qwen-audio-3.1-tts-next`
pub(crate) fn dashscope_audio_gen_body(model: &str, body: &serde_json::Value) -> serde_json::Value {
    if body.get("input").is_some_and(|v| v.is_object()) {
        let mut fwd = body.clone();
        fwd["model"] = serde_json::json!(model);
        if let Some(inp) = fwd.get_mut("input").and_then(|v| v.as_object_mut()) {
            let ref_count = inp
                .get("references")
                .and_then(|v| v.as_array())
                .map_or(0, |a| a.len().min(3));
            if let Some(tp) = inp.get("text_prompt").and_then(|v| v.as_str()) {
                if let std::borrow::Cow::Owned(rewritten) =
                    rewrite_qwen_audio_gen_mentions(tp, ref_count)
                {
                    inp.insert("text_prompt".to_string(), serde_json::json!(rewritten));
                }
            }
            inp.entry("format").or_insert_with(|| serde_json::json!("wav"));
            inp.entry("sample_rate").or_insert_with(|| serde_json::json!(48000));
            inp.entry("channels").or_insert_with(|| serde_json::json!(2));
        }
        return fwd;
    }

    let raw_prompt = body
        .get("input")
        .or_else(|| body.get("text_prompt"))
        .or_else(|| body.get("prompt"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let audios: Vec<&str> = body
        .get("audio_urls")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .take(3)
                .collect()
        })
        .unwrap_or_default();
    let text_prompt = rewrite_qwen_audio_gen_mentions(raw_prompt, audios.len());
    let format = non_empty_str(body, "response_format")
        .or_else(|| non_empty_str(body, "format"))
        .unwrap_or("wav");
    let sample_rate = opt_i64(body, "sample_rate").filter(|&r| r > 0).unwrap_or(48000);
    let channels = opt_i64(body, "channels").filter(|&c| c > 0).unwrap_or(2);

    let mut input_obj = serde_json::json!({
        "text_prompt": text_prompt,
        "format": format,
        "sample_rate": sample_rate,
        "channels": channels
    });
    if !audios.is_empty() {
        let refs: Vec<serde_json::Value> = audios
            .into_iter()
            .map(|url| serde_json::json!({ "audio_url": url }))
            .collect();
        input_obj["references"] = serde_json::json!(refs);
    }

    serde_json::json!({
        "model": model,
        "input": input_obj
    })
}
