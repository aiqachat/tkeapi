/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：火山豆包语音合成 3.0（doubao-seed-tts-3.0）音频方案。
//! 网关入口：`POST /v1/audio/speech`，转发至 `POST /api/v3/text-to-speech/{voice_id}/streaming`。
//! 参考文档：https://docs.volcengine.com/docs/doubao-voice/seed-tts-3-0-http-streaming?lang=zh

use serde_json::{json, Value};

pub const DOUBAO_TTS_3_SCHEME_ID: &str = "doubao_tts_3_0";

pub fn doubao_tts_3_scheme() -> Value {
    json!({
        "id": DOUBAO_TTS_3_SCHEME_ID,
        "name": "Doubao 语音合成 3.0 方案",
        "type": "audio",
        "is_system": true,
        "endpoint": "/v1/audio/speech",
        "max_reference_images": 0,
        "description": "豆包语音合成 3.0（doubao-seed-tts-3.0）：支持 100+ 语种与方言、情感标签及自然语言表达指令（instructions）。音色走「豆包语音合成 3.0」专有音色库（不支持 2.0 音色）；格式支持 MP3 / Ogg Opus / PCM，语速范围 0.5–2.0。",
        "voice_library": {
            "enabled": true,
            "catalog": "doubao_tts_3_0",
            "default": "multi_female_tuanzi_v3_uranus_bigtts"
        },
        "inputs": [
            {
                "key": "prompt",
                "label": "提示词",
                "enabled": true,
                "modality": "text",
                "handle_prefix": "Prompt",
                "bind_key": "prompt",
                "accepts": ["prompt"],
                "required": true,
                "max": 1
            }
        ],
        "outputs": [
            {
                "key": "audio",
                "label": "音频",
                "enabled": true,
                "modality": "audio",
                "handle_prefix": "Audio",
                "result_key": "audio_url",
                "max": 1
            }
        ],
        "params": [
            {
                "key": "response_format",
                "label": "输出格式",
                "type": "select",
                "data_type": "string",
                "options": ["mp3", "ogg_opus", "pcm"],
                "option_labels": {
                    "mp3": "MP3",
                    "ogg_opus": "Ogg Opus",
                    "pcm": "PCM"
                },
                "default": "mp3",
                "required": false,
                "hint": "对应官方 output_format.format（3.0 支持 mp3 / ogg_opus / pcm）"
            },
            {
                "key": "sample_rate",
                "label": "采样率",
                "type": "select",
                "data_type": "integer",
                "options": [16000, 24000, 44100, 48000],
                "option_labels": {
                    "16000": "16 kHz",
                    "24000": "24 kHz",
                    "44100": "44.1 kHz",
                    "48000": "48 kHz"
                },
                "default": 24000,
                "required": false,
                "hint": "对应官方 output_format.sample_rate（ogg_opus 固定 48000）"
            },
            {
                "key": "speed",
                "label": "语速",
                "type": "slider",
                "data_type": "number",
                "min": 0.5,
                "max": 2.0,
                "step": 0.1,
                "default": 1.0,
                "required": false,
                "hint": "对应官方 voice_settings.speed（0.5–2.0，1.0 为正常语速）"
            },
            {
                "key": "instructions",
                "label": "表达指令",
                "type": "input",
                "data_type": "string",
                "default": "",
                "required": false,
                "placeholder": "如：温柔自然、开心活泼、语速偏慢带笑意",
                "hint": "对应官方 voice_settings.instructions，可选填自然语言风格指令"
            }
        ]
    })
}

pub fn seed_doubao_tts_3_scheme(schemes: &mut Vec<Value>) {
    let next = doubao_tts_3_scheme();
    if let Some(pos) = schemes
        .iter()
        .position(|s| s.get("id").and_then(|v| v.as_str()) == Some(DOUBAO_TTS_3_SCHEME_ID))
    {
        schemes[pos] = next;
    } else {
        schemes.push(next);
    }
}
