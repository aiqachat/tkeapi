/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

#[inline]
fn ext_str_eq(extended_config: &str, key: &str, expected: &str) -> bool {
    extended_config.contains(key)
        && serde_json::from_str::<serde_json::Value>(extended_config)
            .ok()
            .and_then(|v| {
                v.get(key)?
                    .as_str()
                    .map(|s| s.eq_ignore_ascii_case(expected))
            })
            .unwrap_or(false)
}

/// 计费时长向上取整为整数秒（带 1e-6 浮点容差，避免 3.0000000000000004 误进位为 4）
#[inline]
pub fn ceil_billable_seconds(sec: f64) -> f64 {
    if sec.is_finite() && sec > 0.0 {
        (sec - 1e-6).ceil().max(1.0)
    } else {
        0.0
    }
}

/// 视频按秒预扣时长：缺省 `5.0s`，自适应（`-1` / `<= 0`）强制 `10.0s`，其余向上取整为整数秒
#[inline]
pub fn pre_deduct_video_seconds(d: Option<f64>) -> f64 {
    d.map_or(5.0, |v| {
        if v <= 0.0 {
            10.0
        } else {
            ceil_billable_seconds(v)
        }
    })
}

/// 从 extended_config 解析时长计费单位是否按分钟（`"minute"` → `true`，缺省或 `"second"` → `false`）
#[inline]
pub fn is_duration_per_minute(extended_config: &str) -> bool {
    ext_str_eq(extended_config, "duration_unit", "minute")
}

/// 从 extended_config 解析按次计费单位是否按千次（`"per_1k"` → `true`，缺省或 `"per_request"` → `false`）
#[inline]
pub fn is_request_per_1k(extended_config: &str) -> bool {
    ext_str_eq(extended_config, "request_unit", "per_1k")
}

/// OpenAI（缓存是 prompt 子集）：独立费率则从 prompt 拆出，否则已含在输入价内。
/// Anthropic（缓存独立于 input）：仅开启的费率参与；关闭则不计、不并入输入。
pub fn split_prompt_subsets(
    prompt: i32,
    cached: i32,
    cache_write: i32,
    bill_cached: bool,
    bill_write: bool,
    is_openai_format: bool,
) -> (i32, i32, i32) {
    let cached = cached.max(0);
    let cache_write = cache_write.max(0);
    let bill_c = if bill_cached { cached } else { 0 };
    let bill_w = if bill_write { cache_write } else { 0 };
    if is_openai_format && prompt >= cached + cache_write {
        (prompt - bill_c - bill_w, bill_c, bill_w)
    } else {
        (prompt, bill_c, bill_w)
    }
}

/// price_table 查表辅助：精确匹配优先，fallback 大小写不敏感遍历
/// - 被 price_table_disabled 标记的 key 视为未配置（返回 None），防止 0 值覆盖默认费率
/// - 大小写不敏感 fallback 兼容 features.resolution 统一转小写后与后台 key 不一致的情况
pub fn lookup_price_table(ext: &serde_json::Value, table_key: &str) -> Option<f64> {
    // 检查 disabled 列表（大小写不敏感）
    if let Some(disabled) = ext.get("price_table_disabled").and_then(|v| v.as_array()) {
        let lower_key = table_key.to_lowercase();
        if disabled
            .iter()
            .any(|k| k.as_str().is_some_and(|s| s.to_lowercase() == lower_key))
        {
            return None;
        }
    }
    let pt = ext.get("price_table")?;
    // 精确匹配
    if let Some(v) = pt.get(table_key).and_then(|v| v.as_f64()) {
        return Some(v);
    }
    // 大小写不敏感 fallback
    let lower_key = table_key.to_lowercase();
    pt.as_object()?
        .iter()
        .find(|(k, _)| k.to_lowercase() == lower_key)
        .and_then(|(_, v)| v.as_f64())
}

/// price_table 前缀匹配求最高价兜底辅助：用于按属性/版本分组查表时，未命中具体规格则兜底同前缀下的最高单价
pub fn lookup_price_table_prefix_max(ext: &serde_json::Value, prefix: &str) -> Option<(String, f64)> {
    let pt = ext.get("price_table")?.as_object()?;
    let prefix_lower = format!("{}|", prefix.to_lowercase());
    pt.iter()
        .filter(|(k, _)| k.to_lowercase().starts_with(&prefix_lower))
        .filter_map(|(k, v)| v.as_f64().map(|p| (k.clone(), p)))
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
}

/// price_table 全表求最高价兜底（排除 `price_table_disabled`）：未命中单维键时防击穿保底
pub fn lookup_price_table_max(ext: &serde_json::Value) -> Option<(String, f64)> {
    let pt = ext.get("price_table")?.as_object()?;
    let disabled = ext.get("price_table_disabled").and_then(|v| v.as_array());
    pt.iter()
        .filter(|(k, _)| {
            disabled.is_none_or(|arr| {
                !arr.iter()
                    .any(|d| d.as_str().is_some_and(|s| s.eq_ignore_ascii_case(k)))
            })
        })
        .filter_map(|(k, v)| v.as_f64().filter(|p| p.is_finite() && *p >= 0.0).map(|p| (k.clone(), p)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// 将 price_table 中用 | 拼接的多维度 key 翻译成友好中文格式显示
pub fn translate_billing_key(key: &str) -> String {
    let parts: Vec<String> = key
        .split('|')
        .map(|part| {
            let part_trimmed = part.trim().to_lowercase();
            match part_trimmed.as_str() {
                "std" => "标准".to_string(),
                "pro" => "专业".to_string(),
                "fast" => "极速".to_string(),
                "standard" => "标准".to_string(),
                "professional" => "专业版".to_string(),
                "max" => "大模型增强版".to_string(),
                "ai" => "大模型".to_string(),
                "text" => "文生".to_string(),
                "image" => "图生".to_string(),
                "ref" => "视频参考".to_string(),
                "ref_no_video" => "参考(无视频)".to_string(),
                "ref_video" => "参考(含视频)".to_string(),
                "dubbing" => "视频翻配".to_string(),
                "separate" => "音频分轨".to_string(),
                "on" => "有声".to_string(),
                "off" => "无声".to_string(),
                "yes" => "含视频".to_string(),
                "no" => "无视频".to_string(),
                "img2img" => "图生图".to_string(),
                "ref_1_3" => "1-3张参考".to_string(),
                "ref_4_7" => "4-7张参考".to_string(),
                other => other.to_string(),
            }
        })
        .collect();
    parts.join("|")
}

/// 从 extended_config 读取输入图免费张数（缺省用 default，且不为负）
pub fn free_image_count_from_ext(extended_config: &str, default: i32) -> i32 {
    serde_json::from_str::<serde_json::Value>(extended_config)
        .ok()
        .and_then(|ext| {
            ext.get("free_image_count")
                .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)))
        })
        .unwrap_or(default as i64)
        .max(0) as i32
}

/// 统一计算输入参考图费用与计费明细片段（免费张数为 0 时省略“免费0张”冗余前缀）
pub fn calc_input_image_cost(
    extended_config: &str,
    default_free: i32,
    image_ref_count: Option<i32>,
    rate: f64,
) -> (f64, String) {
    let free = free_image_count_from_ext(extended_config, default_free);
    let total = image_ref_count.unwrap_or(0).max(0);
    let billable = (total - free).max(0);
    let desc = if free == 0 {
        format!("输入图:{}张*{}¤/张", total, rate)
    } else {
        format!("输入图超额:{}张(共{}张,免费{}张)*{}¤/张", billable, total, free, rate)
    };
    (billable as f64 * rate, desc)
}

/// 解析像素面积（万像素）：仅当能明确解析出合法像素宽高或 K 档位时返回 Some，
/// 纯宽高比（含 ':' 如 "16:9"）或自适应字面量（如 "auto"/"adaptive"）返回 None 交由上层最高档兜底。
pub fn parse_pixels_wan_from_size(size: &str) -> Option<f64> {
    if size.contains(':') {
        return None;
    }
    normalize_pixel_size(size)
        .split_once('x')
        .and_then(|(w, h)| {
            let w = w.parse::<f64>().ok()?;
            let h = h.parse::<f64>().ok()?;
            (w >= 1.0 && h >= 1.0).then_some((w * h) / 10000.0)
        })
}

/// 将 size 参数统一为像素分辨率格式（小写 x 分隔）
/// 支持：1024x1024、1024*1024、1024×1024、1024X1024、2:3
/// K 等级：1k/1.5k/2k/4k → 边长 n×1024
pub fn normalize_pixel_size(size: &str) -> String {
    let s = size.trim().to_lowercase();
    if let Some(k) = s.strip_suffix('k') {
        if let Ok(n) = k.parse::<f64>() {
            if n > 0.0 {
                let px = (n * 1024.0).round() as u32;
                return format!("{}x{}", px, px);
            }
        }
    }
    // 像素格式：支持 x、*、×（Unicode 乘号）、:（比例）分隔
    let normalized = s.replace(&['*', '\u{00d7}', ':'][..], "x");
    let parts: Vec<&str> = normalized.split('x').collect();
    if parts.len() == 2
        && parts[0].trim().parse::<u32>().is_ok()
        && parts[1].trim().parse::<u32>().is_ok()
    {
        return format!("{}x{}", parts[0].trim(), parts[1].trim());
    }
    String::new()
}
