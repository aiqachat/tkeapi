/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：Doubao 音频生成 1.0。
//! 网关 `POST /v1/audio/speech`，model=`seed-audio-1.0`，转发到火山 `/api/v3/tts/create`。
//! 音色可选，沿用语音合成 2.0 公版目录；不传音色时上游不带 references。

use serde_json::{json, Value};

pub const DOUBAO_SEED_AUDIO_1_SCHEME_ID: &str = "doubao_seed_audio_1_0";

pub fn doubao_seed_audio_1_scheme() -> Value {
    json!({
        "id": DOUBAO_SEED_AUDIO_1_SCHEME_ID,
        "name": "Doubao 音频生成 1.0 方案",
        "type": "audio",
        "is_system": true,
        "endpoint": "/v1/audio/speech",
        "max_reference_images": 0,
        "description": "豆包音频生成 1.0（seed-audio-1.0）：用提示词生成对白、音效或环境声，最长 120 秒。可选 1 张参考图，或最多 3 条参考音频，二者不能同时使用。音色可选，沿用语音合成 2.0 公版音色；有参考图时不能再指定音色。",
        "voice_library": {
            "enabled": true,
            "catalog": "doubao_tts_2_0",
            "default": "zh_female_vv_uranus_bigtts"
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
            },
            {
                "key": "reference_image",
                "label": "参考图",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Reference Image",
                "bind_key": "image_url",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "required": false,
                "max": 1
            },
            {
                "key": "reference_audio",
                "label": "参考音频",
                "enabled": true,
                "modality": "audio",
                "handle_prefix": "Reference Audio",
                "bind_key": "audio_urls",
                "accepts": ["asset"],
                "accept_asset_kinds": ["audio"],
                "required": false,
                "max": 3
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
                "options": ["mp3", "wav", "pcm", "ogg_opus"],
                "option_labels": {
                    "mp3": "MP3",
                    "wav": "WAV",
                    "pcm": "PCM",
                    "ogg_opus": "Ogg Opus"
                },
                "default": "mp3",
                "hint": "对应官方 audio_config.format"
            },
            {
                "key": "sample_rate",
                "label": "采样率",
                "type": "select",
                "data_type": "integer",
                "options": [8000, 16000, 24000, 32000, 40000, 44100, 48000],
                "option_labels": {
                    "8000": "8 kHz",
                    "16000": "16 kHz",
                    "24000": "24 kHz",
                    "32000": "32 kHz",
                    "40000": "40 kHz",
                    "44100": "44.1 kHz",
                    "48000": "48 kHz"
                },
                "default": 44100,
                "hint": "MP3 默认 44.1 kHz。WAV、PCM 默认 40 kHz，并可用 40 kHz。Ogg Opus 只能用 48 kHz"
            },
            {
                "key": "speech_rate",
                "label": "语速",
                "type": "slider",
                "data_type": "integer",
                "min": -50,
                "max": 100,
                "step": 1,
                "default": 0,
                "hint": "0 为正常，100 为 2 倍，-50 为 0.5 倍。计费按生成的原始时长，不受语速影响"
            },
            {
                "key": "loudness_rate",
                "label": "音量",
                "type": "slider",
                "data_type": "integer",
                "min": -50,
                "max": 100,
                "step": 1,
                "default": 0,
                "hint": "0 为正常，100 为 2 倍，-50 为 0.5 倍"
            },
            {
                "key": "pitch_rate",
                "label": "音调",
                "type": "slider",
                "data_type": "integer",
                "min": -12,
                "max": 12,
                "step": 1,
                "default": 0,
                "hint": "0 为原调，范围 -12 到 12"
            }
        ]
    })
}

pub fn seed_doubao_seed_audio_1_scheme(schemes: &mut Vec<Value>) {
    let next = doubao_seed_audio_1_scheme();
    if let Some(pos) = schemes.iter().position(|s| {
        s.get("id").and_then(|v| v.as_str()) == Some(DOUBAO_SEED_AUDIO_1_SCHEME_ID)
    }) {
        schemes[pos] = next;
    } else {
        schemes.push(next);
    }
}
