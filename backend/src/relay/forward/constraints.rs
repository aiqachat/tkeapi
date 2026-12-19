/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 转发规则参数与规格约束校验处理器（Constraints & Guards）
//!
//! 负责在请求进入上游转发前，对生图等模型请求的规格（分辨率/画幅、画质、参考图数量、总像素范围等）进行白名单与范围拦截校验。

use super::ResolvedForward;

/// 提取客户端请求中的分辨率字符串
/// 1. 优先提取根级 size 与 resolution 字符串
/// 2. 兼容提取根级 width 与 height 独立整数字段（如 SD/ComfyUI/火山等），合成为 "宽x高"
pub fn extract_image_resolution(body: &serde_json::Value) -> Option<String> {
    if let Some(s) = body
        .get("size")
        .or_else(|| body.get("resolution"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(s.to_string());
    }

    // 兼容独立 width 与 height 整型或数字字符串
    let parse_dim = |k| {
        body.get(k)?
            .as_i64()
            .or_else(|| body.get(k)?.as_str()?.trim().parse().ok())
            .filter(|&n| n > 0)
    };
    Some(format!("{}x{}", parse_dim("width")?, parse_dim("height")?))
}

/// 解析 "宽x高"（如 "1024x1024"、"1920x1080"）格式为 (width, height)
/// 兼容分隔符：'x'、'X'、'*'、'×' (Unicode 乘号)
pub fn parse_dimensions(s: &str) -> Option<(i64, i64)> {
    let norm = s.trim();
    let (w_str, h_str) = norm.split_once(['x', 'X', '*', '×'])?;
    let w = w_str.trim().parse::<i64>().ok()?;
    let h = h_str.trim().parse::<i64>().ok()?;
    (w > 0 && h > 0).then_some((w, h))
}

/// 白名单判断（忽略大小写与首尾空格）
#[inline]
fn in_whitelist(val: &str, allowed: &[String]) -> bool {
    allowed.iter().any(|a| a.trim().eq_ignore_ascii_case(val.trim()))
}

/// 通用白名单校验（空白名单默认放行，未命中统一拦截）
fn check_whitelist(val: &str, allowed: &[String], label: &str) -> Result<(), String> {
    if allowed.is_empty() || in_whitelist(val, allowed) {
        Ok(())
    } else {
        Err(format!("不支持的{}: '{}'，仅支持: {}", label, val, allowed.join(", ")))
    }
}

/// 分辨率白名单校验对外接口
#[allow(dead_code)]
pub fn resolve_resolution(req_res: &str, allowed: &[String]) -> Result<(), String> {
    check_whitelist(req_res, allowed, "分辨率")
}

/// 将计算得到的新分辨率回写到请求体中（同时支持 size、resolution、width/height 字段）
pub fn apply_resolution_to_body(body: &mut serde_json::Value, new_res: &str, w: i64, h: i64) {
    if let Some(obj) = body.as_object_mut() {
        if obj.contains_key("resolution") {
            obj.insert("resolution".to_string(), serde_json::json!(new_res));
        } else if obj.contains_key("width") || obj.contains_key("height") {
            obj.insert("width".to_string(), serde_json::json!(w));
            obj.insert("height".to_string(), serde_json::json!(h));
        } else {
            obj.insert("size".to_string(), serde_json::json!(new_res));
        }
    }
}

/// 等比例降级高分辨率到 1K 内（保持比例一致，宽高对齐 step，总像素 <= 1.6 百万）
pub fn calculate_scale_down_1k(
    w: i64,
    h: i64,
    step_opt: Option<i64>,
    max_aspect_opt: Option<i64>,
) -> (i64, i64) {
    let step = step_opt.unwrap_or(16).max(1);
    let max_aspect = max_aspect_opt.unwrap_or(3).max(1);

    // 1. 限制长短边比例极值
    let (w_clamped, h_clamped) = if w.max(h) > w.min(h).saturating_mul(max_aspect) {
        if w > h {
            (h.saturating_mul(max_aspect), h)
        } else {
            (w, w.saturating_mul(max_aspect))
        }
    } else {
        (w, h)
    };

    // 2. 经典标准比例表驱动快速匹配（主流 1K 标准尺寸）
    const PRESETS: [(f64, i64, i64); 7] = [
        (1.0, 1024, 1024),         // 1:1
        (16.0 / 9.0, 1344, 768),   // 16:9
        (9.0 / 16.0, 768, 1344),   // 9:16
        (1.5, 1536, 1024),         // 3:2
        (2.0 / 3.0, 1024, 1536),   // 2:3
        (4.0 / 3.0, 1152, 864),    // 4:3
        (3.0 / 4.0, 864, 1152),    // 3:4
    ];
    let ratio = w_clamped as f64 / h_clamped as f64;
    for (target_ratio, rw, rh) in PRESETS {
        if (ratio - target_ratio).abs() < 0.05 {
            return (rw, rh);
        }
    }

    // 3. 通用任意比例数学缩放（目标基准 1,048,576 像素，严格 <= 1,600,000）
    let current_pixels = (w_clamped * h_clamped) as f64;
    let target_pixels = 1_048_576.0;
    let scale = (target_pixels / current_pixels).sqrt().min(1.0);

    let mut new_w = (((w_clamped as f64 * scale) / step as f64).round() as i64 * step).max(step);
    let mut new_h = (((h_clamped as f64 * scale) / step as f64).round() as i64 * step).max(step);

    while (new_w * new_h) > 1_600_000 && (new_w > step || new_h > step) {
        if new_w >= new_h && new_w > step {
            new_w -= step;
        } else if new_h > step {
            new_h -= step;
        } else {
            break;
        }
    }

    (new_w, new_h)
}

/// 转发规则规格约束校验入口（前置拦截非法参数，或自动等比例降级至 1K、画质兜底、参考图截断）
pub fn validate_and_adjust_image_request(
    resolved: &ResolvedForward,
    body: &mut serde_json::Value,
) -> Result<(), String> {
    if !resolved.image_options {
        return Ok(());
    }

    // 1. 分辨率校验与自动降级（未传分辨率时受 auto_downgrade 控制补全 1024x1024）
    if let Some(raw_res) = extract_image_resolution(body) {
        if !in_whitelist(&raw_res, &resolved.allowed_resolutions) {
            let parsed = parse_dimensions(&raw_res);
            let (is_valid, err_msg) = match parsed {
                Some((w, h)) => {
                    let mp = (w * h) as f64 / 1_000_000.0;
                    let step = resolved.step.unwrap_or(16);
                    let max_aspect = resolved.max_aspect_ratio.unwrap_or(3);

                    if step > 0 && (w % step != 0 || h % step != 0) {
                        (false, format!("分辨率 '{}' 宽高必须均为 {} 的倍数", raw_res, step))
                    } else if max_aspect > 0 && w.max(h) > w.min(h).saturating_mul(max_aspect) {
                        (false, format!("分辨率 '{}' 比例过畸形，长短边之比不能超过 {}:1", raw_res, max_aspect))
                    } else if let Some(min) = resolved.min_pixels.filter(|&m| mp < m) {
                        (false, format!("分辨率 '{}' ({:.2} 百万像素) 低于允许下限 (最少 {:.2} 百万像素)", raw_res, mp, min))
                    } else if let Some(max) = resolved.max_pixels.filter(|&m| mp > m) {
                        (false, format!("分辨率 '{}' ({:.2} 百万像素) 超出允许上限 (最多 {:.2} 百万像素)", raw_res, mp, max))
                    } else if !resolved.allowed_resolutions.is_empty() && resolved.min_pixels.is_none() && resolved.max_pixels.is_none() {
                        (false, format!("不支持的分辨率: '{}'，仅支持: {}", raw_res, resolved.allowed_resolutions.join(", ")))
                    } else {
                        (true, String::new())
                    }
                }
                None => (false, format!("不支持的分辨率: '{}'，仅支持: {}", raw_res, resolved.allowed_resolutions.join(", "))),
            };

            if !is_valid {
                if resolved.auto_downgrade {
                    let (new_w, new_h) = parsed
                        .map(|(w, h)| calculate_scale_down_1k(w, h, resolved.step, resolved.max_aspect_ratio))
                        .unwrap_or((1024, 1024));
                    apply_resolution_to_body(body, &format!("{}x{}", new_w, new_h), new_w, new_h);
                } else {
                    return Err(err_msg);
                }
            }
        }
    } else if resolved.auto_downgrade {
        apply_resolution_to_body(body, "1024x1024", 1024, 1024);
    }

    // 2. 画质校验与自动兜底
    if !resolved.allowed_qualities.is_empty() {
        let fallback_q = &resolved.allowed_qualities[0];
        let q_opt = body.get("quality").and_then(|v| v.as_str()).map(str::trim).filter(|s| !s.is_empty());
        let is_ok = q_opt.is_some_and(|q| in_whitelist(q, &resolved.allowed_qualities));

        if !is_ok {
            if resolved.auto_downgrade {
                if let Some(obj) = body.as_object_mut() {
                    obj.insert("quality".to_string(), serde_json::json!(fallback_q));
                }
            } else if let Some(q) = q_opt {
                return Err(format!("不支持的画质: '{}'，仅支持: {}", q, resolved.allowed_qualities.join(", ")));
            }
        }
    }

    // 3. 参考图数量上限校验与自动截断（超出上限自动保留前 N 张并丢弃多余项）
    if let Some(max_imgs) = resolved.max_ref_images.filter(|&n| n > 0) {
        let max_u = max_imgs as usize;
        let ref_fields = ["image", "image_urls", "image_url", "images", "image[]"];
        let count = super::media::collect_urls(body, &ref_fields).len();

        if count > max_u {
            if resolved.auto_downgrade {
                if let Some(obj) = body.as_object_mut() {
                    let mut remaining = max_u;
                    for field in &ref_fields {
                        if let Some(val) = obj.get_mut(*field) {
                            if let Some(arr) = val.as_array_mut() {
                                arr.truncate(remaining);
                                remaining = remaining.saturating_sub(arr.len());
                            } else if val.is_string() {
                                if remaining == 0 {
                                    obj.remove(*field);
                                } else {
                                    remaining = remaining.saturating_sub(1);
                                }
                            }
                        }
                    }
                }
            } else {
                return Err(format!("参考图超限，最多允许 {} 张", max_imgs));
            }
        }
    }

    Ok(())
}
