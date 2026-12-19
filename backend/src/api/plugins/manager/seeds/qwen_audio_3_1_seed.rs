/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：阿里云百炼 Qwen-Audio-3.1 语音合成（Flash/Plus）与音频生成（Next）方案。
//! 网关入口：`POST /v1/audio/speech`，转发至百炼 `/api/v1/services/audio/tts/SpeechSynthesizer`。

use serde_json::{json, Value};

pub const QWEN_AUDIO_TTS_3_1_SCHEME_ID: &str = "qwen_audio_tts_3_1";
pub const QWEN_AUDIO_GEN_3_1_NEXT_SCHEME_ID: &str = "qwen_audio_gen_3_1_next";

pub fn qwen_audio_tts_3_1_scheme() -> Value {
    json!({
        "id": QWEN_AUDIO_TTS_3_1_SCHEME_ID,
        "name": "Qwen 语音合成 3.1 方案",
        "type": "audio",
        "is_system": true,
        "endpoint": "/v1/audio/speech",
        "max_reference_images": 0,
        "description": "阿里云百炼语音合成 3.1（qwen-audio-3.1-tts-flash / plus）：文稿经本站 /v1/audio/speech 合成自然语音。音色走方案/模型「音色」专有配置（千问语音合成 3.1 音色库）；支持输出格式与采样率配置。",
        "voice_library": {
            "enabled": true,
            "catalog": "qwen_audio_tts_3_1",
            "default": "longanhuan_v3.1"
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
                "options": ["mp3", "wav", "pcm"],
                "option_labels": {
                    "mp3": "MP3",
                    "wav": "WAV",
                    "pcm": "PCM"
                },
                "default": "mp3",
                "hint": "对应百炼 input.format，默认 mp3"
            },
            {
                "key": "sample_rate",
                "label": "采样率",
                "type": "select",
                "data_type": "integer",
                "options": [16000, 24000, 48000],
                "option_labels": {
                    "16000": "16 kHz",
                    "24000": "24 kHz",
                    "48000": "48 kHz"
                },
                "default": 24000,
                "hint": "对应百炼 input.sample_rate，默认 24000"
            }
        ]
    })
}

pub fn qwen_audio_gen_3_1_next_scheme() -> Value {
    json!({
        "id": QWEN_AUDIO_GEN_3_1_NEXT_SCHEME_ID,
        "name": "Qwen 音频生成 3.1 Next 方案",
        "type": "audio",
        "is_system": true,
        "endpoint": "/v1/audio/speech",
        "max_reference_images": 0,
        "description": "阿里云百炼全场景音频生成（qwen-audio-3.1-tts-next）：支持通过自然语言描述生成多人对话、旁白配音、立体声环境音与精细音效，可选最多 3 条参考音频（提示词通过 @音频1～@音频3 引用，网关自动转换为官方 @voice1～@voice3）。",
        "voice_library": {
            "enabled": false,
            "catalog": "qwen_audio_tts_3_1",
            "default": "longanhuan_v3.1"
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
                "options": ["wav", "mp3", "pcm"],
                "option_labels": {
                    "wav": "WAV",
                    "mp3": "MP3",
                    "pcm": "PCM"
                },
                "default": "wav",
                "hint": "对应百炼 input.format，默认 wav"
            },
            {
                "key": "sample_rate",
                "label": "采样率",
                "type": "select",
                "data_type": "integer",
                "options": [24000, 48000],
                "option_labels": {
                    "24000": "24 kHz",
                    "48000": "48 kHz"
                },
                "default": 48000,
                "hint": "对应百炼 input.sample_rate，默认 48000"
            },
            {
                "key": "channels",
                "label": "声道",
                "type": "select",
                "data_type": "integer",
                "options": [1, 2],
                "option_labels": {
                    "1": "单声道 (1)",
                    "2": "立体声双声道 (2)"
                },
                "default": 2,
                "hint": "对应百炼 input.channels，默认 2（立体声）"
            }
        ]
    })
}

pub fn seed_qwen_audio_3_1_schemes(schemes: &mut Vec<Value>) {
    for (id, next) in [
        (QWEN_AUDIO_TTS_3_1_SCHEME_ID, qwen_audio_tts_3_1_scheme()),
        (
            QWEN_AUDIO_GEN_3_1_NEXT_SCHEME_ID,
            qwen_audio_gen_3_1_next_scheme(),
        ),
    ] {
        if let Some(pos) = schemes
            .iter()
            .position(|s| s.get("id").and_then(|v| v.as_str()) == Some(id))
        {
            schemes[pos] = next;
        } else {
            schemes.push(next);
        }
    }
}
