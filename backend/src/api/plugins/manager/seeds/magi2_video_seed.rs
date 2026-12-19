/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：MAGI-2 视频生成方案。
//! 对齐 Sand.ai 官方 / 上游路由协议（`vendors/magi.rs`）：
//! 文生视频、首帧/首尾帧图生视频、多模态参考（图片 ≤ 10、视频 ≤ 5、音频 ≤ 5）；
//! 固定 1080p，时长 4–30 秒，默认同步音频；禁传 `watermark` 与 `negative_prompt`。

use serde_json::{json, Value};

pub const MAGI2_VIDEO_SCHEME_ID: &str = "magi_2_video";

pub fn magi2_video_scheme_io() -> Value {
    json!({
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
                "key": "start_frame",
                "label": "图生视频",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Start Frame",
                "bind_key": "image_url",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 1
            },
            {
                "key": "end_frame",
                "label": "尾帧",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "End Frame",
                "bind_key": "end_image_url",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 1
            },
            {
                "key": "reference_images",
                "label": "参考图",
                "enabled": true,
                "modality": "image",
                "handle_prefix": "Reference Images",
                "bind_key": "image_urls",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 10,
                "expandable": true,
                "default_count": 1
            },
            {
                "key": "reference_videos",
                "label": "参考视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Reference Videos",
                "bind_key": "video_urls",
                "accepts": ["asset", "ai_video", "preview"],
                "accept_asset_kinds": ["video"],
                "max": 5,
                "expandable": true,
                "default_count": 1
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
                "max": 5,
                "expandable": true,
                "default_count": 1
            }
        ],
        "outputs": [
            {
                "key": "video",
                "label": "视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "result_key": "video_url",
                "max": 1
            }
        ]
    })
}

pub fn magi2_video_scheme() -> Value {
    let io = magi2_video_scheme_io();
    json!({
        "id": MAGI2_VIDEO_SCHEME_ID,
        "name": "MAGI-2 视频生成方案",
        "type": "video",
        "is_system": true,
        "allow_text_to_video": true,
        "allow_prompt": true,
        "max_reference_images": 10,
        "description": "Sand.ai MAGI-2 音画同出视频方案：支持文生视频、首帧/首尾帧与多模态参考（参考图 ≤ 10、参考视频 ≤ 5、参考音频 ≤ 5，视/音总长均 ≤ 30s）；固定 1080p，时长 4–30 秒，默认同步生成音频，首尾帧与参考素材互斥。",
        "inputs": io["inputs"],
        "outputs": io["outputs"],
        "params": [
            {
                "key": "duration",
                "label": "视频时长",
                "type": "slider",
                "data_type": "integer",
                "min": 4,
                "max": 30,
                "step": 1,
                "default": 5,
                "unit": "秒",
                "quick": true,
                "hint": "支持 4–30 秒整数时长"
            },
            {
                "key": "ratio",
                "label": "画面比例",
                "type": "radio",
                "data_type": "string",
                "options": ["21:9", "16:9", "4:3", "1:1", "3:4", "9:16"],
                "default": "16:9",
                "quick": true
            },
            {
                "key": "resolution",
                "label": "输出分辨率",
                "type": "select",
                "data_type": "string",
                "options": ["1080p"],
                "default": "1080p",
                "option_labels": {
                    "1080p": "1080P"
                },
                "quick": true,
                "hint": "官方固定 1080p 输出"
            },
            {
                "key": "generate_audio",
                "label": "生成音频",
                "type": "switch",
                "data_type": "boolean",
                "default": true,
                "hint": "开启后同步生成背景音与台词"
            },
            {
                "key": "enhance_prompt",
                "label": "提示词增强",
                "type": "switch",
                "data_type": "boolean",
                "default": false,
                "hint": "由模型自动润色扩写提示词"
            }
        ]
    })
}

/// 若尚无 MAGI-2 方案则追加；已存在时完整保留管理员自定义配置。
pub fn seed_magi2_video_scheme(schemes: &mut Vec<Value>) -> bool {
    if schemes
        .iter()
        .any(|s| s.get("id").and_then(|v| v.as_str()) == Some(MAGI2_VIDEO_SCHEME_ID))
    {
        return false;
    }
    schemes.push(magi2_video_scheme());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magi2_scheme_matches_official_capabilities() {
        let scheme = magi2_video_scheme();
        assert_eq!(scheme["id"], MAGI2_VIDEO_SCHEME_ID);
        assert_eq!(scheme["type"], "video");

        let inputs = scheme["inputs"].as_array().expect("inputs");
        let port = |k: &str| {
            inputs
                .iter()
                .find(|p| p.get("key").and_then(|v| v.as_str()) == Some(k))
                .unwrap_or_else(|| panic!("missing port {k}"))
        };
        assert_eq!(port("start_frame")["max"], 1);
        assert_eq!(port("end_frame")["max"], 1);
        assert_eq!(port("reference_images")["max"], 10);
        assert_eq!(port("reference_videos")["max"], 5);
        assert_eq!(port("reference_audio")["max"], 5);

        let params = scheme["params"].as_array().expect("params");
        let keys: Vec<&str> = params
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(
            keys,
            ["duration", "ratio", "resolution", "generate_audio", "enhance_prompt"]
        );
        assert!(!keys.contains(&"watermark"));

        let mut list = Vec::new();
        assert!(seed_magi2_video_scheme(&mut list));
        assert!(!seed_magi2_video_scheme(&mut list));
        assert_eq!(list.len(), 1);
    }
}
