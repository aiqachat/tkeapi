/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：可灵 4.0 视频方案。
//! 仅 playground_2026 注入。3.0 仍用 kling_video（首尾帧）。
//! 参考视频口提交为 feature_video，对应腾讯云 ReferenceType=feature。
//!
//! 参数对齐官方 4.0：`resolution` / `audio`（含 original）/ 时长 3–30 / 画幅含 21:9 与 adaptive。
//! 参考图≤10、参考视频≤5；创作中心对可灵 4.0 允许首尾帧与参考混用。Flash 由前端按模型名收紧。

use serde_json::{json, Value};

pub const KLING4_VIDEO_SCHEME_ID: &str = "kling4_video";

pub fn kling4_video_scheme_io() -> Value {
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
                "label": "首帧",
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
                "handle_prefix": "Reference Image",
                "bind_key": "image_urls",
                "accepts": ["asset", "ai_image", "preview"],
                "accept_asset_kinds": ["image"],
                "max": 10
            },
            {
                "key": "reference_videos",
                "label": "参考视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Reference Video",
                "bind_key": "video_urls",
                "accepts": ["asset", "ai_video", "preview"],
                "accept_asset_kinds": ["video"],
                "max": 5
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

pub fn kling4_video_scheme() -> Value {
    let io = kling4_video_scheme_io();
    let mut scheme = json!({
        "id": KLING4_VIDEO_SCHEME_ID,
        "name": "可灵 (Kling) 4.0视频生成方案",
        "type": "video",
        "is_system": true,
        "description": "可灵 4.0 文生、图生与参考视频。参考图最多 10、参考视频最多 5（特征参考 feature）；图+视频合计不超过 15。首尾帧可与参考素材同时使用。4.0-Flash 由模型覆盖收紧（无尾帧、720p、时长≤20）。",
        "allow_text_to_video": true,
        "allow_prompt": true,
        "max_reference_images": 10,
        "params": [
            {
                "key": "duration",
                "label": "视频时长",
                "type": "select",
                "options": [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30],
                "default": 10,
                "unit": "秒",
                "quick": true
            },
            {
                "key": "ratio",
                "label": "画面比例",
                "type": "radio",
                "options": ["21:9", "16:9", "9:16", "1:1", "4:3", "3:4", "adaptive"],
                "default": "16:9",
                "option_labels": {
                    "adaptive": "自适应"
                },
                "hint": "文生视频时生效；自适应对应官方 adaptive",
                "quick": true
            },
            {
                "key": "resolution",
                "label": "分辨率",
                "type": "select",
                "options": ["720p", "1080p", "4k"],
                "default": "1080p",
                "option_labels": {
                    "720p": "720P",
                    "1080p": "1080P",
                    "4k": "4K"
                },
                "hint": "对应官方 settings.resolution",
                "quick": true
            },
            {
                "key": "dynamic_range",
                "label": "动态范围",
                "type": "select",
                "options": ["sdr", "hdr"],
                "default": "sdr",
                "option_labels": {
                    "sdr": "SDR",
                    "hdr": "HDR (10-bit)"
                },
                "description": "对应官方 settings.dynamic_range；仅 1080P/4K 支持 HDR"
            },
            {
                "key": "audio",
                "label": "音频",
                "type": "select",
                "options": ["off", "native", "original"],
                "default": "off",
                "option_labels": {
                    "off": "关闭",
                    "native": "原生配乐",
                    "original": "保留参考视频原声"
                },
                "description": "对应官方 settings.audio；original 需有参考视频，否则提交时降为 native"
            }
        ]
    });
    if let Some(obj) = scheme.as_object_mut() {
        if let Some(inputs) = io.get("inputs").cloned() {
            obj.insert("inputs".into(), inputs);
        }
        if let Some(outputs) = io.get("outputs").cloned() {
            obj.insert("outputs".into(), outputs);
        }
    }
    scheme
}

/// 若列表中尚无 4.0 方案则追加；已有时仅在仍残留 3.x 旧参数（mode/sound）或参数为空时迁移，保留管理员自定义参数控件与默认值
pub fn seed_kling4_video_scheme(schemes: &mut Vec<Value>) -> bool {
    if let Some(pos) = schemes
        .iter()
        .position(|s| s.get("id").and_then(|v| v.as_str()) == Some(KLING4_VIDEO_SCHEME_ID))
    {
        let needs_param_migration = schemes[pos]
            .get("params")
            .and_then(|v| v.as_array())
            .is_none_or(|arr| {
                arr.is_empty()
                    || arr.iter().any(|p| {
                        matches!(
                            p.get("key").and_then(|v| v.as_str()),
                            Some("mode" | "sound")
                        )
                    })
            });
        let fresh = kling4_video_scheme();
        if let Some(obj) = schemes[pos].as_object_mut() {
            for key in [
                "name",
                "description",
                "allow_text_to_video",
                "allow_prompt",
                "max_reference_images",
                "inputs",
                "outputs",
            ] {
                if let Some(v) = fresh.get(key) {
                    obj.insert(key.to_string(), v.clone());
                }
            }
            if needs_param_migration {
                if let Some(v) = fresh.get("params") {
                    obj.insert("params".to_string(), v.clone());
                }
            } else if let Some(params) = obj.get_mut("params").and_then(Value::as_array_mut) {
                if let Some(res) = params
                    .iter_mut()
                    .find(|p| p["key"].as_str() == Some("resolution"))
                    .and_then(Value::as_object_mut)
                {
                    if let Some(opts) = res
                        .get_mut("options")
                        .and_then(Value::as_array_mut)
                        .filter(|opts| !opts.iter().any(|o| o.as_str() == Some("4k")))
                    {
                        opts.push(json!("4k"));
                    }
                    if let Some(m) = res
                        .entry("option_labels")
                        .or_insert_with(|| json!({}))
                        .as_object_mut()
                    {
                        m.entry("4k").or_insert_with(|| json!("4K"));
                    }
                }
                if !params.iter().any(|p| p["key"].as_str() == Some("dynamic_range")) {
                    if let Some(dr) = fresh["params"]
                        .as_array()
                        .and_then(|a| a.iter().find(|p| p["key"].as_str() == Some("dynamic_range")))
                    {
                        params.push(dr.clone());
                    }
                }
            }
        }
        return true;
    }
    schemes.push(kling4_video_scheme());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kling4_scheme_has_feature_video_port() {
        let scheme = kling4_video_scheme();
        assert_eq!(scheme["id"], KLING4_VIDEO_SCHEME_ID);
        assert_eq!(scheme["name"], "可灵 (Kling) 4.0视频生成方案");
        assert_eq!(scheme["type"], "video");
        let inputs = scheme["inputs"].as_array().expect("inputs");
        let video = inputs
            .iter()
            .find(|p| p["key"] == "reference_videos")
            .expect("reference video");
        assert_eq!(video["bind_key"], "video_urls");
        assert_eq!(video["max"], 5);
        assert!(inputs.iter().any(|p| p["key"] == "start_frame"));
        assert!(inputs.iter().any(|p| p["key"] == "end_frame"));
        assert!(inputs
            .iter()
            .any(|p| p["key"] == "reference_images" && p["max"] == 10));
        assert_eq!(scheme["max_reference_images"], 10);

        let params = scheme["params"].as_array().expect("params");
        let keys: Vec<&str> = params
            .iter()
            .filter_map(|p| p["key"].as_str())
            .collect();
        assert!(keys.contains(&"resolution"));
        assert!(keys.contains(&"dynamic_range"));
        assert!(keys.contains(&"audio"));
        assert!(!keys.contains(&"mode"));
        assert!(!keys.contains(&"sound"));

        let res = params.iter().find(|p| p["key"] == "resolution").expect("resolution");
        let res_opts = res["options"].as_array().expect("resolution options");
        assert!(res_opts.iter().any(|v| v.as_str() == Some("4k")));
        assert_eq!(res["option_labels"]["4k"], "4K");

        let dr = params.iter().find(|p| p["key"] == "dynamic_range").expect("dynamic_range");
        assert_eq!(dr["default"], "sdr");
        assert_eq!(dr["options"], json!(["sdr", "hdr"]));

        // 增量补全旧版已有方案（保留已有自定义参数与默认值，仅补 4k 与 dynamic_range）
        let mut legacy = kling4_video_scheme();
        if let Some(arr) = legacy.get_mut("params").and_then(|v| v.as_array_mut()) {
            arr.retain(|p| p["key"] != "dynamic_range");
            if let Some(res_item) = arr.iter_mut().find(|p| p["key"] == "resolution") {
                res_item["options"] = json!(["720p", "1080p"]);
                res_item["default"] = json!("720p");
            }
        }
        let mut list = vec![legacy];
        seed_kling4_video_scheme(&mut list);
        let migrated_params = list[0]["params"].as_array().unwrap();
        let migrated_res = migrated_params.iter().find(|p| p["key"] == "resolution").unwrap();
        assert_eq!(migrated_res["default"], "720p");
        assert!(migrated_res["options"].as_array().unwrap().iter().any(|v| v.as_str() == Some("4k")));
        assert!(migrated_params.iter().any(|p| p["key"] == "dynamic_range"));

        let ratio = params.iter().find(|p| p["key"] == "ratio").expect("ratio");
        let ratio_opts = ratio["options"].as_array().expect("ratio options");
        assert!(ratio_opts.iter().any(|v| v.as_str() == Some("21:9")));
        assert!(ratio_opts.iter().any(|v| v.as_str() == Some("adaptive")));

        let audio = params.iter().find(|p| p["key"] == "audio").expect("audio");
        let audio_opts = audio["options"].as_array().expect("audio options");
        assert!(audio_opts.iter().any(|v| v.as_str() == Some("original")));

        let duration = params
            .iter()
            .find(|p| p["key"] == "duration")
            .expect("duration");
        assert_eq!(duration["default"], 10);
        assert_eq!(duration["options"].as_array().unwrap().len(), 28);
    }
}
