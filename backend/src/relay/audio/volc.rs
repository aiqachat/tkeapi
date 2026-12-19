/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 火山系音频响应解析（豆包 TTS 2.0 SSE/Chunked + TTS 3.0 JSONL 单向流式 + `seed-audio-1.0` / 方舟 `seed-audio-1.5` 音频生成）。

use super::passthrough::{
    audio_content_type, decode_optional_audio_b64, finish_json_audio, read_response_text,
};
use super::{AudioErr, AudioOutcome, AudioRaw};
use crate::relay::{proxy, upstream_headers};
use std::borrow::Cow;

// ── 豆包音频生成（seed-audio-1.0）──────────────────────────────

#[derive(Debug)]
pub(super) struct VolcAudioGenPayload {
    pub bytes: Vec<u8>,
    pub original_duration: f64,
    pub url: Option<String>,
}

/// 解析音频生成 JSON。计费只用 `original_duration`；`decode_audio = false` 时仅校验非空，跳过大体积 Base64 解码。
pub(super) fn take_volc_audio_gen(
    body_text: &str,
    decode_audio: bool,
) -> Result<VolcAudioGenPayload, String> {
    let value: serde_json::Value =
        serde_json::from_str(body_text).map_err(|_| "音频生成响应不是 JSON".to_string())?;
    if value.get("code").and_then(|v| v.as_i64()).is_some_and(|c| c != 0) {
        return Err(body_text.to_string());
    }
    let original_duration = value
        .get("original_duration")
        .and_then(|v| v.as_f64())
        .filter(|s| s.is_finite() && *s > 0.0)
        .ok_or_else(|| "音频生成响应缺少 original_duration".to_string())?;
    let raw_audio = value.get("audio").and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
    let url = value.get("url").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    let bytes = decode_optional_audio_b64(
        raw_audio,
        url,
        decode_audio,
        "音频生成 audio 不是合法 Base64",
        "音频生成响应没有音频",
    )?;
    Ok(VolcAudioGenPayload {
        bytes,
        original_duration,
        url: decode_audio.then_some(url).flatten().map(str::to_string),
    })
}

/// 处理火山音频生成响应（原生 `/api/v3/tts/create` 透传 JSON，兼容入口返回二进制音频）
pub(super) async fn handle_audio_gen(
    resp: reqwest::Response,
    response_format: &str,
    is_native_route: bool,
) -> Result<AudioOutcome, AudioErr> {
    let hdrs = resp.headers().clone();
    let raw_response = read_response_text(resp, &hdrs).await?;
    let parsed = match take_volc_audio_gen(&raw_response, !is_native_route) {
        Ok(p) => p,
        Err(msg) => return Err(AudioErr::from_parse(msg, &raw_response, hdrs)),
    };
    let (raw, resp_summary, url_fallback) = finish_json_audio(
        is_native_route,
        raw_response,
        parsed.bytes,
        parsed.url.as_deref(),
        response_format,
        "音频生成结果",
        hdrs,
    )
    .await;
    Ok(AudioOutcome {
        raw,
        duration_seconds: Some(parsed.original_duration),
        text_characters: None,
        usage_tokens: None,
        resp_summary,
        detail_note: url_fallback.then_some("[外链降级透传]"),
    })
}

// ── 火山方舟音频生成 1.5（doubao-seed-audio-1-5-261128）───────────

#[derive(Debug)]
pub(super) struct VolcArkAudioGenPayload {
    pub first_url: String,
    pub duration_seconds: f64,
    pub output_format: Option<String>,
    #[cfg(test)]
    pub track_count: usize,
}

/// 解析火山方舟音频生成 1.5 JSON。
/// 计费严格读取 `usage.duration_ms`（模型原始输出毫秒数，不受倍速 `final_duration_ms` 影响）；
/// 审核拦截或无有效音频 URL 返回 Err 触发 0 费退费。
pub(super) fn take_volc_ark_audio_gen(body_text: &str) -> Result<VolcArkAudioGenPayload, String> {
    let value: serde_json::Value =
        serde_json::from_str(body_text).map_err(|_| "方舟音频生成响应不是 JSON".to_string())?;
    if value.get("error").is_some_and(|v| !v.is_null()) {
        return Err(body_text.to_string());
    }
    let duration_ms = value
        .pointer("/usage/duration_ms")
        .and_then(serde_json::Value::as_f64)
        .filter(|ms| ms.is_finite() && *ms > 0.0)
        .ok_or_else(|| "方舟音频生成响应缺少 usage.duration_ms".to_string())?;
    let audios = value
        .pointer("/content/audios")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
        .ok_or_else(|| "方舟音频生成响应缺少 content.audios".to_string())?;
    let first_url = audios
        .iter()
        .find_map(|item| {
            item.get("url")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .ok_or_else(|| "方舟音频生成响应缺少有效音频 url".to_string())?
        .to_string();
    let output_format = value
        .get("output_format")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    Ok(VolcArkAudioGenPayload {
        first_url,
        duration_seconds: duration_ms / 1000.0,
        output_format,
        #[cfg(test)]
        track_count: audios.len(),
    })
}

/// 处理火山方舟音频生成 1.5 响应（原生 `/api/v3/contents/generations` 透传完整 JSON，兼容入口下载首条音轨返回二进制）
pub(super) async fn handle_ark_audio_gen(
    resp: reqwest::Response,
    response_format: &str,
    is_native_route: bool,
) -> Result<AudioOutcome, AudioErr> {
    let hdrs = resp.headers().clone();
    let raw_response = read_response_text(resp, &hdrs).await?;
    let parsed = match take_volc_ark_audio_gen(&raw_response) {
        Ok(p) => p,
        Err(msg) => return Err(AudioErr::from_parse(msg, &raw_response, hdrs)),
    };
    let eff_fmt = parsed.output_format.as_deref().unwrap_or(response_format);
    let (raw, resp_summary, url_fallback) = finish_json_audio(
        is_native_route,
        raw_response,
        Vec::new(),
        Some(&parsed.first_url),
        eff_fmt,
        "方舟音频生成结果",
        hdrs,
    )
    .await;
    Ok(AudioOutcome {
        raw,
        duration_seconds: Some(parsed.duration_seconds),
        text_characters: None,
        usage_tokens: None,
        resp_summary,
        detail_note: url_fallback.then_some("[外链降级透传]"),
    })
}

// ── 火山 TTS V3 SSE / Chunked 响应解析 ─────────────────────────

#[derive(serde::Deserialize)]
struct VolcTtsEvent<'a> {
    /// 0=数据块成功, 3000=文档标注成功, 20000000=流结束确认；其余为业务错误
    code: i64,
    #[serde(default, borrow)]
    message: Cow<'a, str>,
    #[serde(default, borrow)]
    data: Option<Cow<'a, str>>,
    #[serde(default)]
    usage: Option<VolcTtsUsage>,
}

#[derive(serde::Deserialize)]
struct VolcTtsUsage {
    #[serde(default)]
    text_words: Option<i32>,
}

impl VolcTtsEvent<'_> {
    #[inline]
    fn is_ok_code(&self) -> bool {
        matches!(self.code, 0 | 3000 | 20000000)
    }
}

/// 迭代 SSE / Chunked 响应中的合法 `VolcTtsEvent`（剥离 `data:` 前缀并跳过空白行，零拷贝借用帧数据）
fn iter_tts_events<'a>(body_text: &'a str) -> impl Iterator<Item = (&'a str, VolcTtsEvent<'a>)> {
    body_text.lines().filter_map(|line| {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        let json_str = line
            .strip_prefix("data: ")
            .or_else(|| line.strip_prefix("data:"))
            .unwrap_or(line);
        serde_json::from_str::<VolcTtsEvent<'a>>(json_str)
            .ok()
            .map(|ev| (json_str, ev))
    })
}

/// 单遍扫描原生火山 TTS V3 响应：遇到首个业务错误立即返回 `Err(raw_json)`，否则返回末尾正整数 `usage.text_words`
pub(super) fn scan_volcengine_tts_native(body_text: &str) -> Result<Option<i32>, String> {
    let mut text_words = None;
    for (raw, ev) in iter_tts_events(body_text) {
        if !ev.is_ok_code() {
            return Err(raw.to_string());
        }
        if let Some(tw) = ev.usage.and_then(|u| u.text_words).filter(|&tw| tw > 0) {
            text_words = Some(tw);
        }
    }
    Ok(text_words)
}

/// 单遍扫描并解码火山 TTS V3 SSE/Chunked 响应为二进制音频与计费字符数
pub(super) fn consume_volcengine_tts_sse(
    body_text: &str,
    fallback_chars: i32,
) -> Result<(Vec<u8>, i32), String> {
    use base64::Engine;

    let mut audio_buf = Vec::with_capacity(body_text.len() / 2);
    let mut text_words = None;
    for (_, ev) in iter_tts_events(body_text) {
        if !ev.is_ok_code() {
            return Err(format!("语音合成失败: code={}, message={}", ev.code, ev.message));
        }
        if let Some(b64) = ev.data.as_deref().filter(|s| !s.is_empty()) {
            let _ = base64::engine::general_purpose::STANDARD.decode_vec(b64, &mut audio_buf);
        }
        if let Some(tw) = ev.usage.and_then(|u| u.text_words).filter(|&tw| tw > 0) {
            text_words = Some(tw);
        }
    }
    if audio_buf.is_empty() {
        return Err("上游未返回音频数据".to_string());
    }
    Ok((audio_buf, text_words.unwrap_or(fallback_chars)))
}

/// 处理火山 TTS V3 响应（原生与兼容均单遍扫描，消除双倍反序列化）
pub(super) async fn handle_tts(
    resp: reqwest::Response,
    response_format: &str,
    is_native_route: bool,
    is_sse: bool,
    request_text_chars: i32,
) -> Result<AudioOutcome, AudioErr> {
    let hdrs = resp.headers().clone();
    let raw_response = read_response_text(resp, &hdrs).await?;

    let (raw, chars, resp_summary) = if is_native_route {
        let default_ct = if is_sse { "text/event-stream" } else { audio_content_type(response_format) };
        let upstream_ct = upstream_headers::header_str(&hdrs, "content-type")
            .unwrap_or(default_ct)
            .to_string();
        match scan_volcengine_tts_native(&raw_response) {
            Ok(usage_chars) => {
                let chars = usage_chars.unwrap_or(request_text_chars);
                let mode = if is_sse { "SSE" } else { "Chunked" };
                let summary = format!("{mode} 透传 {} bytes, {chars}字符", raw_response.len());
                (
                    AudioRaw {
                        headers: hdrs,
                        content_type: upstream_ct,
                        body: raw_response.into(),
                    },
                    chars,
                    summary,
                )
            }
            Err(err_json) => {
                return Err(AudioErr::NativePassthrough {
                    raw: AudioRaw {
                        headers: hdrs,
                        content_type: upstream_ct,
                        body: raw_response.clone().into(),
                    },
                    status: None,
                    err_json,
                    raw_response,
                });
            }
        }
    } else {
        match consume_volcengine_tts_sse(&raw_response, request_text_chars) {
            Ok((bytes, chars)) => {
                let summary = format!("音频数据 {} bytes, {chars}字符", bytes.len());
                (
                    AudioRaw {
                        headers: hdrs,
                        content_type: audio_content_type(response_format).to_string(),
                        body: bytes.into(),
                    },
                    chars,
                    summary,
                )
            }
            Err(msg) => return Err(AudioErr::from_parse(msg, &raw_response, hdrs)),
        }
    };

    Ok(AudioOutcome {
        raw,
        duration_seconds: None,
        text_characters: Some(chars),
        usage_tokens: None,
        resp_summary,
        detail_note: None,
    })
}

// ── 火山豆包语音合成 3.0（JSONL 单向流式）──────────────────────

/// 按火山豆包语音合成 3.0 官方计费口径统计字符数：
/// 汉字（含日文汉字 CJK 表意文字）每个计 2 字符；英文、数字、日文假名、中英文标点、符号、空格与回车均计 1 字符。
/// 示例：`你好，world!` = 11，`日本のアニメ` = 8。
pub(super) fn count_volc_tts_v3_characters(text: &str) -> i32 {
    text.chars()
        .map(|c| {
            let cp = c as u32;
            let is_han = (0x4E00..=0x9FFF).contains(&cp)
                || (0x3400..=0x4DBF).contains(&cp)
                || (0xF900..=0xFAFF).contains(&cp)
                || (0x20000..=0x323AF).contains(&cp);
            if is_han { 2 } else { 1 }
        })
        .sum()
}

#[derive(serde::Deserialize)]
struct VolcTtsV3Event<'a> {
    #[serde(default, borrow)]
    event: Cow<'a, str>,
    #[serde(default, borrow)]
    audio: Option<Cow<'a, str>>,
    #[serde(default, borrow)]
    error: Option<VolcTtsV3ErrorBody<'a>>,
}

#[derive(serde::Deserialize)]
struct VolcTtsV3ErrorBody<'a> {
    #[serde(default, rename = "type", borrow)]
    err_type: Cow<'a, str>,
}

impl VolcTtsV3ErrorBody<'_> {
    fn status_code(&self, fallback: &str) -> u16 {
        match self.err_type.as_ref() {
            "validation_error" | "invalid_request" => 400,
            "authentication_error" => 401,
            "payment_required" => 402,
            "authorization_error" => 403,
            "not_found" => 404,
            "rate_limit_error" => 429,
            "internal_error" => 500,
            _ => proxy::infer_error_status_code_from_str(fallback),
        }
    }
}

/// 单遍扫描火山 TTS 3.0 JSONL 流：
/// - 遇 `event == "error"` 返回 `Err((status, raw_err_line))`（保留原始错误 JSON 供 OpenAI 规范化、原生透传与 HA 提码）；
/// - `decode_audio == true` 时拼接所有 `event == "audio"` 的 Base64 字节（为空报错）。
pub(super) fn parse_volc_tts_v3_jsonl(
    body_text: &str,
    decode_audio: bool,
) -> Result<Vec<u8>, (u16, String)> {
    use base64::Engine;

    let mut audio_buf = if decode_audio {
        Vec::with_capacity(body_text.len() / 2)
    } else {
        Vec::new()
    };
    for line in body_text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(ev) = serde_json::from_str::<VolcTtsV3Event<'_>>(line) else {
            continue;
        };
        if ev.event == "error" {
            let status = ev.error.map_or(502, |e| e.status_code(line));
            return Err((status, line.to_string()));
        }
        if decode_audio && ev.event == "audio" {
            if let Some(b64) = ev.audio.as_deref().filter(|s| !s.is_empty()) {
                let _ = base64::engine::general_purpose::STANDARD.decode_vec(b64, &mut audio_buf);
            }
        }
    }
    if decode_audio && audio_buf.is_empty() {
        return Err((502, "上游未返回音频数据".to_string()));
    }
    Ok(audio_buf)
}

/// 处理火山豆包语音合成 3.0 JSONL 单向流响应（原生透传 JSONL，兼容解码返回二进制音频）
pub(super) async fn handle_tts_v3(
    resp: reqwest::Response,
    response_format: &str,
    is_native_route: bool,
    bill_chars: i32,
) -> Result<AudioOutcome, AudioErr> {
    let hdrs = resp.headers().clone();
    let raw_response = read_response_text(resp, &hdrs).await?;
    let upstream_ct = upstream_headers::header_str(&hdrs, "content-type")
        .unwrap_or("text/plain; charset=utf-8")
        .to_string();

    let (raw, resp_summary) = match parse_volc_tts_v3_jsonl(&raw_response, !is_native_route) {
        Ok(_) if is_native_route => {
            let summary = format!("JSONL 透传 {} bytes, {bill_chars}字符", raw_response.len());
            (
                AudioRaw {
                    headers: hdrs,
                    content_type: upstream_ct,
                    body: raw_response.into(),
                },
                summary,
            )
        }
        Ok(bytes) => {
            let summary = format!("音频数据 {} bytes, {bill_chars}字符", bytes.len());
            (
                AudioRaw {
                    headers: hdrs,
                    content_type: audio_content_type(response_format).to_string(),
                    body: bytes.into(),
                },
                summary,
            )
        }
        Err((status, err_json)) if is_native_route => {
            return Err(AudioErr::NativePassthrough {
                raw: AudioRaw {
                    headers: hdrs,
                    content_type: upstream_ct,
                    body: raw_response.clone().into(),
                },
                status: Some(status),
                err_json,
                raw_response,
            });
        }
        Err((status, msg)) => {
            return Err(AudioErr::Http {
                status,
                msg,
                snippet: Some(raw_response.chars().take(500).collect()),
                hdrs,
            });
        }
    };

    Ok(AudioOutcome {
        raw,
        duration_seconds: None,
        text_characters: Some(bill_chars),
        usage_tokens: None,
        resp_summary,
        detail_note: None,
    })
}
