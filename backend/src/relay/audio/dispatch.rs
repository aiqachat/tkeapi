/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: POST /v1/audio/speech
//! 语音合成（TTS）端点，支持 OpenAI 兼容格式和火山 TTS V3 SSE 协议。
//! 遵循与 video.rs 一致的 7 步流水线模式。

use crate::relay::{forward, proxy, router, upstream_headers};
use super::{AudioErr, AudioProtocol, dashscope, passthrough, volc};
use crate::models::ApiToken;
use crate::{
    error::{AppError, AppResult},
    AppState,
};
use axum::{
    extract::{Extension, OriginalUri, State},
    response::Response,
    Json,
};
use std::sync::Arc;

use super::dashscope::count_dashscope_tts_characters;
use super::passthrough::{
    audio_content_type, format_tkeapi_audio_usage_header, parse_tkeapi_audio_usage_header, TKEAPI_AUDIO_USAGE_HEADER,
};

#[derive(Debug)]
struct VolcAudioGenPayload {
    bytes: Vec<u8>,
    original_duration: f64,
    url: Option<String>,
}

/// 解析音频生成 JSON。计费只用 `original_duration`；`decode_audio = false` 时仅校验非空，跳过大体积 Base64 拷贝与解码。
fn take_volc_audio_gen(body_text: &str, decode_audio: bool) -> Result<VolcAudioGenPayload, String> {
    use base64::Engine;

    let value: serde_json::Value = serde_json::from_str(body_text)
        .map_err(|_| "音频生成响应不是 JSON".to_string())?;
    if let Some(code) = value.get("code").and_then(|v| v.as_i64()) {
        if code != 0 {
            let message = value
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("音频生成失败");
            return Err(format!("音频生成失败: code={code}, message={message}"));
        }
    }
    let original_duration = value
        .get("original_duration")
        .and_then(|v| v.as_f64())
        .filter(|secs| secs.is_finite() && *secs > 0.0)
        .ok_or_else(|| "音频生成响应缺少 original_duration".to_string())?;
    let raw_audio = value.get("audio").and_then(|v| v.as_str()).map(str::trim).unwrap_or("");
    let url = value.get("url").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
    let bytes = if decode_audio && !raw_audio.is_empty() {
        let b64: String = raw_audio.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|_| "音频生成 audio 不是合法 Base64".to_string())?
    } else {
        Vec::new()
    };
    if (if decode_audio { bytes.is_empty() } else { raw_audio.is_empty() }) && url.is_none() {
        return Err("音频生成响应没有音频".to_string());
    }
    Ok(VolcAudioGenPayload {
        bytes,
        original_duration,
        url: decode_audio.then_some(url).flatten().map(str::to_string),
    })
}

use super::AudioRaw;

struct AudioGenOutcome {
    raw: AudioRaw,
    bill_seconds: f64,
    summary: String,
}

enum AudioDelivery<T> {
    Delivered(T),
    Review,
    DownloadFailed(AudioDownloadEvidence),
}

enum AudioDownloadFailure {
    Http(u16),
    Transport(reqwest::Error),
    Read,
    Empty,
}

async fn download_generated_audio(
    client: &reqwest::Client, url: &str,
) -> Result<Vec<u8>, AudioDownloadFailure> {
    let response = client.get(url).timeout(std::time::Duration::from_secs(15)).send().await
        .map_err(AudioDownloadFailure::Transport)?;
    if !response.status().is_success() {
        return Err(AudioDownloadFailure::Http(response.status().as_u16()));
    }
    let bytes = response.bytes().await.map_err(|_| AudioDownloadFailure::Read)?;
    if bytes.is_empty() {
        return Err(AudioDownloadFailure::Empty);
    }
    Ok(bytes.to_vec())
}

struct AudioDownloadEvidence {
    request_id: Option<String>,
    reason: String,
}

fn audio_request_id(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty() && value.len() <= 256
        && value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.')))
        .then_some(value)
}

impl AudioDownloadEvidence {
    fn new(raw_response: &str, duration_seconds: Option<f64>, failure: AudioDownloadFailure) -> Self {
        let (failure, http_status) = match failure {
            AudioDownloadFailure::Http(status) => ("http", Some(status)),
            AudioDownloadFailure::Transport(_) => ("transport", None),
            AudioDownloadFailure::Read => ("read", None),
            AudioDownloadFailure::Empty => ("empty", None),
        };
        let value: serde_json::Value = serde_json::from_str(raw_response).unwrap_or_default();
        let reported = |primary, alias| {
            value.pointer(primary).or_else(|| value.pointer(alias))
                .and_then(serde_json::Value::as_i64).filter(|count| *count >= 0)
        };
        // 只保存供应商回报的标量，不保存临时链接、音频内容或计费保底值。
        let evidence = serde_json::json!({
            "download_failure": failure,
            "http_status": http_status,
            "duration_seconds": duration_seconds,
            "characters": reported("/usage/characters", "/usage/input_characters"),
            "input_tokens": reported("/usage/input_tokens", "/usage/prompt_tokens"),
            "output_tokens": reported("/usage/output_tokens", "/usage/completion_tokens"),
        });
        Self {
            request_id: value.get("request_id").and_then(serde_json::Value::as_str)
                .and_then(audio_request_id).map(str::to_owned),
            reason: format!("{}：音频已生成，下载失败 {evidence}", proxy::MERCHANT_SETTLEMENT_REVIEW_REASON),
        }
    }

    async fn persist(
        &self, state: &AppState, log_id: Option<i64>, merchant_id: i64, user_id: &str,
        header_request_id: Option<&str>,
    ) {
        let Some(log_id) = log_id else { return; };
        // 响应头 ID 沿用共享提取器的校验，正文 ID 仅作兜底。
        let request_id = header_request_id.or(self.request_id.as_deref());
        let write = sqlx::query(
            "UPDATE logs SET error_message = COALESCE(NULLIF(error_message, ''), $1),
             upstream_request_id = COALESCE(NULLIF(upstream_request_id, ''), $2)
             WHERE id = $3 AND merchant_id = $4 AND user_id = $5 AND status_code = 0 AND is_completed = 0
               AND (COALESCE(error_message, '') = '' OR ($2::text IS NOT NULL AND COALESCE(upstream_request_id, '') = ''))",
        ).bind(&self.reason).bind(request_id).bind(log_id).bind(merchant_id).bind(user_id)
            .execute(&state.db.pool);
        match tokio::time::timeout(std::time::Duration::from_secs(1), write).await {
            Ok(Ok(_)) => {}
            Ok(Err(error)) => tracing::warn!("[Audio] 下载待核对凭证写入失败 log_id={}: {}", log_id, error),
            Err(_) => tracing::warn!("[Audio] 下载待核对凭证写入超时 log_id={}", log_id),
        }
    }
}

// 百炼下载失败沿用原 HA 待核对额度状态；渠道异常不能回滚已保存的下载证据。
async fn retain_dashscope_download_hold(
    state: &AppState, log_id: Option<i64>, merchant_id: i64, user_id: &str,
) {
    let Some(log_id) = log_id else { return; };
    let retain = async {
        let mut tx = state.db.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED").execute(&mut *tx).await?;
        let pending: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM logs WHERE id = $1 AND merchant_id = $2 AND user_id = $3
             AND status_code = 0 AND is_completed = 0 FOR UPDATE",
        ).bind(log_id).bind(merchant_id).bind(user_id).fetch_optional(&mut *tx).await?;
        if pending.is_some() {
            proxy::retain_durable_channel(&mut tx, log_id).await?;
        }
        tx.commit().await
    };
    match tokio::time::timeout(std::time::Duration::from_secs(1), retain).await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::warn!("[Audio] 百炼下载待核对额度状态写入失败 log_id={}: {}", log_id, error),
        Err(_) => tracing::warn!("[Audio] 百炼下载待核对额度状态写入超时 log_id={}", log_id),
    }
}

/// 解析火山音频生成响应（原生 `/api/v3/tts/create` 原样透传 JSON，OpenAI 兼容路径解码 Base64 或下载外链返回二进制音频）
#[allow(clippy::too_many_arguments)]
async fn handle_volcengine_audio_gen(
    resp: reqwest::Response,
    attempt_start: std::time::Instant,
    request_content_str: &str,
    upstream_body_str: &str,
    pre_deduction: f64,
    pre_deduct_gift: f64,
    response_format: &str,
    merchant: bool,
    is_native_route: bool,
) -> Result<AudioDelivery<AudioGenOutcome>, (crate::relay::ha::FailBill, Option<axum::http::HeaderMap>)> {
    let mut upstream_hdrs = resp.headers().clone();
    upstream_hdrs.remove(TKEAPI_AUDIO_USAGE_HEADER);
    let raw_response = match resp.text().await {
        Ok(body) => body,
        Err(e) if merchant => { tracing::warn!("[Audio] 商户音频生成响应读取失败: {}", e); return Ok(AudioDelivery::Review); }
        Err(_) => String::new(),
    };
    let parsed = match take_volc_audio_gen(&raw_response, !is_native_route) {
        Ok(parsed) => parsed,
        Err(err_msg) => {
            if merchant && serde_json::from_str::<serde_json::Value>(&raw_response).ok()
                .and_then(|value| value.get("code").and_then(|v| v.as_i64())).is_none_or(|code| code == 0) {
                tracing::warn!("[Audio] 商户音频生成结果无法确认: {}", err_msg);
                return Ok(AudioDelivery::Review);
            }
            let latency_ms = attempt_start.elapsed().as_millis() as u32;
            let status_code = proxy::infer_error_status_code_from_str(&err_msg);
            let bill = crate::relay::ha::FailBill::http(
                latency_ms,
                status_code,
                err_msg.clone(),
                request_content_str,
                upstream_body_str.to_string(),
            )
            .pre(pre_deduction, pre_deduct_gift)
            .content(Some(raw_response.chars().take(500).collect()))
            .client(err_msg);
            return Err((bill, Some(upstream_hdrs)));
        }
    };
    if is_native_route {
        let summary = format!(
            "音频生成原生透传 {} bytes, {:.2}秒",
            raw_response.len(),
            parsed.original_duration
        );
        let raw = AudioRaw {
            headers: upstream_hdrs,
            content_type: "application/json".to_string(),
            body: raw_response.into(),
        };
        return Ok(AudioDelivery::Delivered(AudioGenOutcome {
            raw,
            bill_seconds: parsed.original_duration,
            summary,
        }));
    }
    let bytes = if let Some(url) = parsed.url.as_deref().filter(|_| parsed.bytes.is_empty()) {
        match download_generated_audio(crate::services::http_client::safe_outbound_client(), url).await {
            Ok(bytes) => bytes,
            Err(failure) if merchant => return Ok(AudioDelivery::DownloadFailed(
                AudioDownloadEvidence::new(&raw_response, Some(parsed.original_duration), failure),
            )),
            Err(failure) => {
                let latency_ms = attempt_start.elapsed().as_millis() as u32;
                let bill = match failure {
                    AudioDownloadFailure::Http(status) => {
                        let message = format!("音频生成结果下载失败: HTTP {status}");
                        crate::relay::ha::FailBill::http(latency_ms, status, &message, request_content_str, upstream_body_str).client(message)
                    }
                    AudioDownloadFailure::Transport(error) => {
                        let message = format!("音频生成结果下载失败: {error}");
                        crate::relay::ha::FailBill::transport(latency_ms, message, request_content_str, upstream_body_str)
                    }
                    AudioDownloadFailure::Read | AudioDownloadFailure::Empty => {
                        let message = "音频生成结果为空";
                        crate::relay::ha::FailBill::http(latency_ms, 502, message, request_content_str, upstream_body_str).client(message)
                    }
                };
                return Err((bill.pre(pre_deduction, pre_deduct_gift), Some(upstream_hdrs)));
            }
        }
    } else {
        parsed.bytes
    };
    let summary = format!(
        "音频生成 {} bytes, {:.2}秒",
        bytes.len(),
        parsed.original_duration
    );
    let raw = AudioRaw {
        headers: upstream_hdrs,
        content_type: audio_content_type(response_format).to_string(),
        body: bytes.into(),
    };
    Ok(AudioDelivery::Delivered(AudioGenOutcome {
        raw,
        bill_seconds: parsed.original_duration,
        summary,
    }))
}

// ── 阿里百炼 DashScope 语音合成 & 音频生成响应解析 ─────────────────

#[derive(Debug)]
struct DashscopeAudioPayload {
    bytes: Vec<u8>,
    url: Option<String>,
    duration_seconds: Option<f64>,
    characters: i32,
    input_tokens: Option<i32>,
    output_tokens: Option<i32>,
}

struct DashscopeAudioOutcome {
    raw: AudioRaw,
    usage_tokens: crate::relay::usage_extractor::UsageTokens,
    characters: i32,
    duration_seconds: Option<f64>,
    summary: String,
}

/// 商户请求文本必须能放进现有 i32 字符计费，避免超长文本截断后少计。
fn merchant_audio_text_billable(text: &str) -> bool {
    let chars = text.chars().count();
    let weighted = text.chars().try_fold(0i64, |total, c| total.checked_add(if c.is_ascii() { 1 } else { 2 }));
    i32::try_from(chars).is_ok() && weighted.is_some_and(|total| i32::try_from(total).is_ok())
}

/// 解析阿里百炼 SpeechSynthesizer 响应 JSON（兼容 output.audio.data Base64 与 output.audio.url 外链）
/// 商户不能把超过 i32 的百炼用量截断后结算。缺字段或非正数仍交给原有保底。
fn dashscope_merchant_usage_fits(body: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else { return false; };
    let Some(usage) = value.get("usage") else { return true; };
    let unsafe_count = |keys: &[&str]| {
        keys.iter().filter_map(|key| usage.get(*key)).any(|value| match value.as_i64() {
            Some(number) => number > i64::from(i32::MAX),
            None => value.as_u64().is_some() || value.as_f64().is_some_and(|number| number > f64::from(i32::MAX)),
        })
    };
    !unsafe_count(&["characters", "input_characters", "input_tokens", "prompt_tokens", "output_tokens", "completion_tokens"])
}

fn take_dashscope_audio(
    body_text: &str,
    fallback_cjk_chars: i32,
) -> Result<DashscopeAudioPayload, String> {
    use base64::Engine;

    let value: serde_json::Value = serde_json::from_str(body_text)
        .map_err(|_| "阿里百炼音频响应不是合法 JSON".to_string())?;
    if let Some(code) = value
        .get("code")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let message = value
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("阿里百炼音频请求失败");
        return Err(format!("阿里百炼音频错误: code={code}, message={message}"));
    }

    let audio_obj = value
        .get("output")
        .and_then(|o| o.get("audio"))
        .ok_or_else(|| "阿里百炼音频响应缺少 output.audio".to_string())?;

    let audio_b64 = audio_obj
        .get("data")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>();
    let bytes = if audio_b64.is_empty() {
        Vec::new()
    } else {
        base64::engine::general_purpose::STANDARD
            .decode(audio_b64)
            .map_err(|_| "阿里百炼 output.audio.data 不是合法 Base64".to_string())?
    };

    let url = audio_obj
        .get("url")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    if bytes.is_empty() && url.is_none() {
        return Err("阿里百炼音频响应缺少音频数据（data 与 url 均为空）".to_string());
    }

    let usage_obj = value.get("usage");
    let duration_seconds = audio_obj
        .get("duration")
        .and_then(|v| v.as_f64())
        .or_else(|| usage_obj.and_then(|u| u.get("duration")).and_then(|v| v.as_f64()))
        .filter(|d| d.is_finite() && *d > 0.0);

    let characters = usage_obj
        .and_then(|u| {
            u.get("characters")
                .or_else(|| u.get("input_characters"))
                .and_then(|v| v.as_i64())
        })
        .filter(|&c| c > 0)
        .map(|c| c as i32)
        .unwrap_or_else(|| fallback_cjk_chars.max(1));

    let input_tokens = usage_obj
        .and_then(|u| {
            u.get("input_tokens")
                .or_else(|| u.get("prompt_tokens"))
                .and_then(|v| v.as_i64())
        })
        .filter(|&n| n > 0)
        .map(|n| n as i32);

    let output_tokens = usage_obj
        .and_then(|u| {
            u.get("output_tokens")
                .or_else(|| u.get("completion_tokens"))
                .and_then(|v| v.as_i64())
        })
        .filter(|&n| n > 0)
        .map(|n| n as i32);

    Ok(DashscopeAudioPayload {
        bytes,
        url,
        duration_seconds,
        characters,
        input_tokens,
        output_tokens,
    })
}

/// 处理阿里百炼 `dashscope_tts` 与 `dashscope_audio_gen` 上游响应（支持原生 JSON 透传与 OpenAI 二进制音频流转换）
#[allow(clippy::too_many_arguments)]
async fn handle_dashscope_audio(
    resp: reqwest::Response,
    attempt_start: std::time::Instant,
    request_content_str: &str,
    upstream_body_str: &str,
    pre_deduction: f64,
    pre_deduct_gift: f64,
    response_format: &str,
    fallback_cjk_chars: i32,
    is_native_route: bool,
    merchant: bool,
) -> Result<AudioDelivery<DashscopeAudioOutcome>, (crate::relay::ha::FailBill, Option<axum::http::HeaderMap>)> {
    let upstream_hdrs = resp.headers().clone();
    let raw_response = resp.text().await.unwrap_or_default();
    if merchant && !dashscope_merchant_usage_fits(&raw_response) {
        tracing::warn!("[Audio] 商户百炼用量超出可计价范围，保留冻结记录");
        return Ok(AudioDelivery::Review);
    }
    let parsed = match take_dashscope_audio(&raw_response, fallback_cjk_chars) {
        Ok(parsed) => parsed,
        Err(err_msg) => {
            let latency_ms = attempt_start.elapsed().as_millis() as u32;
            let status_code = proxy::infer_error_status_code_from_str(&err_msg);
            let bill = crate::relay::ha::FailBill::http(
                latency_ms,
                status_code,
                err_msg.clone(),
                request_content_str,
                upstream_body_str.to_string(),
            )
            .pre(pre_deduction, pre_deduct_gift)
            .content(Some(raw_response.chars().take(500).collect()))
            .client(err_msg);
            return Err((bill, Some(upstream_hdrs)));
        }
    };

    let (raw, audio_byte_len) = if is_native_route {
        let len = parsed.bytes.len();
        (
            AudioRaw {
                headers: upstream_hdrs,
                content_type: "application/json".to_string(),
                body: raw_response.into(),
            },
            len,
        )
    } else {
        let bytes = if let Some(url) = parsed.url.as_deref().filter(|_| parsed.bytes.is_empty()) {
            match download_generated_audio(crate::services::http_client::safe_outbound_client(), url).await {
                Ok(bytes) => bytes,
                Err(failure) if merchant => return Ok(AudioDelivery::DownloadFailed(
                    AudioDownloadEvidence::new(&raw_response, parsed.duration_seconds, failure),
                )),
                Err(failure) => {
                    let latency_ms = attempt_start.elapsed().as_millis() as u32;
                    let bill = match failure {
                        AudioDownloadFailure::Http(status) => {
                            let message = format!("阿里百炼音频下载失败: HTTP {status}");
                            crate::relay::ha::FailBill::http(latency_ms, status, &message, request_content_str, upstream_body_str).client(message)
                        }
                        AudioDownloadFailure::Transport(error) => {
                            let message = format!("阿里百炼音频下载失败: {error}");
                            crate::relay::ha::FailBill::transport(latency_ms, message, request_content_str, upstream_body_str)
                        }
                        AudioDownloadFailure::Read | AudioDownloadFailure::Empty => {
                            let message = "阿里百炼音频下载结果为空";
                            crate::relay::ha::FailBill::http(latency_ms, 502, message, request_content_str, upstream_body_str).client(message)
                        }
                    };
                    return Err((bill.pre(pre_deduction, pre_deduct_gift), Some(upstream_hdrs)));
                }
            }
        } else {
            parsed.bytes
        };
        let len = bytes.len();
        (
            AudioRaw {
                headers: upstream_hdrs,
                content_type: audio_content_type(response_format).to_string(),
                body: bytes.into(),
            },
            len,
        )
    };

    // 零亏损保底：若上游未返回 input_tokens / output_tokens，按字符数与时长/字节折算保底
    let est_secs = parsed
        .duration_seconds
        .unwrap_or_else(|| (audio_byte_len as f64 / 6000.0).max(1.0));
    let characters = if merchant { parsed.characters.max(fallback_cjk_chars) } else { parsed.characters };
    let prompt_tokens = parsed
        .input_tokens
        .map(|count| if merchant { count.max(fallback_cjk_chars.max(1)) } else { count })
        .unwrap_or_else(|| fallback_cjk_chars.max(1));
    let completion_floor = ((est_secs * 50.0).ceil() as i32).max(50);
    let completion_tokens = parsed
        .output_tokens
        .map(|count| if merchant { count.max(completion_floor) } else { count })
        .unwrap_or(completion_floor);
    if merchant && (prompt_tokens < 0 || completion_tokens < 0 || i64::from(prompt_tokens) + i64::from(completion_tokens) > i64::from(i32::MAX)) {
        tracing::warn!("[Audio] 商户百炼用量合计超出可计价范围，保留冻结记录");
        return Ok(AudioDelivery::Review);
    }
    let usage_tokens = crate::relay::usage_extractor::UsageTokens {
        prompt: prompt_tokens,
        completion: completion_tokens,
        total: prompt_tokens + completion_tokens,
        ..Default::default()
    };

    let summary = format!(
        "百炼音频 {} bytes, 输入{} tokens, 输出{} tokens, {}字符",
        audio_byte_len, prompt_tokens, completion_tokens, characters
    );

    Ok(AudioDelivery::Delivered(DashscopeAudioOutcome {
        raw,
        usage_tokens,
        characters,
        duration_seconds: parsed.duration_seconds,
        summary,
    }))
}

// ── 火山 TTS V3 SSE 响应结构 ───────────────────────────────────

/// 火山 TTS V3 SSE 事件 JSON 结构
#[derive(serde::Deserialize)]
struct VolcTtsEvent {
    /// 状态码: 0 或 3000 表示成功，其他为错误
    code: i32,
    /// 状态消息
    #[serde(default)]
    message: String,
    /// Base64 编码的音频数据片段
    #[serde(default)]
    data: Option<String>,
    /// 用量信息（最后一个事件包含）
    #[serde(default)]
    usage: Option<VolcTtsUsage>,
}

/// 火山 TTS 用量
#[derive(serde::Deserialize)]
struct VolcTtsUsage {
    /// 文本字数
    #[serde(default)]
    text_words: Option<i32>,
}

impl VolcTtsEvent {
    /// 兼容多种成功/完成码：0=数据块成功, 3000=文档标注成功, 20000000=流结束确认
    #[inline]
    fn is_ok_code(&self) -> bool {
        matches!(self.code, 0 | 3000 | 20000000)
    }

    /// 剥离 SSE `data:` 前缀并跳过空白行，返回 JSON 字符串切片
    #[inline]
    fn strip_sse_line(line: &str) -> Option<&str> {
        let line = line.trim();
        if line.is_empty() {
            return None;
        }
        Some(
            line.strip_prefix("data: ")
                .or_else(|| line.strip_prefix("data:"))
                .unwrap_or(line),
        )
    }
}

// ── 主处理函数 ──────────────────────────────────────────────────

/// POST /v1/audio/speech — 语音合成
pub async fn audio_speech(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    OriginalUri(uri): OriginalUri,
    headers: axum::http::HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> AppResult<Response> {
    let req_start = std::time::Instant::now();
    let raw_path = uri.path();
    let entry_path = raw_path.to_string();
    let log_id = upstream_headers::resolve_request_log_id_with_headers(&headers, Some("音频"));
    // 判断是否为官方原生路由（/api/v3/tts/...），影响模型提取和响应格式
    let is_native_route = raw_path != "/v1/audio/speech";
    let is_model_source_caller = upstream_headers::header_str(
        &headers,
        crate::api::tokens::MODEL_SOURCE_RELAY_HEADER,
    )
    .is_some_and(|v| v.trim() == "1");
    let request_content_str =
        proxy::sanitize_base64(&serde_json::to_string(&body).unwrap_or_default());

    let model = super::extract_audio_model(raw_path, is_native_route, &headers, &body)
    .ok_or_else(|| AppError::BadRequest("Missing required parameter: model".to_string()))?;

    // ── 1. Token 模型权限校验（渠道选择前快速拦截） ──
    proxy::check_model_permission(&state, &token, model, &entry_path, Some("音频")).await?;

    // ── 2. 用户上下文 ──
    let ctx = proxy::get_user_context(&state, &token.user_id, token.team_id).await?;
    proxy::require_merchant_pricing(&ctx)?;

    // ── 3. 渠道选择 + HA failover ──
    let mut ha = crate::relay::ha::HaAttempt::begin(&state, token.high_availability, req_start).await;
    let mut billing_rule_cache = None;
    let mut access_cache = None;
    let mut db_model: Option<crate::models::Model> = None;

    while ha.cont() {
        let attempt_start = std::time::Instant::now();
        let mut ha_pool = ha.init_pool();
        let channel = match proxy::select_channel_with_db(
            &state,
            &token,
            model,
            &ctx,
            &entry_path,
            db_model.as_ref(),
            &ha.exclude_aids,
            !ha.had_upstream,
            Some("音频"),
            &mut ha_pool,
        )
        .await
        {
            Ok(c) => {
                ha.note_pool(ha_pool);
                ha.on_channel(&c);
                c
            }
            Err(e) => {
                ha.note_pool(ha_pool);
                ha.on_select_err(e);
                break;
            }
        };

        // ── 4. 预扣费检查（category = "音频"） ──
        let (pre_deduction, resolved_cat) = match proxy::check_access_with_model(
            &state,
            &token,
            model,
            &ctx,
            Some("音频"),
            &channel,
            db_model.as_ref(),
            &mut access_cache,
            &mut billing_rule_cache,
        )
        .await
        {
            Ok((pre, m, cat)) => {
                if db_model.is_none() {
                    db_model = m;
                }
                (pre, cat)
            }
            Err(e) => {
                if ha.retry_channel_quota(&channel, &e) {
                    continue;
                }
                ha.on_access_err(e);
                break;
            }
        };

        // ── 5. 转发规则解析（category = "音频"） ──
        let mut resolved = match forward::resolve_or_infer_forward(
            &state,
            &token,
            &channel,
            model,
            &resolved_cat,
            &entry_path,
            raw_path,
            db_model.as_ref(),
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                ha.on_access_err(e);
                break;
            }
        };
        if let Err(e) = resolved.check_merchant_access(&channel, ctx.merchant_id) {
            ha.on_access_err(e);
            break;
        }

        // 火山 TTS 3.0 动态音色路径占位符替换（原生入口零拷贝沿用原路径段防二次编码，兼容入口取 body.voice 归一化后编码）
        if resolved.upstream_path.contains("${voice_id}") {
            let encoded = match forward::extract_volc_tts_v3_path_voice(raw_path) {
                Some(v) => std::borrow::Cow::Borrowed(v),
                None => urlencoding::encode(forward::normalize_volc_tts_v3_voice(
                    body.get("voice").and_then(|v| v.as_str()),
                )),
            };
            resolved.upstream_path = resolved.upstream_path.replace("${voice_id}", &encoded);
        }

        // 模型映射：渠道内部映射 + 模型表别名映射
        let (final_resolved_model, mapping_source) =
            router::resolve_model(&channel, model, db_model.as_ref(), None);

        // 查询计费规则（同 billing_rule_id 复用，供计费阶段使用）
        let mut db_rule =
            proxy::get_model_billing_rule(&state, db_model.as_ref(), &mut billing_rule_cache)
                .await
                .cloned();

        // ── 6. 请求体转换 ──
        let mut upstream_body: serde_json::Value = forward::transform_request_body(
            &resolved,
            &final_resolved_model,
            &body,
            &resolved_cat,
            db_rule.as_ref(),
            Some(&state.http_client),
        )
        .await;
        if resolved.target_type == "volcengine_audio_gen" {
            if let Some(reason) = forward::seed_audio_ref_block_reason(&upstream_body) {
                ha.on_access_err(AppError::BadRequest(reason));
                break;
            }
        }

        let preferred_base =
            crate::relay::domain_pool::preferred_base_url(&channel.base_url, &channel.backup_base_urls);
        let url = forward::build_upstream_url(
            &preferred_base,
            &resolved,
            &final_resolved_model,
            &channel.api_key,
        );

        // 提取请求文本（OpenAI input / 顶层 text / 阿里百炼 input.text 或 input.text_prompt / 火山 req_params.text / 旧版 request.text）
        let request_text_str = super::extract_request_text(&body);
        if ctx.merchant_id != 0 && !merchant_audio_text_billable(request_text_str) {
            ha.on_access_err(AppError::BadRequest("请求文本超出可计价长度".into()));
            break;
        }
        let mut request_text_chars: i32 = request_text_str.chars().count() as i32;
        if ctx.merchant_id != 0 && resolved.target_type == "volcengine_tts" {
            if let Some(sent) = upstream_body.pointer("/req_params/text").and_then(|value| value.as_str()).or_else(|| upstream_body.pointer("/req_params/ssml").and_then(|value| value.as_str())) {
                if !merchant_audio_text_billable(sent) {
                    ha.on_access_err(AppError::BadRequest("请求文本超出可计价长度".into()));
                    break;
                }
                request_text_chars = request_text_chars.max(sent.chars().count() as i32);
            }
        }
        let sent_audio_prompt = (ctx.merchant_id != 0 && resolved.target_type == "dashscope_audio_gen")
            .then(|| upstream_body.pointer("/input/text_prompt").and_then(|value| value.as_str()))
            .flatten();
        if let Some(sent) = sent_audio_prompt {
            if !merchant_audio_text_billable(sent) {
                ha.on_access_err(AppError::BadRequest("请求文本超出可计价长度".into()));
                break;
            }
        }
        let dashscope_cjk_chars: i32 = count_dashscope_tts_characters(sent_audio_prompt.unwrap_or(request_text_str)).max(count_dashscope_tts_characters(request_text_str));

        // 提取音频格式（OpenAI response_format / 阿里百炼 input.format / 火山 req_params.audio_params.format）
        let protocol = AudioProtocol::resolve(&resolved.target_type, raw_path, &body);
        let audio_task = (protocol == AudioProtocol::VolcArkAudioGen || db_rule.as_ref().is_some_and(|r| r.billing_rule == "volc_audio_gen"))
            .then(|| forward::detect_volc_ark_audio_task(&upstream_body));
        let bill_chars = super::count_bill_chars(protocol, request_text_str, model, db_model.as_ref().map(|m| m.original_id.as_str()));
        let response_format = super::extract_response_format(&body, protocol);
        let is_duration_billing = db_rule.as_ref().is_some_and(|r| r.billing_type == "duration");
        let is_token_billing = db_rule.as_ref().is_some_and(|r| r.billing_type == "tokens");

        // 【一条日志原则】请求前预记录日志
        let ep = format!(
            "{}|{}",
            raw_path,
            resolved
                .upstream_path
                .replace("${model}", &final_resolved_model)
        );

        crate::relay_debug!(
            "[Audio] 模型={} 目标类型={} URL={} 文本字符数={}",
            model,
            resolved.target_type,
            url,
            request_text_chars
        );

        if ha.pending_log_id.is_none() {
            match proxy::record_pending_log(proxy::PendingLog {
                    state: &state,
                    token: &token,
                    model,
                    endpoint: &ep,
                    is_stream: 0,
                    request_content: Some(&request_content_str),
                    upstream_url: Some(&url),
                    channel: &channel,
                    plugin_tag: None,
                    category: Some(resolved_cat.as_str()),
                    db_model: db_model.as_ref(),
                    billing_rule: db_rule.as_ref(),
                    forward_eid: Some(&resolved.eid),
                    requested_log_id: Some(&log_id),
                    task_id: None,
                    inflight_seq: proxy::take_inflight_seq(&mut access_cache),
                })
                .await {
                Ok(id) => ha.set_pending(Some(id)),
                Err(e) => { ha.on_access_err(e); break; }
            }
        } else if let Some(id) = ha.pending_log_id {
            if let Err(e) = proxy::sync_fallback_pending_holds(&state, &token, id, &channel, &mut access_cache).await {
                ha.on_access_err(e);
                break;
            }
        }

        // 【连接保护】上游请求+预扣+落库放独立 task，客户端断开后仍能完成
        let is_sse = raw_path.ends_with("/sse");
        let is_volc_tts_route = raw_path == "/api/v3/tts/unidirectional/sse"
            || raw_path == "/api/v3/tts/unidirectional";
        let is_volc_audio_gen_route = raw_path == "/api/v3/tts/create";
        let is_dashscope_audio_route = raw_path.starts_with("/api/v1/services/audio/");
        let pending_log_id = ha.pending_log_id;
        let timeout_ctx = ha.timeout_ctx();
        let fail_buf = ha.buf();

        let result_rx = crate::relay::spawn_protected(&state, &ha, {
            let (state, token, mut channel, ctx) = (state.clone(), token.clone(), channel.clone(), ctx.clone());
            let entry_path = entry_path.clone();
            let (model, response_format, ep) = (model.to_string(), response_format.clone(), ep.clone());
            let (request_content_str, db_model, resolved_cat) = (request_content_str.clone(), db_model.clone(), resolved_cat.clone());
            async move {
                // 先执行资金锁校验与预扣冻结（防并发透支），失败分支通过 FailBill 挂载预扣额自动退还
                let upstream_body_str = proxy::sanitize_base64(&upstream_body.to_string());
                let (pre_deduct_gift, pre_deduction) = proxy::pre_deduct_or_intercept(
                    &state,
                    &token,
                    &channel,
                    &model,
                    pre_deduction,
                    &ep,
                    req_start,
                    0,
                    &request_content_str,
                    &upstream_body_str,
                    None,
                    pending_log_id,
                    db_model.as_ref(),
                    Some(resolved_cat.as_str()),
                    ctx.merchant_id,
                )
                .await?;

                let body_bytes = forward::prepare_request_auth_bytes(
                    &resolved,
                    &channel.api_key,
                    &mut upstream_body,
                );
                drop(upstream_body);
                let (hit_base, _, resp) = match crate::relay::domain_pool::send_ha(
                    &channel,
                    timeout_ctx,
                    false,
                    ctx.merchant_id,
                    &fail_buf,
                    |base_url| {
                        let req_url = forward::build_upstream_url(
                            base_url,
                            &resolved,
                            &final_resolved_model,
                            &channel.api_key,
                        );
                        let builder = crate::relay::outbound_request(
                            &channel,
                            reqwest::Method::POST,
                            &req_url,
                        )
                        .header("Content-Type", "application/json");
                        let builder = forward::apply_request_auth_bytes(
                            builder,
                            &resolved,
                            &channel.api_key,
                            body_bytes.clone(),
                            base_url,
                        );
                        let builder = forward::apply_audio_request_headers(builder, &resolved.target_type, &final_resolved_model, &entry_path);
                        (req_url, crate::services::http_client::with_timeout(builder, timeout_ctx.resolve()))
                    },
                )
                .await
                {
                    Ok(pair) => pair,
                    Err(err_msg) => {
                        let latency_ms = attempt_start.elapsed().as_millis() as u32;
                        let bill = crate::relay::ha::FailBill::transport(
                            latency_ms,
                            err_msg,
                            &request_content_str,
                            upstream_body_str,
                        )
                        .pre(pre_deduction, pre_deduct_gift);
                        return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, None));
                    }
                };
                // 记账日志 upstream_url 按实际命中域名拼接（管理员可见切域，用户侧日志不返回该字段）
                channel.base_url = hit_base;

                #[cfg(test)]
                if std::env::var_os("MERCHANT_E2E_ALL_PROTECTED_PANIC").is_some() && token.user_id == "e2e-audio" { panic!("injected audio protected task termination"); }
                let status = resp.status().as_u16();
                if !resp.status().is_success() {
                    let upstream_hdrs = resp.headers().clone();
                    let err = resp.text().await.unwrap_or_default();
                    let latency_ms = attempt_start.elapsed().as_millis() as u32;
                    let bill = crate::relay::ha::FailBill::http(
                        latency_ms,
                        status,
                        err,
                        &request_content_str,
                        upstream_body_str,
                    )
                    .pre(pre_deduction, pre_deduct_gift);
                    return Err(crate::relay::ha::HaAttempt::park(
                        &fail_buf,
                        bill,
                        Some(upstream_hdrs),
                    ));
                }

                // 根据 target_type 和路由类型分发响应处理（tkeapi 直通在原生音频路径下按入口路由自动匹配响应解析与计费提取）
                let request_id = upstream_headers::extract_upstream_request_id(resp.headers());
                let preserve_request_id = || crate::relay::save_merchant_upstream_request_id(
                    &state, pending_log_id, ctx.merchant_id, request_id.as_deref(),
                );
                let mut bill_seconds: Option<f64> = None;
                let mut custom_usage_tokens: Option<crate::relay::usage_extractor::UsageTokens> =
                    None;
                let is_tkeapi_target = resolved.target_type == "tkeapi";
                let is_volc_audio_gen = resolved.target_type == "volcengine_audio_gen"
                    || (is_tkeapi_target && is_volc_audio_gen_route);
                let is_dashscope_audio = matches!(
                    resolved.target_type.as_str(),
                    "dashscope_tts" | "dashscope_audio_gen"
                ) || (is_tkeapi_target && is_dashscope_audio_route);
                let use_protocol_decoder = ctx.merchant_id == 0 || matches!(protocol, AudioProtocol::VolcTtsV3 | AudioProtocol::VolcArkAudioGen);
                let mut detail_note = None;
                let mut decoded_chars = None;
                let (raw, text_characters, resp_summary) = if use_protocol_decoder {
                    let outcome = match protocol {
                        AudioProtocol::VolcAudioGen => {
                            volc::handle_audio_gen(resp, &response_format, is_native_route).await
                        }
                        AudioProtocol::VolcArkAudioGen => {
                            volc::handle_ark_audio_gen(resp, &response_format, is_native_route).await
                        }
                        AudioProtocol::VolcTts { is_sse } => {
                            volc::handle_tts(
                                resp, &response_format, is_native_route, is_sse, bill_chars,
                            )
                            .await
                        }
                        AudioProtocol::VolcTtsV3 => {
                            volc::handle_tts_v3(
                                resp, &response_format, is_native_route, bill_chars,
                            )
                            .await
                        }
                        AudioProtocol::Dashscope { .. } => {
                            dashscope::handle_response(
                                resp, &response_format, bill_chars, is_native_route,
                                is_token_billing,
                            )
                            .await
                        }
                        AudioProtocol::BinaryPassthrough { is_tkeapi } => {
                            passthrough::handle_response(
                                resp, &response_format, bill_chars, is_tkeapi,
                                is_duration_billing, is_token_billing,
                            )
                            .await
                        }
                    };
                    let outcome = match outcome {
                        Ok(o) => o,
                        Err(_) if ctx.merchant_id != 0 => {
                            preserve_request_id().await;
                            return Ok(None);
                        }
                        Err(AudioErr::NativePassthrough { raw, status, err_json, raw_response }) => {
                            let status_code = status
                                .unwrap_or_else(|| proxy::infer_error_status_code_from_str(&err_json));
                            let _ = proxy::record_zero_cost_fail(proxy::ZeroCostUpstreamFail {
                                state: &state,
                                token: &token,
                                channel: &channel,
                                model: &model,
                                prefer_http_status: Some(status_code),
                                endpoint: &ep,
                                latency_ms: req_start.elapsed().as_millis() as u32,
                                is_stream: 0,
                                request_content: request_content_str,
                                response_body: err_json.clone(),
                                response_content: Some(raw_response),
                                upstream_req_content: Some(upstream_body_str),
                                billing_detail: None,
                                hint_category: Some(db_model.as_ref().and_then(|m| m.type_name.as_deref()).unwrap_or("音频")),
                                pending_log_id,
                                db_model: db_model.as_ref(),
                                client_msg: Some(&err_json),
                                pre_deducted: pre_deduction,
                                pre_deduct_gift,
                                upstream_request_id: upstream_headers::extract_upstream_request_id(&raw.headers),
                            })
                            .await;
                            return Ok(Some((raw, None)));
                        }
                        Err(AudioErr::Http { status, msg, snippet, hdrs }) => {
                            let mut bill = crate::relay::ha::FailBill::http(
                                attempt_start.elapsed().as_millis() as u32,
                                status,
                                msg,
                                &request_content_str,
                                upstream_body_str,
                            )
                            .pre(pre_deduction, pre_deduct_gift);
                            if snippet.is_some() {
                                bill = bill.content(snippet);
                            }
                            return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, Some(hdrs)));
                        }
                        Err(AudioErr::Transport { msg, hdrs }) => {
                            let bill = crate::relay::ha::FailBill::transport(
                                attempt_start.elapsed().as_millis() as u32,
                                msg,
                                &request_content_str,
                                upstream_body_str,
                            )
                            .pre(pre_deduction, pre_deduct_gift);
                            return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, hdrs));
                        }
                    };

                    bill_seconds = outcome.duration_seconds;
                    decoded_chars = outcome.text_characters;
                    custom_usage_tokens = outcome.usage_tokens;
                    detail_note = outcome.detail_note;
                    (outcome.raw, decoded_chars.unwrap_or(0), outcome.resp_summary)
                } else if is_volc_audio_gen {
                    let outcome = match handle_volcengine_audio_gen(
                        resp,
                        attempt_start,
                        &request_content_str,
                        &upstream_body_str,
                        pre_deduction,
                        pre_deduct_gift,
                        &response_format,
                        ctx.merchant_id != 0,
                        is_native_route,
                    )
                    .await
                    {
                        Ok(AudioDelivery::Delivered(o)) => o,
                        Ok(AudioDelivery::DownloadFailed(evidence)) => {
                            evidence.persist(&state, pending_log_id, ctx.merchant_id, &token.user_id, request_id.as_deref()).await;
                            return Ok(None);
                        }
                        Ok(AudioDelivery::Review) => {
                            preserve_request_id().await;
                            return Ok(None);
                        }
                        Err((bill, hdrs)) => {
                            return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, hdrs));
                        }
                    };
                    bill_seconds = Some(outcome.bill_seconds);
                    (outcome.raw, 0, outcome.summary)
                } else if is_dashscope_audio {
                    let outcome = match handle_dashscope_audio(
                        resp,
                        attempt_start,
                        &request_content_str,
                        &upstream_body_str,
                        pre_deduction,
                        pre_deduct_gift,
                        &response_format,
                        dashscope_cjk_chars,
                        is_native_route,
                        ctx.merchant_id != 0,
                    )
                    .await
                    {
                        Ok(AudioDelivery::Delivered(o)) => o,
                        Ok(AudioDelivery::DownloadFailed(evidence)) => {
                            evidence.persist(&state, pending_log_id, ctx.merchant_id, &token.user_id, request_id.as_deref()).await;
                            retain_dashscope_download_hold(&state, pending_log_id, ctx.merchant_id, &token.user_id).await;
                            return Ok(None);
                        }
                        Ok(AudioDelivery::Review) => {
                            preserve_request_id().await;
                            return Ok(None);
                        }
                        Err((bill, hdrs)) => {
                            return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, hdrs));
                        }
                    };
                    bill_seconds = outcome.duration_seconds;
                    custom_usage_tokens = Some(outcome.usage_tokens);
                    (outcome.raw, outcome.characters, outcome.summary)
                } else if resolved.target_type == "volcengine_tts"
                    || (is_tkeapi_target && is_volc_tts_route)
                {
                    // 在所有权被 raw_response 消耗前提取响应头
                    let upstream_hdrs = resp.headers().clone();
                    let default_ct = if is_sse {
                        "text/event-stream"
                    } else {
                        audio_content_type(&response_format)
                    };
                    let upstream_ct = upstream_headers::header_str(&upstream_hdrs, "content-type")
                        .unwrap_or(default_ct)
                        .to_string();

                    let raw_response = match resp.text().await {
                        Ok(body) => body,
                        Err(e) if ctx.merchant_id != 0 => {
                            tracing::warn!("[Audio] 商户上游响应读取失败，保留冻结记录: {}", e);
                            preserve_request_id().await;
                            return Ok(None);
                        }
                        Err(_) => String::new(),
                    };

                    // 检查并记录火山 TTS 的业务错误（原生路由退费并透传 200，兼容路由退费并返回推断状态码）
                    if let Some(err_json) = detect_volcengine_tts_error(&raw_response) {
                        if ctx.merchant_id != 0 {
                            preserve_request_id().await;
                            crate::relay::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id,
                                "上游语音流返回业务错误，预扣保留待核对").await;
                            return Ok(None);
                        }
                        if is_native_route {
                            let latency_ms = req_start.elapsed().as_millis() as u32;
                            let _ = record_volcengine_tts_error(
                                &state,
                                &token,
                                &channel,
                                &model,
                                pre_deduction,
                                pre_deduct_gift,
                                &ep,
                                &err_json,
                                latency_ms,
                                &request_content_str,
                                &raw_response,
                                &upstream_body_str,
                                pending_log_id,
                                db_model.as_ref(),
                                upstream_headers::extract_upstream_request_id(&upstream_hdrs),
                            )
                            .await;

                            return Ok(Some((
                                AudioRaw {
                                    headers: upstream_hdrs,
                                    content_type: upstream_ct,
                                    body: raw_response.into(),
                                },
                                None,
                            )));
                        } else {
                            let latency_ms = attempt_start.elapsed().as_millis() as u32;
                            let display_err = if let Ok(event) =
                                serde_json::from_str::<VolcTtsEvent>(&err_json)
                            {
                                format!(
                                    "火山 TTS 错误: code={}, message={}",
                                    event.code, event.message
                                )
                            } else {
                                err_json.clone()
                            };
                            let status_code = proxy::infer_error_status_code_from_str(&display_err);
                            let bill = crate::relay::ha::FailBill::http(
                                latency_ms,
                                status_code,
                                display_err.clone(),
                                &request_content_str,
                                upstream_body_str,
                            )
                            .pre(pre_deduction, pre_deduct_gift)
                            .content(Some(raw_response))
                            .client(display_err);
                            return Err(crate::relay::ha::HaAttempt::park(
                                &fail_buf,
                                bill,
                                Some(upstream_hdrs),
                            ));
                        }
                    }

                    let merchant_audio = if ctx.merchant_id != 0 {
                        match consume_volcengine_tts_sse(&raw_response, request_text_chars, true) {
                            Ok(audio) => Some(audio),
                            Err(_) => {
                                preserve_request_id().await;
                                crate::relay::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id,
                                    "上游语音流完整性无法确认，预扣保留待核对").await;
                                return Ok(None);
                            }
                        }
                    } else {
                        None
                    };

                    if is_native_route {
                        // 官方原生路由：透传上游 SSE/Chunked 响应原文，同时提取 usage.text_words 用于计费
                        let chars = extract_volcengine_tts_usage(&raw_response)
                            .map(|count| if ctx.merchant_id != 0 { count.max(request_text_chars) } else { count })
                            .unwrap_or(request_text_chars);
                        let mode_str = if is_sse { "SSE" } else { "Chunked" };
                        let summary = format!(
                            "{} 透传 {} bytes, {}字符",
                            mode_str,
                            raw_response.len(),
                            chars
                        );
                        let raw = AudioRaw {
                            headers: upstream_hdrs,
                            content_type: upstream_ct,
                            body: raw_response.into(),
                        };
                        (raw, chars, summary)
                    } else {
                        // OpenAI 兼容路由：解析 SSE 事件流 → Base64 解码 → 返回二进制音频流
                        match merchant_audio.map(Ok).unwrap_or_else(|| consume_volcengine_tts_sse(&raw_response, request_text_chars, false)) {
                            Ok((bytes, chars)) => {
                                let chars = if ctx.merchant_id != 0 { chars.max(request_text_chars) } else { chars };
                                let summary =
                                    format!("音频数据 {} bytes, {}字符", bytes.len(), chars);
                                let raw = AudioRaw {
                                    headers: upstream_hdrs,
                                    content_type: audio_content_type(&response_format).to_string(),
                                    body: bytes.into(),
                                };
                                (raw, chars, summary)
                            }
                            Err(err_msg) => {
                                // SSE 事件级错误（HTTP 200 但业务失败，如 Invalid X-Api-Key）
                                let latency_ms = attempt_start.elapsed().as_millis() as u32;
                                let status_code = proxy::infer_error_status_code_from_str(&err_msg);
                                let bill = crate::relay::ha::FailBill::http(
                                    latency_ms,
                                    status_code,
                                    err_msg.clone(),
                                    &request_content_str,
                                    upstream_body_str,
                                )
                                .pre(pre_deduction, pre_deduct_gift)
                                .content(Some(raw_response))
                                .client(err_msg);
                                return Err(crate::relay::ha::HaAttempt::park(
                                    &fail_buf,
                                    bill,
                                    Some(upstream_hdrs),
                                ));
                            }
                        }
                    }
                } else {
                    // 其他 target_type（如 openai / tkeapi 二进制音频流）：直接透传；
                    // TKEAPI 模型源直通优先读取上游回传的 x-tkeapi-audio-usage 头确保按秒/字符/Token 同口径结算
                    let mut upstream_hdrs = resp.headers().clone();
                    let upstream_ct = upstream_headers::header_str(&upstream_hdrs, "content-type")
                        .unwrap_or(audio_content_type(&response_format))
                        .to_string();
                    let mut eff_chars = request_text_chars;
                    if is_tkeapi_target {
                        let (hdr_secs, hdr_chars, hdr_usage) =
                            parse_tkeapi_audio_usage_header(&upstream_hdrs);
                        upstream_hdrs.remove(TKEAPI_AUDIO_USAGE_HEADER);
                        bill_seconds = bill_seconds.or(hdr_secs);
                        custom_usage_tokens = custom_usage_tokens.or(hdr_usage);
                        if let Some(c) = hdr_chars {
                            eff_chars = c;
                        }
                    }
                    let bytes = match resp.bytes().await {
                        Ok(bytes) => bytes,
                        Err(e) if ctx.merchant_id != 0 => {
                            tracing::warn!("[Audio] 商户上游音频读取失败，保留冻结记录: {}", e);
                            preserve_request_id().await;
                            return Ok(None);
                        }
                        Err(_) => Default::default(),
                    };
                    if ctx.merchant_id != 0 && bytes.is_empty() {
                        tracing::warn!("[Audio] 商户上游音频为空，保留冻结记录");
                        preserve_request_id().await;
                        return Ok(None);
                    }
                    if ctx.merchant_id > 0 {
                        let media_type = upstream_ct.split(';').next().unwrap_or_default().trim();
                        let declared_json = media_type.eq_ignore_ascii_case("application/json")
                            || media_type.rsplit_once('+').is_some_and(|(_, suffix)| suffix.eq_ignore_ascii_case("json"));
                        let candidate = bytes.trim_ascii_start();
                        let json_body = matches!(candidate.first(), Some(b'{' | b'['))
                            .then(|| std::str::from_utf8(candidate).ok()).flatten()
                            .filter(|body| serde_json::from_str::<serde_json::Value>(body).is_ok());
                        if declared_json || json_body.is_some() {
                            if let Some(rejection) = json_body.filter(|body| proxy::merchant_pre_generation_rejection(body)) {
                                let bill = crate::relay::ha::FailBill::biz(
                                    attempt_start.elapsed().as_millis() as u32,
                                    rejection, proxy::extract_error_message(rejection), &request_content_str,
                                    upstream_body_str,
                                ).pre(pre_deduction, pre_deduct_gift);
                                return Err(crate::relay::ha::HaAttempt::park(&fail_buf, bill, Some(upstream_hdrs)));
                            }
                            preserve_request_id().await;
                            crate::relay::mark_merchant_submission_uncertain(
                                &state, pending_log_id, ctx.merchant_id, "上游语音接口返回 JSON，音频交付结果待核对",
                            ).await;
                            return Ok(None);
                        }
                    }
                    if is_tkeapi_target && ctx.merchant_id == 0 {
                        // 兼容旧版未透传计量头的上游：若本站模型为按秒计费且未拿到时长，从音频字节保守估算，杜绝 0 元白嫖
                        if bill_seconds.is_none()
                            && db_rule
                                .as_ref()
                                .is_some_and(|r| r.billing_type == "duration")
                            && !bytes.is_empty()
                        {
                            let est_secs = if bytes.len() >= 44
                                && &bytes[0..4] == b"RIFF"
                                && &bytes[8..12] == b"WAVE"
                            {
                                let byte_rate =
                                    u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]])
                                        as f64;
                                if byte_rate > 0.0 {
                                    ((bytes.len().saturating_sub(44)) as f64 / byte_rate).max(1.0)
                                } else {
                                    (bytes.len() as f64 / 16_000.0).max(1.0)
                                }
                            } else {
                                // MP3/AAC/OPUS 兜底按 128kbps (16KB/s) 保底估算，至少 1 秒
                                (bytes.len() as f64 / 16_000.0).max(1.0)
                            };
                            bill_seconds = Some((est_secs * 100.0).round() / 100.0);
                        }
                    }

                    let summary = format!("音频数据 {} bytes", bytes.len());
                    let raw = AudioRaw {
                        headers: upstream_hdrs,
                        content_type: upstream_ct,
                        body: bytes,
                    };
                    (raw, eff_chars, summary)
                };

                // ── 计费结算 ──
                let latency_ms = req_start.elapsed().as_millis() as u32;

                // 音频生成按 original_duration 走现有按秒公式；语音合成仍按字符；百炼与 TKEAPI 直通同时保留字符数、时长与真实 UsageTokens。
                let mut features = crate::relay::usage_extractor::ExtractedFeatures {
                    audio_task: audio_task.map(str::to_string),
                    text_characters: if use_protocol_decoder { decoded_chars } else if (bill_seconds.is_some() && !is_dashscope_audio && !is_tkeapi_target)
                        || (ctx.merchant_id != 0 && text_characters == 0)
                    {
                        None
                    } else {
                        Some(text_characters)
                    },
                    duration_seconds: bill_seconds,
                    ..Default::default()
                };

                let usage_hdr = is_model_source_caller
                    .then(|| {
                        format_tkeapi_audio_usage_header(
                            bill_seconds,
                            text_characters,
                            custom_usage_tokens.as_ref(),
                        )
                    })
                    .flatten();
                let usage_tokens = if let Some(u) = custom_usage_tokens {
                    u
                } else if bill_seconds.is_some() {
                    crate::relay::usage_extractor::UsageTokens::default()
                } else {
                    crate::relay::usage_extractor::UsageTokens {
                        completion: text_characters,
                        total: text_characters,
                        ..Default::default()
                    }
                };

                let (cost, mut billing_detail) = crate::relay::calculate_relay_cost(
                    &state,
                    db_model.as_ref(),
                    db_rule.as_mut(),
                    &channel,
                    &ctx,
                    &usage_tokens,
                    &mut features,
                    mapping_source.as_deref(),
                    &model,
                    &final_resolved_model,
                    pending_log_id,
                )
                .await;
                billing_detail = if use_protocol_decoder {
                    match detail_note { Some(note) => format!("{billing_detail} | {note}"), None => billing_detail }
                } else if resolved.target_type == "dashscope_audio_gen" {
                    format!("音频生成 | {billing_detail}")
                } else if resolved.target_type == "dashscope_tts" {
                    format!("语音合成 {text_characters}字符 | {billing_detail}")
                } else if let Some(secs) = bill_seconds {
                    format!("音频生成 {secs:.2}秒 | {billing_detail}")
                } else {
                    format!("语音合成 {text_characters}字符 | {billing_detail}")
                };

                #[cfg(feature = "commercial_plugins")]
                if ctx.merchant_id != 0 && usage_tokens.prompt == 0 && usage_tokens.completion == 0 && crate::relay::generic::merchant_zero_usage_requires_review(&features) {
                    preserve_request_id().await;
                    let reason = format!("{}：音频响应缺少可计费用量", proxy::MERCHANT_SETTLEMENT_REVIEW_REASON);
                    crate::relay::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, &reason).await;
                    if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                    return Ok(None);
                }

                let committed = proxy::record_recoverable_bill(proxy::BillRecord {
                    ctx: crate::relay::ha::HaBillCtx::new(&state, &token, &model, &ep)
                        .category(resolved_cat.as_str())
                        .db(db_model.as_ref()),
                    channel: &channel,
                    log_id: pending_log_id,
                    usage: usage_tokens,
                    cost,
                    pre_deducted: pre_deduction,
                    pre_deduct_gift,
                    latency_ms,
                    is_stream: 0,
                    status_code: 200,
                    error_msg: None,
                    request: Some(request_content_str),
                    response: Some(resp_summary),
                    upstream_req: Some(upstream_body_str),
                    detail: Some(billing_detail),
                    features: Some(features),
                    time_multiplier: db_rule.as_ref().map(|r| r.applied_multiplier),
                    db_rule: db_rule.as_ref(),
                    plugin_tag: None,
                    upstream_request_id: request_id,
                }, ctx.merchant_id)
                .await;

                if ctx.merchant_id != 0 && !committed { return Ok(None); }

                Ok(Some((raw, usage_hdr)))
            }
        });

        let bill_ctx = crate::relay::ha::HaBillCtx::new(&state, &token, model, &ep)
            .category(resolved_cat.as_str())
            .db(db_model.as_ref());
        match crate::relay::join_protected(&mut ha, result_rx, &bill_ctx, &channel, Some(&url)).await {
            crate::relay::ProtectJoin::Ok(Some((raw, usage_hdr))) => {
                let ms = attempt_start.elapsed().as_millis() as u32;
                ha.ok(&state, &channel, &url, ms).await;
                let mut resp = upstream_headers::with_request_id(
                    upstream_headers::with_content_type(&raw.headers, raw.content_type, raw.body),
                    &log_id,
                );
                if let Some(val) = usage_hdr {
                    resp.headers_mut().insert(
                        axum::http::header::HeaderName::from_static(TKEAPI_AUDIO_USAGE_HEADER),
                        val,
                    );
                }
                return Ok(resp);
            }
            crate::relay::ProtectJoin::Ok(None) => {
                if ctx.merchant_id != 0 { crate::relay::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, crate::relay::proxy::MERCHANT_SETTLEMENT_REVIEW_REASON).await; }
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                ha.retain_pending_for_review();
                ha.save(&state).await;
                return Ok(upstream_headers::with_request_id(crate::relay::merchant_settlement_review_response(), &log_id));
            }
            crate::relay::ProtectJoin::Retry => {
                ha.bump();
                continue;
            }
            crate::relay::ProtectJoin::Terminated if ctx.merchant_id != 0 => {
                ha.retain_pending_for_review();
                crate::relay::mark_merchant_submission_uncertain(&state, pending_log_id, ctx.merchant_id, "请求处理异常终止，请核对上游后处理").await;
                if let Some(id) = pending_log_id { state.in_flight_logs.remove(&id); }
                ha.save(&state).await;
                return Ok(upstream_headers::with_request_id(crate::relay::merchant_settlement_review_response(), &log_id));
            }
            crate::relay::ProtectJoin::Stop | crate::relay::ProtectJoin::Terminated => break,
        }
    } // end while

    Err(ha
        .finish(
            &crate::relay::ha::HaBillCtx::new(&state, &token, model, &entry_path)
                .category("音频")
                .db(db_model.as_ref()),
        )
        .await)
}

// ── 火山 TTS V3 响应解析 ───────────────────────────────────

/// 从火山 TTS V3 SSE 响应文本中提取 usage.text_words（最后一个事件包含）。
/// 轻量级函数：仅解析 JSON 事件提取用量，不解码音频数据。
/// 返回 None 表示上游未返回用量。
fn extract_volcengine_tts_usage(body_text: &str) -> Option<i32> {
    let mut text_words: Option<i32> = None;
    for line in body_text.lines() {
        let Some(json_str) = VolcTtsEvent::strip_sse_line(line) else {
            continue;
        };
        if let Ok(event) = serde_json::from_str::<VolcTtsEvent>(json_str) {
            if let Some(tw) = event.usage.and_then(|u| u.text_words) {
                text_words = Some(tw);
            }
        }
    }
    text_words
}

/// 解析火山 TTS V3 SSE 响应文本，解码 Base64 音频片段并拼接。
/// 返回 Ok((完整音频字节, 文本字符数)) 或 Err(错误描述)。
/// 调用方负责读取原始响应文本，以便在错误时用于日志记录。
fn consume_volcengine_tts_sse(
    body_text: &str,
    fallback_chars: i32,
    strict: bool,
) -> Result<(Vec<u8>, i32), String> {
    use base64::Engine;

    let mut audio_buf: Vec<u8> = Vec::new();
    let mut text_words: Option<i32> = None;
    let mut completed = false;

    for line in body_text.lines() {
        let Some(json_str) = VolcTtsEvent::strip_sse_line(line) else {
            continue;
        };
        if strict && (json_str.starts_with(':') || json_str.starts_with("event:") || json_str.starts_with("id:") || json_str.starts_with("retry:")) {
            continue;
        }
        let Ok(event) = serde_json::from_str::<VolcTtsEvent>(json_str) else {
            if strict {
                return Err("火山 TTS 响应包含无法解析的事件".to_string());
            }
            continue;
        };

        if !event.is_ok_code() {
            return Err(format!(
                "火山 TTS 错误: code={}, message={}",
                event.code, event.message
            ));
        }

        // 解码 Base64 音频数据片段并拼接
        if let Some(ref b64_data) = event.data {
            if !b64_data.is_empty() {
                match base64::engine::general_purpose::STANDARD.decode(b64_data) {
                    Ok(decoded) => audio_buf.extend_from_slice(&decoded),
                    Err(_) if strict => return Err("火山 TTS 音频片段无法解码".to_string()),
                    Err(_) => {}
                }
            }
        }

        completed |= event.code == 20000000;

        // 提取用量（最后一个事件包含 usage.text_words）
        if let Some(tw) = event.usage.and_then(|u| u.text_words) {
            text_words = Some(tw);
        }
    }

    if audio_buf.is_empty() {
        return Err("火山 TTS 未返回音频数据".to_string());
    }
    if strict && !completed {
        return Err("火山 TTS 缺少结束事件".to_string());
    }

    // 优先使用上游返回的 text_words，否则回落到请求文本字符数
    let final_chars = text_words.unwrap_or(fallback_chars);
    Ok((audio_buf, final_chars))
}

/// 检查火山 TTS V3 SSE 或 Chunked 响应体文本中是否包含错误事件。
/// 如果包含，返回代表错误的原始 JSON 字符串（原生响应结构）。
fn detect_volcengine_tts_error(body_text: &str) -> Option<String> {
    for line in body_text.lines() {
        let Some(json_str) = VolcTtsEvent::strip_sse_line(line) else {
            continue;
        };
        if let Ok(event) = serde_json::from_str::<VolcTtsEvent>(json_str) {
            if !event.is_ok_code() {
                return Some(json_str.to_string());
            }
        }
    }
    None
}

/// 记录火山 TTS 错误日志并执行退费结算（不包装错误类型：原生路径可仍返回 200 透传）。
/// 返回已规范化的状态码，兼容路由须用同一码构造 `upstream_fail`，避免日志与 HA/客户端不一致。
async fn record_volcengine_tts_error(
    state: &Arc<AppState>,
    token: &ApiToken,
    channel: &crate::models::Channel,
    model: &str,
    pre_deduction: f64,
    pre_deduct_gift: f64,
    ep: &str,
    err_msg: &str,
    latency_ms: u32,
    request_content_str: &str,
    raw_response: &str,
    upstream_body_str: &str,
    pending_log_id: Option<i64>,
    db_model: Option<&crate::models::Model>,
    upstream_request_id: Option<String>,
) -> u16 {
    let status_code = proxy::infer_error_status_code_from_str(err_msg);
    let (status_code, _) = proxy::record_zero_cost_fail(proxy::ZeroCostUpstreamFail {
        state,
        token,
        channel,
        model,
        prefer_http_status: Some(status_code),
        endpoint: ep,
        latency_ms,
        is_stream: 0,
        request_content: request_content_str.to_string(),
        response_body: err_msg.to_string(),
        response_content: Some(raw_response.to_string()),
        upstream_req_content: Some(upstream_body_str.to_string()),
        billing_detail: None,
        hint_category: Some(
            db_model
                .and_then(|m| m.type_name.as_deref())
                .unwrap_or("音频"),
        ),
        pending_log_id,
        db_model,
        client_msg: Some(err_msg),
        pre_deducted: pre_deduction,
        pre_deduct_gift,
        upstream_request_id,
    })
    .await;
    status_code
}

#[cfg(test)]
mod audio_gen_tests {
    use super::{take_volc_audio_gen, AudioDelivery};

    #[test]
    fn bills_original_duration_and_decodes_audio() {
        let payload = r#"{"audio":"YQ==","duration":10.0,"original_duration":82.8,"url":"https://example.invalid/a.mp3"}"#;
        let parsed = take_volc_audio_gen(payload, true).expect("payload");
        assert_eq!(parsed.bytes, b"a");
        assert_eq!(parsed.original_duration, 82.8);
        assert!(parsed.url.is_none() || parsed.bytes == b"a");

        // 原生透传跳过 Base64 解码，仅校验音频非空并保留 original_duration 计费
        let native = take_volc_audio_gen(payload, false).expect("native payload");
        assert!(native.bytes.is_empty());
        assert_eq!(native.original_duration, 82.8);
    }

    #[test]
    fn rejects_missing_duration() {
        let err = take_volc_audio_gen(r#"{"audio":"YQ==","duration":10.0}"#, true).unwrap_err();
        assert!(err.contains("original_duration"));
    }

    #[tokio::test]
    async fn merchant_audio_generation_distinguishes_uncertain_results() {
        use axum::response::IntoResponse;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let app = axum::Router::new().route("/{kind}", axum::routing::get(move |axum::extract::Path(kind): axum::extract::Path<String>| async move {
            match kind.as_str() {
                "download" => axum::http::StatusCode::BAD_GATEWAY.into_response(),
                "empty" => axum::http::StatusCode::OK.into_response(),
                "success" => r#"{"code":0,"original_duration":1,"audio":"YQ=="}"#.into_response(),
                "failure" => r#"{"code":100,"message":"failed"}"#.into_response(),
                "invalid" => "not json".into_response(),
                "dashscope" => axum::Json(serde_json::json!({
                    "request_id": "dashscope-request",
                    "output": {"audio": {"url": format!("http://{address}/empty?signature=secret"), "duration": 3.5}},
                    "usage": {"input_tokens": 12, "output_tokens": 17},
                })).into_response(),
                _ => axum::Json(serde_json::json!({
                    "code": 0,
                    "request_id": "volc-request",
                    "original_duration": 1,
                    "url": format!("http://{address}/download?signature=secret"),
                })).into_response(),
            }
        }));
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        for (path, merchant, expected) in [("success", true, 1), ("failure", true, 2), ("invalid", true, 0), ("result", true, 3), ("result", false, 2)] {
            let response = client.get(format!("http://{address}/{path}")).send().await.unwrap();
            let result = super::handle_volcengine_audio_gen(response, std::time::Instant::now(), "", "", 1.5, 1.0, "mp3", merchant, false).await;
            match expected {
                0 => assert!(matches!(result, Ok(AudioDelivery::Review))),
                1 => { let Ok(AudioDelivery::Delivered(outcome)) = result else { panic!("expected audio"); }; assert_eq!(outcome.raw.body.as_ref(), b"a"); assert_eq!(outcome.bill_seconds, 1.0); }
                3 => {
                    let Ok(AudioDelivery::DownloadFailed(evidence)) = result else { panic!("expected download evidence"); };
                    assert_eq!(evidence.request_id.as_deref(), Some("volc-request"));
                    assert!(!evidence.reason.contains("signature"));
                    let fields: serde_json::Value = serde_json::from_str(evidence.reason.split_once("下载失败 ").unwrap().1).unwrap();
                    assert_eq!(fields["download_failure"], "http");
                    assert_eq!(fields["http_status"], 502);
                    assert_eq!(fields["duration_seconds"], 1.0);
                    assert!(fields["input_tokens"].is_null());
                }
                _ => assert!(result.is_err()),
            }
        }
        let response = client.get(format!("http://{address}/dashscope")).send().await.unwrap();
        let result = super::handle_dashscope_audio(response, std::time::Instant::now(), "", "", 1.5, 1.0, "mp3", 100, false, true).await;
        let Ok(AudioDelivery::DownloadFailed(evidence)) = result else { panic!("expected DashScope download evidence"); };
        assert_eq!(evidence.request_id.as_deref(), Some("dashscope-request"));
        assert!(!evidence.reason.contains("signature"));
        let fields: serde_json::Value = serde_json::from_str(evidence.reason.split_once("下载失败 ").unwrap().1).unwrap();
        assert_eq!(fields["download_failure"], "empty");
        assert_eq!(fields["duration_seconds"], 3.5);
        assert_eq!(fields["input_tokens"], 12);
        assert_eq!(fields["output_tokens"], 17);
        assert!(fields["characters"].is_null());
        server.abort();
    }

    #[test]
    fn volc_tts_sse_parsing_and_error_detection() {
        let sse_ok = concat!(
            "data: {\"code\":0,\"message\":\"\",\"data\":\"SGVs\"}\n\n",
            "data:{\"code\":3000,\"message\":\"ok\",\"data\":\"bG8=\"}\n\n",
            "data: {\"code\":20000000,\"message\":\"done\",\"usage\":{\"text_words\":18}}\n\n"
        );
        assert_eq!(super::extract_volcengine_tts_usage(sse_ok), Some(18));
        assert!(super::detect_volcengine_tts_error(sse_ok).is_none());
        let (audio, chars) = super::consume_volcengine_tts_sse(sse_ok, 5, true).expect("sse ok");
        assert_eq!(audio, b"Hello");
        assert_eq!(chars, 18);

        let sse_err = "data: {\"code\":40401,\"message\":\"invalid voice\"}\n";
        assert_eq!(
            super::detect_volcengine_tts_error(sse_err).as_deref(),
            Some("{\"code\":40401,\"message\":\"invalid voice\"}")
        );
        let err_msg = super::consume_volcengine_tts_sse(sse_err, 5, true).unwrap_err();
        assert!(err_msg.contains("code=40401"));
        for body in [
            "data: {\"code\":0,\"data\":\"YQ==\"}\n",
            "data: {\"code\":0,\"data\":\"YQ==\"}\ndata: {broken}\ndata: {\"code\":20000000}\n",
            "data: {\"code\":0,\"data\":\"YQ==\"}\ndata: {\"code\":0,\"data\":\"!\"}\ndata: {\"code\":20000000}\n",
        ] {
            assert!(super::consume_volcengine_tts_sse(body, 5, true).is_err());
            assert!(super::consume_volcengine_tts_sse(body, 5, false).is_ok());
        }
    }

    #[test]
    fn dashscope_tts_cjk_character_count_and_response_parsing() {
        // 中文汉字计 2 字符，ASCII 字母/数字/标点计 1 字符："你好A1!" => 2+2+1+1+1 = 7
        assert_eq!(super::count_dashscope_tts_characters("你好A1!"), 7);
        assert!(super::merchant_audio_text_billable("你好A1!"));
        assert!(super::merchant_audio_text_billable(""));

        let resp_ok = r#"{
            "output": {
                "audio": {
                    "data": "SGVsbG8=",
                    "url": "https://dashscope.oss.aliyuncs.com/test.mp3",
                    "duration": 3.5
                }
            },
            "usage": {
                "characters": 14,
                "input_tokens": 12,
                "output_tokens": 180
            },
            "request_id": "req-123"
        }"#;
        let parsed = super::take_dashscope_audio(resp_ok, 7).expect("dashscope ok");
        assert_eq!(parsed.bytes, b"Hello");
        assert_eq!(parsed.characters, 14);
        assert_eq!(parsed.input_tokens, Some(12));
        assert_eq!(parsed.output_tokens, Some(180));
        assert_eq!(parsed.duration_seconds, Some(3.5));
        assert!(super::dashscope_merchant_usage_fits(resp_ok));
        let overflow = resp_ok.replace("\"input_tokens\": 12", "\"input_tokens\": 2147483648");
        assert!(!super::dashscope_merchant_usage_fits(&overflow));

        let resp_err = r#"{"code":"InvalidParameter","message":"voice is invalid"}"#;
        let err = super::take_dashscope_audio(resp_err, 7).unwrap_err();
        assert!(err.contains("InvalidParameter"));
    }

    #[test]
    fn tkeapi_audio_usage_header_roundtrip_and_stripped_for_end_clients() {
        let val = super::format_tkeapi_audio_usage_header(
            Some(6.25),
            14,
            Some(&crate::relay::usage_extractor::UsageTokens {
                prompt: 12,
                completion: 180,
                total: 192,
                ..Default::default()
            }),
        )
        .expect("encoded header");
        let mut hdrs = axum::http::HeaderMap::new();
        hdrs.insert(axum::http::header::HeaderName::from_static(super::TKEAPI_AUDIO_USAGE_HEADER), val);
        let (secs, chars, usage) = super::parse_tkeapi_audio_usage_header(&hdrs);
        assert_eq!((secs, chars), (Some(6.25), Some(14)));
        let u = usage.expect("usage tokens");
        assert_eq!((u.prompt, u.completion, u.total), (12, 180, 192));
        let client_resp = crate::relay::upstream_headers::with_content_type(&hdrs, "audio/mpeg", Vec::new());
        assert!(client_resp.headers().get(super::TKEAPI_AUDIO_USAGE_HEADER).is_none());
    }
}
