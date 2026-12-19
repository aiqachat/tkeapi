/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：火山引擎 MediaKit 视频画质增强与字幕擦除方案种子。
//! 仅 playground_2026 注入：
//! - `volc_video_enhance_std`：火山画质增强-标准版（支持 scene + resolution + fps）
//! - `volc_video_enhance`：火山画质增强-专业版/极速版/大模型版（支持 resolution + fps）
//! - `volc_subtitle_erase`：火山字幕擦除-标准版/精细版（纯视频输入）

use serde_json::{json, Value};

pub const VOLC_VIDEO_ENHANCE_STD_SCHEME_ID: &str = "volc_video_enhance_std";
pub const VOLC_VIDEO_ENHANCE_SCHEME_ID: &str = "volc_video_enhance";
pub const VOLC_SUBTITLE_ERASE_SCHEME_ID: &str = "volc_subtitle_erase";

pub fn is_volc_video_enhance_scheme_id(id: &str) -> bool {
    matches!(
        id,
        VOLC_VIDEO_ENHANCE_STD_SCHEME_ID
            | VOLC_VIDEO_ENHANCE_SCHEME_ID
            | VOLC_SUBTITLE_ERASE_SCHEME_ID
    )
}

/// 按模型 mid / library_mid / model_id 推断火山视频增强或字幕擦除的默认方案（仅默认绑定，不自动启用创作）
pub fn default_scheme_id_for_volc_model(
    mid: &str,
    library_mid: Option<&str>,
    model_id: &str,
) -> Option<&'static str> {
    let check = |s: &str| match s.trim().to_ascii_lowercase().as_str() {
        "vve-sd" | "volc_video_enhance_standard" => Some(VOLC_VIDEO_ENHANCE_STD_SCHEME_ID),
        "vve-pf"
        | "vve-ft"
        | "vve-gt"
        | "volc_video_enhance_professional"
        | "volc_video_enhance_fast"
        | "volc_video_enhance_generative" => Some(VOLC_VIDEO_ENHANCE_SCHEME_ID),
        "vvs-er"
        | "vvs-ep"
        | "volc_video_subtitle_erase"
        | "volc_video_subtitle_erase_pro" => Some(VOLC_SUBTITLE_ERASE_SCHEME_ID),
        _ => None,
    };
    check(mid)
        .or_else(|| library_mid.and_then(check))
        .or_else(|| check(model_id))
}

/// 火山视频增强 / 字幕擦除统一 IO：输入 1 个待处理视频，输出 1 个处理后视频，无提示词
pub fn volc_video_enhance_scheme_io() -> Value {
    json!({
        "inputs": [
            {
                "key": "input_video",
                "label": "待处理视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "bind_key": "video_urls",
                "accepts": ["asset", "ai_video", "video", "preview"],
                "accept_asset_kinds": ["video"],
                "max": 1,
                "required": true
            }
        ],
        "outputs": [
            {
                "key": "video",
                "label": "输出视频",
                "enabled": true,
                "modality": "video",
                "handle_prefix": "Video",
                "result_key": "video_url",
                "max": 1
            }
        ]
    })
}

fn param_resolution() -> Value {
    json!({
        "key": "resolution",
        "label": "目标分辨率",
        "type": "radio",
        "data_type": "string",
        "required": false,
        "options": ["540p", "720p", "1080p", "2k", "4k"],
        "option_labels": {
            "": "保持原分辨率",
            "540p": "540P",
            "720p": "720P 高清",
            "1080p": "1080P 全高清",
            "2k": "2K 超清",
            "4k": "4K 极致超清"
        },
        "default": Value::Null,
        "hint": "留空则保持源视频分辨率"
    })
}

fn param_fps() -> Value {
    json!({
        "key": "fps",
        "label": "目标帧率 (FPS)",
        "type": "radio",
        "data_type": "string",
        "required": false,
        "options": ["24", "30", "60", "120"],
        "option_labels": {
            "": "保持原帧率",
            "24": "24 FPS",
            "30": "30 FPS",
            "60": "60 FPS 丝滑插帧",
            "120": "120 FPS 高帧插帧"
        },
        "default": Value::Null,
        "hint": "留空则保持源视频帧率"
    })
}

fn param_scene() -> Value {
    json!({
        "key": "scene",
        "label": "场景类型",
        "type": "radio",
        "data_type": "string",
        "options": ["aigc", "ugc", "short_series", "old_film", "common"],
        "option_labels": {
            "aigc": "AI 生成 (AIGC)",
            "ugc": "用户原创 (UGC)",
            "short_series": "短剧",
            "old_film": "老片修复",
            "common": "通用"
        },
        "default": "aigc",
        "hint": "仅火山画质增强标准版支持的画面场景优化模式"
    })
}

fn build_scheme(id: &str, name: &str, description: &str, params: Vec<Value>) -> Value {
    let io = volc_video_enhance_scheme_io();
    let mut scheme = json!({
        "id": id,
        "name": name,
        "type": "media_tool",
        "is_system": true,
        "description": description,
        "allow_text_to_video": false,
        "allow_prompt": false,
        "max_reference_images": 0,
        "params": params,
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

pub fn volc_video_enhance_schemes() -> Vec<Value> {
    vec![
        build_scheme(
            VOLC_VIDEO_ENHANCE_STD_SCHEME_ID,
            "火山视频画质增强（标准版）方案",
            "火山引擎 MediaKit 视频画质增强标准版（vve-sd）。支持场景类型（AIGC/UGC/短剧/老片修复/通用）、目标分辨率与智能插帧。",
            vec![param_scene(), param_resolution(), param_fps()],
        ),
        build_scheme(
            VOLC_VIDEO_ENHANCE_SCHEME_ID,
            "火山视频画质增强方案",
            "火山引擎 MediaKit 视频画质增强专业版 / 极速版 / 大模型版（vve-pf / vve-ft / vve-gt）。支持目标分辨率与智能插帧。",
            vec![param_resolution(), param_fps()],
        ),
        build_scheme(
            VOLC_SUBTITLE_ERASE_SCHEME_ID,
            "火山视频字幕擦除方案",
            "火山引擎 MediaKit 视频字幕擦除标准版 / 精细版（vvs-er / vvs-ep）。输入待擦除视频，自动识别并无痕擦除画面硬字幕。",
            vec![],
        ),
    ]
}

/// 清理历史遗留的空串选项 `""`（统一收口为 `required: false` + `default: null`）与无效快捷栏标记，
/// 旧种子默认（仍带 `quick` 或 `""` 选项的 `select`）平滑迁移为按钮直选 `radio`，
/// 管理员保存后的显式 `select`/`radio`、自定义 `options`、`default` 与 `option_labels` 完整保留。
fn normalize_saved_volc_params(params: &mut Value) {
    let Some(arr) = params.as_array_mut() else {
        return;
    };
    for p in arr.iter_mut() {
        let Some(obj) = p.as_object_mut() else {
            continue;
        };
        let had_quick = obj.remove("quick").is_some();
        let mut had_empty_opt = false;
        if let Some(opts) = obj.get_mut("options").and_then(|v| v.as_array_mut()) {
            let before = opts.len();
            opts.retain(|v| !v.as_str().is_some_and(|s| s.trim().is_empty()));
            had_empty_opt = opts.len() != before;
        }
        if had_empty_opt {
            obj.insert("required".into(), json!(false));
        }
        let is_optional = obj.get("required").and_then(|v| v.as_bool()) == Some(false);
        if is_optional && obj.get("default").and_then(|v| v.as_str()) == Some("") {
            obj.insert("default".into(), Value::Null);
        }
        let has_opts = obj
            .get("options")
            .and_then(|v| v.as_array())
            .is_some_and(|a| !a.is_empty());
        if has_opts {
            let ty = obj.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if (ty != "select" && ty != "radio")
                || ((had_quick || had_empty_opt) && ty == "select")
            {
                obj.insert("type".into(), json!("radio"));
            }
            if obj.get("data_type").and_then(|v| v.as_str()) == Some("boolean") {
                obj.insert("data_type".into(), json!("string"));
            }
            if obj.get("default").is_some_and(Value::is_boolean) {
                let fallback = if is_optional {
                    Value::Null
                } else {
                    obj.get("options")
                        .and_then(|v| v.as_array())
                        .and_then(|a| a.first())
                        .cloned()
                        .unwrap_or(Value::Null)
                };
                obj.insert("default".into(), fallback);
            }
        }
    }
}

fn upsert_seed(schemes: &mut Vec<Value>, fresh: Value) {
    let id = fresh.get("id").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(pos) = schemes
        .iter()
        .position(|s| s.get("id").and_then(|v| v.as_str()) == Some(id))
    {
        if let Some(obj) = schemes[pos].as_object_mut() {
            for key in [
                "type",
                "allow_text_to_video",
                "allow_prompt",
                "max_reference_images",
            ] {
                if let Some(v) = fresh.get(key) {
                    obj.insert(key.to_string(), v.clone());
                }
            }
            for key in ["name", "description"] {
                let empty = obj
                    .get(key)
                    .and_then(|v| v.as_str())
                    .is_none_or(|s| s.trim().is_empty());
                if empty {
                    if let Some(v) = fresh.get(key) {
                        obj.insert(key.to_string(), v.clone());
                    }
                }
            }
            for key in ["inputs", "outputs"] {
                let empty = obj
                    .get(key)
                    .and_then(|v| v.as_array())
                    .is_none_or(Vec::is_empty);
                if empty {
                    if let Some(v) = fresh.get(key) {
                        obj.insert(key.to_string(), v.clone());
                    }
                }
            }
            let fresh_params_empty = fresh
                .get("params")
                .and_then(|v| v.as_array())
                .is_none_or(Vec::is_empty);
            let saved_params_empty = obj
                .get("params")
                .and_then(|v| v.as_array())
                .is_none_or(Vec::is_empty);
            if fresh_params_empty || saved_params_empty {
                if let Some(v) = fresh.get("params") {
                    obj.insert("params".to_string(), v.clone());
                }
            } else if let Some(saved_params) = obj.get_mut("params") {
                normalize_saved_volc_params(saved_params);
            }
        }
    } else {
        schemes.push(fresh);
    }
}

/// 若列表中尚无火山视频增强/字幕擦除方案则追加；已有则保留管理员已保存的参数配置并迁移历史空串选项
pub fn seed_volc_video_enhance_schemes(schemes: &mut Vec<Value>) {
    for fresh in volc_video_enhance_schemes() {
        upsert_seed(schemes, fresh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volc_enhance_seed_defaults_to_radio_without_empty_option() {
        let schemes = volc_video_enhance_schemes();
        let std = schemes
            .iter()
            .find(|s| s["id"] == VOLC_VIDEO_ENHANCE_STD_SCHEME_ID)
            .expect("volc_video_enhance_std");
        let std_params = std["params"].as_array().expect("std params");
        assert_eq!(
            std_params
                .iter()
                .find(|p| p["key"] == "scene")
                .expect("scene")["type"],
            "radio"
        );

        let enh = schemes
            .iter()
            .find(|s| s["id"] == VOLC_VIDEO_ENHANCE_SCHEME_ID)
            .expect("volc_video_enhance");
        let params = enh["params"].as_array().expect("params");
        for key in ["resolution", "fps"] {
            let p = params.iter().find(|p| p["key"] == key).expect(key);
            assert_eq!(p["type"], "radio");
            assert_eq!(p["required"], false);
            assert!(p["default"].is_null());
            assert!(p.get("quick").is_none());
            let opts = p["options"].as_array().expect("options");
            assert!(!opts.iter().any(|v| v.as_str() == Some("")));
            assert!(p["option_labels"][""].as_str().is_some_and(|s| !s.is_empty()));
        }
    }

    #[test]
    fn volc_enhance_reseed_migrates_legacy_seed_to_radio_and_preserves_explicit_select() {
        let mut schemes = vec![json!({
            "id": VOLC_VIDEO_ENHANCE_SCHEME_ID,
            "name": "火山视频画质增强方案",
            "type": "media_tool",
            "params": [
                {
                    "key": "resolution",
                    "label": "目标分辨率",
                    "type": "select",
                    "data_type": "string",
                    "required": false,
                    "options": ["720p", "1080p", "4k"],
                    "default": null
                },
                {
                    "key": "fps",
                    "label": "目标帧率 (FPS)",
                    "type": "select",
                    "data_type": "boolean",
                    "options": ["", "30", "60"],
                    "default": false,
                    "quick": true
                }
            ]
        })];

        seed_volc_video_enhance_schemes(&mut schemes);

        let enh = schemes
            .iter()
            .find(|s| s["id"] == VOLC_VIDEO_ENHANCE_SCHEME_ID)
            .expect("enh");
        let params = enh["params"].as_array().expect("params");
        // 管理员显式保存的 select（无 quick/空串遗留）必须保留
        let res = params.iter().find(|p| p["key"] == "resolution").expect("resolution");
        assert_eq!(res["type"], "select");
        assert_eq!(res["required"], false);
        assert!(res["default"].is_null());
        assert_eq!(res["options"], json!(["720p", "1080p", "4k"]));

        // 历史旧种子（含 quick / 空串 / false 默认值）平滑迁移为 radio
        let fps = params.iter().find(|p| p["key"] == "fps").expect("fps");
        assert_eq!(fps["type"], "radio");
        assert_eq!(fps["data_type"], "string");
        assert_eq!(fps["required"], false);
        assert!(fps["default"].is_null());
        assert!(fps.get("quick").is_none());
        assert_eq!(fps["options"], json!(["30", "60"]));
    }
}
