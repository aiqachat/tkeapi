/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: POST /v1/audio/speech 及各厂商原生音频入口
//! - `dispatch.rs` — `audio_speech`、商户结算与协议分发
//! - `volc.rs` — 火山系音频响应解析（TTS 2.0 SSE/Chunked / TTS 3.0 JSONL / 音频生成 1.0 & 1.5）
//! - `dashscope.rs` — 阿里百炼音频响应解析与 CJK 字符统计
//! - `passthrough.rs` — OpenAI / TKEAPI 二进制流透传、外链下载与计量头编解码
//! - `tests.rs` — 音频模块全部单元测试

mod dashscope;
mod passthrough;
#[cfg(test)]
mod tests;
mod volc;

use super::{forward, proxy};
use crate::relay::usage_extractor::UsageTokens;

mod dispatch;
pub use dispatch::audio_speech;

// ── 协议分发与统一响应契约 ─────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AudioProtocol {
    VolcTts { is_sse: bool },
    /// 火山豆包语音合成 3.0 单向流式 JSONL（`/api/v3/text-to-speech/{voice_id}/streaming`）
    VolcTtsV3,
    VolcAudioGen,
    /// 火山方舟音频生成 1.5（`POST /api/v3/contents/generations`）
    VolcArkAudioGen,
    Dashscope { is_audio_gen: bool },
    BinaryPassthrough { is_tkeapi: bool },
}

impl AudioProtocol {
    /// 非 `tkeapi` 目标 100% 依据 `target_type` 分发；仅 `tkeapi` 在原生路径下按入口路由还原协议。
    pub(super) fn resolve(target_type: &str, raw_path: &str, body: &serde_json::Value) -> Self {
        match target_type {
            "volcengine_tts" => Self::VolcTts {
                is_sse: raw_path.ends_with("/sse"),
            },
            "volcengine_tts_v3" => Self::VolcTtsV3,
            "volcengine_audio_gen" => Self::VolcAudioGen,
            "volcengine_ark_audio" => Self::VolcArkAudioGen,
            "dashscope_tts" => Self::Dashscope {
                is_audio_gen: false,
            },
            "dashscope_audio_gen" => Self::Dashscope { is_audio_gen: true },
            "tkeapi" if raw_path == "/api/v3/tts/create" => Self::VolcAudioGen,
            "tkeapi" if raw_path == "/api/v3/contents/generations" => Self::VolcArkAudioGen,
            "tkeapi" if raw_path.starts_with("/api/v1/services/audio/") => Self::Dashscope {
                is_audio_gen: body.get("input").and_then(|i| i.get("text_prompt")).is_some(),
            },
            "tkeapi" if forward::is_volc_tts_native_path(raw_path) => Self::VolcTts {
                is_sse: raw_path.ends_with("/sse"),
            },
            "tkeapi" if forward::extract_volc_tts_v3_path_voice(raw_path).is_some() => {
                Self::VolcTtsV3
            }
            "tkeapi" => Self::BinaryPassthrough { is_tkeapi: true },
            _ => Self::BinaryPassthrough { is_tkeapi: false },
        }
    }
}

pub(super) struct AudioRaw {
    pub headers: axum::http::HeaderMap,
    pub content_type: String,
    pub body: axum::body::Bytes,
}

pub(super) struct AudioOutcome {
    pub raw: AudioRaw,
    pub duration_seconds: Option<f64>,
    pub text_characters: Option<i32>,
    pub usage_tokens: Option<UsageTokens>,
    pub resp_summary: String,
    pub detail_note: Option<&'static str>,
}

pub(super) enum AudioErr {
    Http {
        status: u16,
        msg: String,
        snippet: Option<String>,
        hdrs: axum::http::HeaderMap,
    },
    Transport {
        msg: String,
        hdrs: Option<axum::http::HeaderMap>,
    },
    /// 原生协议业务错误透传（不触发 HA 切渠：零费用退费后按 HTTP 200 原样返回上游响应体）
    NativePassthrough {
        raw: AudioRaw,
        status: Option<u16>,
        err_json: String,
        raw_response: String,
    },
}

impl AudioErr {
    /// 上游 200 响应解析失败 / 业务错误统一构造（截断原始片段防大 Base64 撑爆日志）
    pub(super) fn from_parse(msg: String, raw_response: &str, hdrs: axum::http::HeaderMap) -> Self {
        Self::Http {
            status: proxy::infer_error_status_code_from_str(&msg),
            msg,
            snippet: Some(raw_response.chars().take(500).collect()),
            hdrs,
        }
    }
}

/// 火山 TTS 2.0 原生单向流优先 `X-Api-Resource-Id`；火山 TTS 3.0 原生路由读 `body.model_id`/`model`（官方缺省 `doubao-seed-tts-3.0`）；
/// 其余原生路由优先 `body.model` 兜底 Header；OpenAI 仅取 `body.model`。
pub(super) fn extract_audio_model<'a>(
    raw_path: &str,
    is_native_route: bool,
    headers: &'a axum::http::HeaderMap,
    body: &'a serde_json::Value,
) -> Option<&'a str> {
    let hdr = || {
        headers
            .get("x-api-resource-id")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    let bod = || {
        body.get("model")
            .or_else(|| body.get("model_id"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    if forward::is_volc_tts_native_path(raw_path) {
        hdr().or_else(bod)
    } else if forward::extract_volc_tts_v3_path_voice(raw_path).is_some() {
        bod().or(Some("doubao-seed-tts-3.0"))
    } else if is_native_route {
        bod().or_else(hdr)
    } else {
        bod()
    }
}

fn first_non_empty_str<'a>(body: &'a serde_json::Value, paths: &[&str]) -> Option<&'a str> {
    paths.iter().find_map(|p| {
        body.pointer(p)
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
    })
}

/// 提取待合成请求文本（纯空白串视为空继续回落；命中后保留原始首尾空白，确保与发往上游的原串计费口径 100% 一致）
pub(super) fn extract_request_text(body: &serde_json::Value) -> &str {
    const PATHS: &[&str] = &[
        "/input", "/input/text", "/input/text_prompt", "/text", "/ssml",
        "/text_prompt", "/prompt", "/req_params/text", "/req_params/ssml", "/request/text",
    ];
    first_non_empty_str(body, PATHS).unwrap_or("")
}

/// 按协议与模型口径计算请求文本计费字符数（二进制透传缺计量头时对汉字=2 模型防少扣 50%）
pub(super) fn count_bill_chars(
    protocol: AudioProtocol,
    request_text: &str,
    model: &str,
    original_id: Option<&str>,
) -> i32 {
    let has_cjk2 = |s: &str| {
        s.as_bytes().windows(7).any(|w| w.eq_ignore_ascii_case(b"tts-3.0"))
            || s.as_bytes().windows(23).any(|w| w.eq_ignore_ascii_case(b"qwen-audio-3.1-tts-plus"))
    };
    match protocol {
        AudioProtocol::VolcTtsV3 => volc::count_volc_tts_v3_characters(request_text),
        AudioProtocol::Dashscope { .. } => dashscope::count_dashscope_tts_characters(request_text),
        AudioProtocol::BinaryPassthrough { .. }
            if has_cjk2(model) || original_id.is_some_and(has_cjk2) =>
        {
            volc::count_volc_tts_v3_characters(request_text)
        }
        _ => request_text.chars().count() as i32,
    }
}

fn extract_response_format(body: &serde_json::Value, protocol: AudioProtocol) -> String {
    const PATHS: &[&str] = &[
        "/output_format", "/response_format", "/format",
        "/output_format/format", "/input/format", "/req_params/audio_params/format",
    ];
    let default_fmt = match protocol {
        AudioProtocol::Dashscope { is_audio_gen: true } | AudioProtocol::VolcArkAudioGen => "wav",
        _ => "mp3",
    };
    let raw = first_non_empty_str(body, PATHS).map(str::trim).unwrap_or(default_fmt);
    if protocol == AudioProtocol::VolcTtsV3 && !matches!(raw, "mp3" | "pcm" | "ogg_opus") {
        return "mp3".to_string();
    }
    raw.to_string()
}
