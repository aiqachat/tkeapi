/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 3D 生成多厂商请求体适配器。
//! 当前接入火山方舟 3D（Doubao-Seed3D / 影眸 Hyper3D / 数美 Hitem3D 共用 `/api/v3/contents/generations/tasks`），
//! 后续扩展腾讯混元 3D、Tripo、Meshy 等厂商直接在此模块增量实现对应 `build_*_3d_body`。

use super::super::media;
use serde_json::{json, Map, Value};

/// 影眸 Hyper3D 独有生成参数（必须转为 `content.text` 内的 `--<flag> <val>`，同时触发 `is_hyper3d` 反推）
const HYPER3D_CLI_KEYS: &[&str] = &[
    "material",
    "mesh_mode",
    "quality_override",
    "addons",
    "use_original_alpha",
    "bbox_condition",
    "TAPose",
    "hd_texture",
];
/// 数美 Hitem3D 独有生成参数（必须转为 `content.text` 内的 `--<flag> <val>`，同时触发 `is_hitem3d` 反推）
const HITEM3D_CLI_KEYS: &[&str] = &["resolution", "face", "request_type", "multi_images_bit"];

#[inline]
fn has_non_null(body: &Value, keys: &[&str]) -> bool {
    keys.iter()
        .any(|k| body.get(*k).is_some_and(|v| !v.is_null()))
}

#[inline]
fn format_cli_val(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Value::Bool(b) => Some(b.to_string()),
        Value::Number(n) => Some(n.to_string()),
        Value::Array(_) => serde_json::to_string(v).ok(),
        _ => None,
    }
}

#[inline]
fn hitem3d_fileformat_val(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str().map(str::trim) {
        if let Some(code) = match s.to_ascii_lowercase().as_str() {
            "obj" => Some("1"),
            "glb" => Some("2"),
            "stl" => Some("3"),
            "fbx" => Some("4"),
            "usdz" => Some("5"),
            _ => None,
        } {
            return Some(code.to_string());
        }
    }
    format_cli_val(v)
}

/// 构建火山方舟 3D 任务请求体（`target_type = "volcengine_3d"`）。
/// 单通道洁净组装：原生 `content[]` 优先、缺失项从顶层 `prompt` / `image*` 补齐；
/// 依据独有生成参数反推 Seed3D / 影眸 / 数美差异，自动将 CLI 控制参数转为 `content.text` 的 `--<flag> <val>`（防重复追加），
/// 未命中影眸/数美独有键时默认回退 Seed3D 保留根级 `file_format` / `subdivision_level`（绝不注入视频默认字段）。
pub(crate) fn build_volcengine_3d_body(model: &str, body: &Value) -> Value {
    let mut parts: Vec<Value> = body
        .get("content")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter(|v| v.is_object()).cloned().collect())
        .unwrap_or_default();

    let mut text_idx = parts
        .iter()
        .position(|p| p.get("type").and_then(Value::as_str) == Some("text"));
    if text_idx.is_none() {
        if let Some(prompt) = body
            .get("prompt")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parts.insert(0, json!({ "type": "text", "text": prompt }));
            text_idx = Some(0);
        }
    }

    let has_image = parts
        .iter()
        .any(|p| p.get("type").and_then(Value::as_str) == Some("image_url"));
    if !has_image {
        for item in
            media::collect_media_values(body, &["images", "image_urls", "image_url", "image"])
        {
            let (url, _) = media::parse_media_item(&item, "");
            if let Some(u) = url.map(str::trim).filter(|s| !s.is_empty()) {
                let mut entry = json!({
                    "type": "image_url",
                    "image_url": { "url": u },
                });
                if let Some(role) = item
                    .get("role")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    entry["role"] = json!(role);
                }
                parts.push(entry);
            }
        }
    }

    // 反推方言（排除 callback_url，防止 Seed3D 带回调被误判）
    let is_hitem3d = has_non_null(body, HITEM3D_CLI_KEYS);
    let is_hyper3d = has_non_null(body, &["seed"]) || has_non_null(body, HYPER3D_CLI_KEYS);

    let existing_text = text_idx
        .and_then(|i| parts[i].get("text").and_then(Value::as_str))
        .unwrap_or("");
    let has_flag = |names: &[&str]| -> bool {
        existing_text.split_whitespace().any(|tok| {
            tok.strip_prefix("--")
                .is_some_and(|f| names.iter().any(|n| f.eq_ignore_ascii_case(n)))
        })
    };

    let mut cli_args = Vec::new();
    let mut push_flag = |names: &[&str], keys: &[&str], map: fn(&Value) -> Option<String>| {
        if has_flag(names) {
            return;
        }
        if let Some(val) = keys
            .iter()
            .find_map(|k| body.get(*k).filter(|v| !v.is_null()))
            .and_then(map)
        {
            cli_args.push(format!("--{} {val}", names[0]));
        }
    };

    for &k in HYPER3D_CLI_KEYS.iter().chain(HITEM3D_CLI_KEYS) {
        push_flag(&[k], &[k], format_cli_val);
    }
    let sl_keys: &[&str] = if is_hyper3d {
        &["subdivisionlevel", "sl", "subdivision_level"]
    } else {
        &["subdivisionlevel", "sl"]
    };
    push_flag(&["subdivisionlevel", "sl"], sl_keys, format_cli_val);

    let (ff_keys, ff_fmt): (&[&str], fn(&Value) -> Option<String>) = if is_hitem3d {
        (&["fileformat", "ff", "file_format"], hitem3d_fileformat_val)
    } else if is_hyper3d {
        (&["fileformat", "ff", "file_format"], format_cli_val)
    } else {
        (&["fileformat", "ff"], format_cli_val)
    };
    push_flag(&["fileformat", "ff"], ff_keys, ff_fmt);

    if !cli_args.is_empty() {
        let suffix = cli_args.join(" ");
        if let Some(idx) = text_idx {
            let merged = if existing_text.trim().is_empty() {
                suffix
            } else {
                format!("{} {suffix}", existing_text.trim_end())
            };
            parts[idx]["text"] = json!(merged);
        } else {
            parts.insert(0, json!({ "type": "text", "text": suffix }));
        }
    }

    let mut out = Map::new();
    out.insert("model".to_string(), json!(model));
    out.insert("content".to_string(), Value::Array(parts));
    let top_keys: &[&str] = if is_hyper3d || is_hitem3d {
        &["seed", "callback_url"]
    } else {
        &["seed", "callback_url", "file_format", "subdivision_level"]
    };
    for key in top_keys {
        if let Some(v) = body.get(*key).filter(|v| !v.is_null()) {
            out.insert((*key).to_string(), v.clone());
        }
    }
    Value::Object(out)
}
