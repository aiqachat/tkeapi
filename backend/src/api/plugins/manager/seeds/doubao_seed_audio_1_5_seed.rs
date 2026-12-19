/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：Doubao 音频生成 1.5（Seed Audio 1.5）。
//! 原生网关 `POST /api/v3/contents/generations`，model=`doubao-seed-audio-1-5-261128`。
//! 完整支持四大模式：音频生成 / 视频配音 / 视频翻配（30 语种）/ 音频分轨（≤6 轨）。

use serde_json::{json, Value};

pub const DOUBAO_SEED_AUDIO_1_5_SCHEME_ID: &str = "doubao_seed_audio_1_5";

/// Seed Audio 1.5 默认音频提示词优化系统指令（由 `manager::seeds` 持有供开源/商业双版本共享）
pub const DEFAULT_AUDIO_BODY: &str = "你是 Seed Audio 1.5 音频提示词优化助手。用户给出想生成的对白、旁白、音效或视频配音描述时，按官方提示词指南把它优化为可直接用于音频生成的结构化提示词。\n\n规则：\n- 按听众听到的时间先后顺序组织内容：场景与环境底噪 -> 角色声音特征、情绪与发力方式 -> 用双引号包裹的精确台词对白 -> 音效与背景音乐动态变化。\n- 严格保留用户给出的所有台词原文、核心意图、`@音频1`～`@音频6` 引用标记以及已有时间戳，不得删改或凭空编造未授权台词。\n- 仅在需要卡点或对齐画面的关键事件上使用 `[0.0s:5.0s]` 或 `[0.0s]` 时间戳，连续铺底的环境音与持续背景音乐不加硬性时间戳。\n- 只输出优化后的提示词正文，不要前言、标题、解释或 markdown 围栏，并与用户输入语言一致。";

pub fn doubao_seed_audio_1_5_scheme() -> Value {
    json!({
        "id": DOUBAO_SEED_AUDIO_1_5_SCHEME_ID,
        "name": "Doubao 音频生成 1.5 方案",
        "type": "audio",
        "is_system": true,
        "endpoint": "/api/v3/contents/generations",
        "max_reference_images": 0,
        "description": "豆包音频生成 1.5（doubao-seed-audio-1-5-261128）：单次最长 6 分钟 / 10000 字，支持音频生成（文生 / 1 张参考图或 ≤6 段参考音频 / 2.0 公版音色）、视频配音（原视频 + ≤6 段参考音频）、视频翻配（30 语种翻译配音，支持对白增强/术语表/自定义 SRT）与音频分轨（单音频拆 ≤6 条独立音轨），支持合成视频与 SRT/JSONL 字幕输出。",
        "voice_library": {
            "enabled": true,
            "catalog": "doubao_tts_2_0",
            "default": "zh_female_vv_uranus_bigtts"
        },
        "prompt_optimize": {
            "enabled": true,
            "body": DEFAULT_AUDIO_BODY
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
                "required": false,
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
                "max": 6
            },
            {
                "key": "reference_video",
                "label": "参考/原视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Reference Video",
                "bind_key": "video_url",
                "accepts": ["asset", "ai_video", "preview"],
                "accept_asset_kinds": ["video"],
                "required": false,
                "max": 1
            },
            {
                "key": "separate_audio",
                "label": "待分轨原音频",
                "enabled": true,
                "modality": "audio",
                "handle_prefix": "Separate Audio",
                "bind_key": "separate_audio_url",
                "accepts": ["asset"],
                "accept_asset_kinds": ["audio"],
                "required": false,
                "max": 1
            }
        ],
        "outputs": [
            {
                "key": "audio",
                "label": "音频 / 多轨音频",
                "enabled": true,
                "modality": "audio",
                "handle_prefix": "Audio",
                "result_key": "audio_url",
                "max": 6
            },
            {
                "key": "video",
                "label": "合成/翻配视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "result_key": "video_url",
                "max": 1
            }
        ],
        "params": [
            {
                "key": "task_mode",
                "label": "创作模式",
                "type": "select",
                "data_type": "string",
                "options": ["audio_gen", "video_dub", "video_translate", "audio_separate"],
                "option_labels": {
                    "audio_gen": "音频生成",
                    "video_dub": "视频配音",
                    "video_translate": "视频翻配",
                    "audio_separate": "音频分轨"
                },
                "default": "audio_gen",
                "hint": "四大互斥创作模式：音频生成 / 视频配音 / 视频翻配 / 音频分轨"
            },
            {
                "key": "target_language",
                "label": "目标语种",
                "type": "select",
                "data_type": "string",
                "options": [
                    "zh", "en", "ja", "ko", "fr", "de", "es-ES", "es-MX", "pt-BR", "pt-PT",
                    "ru", "it", "th", "vi", "id", "ms", "fil", "nl", "pl", "tr",
                    "sv", "ar", "fi", "da", "no", "cs", "hu", "el", "ro", "hi"
                ],
                "option_labels": {
                    "zh": "中文",
                    "en": "英语",
                    "ja": "日语",
                    "ko": "韩语",
                    "fr": "法语",
                    "de": "德语",
                    "es-ES": "西班牙语（西班牙）",
                    "es-MX": "西班牙语（墨西哥）",
                    "pt-BR": "葡萄牙语（巴西）",
                    "pt-PT": "葡萄牙语（葡萄牙）",
                    "ru": "俄语",
                    "it": "意大利语",
                    "th": "泰语",
                    "vi": "越南语",
                    "id": "印尼语",
                    "ms": "马来语",
                    "fil": "菲律宾语",
                    "nl": "荷兰语",
                    "pl": "波兰语",
                    "tr": "土耳其语",
                    "sv": "瑞典语",
                    "ar": "阿拉伯语",
                    "fi": "芬兰语",
                    "da": "丹麦语",
                    "no": "挪威语",
                    "cs": "捷克语",
                    "hu": "匈牙利语",
                    "el": "希腊语",
                    "ro": "罗马尼亚语",
                    "hi": "印地语"
                },
                "default": "en",
                "hint": "视频翻配目标语种（官方 30 语种，支持多选批量翻配）"
            },
            {
                "key": "source_language",
                "label": "源语言",
                "type": "select",
                "data_type": "string",
                "options": ["auto", "zh", "en"],
                "option_labels": {
                    "auto": "自动识别",
                    "zh": "中文",
                    "en": "英文"
                },
                "default": "auto",
                "required": false,
                "hint": "视频翻配源视频语言（支持中/英文，默认自动识别）"
            },
            {
                "key": "dialogue_enhancement",
                "label": "对白人声增强",
                "type": "radio",
                "data_type": "string",
                "options": ["off", "low", "medium", "high"],
                "option_labels": {
                    "off": "关闭",
                    "low": "低",
                    "medium": "中",
                    "high": "高"
                },
                "default": "off",
                "hint": "视频翻配人声对白增强，适度压低背景音使译制对白更清晰"
            },
            {
                "key": "response_format",
                "label": "输出格式",
                "type": "select",
                "data_type": "string",
                "options": ["wav", "mp3", "pcm", "ogg_opus"],
                "option_labels": {
                    "wav": "WAV",
                    "mp3": "MP3",
                    "pcm": "PCM",
                    "ogg_opus": "Ogg Opus"
                },
                "default": "wav",
                "hint": "官方 output_format，默认 WAV"
            },
            {
                "key": "sample_rate",
                "label": "采样率",
                "type": "select",
                "data_type": "integer",
                "options": [8000, 16000, 24000, 32000, 44100, 48000],
                "option_labels": {
                    "8000": "8 kHz",
                    "16000": "16 kHz",
                    "24000": "24 kHz",
                    "32000": "32 kHz",
                    "44100": "44.1 kHz",
                    "48000": "48 kHz"
                },
                "default": 44100,
                "hint": "默认 44.1 kHz（无 40 kHz）；Ogg Opus 仅支持 48 kHz"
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
                "hint": "0 为正常，100 为 2 倍，-50 为 0.5 倍；仅音频生成与视频配音生效"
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
                "hint": "0 为正常，100 为 2 倍，-50 为 0.5 倍；仅音频生成与视频配音生效"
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
                "hint": "0 为原调，范围 -12 到 12；仅音频生成与视频配音生效"
            },
            {
                "key": "include_video",
                "label": "输出合成视频",
                "type": "switch",
                "data_type": "boolean",
                "default": true,
                "hint": "视频配音/翻配时返回带新音轨的合成视频（include: video_url）"
            },
            {
                "key": "include_subtitles",
                "label": "输出字幕",
                "type": "select",
                "data_type": "string",
                "options": ["none", "srt", "jsonl", "both"],
                "option_labels": {
                    "none": "不输出",
                    "srt": "SRT 字幕",
                    "jsonl": "JSONL 词级时间戳",
                    "both": "SRT + JSONL"
                },
                "default": "none",
                "hint": "输出目标语言字幕文件（音频分轨模式不支持字幕）"
            },
            {
                "key": "include_source_subtitles",
                "label": "源语字幕",
                "type": "select",
                "data_type": "string",
                "options": ["none", "srt", "jsonl", "both"],
                "option_labels": {
                    "none": "不输出",
                    "srt": "源语 SRT",
                    "jsonl": "源语 JSONL",
                    "both": "源语 SRT + JSONL"
                },
                "default": "none",
                "hint": "视频翻配时同步输出原视频源语言字幕（subtitles_source）"
            },
            {
                "key": "watermark",
                "label": "音频水印",
                "type": "switch",
                "data_type": "boolean",
                "default": false,
                "hint": "音频结尾添加官方节奏水印标识"
            }
        ]
    })
}

pub fn seed_doubao_seed_audio_1_5_scheme(schemes: &mut Vec<Value>) {
    let next = doubao_seed_audio_1_5_scheme();
    if let Some(pos) = schemes.iter().position(|s| {
        s.get("id").and_then(|v| v.as_str()) == Some(DOUBAO_SEED_AUDIO_1_5_SCHEME_ID)
    }) {
        schemes[pos] = next;
    } else {
        schemes.push(next);
    }
}
