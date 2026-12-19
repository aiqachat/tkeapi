/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 音频中继共享传输工具与 OpenAI / TKEAPI 二进制流透传处理。

use super::{AudioErr, AudioOutcome, AudioRaw};
use crate::relay::upstream_headers;
use crate::relay::usage_extractor::UsageTokens;

/// TKEAPI 模型源内部音频计费元数据头（`secs,chars,prompt,completion`；
/// 仅在上游收到 `X-Tkeapi-Model-Source: 1` 且成功结算时回传，`upstream_headers` 默认屏蔽防透给终端客户）
pub(super) const TKEAPI_AUDIO_USAGE_HEADER: &str = "x-tkeapi-audio-usage";

/// 读取上游文本响应体，传输中断直接返回 `AudioErr::Transport` 防止空包误扣费
pub(super) async fn read_response_text(
    resp: reqwest::Response,
    hdrs: &axum::http::HeaderMap,
) -> Result<String, AudioErr> {
    resp.text().await.map_err(|err| AudioErr::Transport {
        msg: format!("读取上游音频失败: {err}"),
        hdrs: Some(hdrs.clone()),
    })
}

/// 根据音频格式返回对应的 MIME Content-Type
pub(super) fn audio_content_type(format: &str) -> &'static str {
    match format {
        "mp3" => "audio/mpeg",
        "opus" | "ogg_opus" => "audio/ogg",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "wav" => "audio/wav",
        "pcm" => "audio/pcm",
        _ => "audio/mpeg",
    }
}

/// 按需解码可选 Base64 音频并校验非空（`decode_audio = false` 时跳过大体积解码，仅校验 `raw_b64` 或 `url` 至少其一非空）
pub(super) fn decode_optional_audio_b64(
    raw_b64: &str,
    url: Option<&str>,
    decode_audio: bool,
    b64_err: &str,
    empty_err: &str,
) -> Result<Vec<u8>, String> {
    use base64::Engine;

    let bytes = if decode_audio && !raw_b64.is_empty() {
        let decoded = if raw_b64.bytes().any(|b| b.is_ascii_whitespace()) {
            let clean: Vec<u8> = raw_b64.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
            base64::engine::general_purpose::STANDARD.decode(&clean)
        } else {
            base64::engine::general_purpose::STANDARD.decode(raw_b64)
        };
        decoded.map_err(|_| b64_err.to_string())?
    } else {
        Vec::new()
    };
    let has_inline = if decode_audio { !bytes.is_empty() } else { !raw_b64.is_empty() };
    if !has_inline && url.is_none() {
        return Err(empty_err.to_string());
    }
    Ok(bytes)
}

/// 下载上游已生成的免费音频外链：单次 600s 超时，遇瞬时网络错 / 5xx / 429 重试 1 次；彻底失败打 1 条 warn。
async fn download_audio_url(url: &str, vendor_label: &str) -> Option<axum::body::Bytes> {
    let client = crate::services::http_client::safe_outbound_client();
    for attempt in 0..2 {
        let req = crate::services::http_client::with_timeout(
            client.get(url),
            std::time::Duration::from_secs(600),
        );
        match req.send().await {
            Ok(r) if r.status().is_success() => {
                if let Ok(b) = r.bytes().await {
                    if !b.is_empty() {
                        return Some(b);
                    }
                }
            }
            Ok(r) if (400..500).contains(&r.status().as_u16()) && r.status().as_u16() != 429 => {
                break;
            }
            Err(e) if e.is_timeout() => break,
            _ => {}
        }
        if attempt == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
    }
    tracing::warn!("[Audio] {vendor_label}外链下载失败，已降级透传上游 URL");
    None
}

/// 火山生成 / 百炼共用：原生路由透传 JSON；兼容路由优先用已解码字节，否则高超时 + 短重试下载外链返回二进制音频；
/// 上游已生成成功并计费，若外链重试后仍下载失败则不退费、不触发 HA 切渠，直接降级透传含上游 URL 的原始 JSON。
/// 同步在源头单次脱敏 `raw_response` 返回供日志落库（避免克隆大体积 Base64）。
pub(super) async fn finish_json_audio(
    is_native_route: bool,
    raw_response: String,
    bytes: Vec<u8>,
    url: Option<&str>,
    response_format: &str,
    vendor_label: &str,
    hdrs: axum::http::HeaderMap,
) -> (AudioRaw, String, bool) {
    let resp_log = crate::relay::proxy::sanitize_base64(&raw_response);
    if !is_native_route {
        let bin = if !bytes.is_empty() {
            Some(axum::body::Bytes::from(bytes))
        } else {
            download_audio_url(url.unwrap_or(""), vendor_label).await
        };
        if let Some(body) = bin {
            return (
                AudioRaw {
                    headers: hdrs,
                    content_type: audio_content_type(response_format).to_string(),
                    body,
                },
                resp_log,
                false,
            );
        }
    }
    (
        AudioRaw {
            headers: hdrs,
            content_type: "application/json".to_string(),
            body: raw_response.into(),
        },
        resp_log,
        !is_native_route,
    )
}

pub(super) fn format_tkeapi_audio_usage_header(
    secs: Option<f64>,
    chars: i32,
    usage: Option<&UsageTokens>,
) -> Option<axum::http::HeaderValue> {
    let s = secs.filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.0);
    let (c, (p, o)) = (
        chars.max(0),
        usage.map_or((0, 0), |u| (u.prompt.max(0), u.completion.max(0))),
    );
    (s > 0.0 || c > 0 || p > 0 || o > 0)
        .then(|| axum::http::HeaderValue::from_str(&format!("{s:.4},{c},{p},{o}")).ok())
        .flatten()
}

pub(super) fn parse_tkeapi_audio_usage_header(
    headers: &axum::http::HeaderMap,
) -> (Option<f64>, Option<i32>, Option<UsageTokens>) {
    let Some(raw) = upstream_headers::header_str(headers, TKEAPI_AUDIO_USAGE_HEADER) else {
        return (None, None, None);
    };
    let mut it = raw.split(',').map(str::trim);
    let secs = it
        .next()
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    let mut pos_i32 = || it.next().and_then(|v| v.parse::<i32>().ok()).filter(|&v| v > 0);
    let (chars, p, o) = (pos_i32(), pos_i32().unwrap_or(0), pos_i32().unwrap_or(0));
    let usage = (p > 0 || o > 0).then_some(UsageTokens {
        prompt: p,
        completion: o,
        total: p + o,
        ..Default::default()
    });
    (secs, chars, usage)
}

/// 从二进制音频字节推导时长（秒），返回 `(时长, 是否为非 WAV 保守估算)`。
/// 标准 WAV 按 `byte_rate` 精确计算；非 WAV 按 64kbps（8KB/s，对齐火山/主流默认 MP3 码率，至少 1 秒）保底防白嫖并标记估算。
pub(super) fn estimate_binary_audio_duration(bytes: &[u8]) -> (f64, bool) {
    let wav_secs = (bytes.len() >= 44 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE")
        .then(|| u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]) as f64)
        .filter(|&rate| rate > 0.0)
        .map(|rate| ((bytes.len() - 44) as f64 / rate).max(1.0));
    let (raw_secs, estimated) = match wav_secs {
        Some(s) => (s, false),
        None => ((bytes.len() as f64 / 8_000.0).max(1.0), true),
    };
    ((raw_secs * 100.0).round() / 100.0, estimated)
}

/// Token 计费音频走二进制透传缺计量头时，按音频时长（50 tokens/s）与输入字符数取大保底防击穿
pub(super) fn estimate_passthrough_audio_tokens(bytes: &[u8], request_text_chars: i32) -> UsageTokens {
    let (secs, _) = estimate_binary_audio_duration(bytes);
    let prompt = request_text_chars.max(1);
    let completion = ((secs * 50.0).ceil() as i32).max(prompt);
    UsageTokens {
        prompt,
        completion,
        total: prompt + completion,
        ..Default::default()
    }
}

/// 处理 OpenAI / TKEAPI 二进制音频流透传响应
pub(super) async fn handle_response(
    resp: reqwest::Response,
    response_format: &str,
    request_text_chars: i32,
    is_tkeapi: bool,
    is_duration_billing: bool,
    is_token_billing: bool,
) -> Result<AudioOutcome, AudioErr> {
    let mut hdrs = resp.headers().clone();
    let content_type = upstream_headers::header_str(&hdrs, "content-type")
        .unwrap_or(audio_content_type(response_format))
        .to_string();

    let (mut duration_seconds, mut eff_chars, mut usage_tokens) = (None, request_text_chars, None);
    if is_tkeapi {
        let (s, c, u) = parse_tkeapi_audio_usage_header(&hdrs);
        hdrs.remove(TKEAPI_AUDIO_USAGE_HEADER);
        duration_seconds = s;
        usage_tokens = u;
        if let Some(c) = c {
            eff_chars = c;
        }
    }

    let bytes = resp.bytes().await.map_err(|err| AudioErr::Transport {
        msg: format!("读取上游音频失败: {err}"),
        hdrs: Some(hdrs.clone()),
    })?;
    if bytes.is_empty() {
        return Err(AudioErr::Http {
            status: 502,
            msg: "上游未返回音频数据".to_string(),
            snippet: None,
            hdrs,
        });
    }

    let mut detail_note = None;
    if duration_seconds.is_none() && is_duration_billing {
        let (secs, estimated) = estimate_binary_audio_duration(&bytes);
        duration_seconds = Some(secs);
        if estimated {
            detail_note = Some("[时长估算]");
        }
    } else if usage_tokens.is_none() && is_token_billing {
        usage_tokens = Some(estimate_passthrough_audio_tokens(&bytes, eff_chars));
        detail_note = Some("[Token保底估算]");
    }

    let is_json = content_type
        .as_bytes()
        .windows(4)
        .any(|w| w.eq_ignore_ascii_case(b"json"));
    let resp_summary = is_json
        .then(|| std::str::from_utf8(&bytes).ok().map(crate::relay::proxy::sanitize_base64))
        .flatten()
        .unwrap_or_else(|| format!("音频数据 {} bytes", bytes.len()));

    Ok(AudioOutcome {
        raw: AudioRaw {
            headers: hdrs,
            content_type,
            body: bytes,
        },
        duration_seconds,
        text_characters: Some(eff_chars),
        usage_tokens,
        resp_summary,
        detail_note,
    })
}
