/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 阿里百炼 DashScope 语音合成（`dashscope_tts`）与音频生成（`dashscope_audio_gen`）响应解析。

use super::passthrough::{decode_optional_audio_b64, finish_json_audio, read_response_text};
use super::{AudioErr, AudioOutcome};
use crate::relay::usage_extractor::UsageTokens;

#[derive(Debug)]
pub(super) struct DashscopeAudioPayload {
    pub bytes: Vec<u8>,
    pub url: Option<String>,
    pub duration_seconds: Option<f64>,
    pub characters: i32,
    pub input_tokens: Option<i32>,
    pub output_tokens: Option<i32>,
}

/// 按阿里百炼官方口径统计字符数：中文/日韩文等非 ASCII 字符计 2，ASCII 计 1。
pub(super) fn count_dashscope_tts_characters(text: &str) -> i32 {
    text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

/// 解析百炼 SpeechSynthesizer 响应 JSON（`decode_audio = false` 时跳过 Base64 解码）。
/// 官方注明 `usage.duration` 不用于 Token 计费，此处 `duration_seconds` 仅取 `output.audio.duration`。
pub(super) fn take_dashscope_audio(
    body_text: &str,
    fallback_cjk_chars: i32,
    decode_audio: bool,
) -> Result<DashscopeAudioPayload, String> {
    let value: serde_json::Value =
        serde_json::from_str(body_text).map_err(|_| "上游音频响应不是合法 JSON".to_string())?;
    if value.get("code").and_then(|v| v.as_str()).is_some_and(|s| !s.trim().is_empty()) {
        return Err(body_text.to_string());
    }

    let audio_obj = value
        .get("output")
        .and_then(|o| o.get("audio"))
        .ok_or_else(|| "上游音频响应缺少 output.audio".to_string())?;
    let raw_data = audio_obj.get("data").and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
    let url = audio_obj.get("url").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    let bytes = decode_optional_audio_b64(
        raw_data,
        url,
        decode_audio,
        "音频数据不是合法 Base64",
        "上游未返回音频数据",
    )?;

    let usage_obj = value.get("usage");
    let pos_i32 = |k1: &str, k2: &str| {
        usage_obj
            .and_then(|u| u.get(k1).or_else(|| u.get(k2)).and_then(|v| v.as_i64()))
            .filter(|&n| n > 0)
            .map(|n| n as i32)
    };

    Ok(DashscopeAudioPayload {
        bytes,
        url: decode_audio.then_some(url).flatten().map(str::to_string),
        duration_seconds: audio_obj
            .get("duration")
            .and_then(|v| v.as_f64())
            .filter(|d| d.is_finite() && *d > 0.0),
        characters: pos_i32("characters", "input_characters")
            .unwrap_or_else(|| fallback_cjk_chars.max(1)),
        input_tokens: pos_i32("input_tokens", "prompt_tokens"),
        output_tokens: pos_i32("output_tokens", "completion_tokens"),
    })
}

/// 解析百炼 Token 用量；上游缺 Token 时以请求字符数作保守下限，仅 Token 计费模型打估算标（避免字符计费模型误标）。
pub(super) fn resolve_dashscope_tokens(
    parsed: &DashscopeAudioPayload,
    fallback_cjk_chars: i32,
    is_token_billing: bool,
) -> (UsageTokens, bool) {
    let floor = fallback_cjk_chars.max(1);
    let prompt = parsed.input_tokens.unwrap_or(floor);
    let completion = parsed.output_tokens.unwrap_or(floor);
    let is_estimated =
        is_token_billing && (parsed.input_tokens.is_none() || parsed.output_tokens.is_none());
    (
        UsageTokens {
            prompt,
            completion,
            total: prompt + completion,
            ..Default::default()
        },
        is_estimated,
    )
}

/// 处理阿里百炼音频响应（支持原生 JSON 透传与 OpenAI 二进制音频流转换）
pub(super) async fn handle_response(
    resp: reqwest::Response,
    response_format: &str,
    fallback_cjk_chars: i32,
    is_native_route: bool,
    is_token_billing: bool,
) -> Result<AudioOutcome, AudioErr> {
    let hdrs = resp.headers().clone();
    let raw_response = read_response_text(resp, &hdrs).await?;
    let parsed = match take_dashscope_audio(&raw_response, fallback_cjk_chars, !is_native_route) {
        Ok(p) => p,
        Err(msg) => return Err(AudioErr::from_parse(msg, &raw_response, hdrs)),
    };

    let (usage_tokens, is_estimated) =
        resolve_dashscope_tokens(&parsed, fallback_cjk_chars, is_token_billing);
    let (characters, duration_seconds) = (parsed.characters, parsed.duration_seconds);
    let (raw, resp_summary, url_fallback) = finish_json_audio(
        is_native_route,
        raw_response,
        parsed.bytes,
        parsed.url.as_deref(),
        response_format,
        "音频文件",
        hdrs,
    )
    .await;

    Ok(AudioOutcome {
        raw,
        duration_seconds,
        text_characters: Some(characters),
        usage_tokens: Some(usage_tokens),
        resp_summary,
        detail_note: url_fallback
            .then_some("[外链降级透传]")
            .or_else(|| is_estimated.then_some("[Token保底估算]")),
    })
}
