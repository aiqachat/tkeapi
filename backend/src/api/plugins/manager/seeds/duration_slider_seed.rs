/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 创作中心2026：视频时长 duration 统一为滑块。
//! 仅 playground_2026 覆写，不改旧创作中心方案控件。

use serde_json::{json, Value};

pub fn is_duration_param_value(p: &Value) -> bool {
    is_duration_param(p)
}

fn is_duration_param(p: &Value) -> bool {
    let key = p
        .get("key")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let label = p.get("label").and_then(|v| v.as_str()).unwrap_or("");
    key == "duration"
        || key == "duration_seconds"
        || key == "seconds"
        || label.contains("视频时长")
        || label == "时长"
}

fn as_i64_loose(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_u64().map(|n| n as i64))
        .or_else(|| v.as_f64().map(|n| n as i64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

fn option_nums(p: &Value) -> Vec<i64> {
    p.get("options")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(as_i64_loose).collect())
        .unwrap_or_default()
}

/// 将单条 duration 参数改成「允许的秒数」滑块。
/// 已有不连续的秒数清单保持不变；只有最小/最大/步长时，展开成连续整数秒并写入 options。
fn materialize_duration_param(p: &mut Value) -> bool {
    if !is_duration_param(p) {
        return false;
    }
    let ty = p.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if ty != "slider" && ty != "select" && ty != "radio" && ty != "number" {
        return false;
    }

    let listed = option_nums(p);
    let min = p
        .get("min")
        .and_then(as_i64_loose)
        .or_else(|| listed.iter().copied().min())
        .unwrap_or(1);
    let max = p
        .get("max")
        .and_then(as_i64_loose)
        .or_else(|| listed.iter().copied().max())
        .unwrap_or(min);
    let lo = min.min(max);
    let hi = min.max(max);
    let step = p
        .get("step")
        .and_then(as_i64_loose)
        .filter(|n| *n > 0)
        .unwrap_or(1);
    let contiguous = listed.len() > 1 && listed.windows(2).all(|w| w[1] == w[0] + 1);
    let expanded = expand_stops(lo, hi, step);
    let stops = if listed.is_empty() {
        expanded
    } else if contiguous && listed.first() == Some(&lo) && listed.last() == Some(&hi) {
        listed
    } else if contiguous {
        expanded
    } else {
        let kept: Vec<i64> = listed.into_iter().filter(|n| *n >= lo && *n <= hi).collect();
        if kept.is_empty() { expanded } else { kept }
    };
    if stops.is_empty() {
        return false;
    }
    let stop_min = stops[0];
    let stop_max = *stops.last().unwrap_or(&stop_min);
    let same = ty == "slider"
        && p.get("step").and_then(as_i64_loose) == Some(1)
        && p.get("min").and_then(as_i64_loose) == Some(stop_min)
        && p.get("max").and_then(as_i64_loose) == Some(stop_max)
        && same_stops(p, &stops);
    if same {
        return false;
    }

    let Some(obj) = p.as_object_mut() else {
        return false;
    };
    obj.insert("type".into(), json!("slider"));
    obj.insert("data_type".into(), json!("integer"));
    obj.insert("min".into(), json!(stop_min));
    obj.insert("max".into(), json!(stop_max));
    obj.insert("step".into(), json!(1));
    obj.insert(
        "options".into(),
        Value::Array(stops.iter().copied().map(|n| json!(n)).collect()),
    );
    if let Some(def) = obj.get("default").and_then(as_i64_loose) {
        if !stops.contains(&def) {
            let snapped = stops
                .iter()
                .copied()
                .min_by_key(|n| (n - def).abs())
                .unwrap_or(stop_min);
            obj.insert("default".into(), json!(snapped));
        }
    }
    true
}

fn expand_stops(lo: i64, hi: i64, step: i64) -> Vec<i64> {
    let step = if step > 0 { step } else { 1 };
    let mut out = Vec::new();
    let mut n = lo;
    while n <= hi && out.len() < 400 {
        out.push(n);
        n += step;
    }
    if out.is_empty() {
        out.push(lo);
    }
    out
}

fn same_stops(p: &Value, stops: &[i64]) -> bool {
    let Some(arr) = p.get("options").and_then(|v| v.as_array()) else {
        return false;
    };
    arr.len() == stops.len()
        && arr
            .iter()
            .zip(stops)
            .all(|(v, n)| as_i64_loose(v) == Some(*n))
}

/// 模型参数覆写里的时长，按合并后的最小/最大重写秒数清单。
pub fn materialize_duration_overrides(
    overrides: &mut Value,
    scheme_params: &[Value],
) -> bool {
    let Some(modify) = overrides.get_mut("modify").and_then(|v| v.as_object_mut()) else {
        return false;
    };
    let keys: Vec<String> = modify.keys().cloned().collect();
    let mut changed = false;
    for key in keys {
        let Some(base) = scheme_params.iter().find(|p| {
            p.get("key").and_then(|v| v.as_str()) == Some(key.as_str())
        }) else {
            continue;
        };
        if !is_duration_param(base) {
            continue;
        }
        let Some(patch_obj) = modify.get(&key).and_then(|v| v.as_object()) else {
            continue;
        };
        let touches_range = ["min", "max", "step", "options", "type"]
            .iter()
            .any(|field| patch_obj.contains_key(*field));
        if !touches_range {
            continue;
        }
        let mut merged = base.clone();
        if let (Some(obj), Some(patch)) = (
            merged.as_object_mut(),
            modify.get(&key).and_then(|v| v.as_object()),
        ) {
            for (k, v) in patch {
                obj.insert(k.clone(), v.clone());
            }
        }
        if !materialize_duration_param(&mut merged) {
            continue;
        }
        let Some(patch) = modify.get_mut(&key).and_then(|v| v.as_object_mut()) else {
            continue;
        };
        for field in ["type", "data_type", "min", "max", "step", "options", "default"] {
            if let Some(v) = merged.get(field) {
                if patch.get(field) != Some(v) && base.get(field) != Some(v) {
                    patch.insert(field.to_string(), v.clone());
                    changed = true;
                }
            }
        }
    }
    changed
}

pub fn seed_video_duration_sliders(schemes: &mut [Value]) -> bool {
    let mut changed = false;
    for s in schemes.iter_mut() {
        let Some(params) = s.get_mut("params").and_then(|v| v.as_array_mut()) else {
            continue;
        };
        for p in params {
            if materialize_duration_param(p) {
                changed = true;
            }
        }
    }
    changed
}

/// 规范化已保存的 duration 参数：仅保留 select（下拉）与 slider（滑块），其余类型收敛为 slider；
/// 同时确保 options（支持的秒数）、min、max、step、default 一致。
pub fn normalize_duration_param_value(p: &mut Value) -> bool {
    if !is_duration_param(p) {
        return false;
    }
    let raw_ty = p.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let target_ty: &'static str = if raw_ty == "select" {
        "select"
    } else {
        "slider"
    };

    let mut listed = option_nums(p);
    listed.sort_unstable();
    listed.dedup();

    let min = p
        .get("min")
        .and_then(as_i64_loose)
        .or_else(|| listed.first().copied())
        .unwrap_or(1);
    let max = p
        .get("max")
        .and_then(as_i64_loose)
        .or_else(|| listed.last().copied())
        .unwrap_or(min);
    let lo = min.min(max);
    let hi = min.max(max);

    let stops = expand_stops(lo, hi, 1);
    if stops.is_empty() {
        return false;
    }
    let stop_min = stops[0];
    let stop_max = *stops.last().unwrap_or(&stop_min);
    let def_num = p.get("default").and_then(as_i64_loose);
    let target_def = match def_num {
        Some(d) if stops.contains(&d) => d,
        Some(d) => stops
            .iter()
            .copied()
            .min_by_key(|n| (n - d).abs())
            .unwrap_or(stop_min),
        None => stop_min,
    };

    let same = raw_ty == target_ty
        && p.get("data_type").and_then(|v| v.as_str()) == Some("integer")
        && p.get("step").and_then(as_i64_loose) == Some(1)
        && p.get("min").and_then(as_i64_loose) == Some(stop_min)
        && p.get("max").and_then(as_i64_loose) == Some(stop_max)
        && p.get("default").and_then(|v| v.as_i64()) == Some(target_def)
        && same_stops(p, &stops);
    if same {
        return false;
    }

    let Some(obj) = p.as_object_mut() else {
        return false;
    };
    obj.insert("type".into(), json!(target_ty));
    obj.insert("data_type".into(), json!("integer"));
    obj.insert("min".into(), json!(stop_min));
    obj.insert("max".into(), json!(stop_max));
    obj.insert("step".into(), json!(1));
    obj.insert("default".into(), json!(target_def));
    obj.insert(
        "options".into(),
        Value::Array(stops.iter().copied().map(|n| json!(n)).collect()),
    );
    true
}

pub fn normalize_saved_video_duration_params(schemes: &mut [Value]) -> bool {
    let mut changed = false;
    for s in schemes.iter_mut() {
        let Some(params) = s.get_mut("params").and_then(|v| v.as_array_mut()) else {
            continue;
        };
        for p in params {
            if normalize_duration_param_value(p) {
                changed = true;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_preserves_select_and_supported_seconds() {
        let mut p = json!({
            "key": "duration",
            "label": "视频时长",
            "type": "select",
            "data_type": "integer",
            "min": 4,
            "max": 8,
            "step": 1,
            "default": 10
        });
        assert!(normalize_duration_param_value(&mut p));
        assert_eq!(p["type"], json!("select"));
        assert_eq!(p["options"], json!([4, 5, 6, 7, 8]));
        assert_eq!(p["min"], json!(4));
        assert_eq!(p["max"], json!(8));
        assert_eq!(p["default"], json!(8));
        assert!(!normalize_duration_param_value(&mut p));
    }

    #[test]
    fn normalize_coerces_legacy_radio_to_slider() {
        let mut p = json!({
            "key": "duration",
            "label": "视频时长",
            "type": "radio",
            "data_type": "string",
            "options": ["4", "8"],
            "default": "6"
        });
        assert!(normalize_duration_param_value(&mut p));
        assert_eq!(p["type"], json!("slider"));
        assert_eq!(p["data_type"], json!("integer"));
        assert_eq!(p["options"], json!([4, 5, 6, 7, 8]));
        assert_eq!(p["min"], json!(4));
        assert_eq!(p["max"], json!(8));
        assert_eq!(p["default"], json!(6));
    }
}
