/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：HappyWan 全能参考视频生成方案。
//! 对齐阿里云百炼官方 API：https://docs.bailian.console.aliyun.com/zh/model-studio/happywan-video-generation-api-reference
//! - 支持文生视频、首帧/尾帧/首尾帧、参考生视频（参考图 ≤ 50、参考视频 ≤ 10、参考音频 ≤ 10）、视频编辑与视频延长；
//! - 支持 480P / 720P / 1080P，时长 -1（智能时长）或 2–45 秒，输出格式 mp4 / mov，返回尾帧 return_last_frame。

use serde_json::{json, Value};

pub const HAPPYWAN_SCHEME_ID: &str = "happywan";

pub fn happywan_video_scheme_io() -> Value {
    let mut io = super::dashscope_video_seed::dashscope_video_wan3_scheme_io();
    if let Some(inputs) = io.get_mut("inputs").and_then(|v| v.as_array_mut()) {
        for p in inputs {
            let max = match p.get("key").and_then(|v| v.as_str()) {
                Some("reference_images") => Some(50),
                Some("reference_videos") | Some("reference_audio") => Some(10),
                _ => None,
            };
            if let Some(m) = max {
                p["max"] = json!(m);
            }
        }
    }
    io
}

pub fn happywan_video_scheme() -> Value {
    let io = happywan_video_scheme_io();
    let duration_options: Vec<Value> = std::iter::once(-1)
        .chain(2..=45)
        .map(|n| json!(n))
        .collect();
    json!({
        "id": HAPPYWAN_SCHEME_ID,
        "name": "HappyWan 全能视频生成方案",
        "type": "video",
        "is_system": true,
        "allow_text_to_video": true,
        "allow_prompt": true,
        "max_reference_images": 50,
        "description": "阿里百炼 HappyWan（happywan / happywan-prime）：文生/首尾帧/全模态参考（图≤50、视≤10、音≤10）/编辑/延长，最长 45s 有声视频。首尾帧与参考互斥。",
        "inputs": io["inputs"],
        "outputs": io["outputs"],
        "params": [
            {
                "key": "duration",
                "label": "视频时长",
                "type": "slider",
                "data_type": "integer",
                "min": -1,
                "max": 45,
                "step": 1,
                "options": duration_options,
                "default": 5,
                "unit": "秒",
                "quick": true,
                "required": false,
                "hint": "-1 智能时长，支持 2–45s；编辑自动锁定 -1"
            },
            {
                "key": "ratio",
                "label": "画面比例",
                "type": "radio",
                "data_type": "string",
                "options": ["adaptive", "16:9", "9:16", "4:3", "3:4", "1:1", "21:9"],
                "default": "adaptive",
                "quick": true,
                "required": false,
                "hint": "参考推荐 adaptive；编辑/延长固定 adaptive"
            },
            {
                "key": "resolution",
                "label": "输出分辨率",
                "type": "select",
                "data_type": "string",
                "options": ["480P", "720P", "1080P"],
                "default": "1080P",
                "quick": true,
                "required": false
            },
            {
                "key": "audio",
                "label": "生成音频",
                "type": "switch",
                "data_type": "boolean",
                "default": true,
                "hint": "开关同价"
            },
            {
                "key": "output_format",
                "label": "输出格式",
                "type": "radio",
                "data_type": "string",
                "options": ["mp4", "mov"],
                "default": "mp4",
                "required": false
            },
            {
                "key": "return_last_frame",
                "label": "返回尾帧",
                "type": "switch",
                "data_type": "boolean",
                "default": false
            }
        ]
    })
}

/// 若尚无 HappyWan 方案则追加；已存在时完整保留管理员自定义配置。
pub fn seed_happywan_video_scheme(schemes: &mut Vec<Value>) -> bool {
    if schemes
        .iter()
        .any(|s| s.get("id").and_then(|v| v.as_str()) == Some(HAPPYWAN_SCHEME_ID))
    {
        return false;
    }
    schemes.push(happywan_video_scheme());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happywan_scheme_matches_official_capabilities() {
        let scheme = happywan_video_scheme();
        assert_eq!(scheme["id"], HAPPYWAN_SCHEME_ID);
        assert_eq!(scheme["type"], "video");
        assert_eq!(scheme["max_reference_images"], 50);

        let inputs = scheme["inputs"].as_array().expect("inputs");
        let port = |k: &str| {
            inputs
                .iter()
                .find(|p| p.get("key").and_then(|v| v.as_str()) == Some(k))
                .unwrap_or_else(|| panic!("missing port {k}"))
        };
        assert_eq!(port("start_frame")["max"], 1);
        assert_eq!(port("end_frame")["max"], 1);
        assert_eq!(port("reference_images")["max"], 50);
        assert_eq!(port("reference_videos")["max"], 10);
        assert_eq!(port("reference_audio")["max"], 10);
        assert_eq!(port("edit_video")["bind_key"], "feature:edit_video");
        assert_eq!(port("extend_video")["bind_key"], "feature:extend_video");

        let params = scheme["params"].as_array().expect("params");
        let keys: Vec<&str> = params
            .iter()
            .filter_map(|p| p.get("key").and_then(|v| v.as_str()))
            .collect();
        assert_eq!(
            keys,
            [
                "duration",
                "ratio",
                "resolution",
                "audio",
                "output_format",
                "return_last_frame"
            ]
        );
        let dur_opts: Vec<i64> = params[0]["options"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_i64())
            .collect();
        assert_eq!(dur_opts.first(), Some(&-1));
        assert_eq!(dur_opts.get(1), Some(&2));
        assert_eq!(dur_opts.last(), Some(&45));
        assert!(!dur_opts.contains(&0));
        assert!(!dur_opts.contains(&1));

        let mut list = Vec::new();
        assert!(seed_happywan_video_scheme(&mut list));
        assert!(!seed_happywan_video_scheme(&mut list));
        assert_eq!(list.len(), 1);
    }
}
