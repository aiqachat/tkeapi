/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */
//! 统一转发规则解析器：规则解析、鉴权、URL、厂商 body 分发。
//!
//! ## 目录
//! - `mod.rs` — `ResolvedForward`、配置解析（`parse_forward_config`）、级联倍率（`res_mul`）
//! - `resolve.rs` — DB 规则匹配、EID 快照、渠道域名推断与 `resolve_or_infer_forward` 统一收口
//! - `request.rs` — 上游 URL 构建、多厂商鉴权注入、POST 错误初检、密钥脱敏
//! - `transform.rs` — `transform_request_body` 按 target_type 分发
//! - `media.rs` — 图片/multipart/URL/base64 共享 helper
//! - `official_client/` — 官方路由信封适配（按厂商分文件 + 独立 `tests.rs`）
//! - `poll_enrich.rs` — 轮询后处理扩展点（fal 队列等）
//! - `sse.rs` — SSE 流式转换
//! - `vendors/` — 各厂商请求体（dashscope / kling / tencent / jimeng / fal / standard）
//!
//! ## 扩展
//! 新厂商 → `vendors/{name}.rs`；新 target_type → `transform.rs`；新官方信封 → `official_client/{name}.rs` + `OfficialFamily`。
//! 队列类轮询补齐 → `poll_enrich.rs` + vendor 内实现，勿堆在 `task.rs`。
//! 新规则字段 → 只改 `ResolvedForward` + `parse_forward_config`。
//! 共享媒体逻辑放 `media.rs`；鉴权差异只进 `build_auth_headers` / `apply_request_auth`。
//!
//! ## 契约
//! `crate::relay::forward::*` 路径与签名不可破坏。

use std::collections::HashMap;

pub mod constraints;
mod media;
mod official_client;
mod poll_enrich;
mod request;
mod resolve;
mod sse;
mod transform;
mod vendors;

pub use media::*;
pub use official_client::*;
pub use poll_enrich::{
    enrich_client_poll, enrich_poll_response, normalize_origin_video_url, ClientPollCtx,
};
pub use request::*;
pub use resolve::*;
pub use sse::*;
pub use transform::*;
pub use vendors::*;
// ── 解析后的转发配置 ──────────────────────────────────────────

/// 转发规则解析结果
#[derive(Debug, Clone)]
pub struct ResolvedForward {
    /// 目标协议类型: "openai", "volcengine", "volcengine_no_expires", "volcengine_chat", "gemini", "gemini_image", "anthropic", "kling", "kling_video", "token103_video", "token103_magi", "token103_dashscope", "jimeng_image", "jimeng_video", "minimax_image", "minimax_video", "fal_video", "vidu", "magi_video", "tencent_vod_image", "tencent_vod_video", "tencent_mps_image", "tencent_mps_create_image"
    pub target_type: String,
    /// 上游路径 e.g. "/api/v3/chat/completions"
    pub upstream_path: String,
    /// MAGI-2 规则声明的 Ark 上游路径（OpenAI 入口首帧/首尾帧分流用）
    pub magi_ark_path: Option<String>,
    /// 鉴权方式: "bearer", "query_key", "x-goog-api-key", "x-api-key", "key"（Authorization: Key）
    pub auth_type: String,
    /// 是否启用素材 URL→素材ID 自动转换（火山方舟视频素材专用）
    pub asset_convert: bool,
    /// 素材转换使用的插件命名空间（默认 asset_manager，国际版可设为 asset_manager_intl）
    pub asset_convert_ns: String,
    /// 是否启用上游渠道素材转换（与 asset_convert 正交，默认关闭）
    pub upstream_asset_convert: bool,
    /// 上游素材绑定 ID（upstream_asset_bindings.id）
    pub upstream_asset_binding_id: Option<i64>,
    /// 异步任务轮询路径 (可选)，如果规则里配置了则优先使用
    pub poll_path: Option<String>,
    /// 是否启用免审核策略
    pub asset_moderation: bool,
    /// 是否自动注入 `skip_content_safety: true`（仅 `volcengine_no_expires` 生效；关闭时剥离）
    pub skip_content_safety: bool,
    /// 转发规则 EID（供日志记录，避免二次查库）
    pub eid: String,
    /// 关联的数据库模型唯一标识 (系统内持久不可变的唯一 mid，如 vve-sd/vve-pf 等)
    pub mid: Option<String>,
    /// 是否为级联转发模型（二阶段级联执行）
    pub is_cascade: bool,
    /// 级联用量：`mul` 按 res_mul 放大（缺省）；`pixel` 按三级优先级（同档复用 S1 → 官方面积表 → 表外探测宽高）× res_mul 算 Token
    pub cascade_token_mode: String,
    /// 级联阶段二引擎：`volc`（缺省）或 `tencent`
    pub cascade_engine: String,
    /// 级联：目标 720p 且底座为 480p 时，是否封装前居中裁成标准 480p；缺省 true（兼容现网）
    pub crop_480p: bool,
    /// 裁剪时机，兼容历史封装后裁剪规则。
    pub crop_timing: String,
    pub crop_coords_720p: HashMap<String, (i32, i32, i32, i32)>,
    /// 级联：720p←480p 裁剪坐标（比例 "16:9" / "9:16" → (tlx, tly, brx, bry)）
    pub crop_coords_480p: HashMap<String, (i32, i32, i32, i32)>,
    /// 级联：480p←720p 按比例目标转码宽高（比例 → (宽, 高)）；未命中的比例自动回退 480p 封装增强
    pub transcode_480p: HashMap<String, (i64, i64)>,
    /// 是否将 content 字段提取为 prompt（针对火山视频某些上游通道特判兼容）
    pub content_to_prompt: bool,
    /// 级联分辨率倍率表（config_json.res_mul）；阶段二：有 usage 则乘入 token，否则乘费用；空表=1.0
    pub res_mul: HashMap<String, f64>,
    /// Invalid configured resolution keys; None means the res_mul container is malformed.
    #[cfg(feature = "commercial_plugins")]
    pub(crate) invalid_res_mul_keys: Option<Vec<String>>,
    /// 级联 `pixel` 模式下各分辨率算 Token 的视频源（config_json.res_pixel_src）；`s1` 为阶段一底座视频，缺省/`s2` 为阶段二成片视频
    pub res_pixel_src: HashMap<String, String>,
    /// 级联：各分辨率是否启用增强（缺省/未配置默认为 true；关闭后不走 S2 增强但 usage/cost 仍按 res_mul 放大）
    pub res_enhance_enabled: HashMap<String, bool>,
    /// 级联：目标分辨率 → 增强版本（fast|standard|pro|ai）；ai 支持 720p/1080p/2k/4k；缺 key/非法 → 标准版
    pub res_enhance: HashMap<String, String>,
    /// 级联：目标分辨率 → 阶段一座底分辨率；缺 key / 非法则用默认一级底座
    pub res_base: HashMap<String, String>,
    /// 级联：目标分辨率 → 标准版增强场景（common|ugc|short_series|aigc|old_film）；仅 standard 生效
    pub res_scene: HashMap<String, String>,
    /// 级联：目标分辨率 → 短边像素限制（resolution_limit，仅标准版/专业版生效）；0 或未配置则不限制
    pub res_limit: HashMap<String, i64>,
    /// 级联：大模型增强遇短边像素限制时的回退档位（pro|standard|fast）；缺省 pro
    pub res_limit_fallback: String,
    /// 级联：阶段二运行超时自动废弃并重提的阈值（分钟，默认 20 分钟）
    pub s2_timeout_mins: i64,
    /// 级联：阶段二提交/执行失败阶梯退避重提最大次数（默认 12 次，范围 0–20）
    pub s2_fail_retry_max: i64,
    /// 是否启用异步任务优先快返（先 200 返回受理，后台异步转素材并调用上游；缺省 false 保持同步上游等待）
    pub fast_response: bool,
    /// 图片模型规格约束开关（默认 false 不启用约束）
    pub image_options: bool,
    /// 允许的分辨率列表（支持 1k/2k 档位与 1024x1024 像素尺寸，空=不限制）
    pub allowed_resolutions: Vec<String>,
    /// 允许的画质列表（如 standard, hd 等，空=不限制）
    pub allowed_qualities: Vec<String>,
    /// 最大允许传入的参考图数量（None / 0 为不限制）
    pub max_ref_images: Option<i64>,
    /// 最小总像素限制（以百万像素为单位，如 0.5 百万，None 为不限制）
    pub min_pixels: Option<f64>,
    /// 最大总像素限制（以百万像素为单位，如 1.6 百万即 1K 档位上限，None 为不限制）
    pub max_pixels: Option<f64>,
    /// 超限参数是否自动降级兜底（不报 400：分辨率等比例降级至 1K、画质兜底、参考图截断；未传分辨率默认 1024x1024）
    pub auto_downgrade: bool,
    /// 宽高步长整除倍数（None 时默认按 16 校验，0 为不限制）
    pub step: Option<i64>,
    /// 最大长宽比上限（None 时默认按 3 即 [1:3, 3:1] 校验，火山方舟等可调为 16）
    pub max_aspect_ratio: Option<i64>,
}

impl Default for ResolvedForward {
    fn default() -> Self {
        Self {
            target_type: "openai".to_string(),
            upstream_path: String::new(),
            magi_ark_path: None,
            auth_type: "bearer".to_string(),
            asset_convert: false,
            asset_convert_ns: "asset_manager".to_string(),
            upstream_asset_convert: false,
            upstream_asset_binding_id: None,
            poll_path: None,
            asset_moderation: false,
            skip_content_safety: false,
            eid: String::new(),
            mid: None,
            is_cascade: false,
            cascade_token_mode: "mul".to_string(),
            cascade_engine: "volc".to_string(),
            crop_480p: true,
            crop_timing: "pre".to_string(),
            crop_coords_720p: HashMap::new(),
            crop_coords_480p: HashMap::new(),
            transcode_480p: default_transcode_480p(),
            content_to_prompt: false,
            res_mul: HashMap::new(),
            #[cfg(feature = "commercial_plugins")]
            invalid_res_mul_keys: Some(Vec::new()),
            res_pixel_src: HashMap::new(),
            res_enhance_enabled: HashMap::new(),
            res_enhance: HashMap::new(),
            res_base: HashMap::new(),
            res_scene: HashMap::new(),
            res_limit: HashMap::new(),
            res_limit_fallback: "pro".to_string(),
            s2_timeout_mins: 20,
            s2_fail_retry_max: 12,
            fast_response: false,
            image_options: false,
            allowed_resolutions: Vec::new(),
            allowed_qualities: Vec::new(),
            max_ref_images: None,
            min_pixels: None,
            max_pixels: None,
            auto_downgrade: false,
            step: None,
            max_aspect_ratio: None,
        }
    }
}

impl ResolvedForward {
    /// 新请求的渠道准入。历史任务查询仍按原路由处理。
    pub(super) fn check_merchant_access(&self, channel: &crate::models::Channel, merchant_id: i64) -> crate::error::AppResult<()> {
        if merchant_id != 0 && (self.target_type == "comfyui" || channel.provider_type == "comfyui") {
            return Err(crate::error::AppError::Forbidden("商户用户不能使用 ComfyUI".into()));
        }
        Ok(())
    }

    /// 目标分辨率是否启用阶段二画质增强（缺省或未配置时默认为 true）
    #[inline]
    pub fn is_res_enhance_enabled(&self, res: &str) -> bool {
        self.res_enhance_enabled
            .get(&normalize_res_mul_key(res))
            .copied()
            .unwrap_or(true)
    }

    /// `pixel` 模式下目标分辨率是否按阶段一底座视频算 Token（缺省或其余值均为阶段二成片）
    #[inline]
    pub fn is_res_pixel_s1(&self, res: &str) -> bool {
        self.res_pixel_src
            .get(&normalize_res_mul_key(res))
            .is_some_and(|v| v == "s1")
    }
}

/// 整段匹配含 `${model}` / `${voice_id}` 占位宏的路径模板（占位段非空，需传入已剥离首 `/` 的路径）
fn macro_path_eq(req_clean: &str, pat_clean: &str) -> bool {
    ["${model}", "${voice_id}"].iter().any(|ph| {
        pat_clean.split_once(ph).is_some_and(|(prefix, suffix)| {
            req_clean.starts_with(prefix)
                && req_clean.ends_with(suffix)
                && req_clean.len() > prefix.len() + suffix.len()
        })
    })
}

/// 路径比较（忽略首部 `/`，允许 req 以 candidate 结尾，支持 ${model}/${voice_id} 占位宏匹配）— 用于 path_rewrite 评分
pub(super) fn path_matches(req: &str, candidate: &str) -> bool {
    let req = req.trim_start_matches('/');
    let cand = candidate.trim_start_matches('/');
    !cand.is_empty() && (req == cand || req.ends_with(cand) || macro_path_eq(req, cand))
}

/// 路径精确相等（忽略首部 `/`）
fn path_eq(a: &str, b: &str) -> bool {
    a.trim_start_matches('/') == b.trim_start_matches('/')
}

/// 路径整段精确相等，或匹配含 `${model}` / `${voice_id}` 占位宏的整段模板（占位段非空）
pub(super) fn path_exact_or_macro_eq(req: &str, pattern: &str) -> bool {
    let req = req.trim_start_matches('/');
    let pat = pattern.trim_start_matches('/');
    req == pat || macro_path_eq(req, pat)
}

/// Anthropic Messages 入口：官方 `/v1/messages`、MiniMax `/anthropic/v1/messages` 或火山方舟 `/api/compatible/v1/messages`
#[inline]
pub(crate) fn is_anthropic_messages_path(path: &str) -> bool {
    path_eq(path, "/v1/messages")
        || path_eq(path, "/anthropic/v1/messages")
        || path_eq(path, "/api/compatible/v1/messages")
}

/// Google Gemini Interactions API 官方路由：`/v1/interactions` 或 `/v1beta/interactions`
#[inline]
pub(crate) fn is_google_interactions_path(path: &str) -> bool {
    let clean = path.split(['|', '?']).next().unwrap_or(path).trim_matches('/');
    clean == "v1/interactions" || clean == "v1beta/interactions"
}

/// Google Gemini 官方原生入口：`/v1(beta)/models/*` 或 `/v1(beta)/interactions`
#[inline]
pub(crate) fn is_google_native_path(path: &str) -> bool {
    let clean = path.split(['|', '?']).next().unwrap_or(path).trim_start_matches('/');
    clean.starts_with("v1/models/")
        || clean.starts_with("v1beta/models/")
        || is_google_interactions_path(clean)
}

/// 火山 TTS V3 官方单向流原生入口：`/api/v3/tts/unidirectional` 或 `/api/v3/tts/unidirectional/sse`
#[inline]
pub(crate) fn is_volc_tts_native_path(path: &str) -> bool {
    path_eq(path, "/api/v3/tts/unidirectional/sse") || path_eq(path, "/api/v3/tts/unidirectional")
}

/// 从火山 TTS 3.0 官方单向流路径 `/api/v3/text-to-speech/{voice_id}/streaming` 提取 `voice_id`
#[inline]
pub(crate) fn extract_volc_tts_v3_path_voice(path: &str) -> Option<&str> {
    let clean = path.split(['|', '?']).next().unwrap_or(path).trim_start_matches('/');
    let voice = clean
        .strip_prefix("api/v3/text-to-speech/")?
        .strip_suffix("/streaming")?;
    (!voice.is_empty() && !voice.contains('/')).then_some(voice)
}

#[inline]
fn parse_rewrite_pair(item: &serde_json::Value) -> Option<(&str, &str)> {
    if let Some(s) = item.as_str().map(str::trim).filter(|s| !s.is_empty()) {
        return Some((s, s));
    }
    let o = item.get("old").and_then(|v| v.as_str()).unwrap_or("");
    let n = item.get("new").and_then(|v| v.as_str()).unwrap_or("");
    (!o.is_empty() || !n.is_empty()).then_some((o, n))
}

/// 提取规则中的路径重写列表（优先读取 `path_rewrites` 数组，回退到单个 `path_rewrite` 对象）
pub(crate) fn collect_rewrites(config: &serde_json::Value) -> Vec<(&str, &str)> {
    if let Some(arr) = config.get("path_rewrites").and_then(|v| v.as_array()) {
        arr.iter().filter_map(parse_rewrite_pair).collect()
    } else if let Some(pair) = config.get("path_rewrite").and_then(parse_rewrite_pair) {
        vec![pair]
    } else {
        vec![]
    }
}

/// config_json 字符串数组字段是否包含当前请求路径（支持 ${model}/${voice_id} 整段宏匹配）
fn path_list_hit(config: &serde_json::Value, key: &str, request_path: &str) -> bool {
    config
        .get(key)
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter()
                .any(|p| p.as_str().is_some_and(|s| path_exact_or_macro_eq(request_path, s)))
        })
}

/// path_passthrough：命中则上游路径=入口且 body 仅换 model
pub(super) fn path_passthrough_hit(config: &serde_json::Value, request_path: &str) -> bool {
    path_list_hit(config, "path_passthrough", request_path)
}

/// path_accept：命中则规则可匹配，仍走 path_rewrite.new（不做入口原样上游）
pub(super) fn path_accept_hit(config: &serde_json::Value, request_path: &str) -> bool {
    path_list_hit(config, "path_accept", request_path)
}

/// 按目标分辨率查级联倍率；无表/无 key/非法值 → 1.0
pub fn lookup_res_mul(map: &HashMap<String, f64>, resolution: &str) -> f64 {
    let key = normalize_res_mul_key(resolution);
    map.get(&key).copied().filter(|&v| v > 0.0).unwrap_or(1.0)
}

fn scale_json_num_field(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    mult: f64,
) {
    let Some(v) = obj.get_mut(key) else { return };
    let Some(n) = v.as_i64() else { return };
    if n != 0 {
        *v = serde_json::json!(((n as f64) * mult).round() as i64);
    }
}

fn scale_usage_token_object(obj: &mut serde_json::Map<String, serde_json::Value>, mult: f64) {
    for key in [
        "prompt_tokens",
        "completion_tokens",
        "total_tokens",
        "input_tokens",
        "output_tokens",
        "image_tokens",
        "output_image_tokens",
    ] {
        scale_json_num_field(obj, key, mult);
    }
}

/// 级联阶段二：放大响应中的 usage token（返回 / 落库 / 结算共用）
pub fn scale_usage_in_json(root: &mut serde_json::Value, mult: f64) {
    if (mult - 1.0).abs() <= 1e-9 {
        return;
    }
    for ptr in ["/usage", "/data/usage"] {
        if let Some(serde_json::Value::Object(obj)) = root.pointer_mut(ptr) {
            scale_usage_token_object(obj, mult);
        }
    }
}

pub(crate) fn normalize_res_mul_key(resolution: &str) -> String {
    let s = resolution.trim().to_lowercase();
    match s.as_str() {
        "480" | "480p" => "480p".to_string(),
        "540" | "540p" => "540p".to_string(),
        "720" | "720p" => "720p".to_string(),
        "768" | "768p" => "768p".to_string(),
        "1080" | "1080p" => "1080p".to_string(),
        "2k" | "2kp" => "2k".to_string(),
        "4k" | "4kp" => "4k".to_string(),
        _ => s,
    }
}

fn parse_res_mul(config: &serde_json::Value) -> HashMap<String, f64> {
    let Some(obj) = config.get("res_mul").and_then(|v| v.as_object()) else {
        return HashMap::new();
    };
    obj.iter()
        .filter_map(|(k, v)| {
            let rate = v.as_f64().filter(|&r| r > 0.0)?;
            Some((normalize_res_mul_key(k), rate))
        })
        .collect()
}

#[cfg(feature = "commercial_plugins")]
fn invalid_res_mul_keys(config: &serde_json::Value) -> Option<Vec<String>> {
    let Some(raw) = config.get("res_mul") else { return Some(Vec::new()) };
    let object = raw.as_object()?;
    let rates = parse_res_mul(config);
    Some(object.iter().filter_map(|(key, value)| {
        let key = normalize_res_mul_key(key);
        if !rates.contains_key(&key) && !value.as_f64().is_some_and(|rate| rate.is_finite() && rate > 0.0) { Some(key) } else { None }
    }).collect())
}

/// 解析级联字符串映射（res_enhance / res_base / res_scene）；非空值转小写，合法性在 cascade_resolve_* 校验
fn parse_res_str_map(config: &serde_json::Value, field: &str) -> HashMap<String, String> {
    let Some(obj) = config.get(field).and_then(|v| v.as_object()) else {
        return HashMap::new();
    };
    obj.iter()
        .filter_map(|(k, v)| {
            let val = v.as_str()?.trim();
            if val.is_empty() {
                return None;
            }
            Some((normalize_res_mul_key(k), val.to_ascii_lowercase()))
        })
        .collect()
}

/// 解析级联布尔映射（res_enhance_enabled，各分辨率是否启用增强）
fn parse_res_bool_map(config: &serde_json::Value, field: &str) -> HashMap<String, bool> {
    let Some(obj) = config.get(field).and_then(|v| v.as_object()) else {
        return HashMap::new();
    };
    obj.iter()
        .filter_map(|(k, v)| {
            let b = v.as_bool()?;
            Some((normalize_res_mul_key(k), b))
        })
        .collect()
}

fn normalize_res_limit_key(key: &str) -> String {
    let s = key.trim().to_lowercase();
    if let Some((res, ratio)) = s.split_once('@') {
        format!("{}@{}", normalize_res_mul_key(res), ratio.trim())
    } else {
        normalize_res_mul_key(&s)
    }
}

/// 解析级联整型映射（res_limit，短边像素限制，必须为正整数）
fn parse_res_i64_map(config: &serde_json::Value, field: &str) -> HashMap<String, i64> {
    let Some(obj) = config.get(field).and_then(|v| v.as_object()) else {
        return HashMap::new();
    };
    obj.iter()
        .filter_map(|(k, v)| {
            let n = v.as_i64().or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))?;
            if n <= 0 {
                return None;
            }
            Some((normalize_res_limit_key(k), n))
        })
        .collect()
}

/// 解析裁剪矩形坐标（支持 [x1, y1, x2, y2] 或 "x1, y1, x2, y2"）
fn parse_rect_coords(val: &serde_json::Value) -> Option<(i32, i32, i32, i32)> {
    if let Some(arr) = val.as_array() {
        if arr.len() == 4 {
            let x1 = arr[0].as_i64()? as i32;
            let y1 = arr[1].as_i64()? as i32;
            let x2 = arr[2].as_i64()? as i32;
            let y2 = arr[3].as_i64()? as i32;
            if x2 > x1 && y2 > y1 {
                return Some((x1, y1, x2, y2));
            }
        }
    } else if let Some(s) = val.as_str() {
        let parts: Vec<i32> = s
            .split(&[',', ' ', ';'][..])
            .filter(|p| !p.trim().is_empty())
            .filter_map(|p| p.trim().parse::<i32>().ok())
            .collect();
        if parts.len() == 4 && parts[2] > parts[0] && parts[3] > parts[1] {
            return Some((parts[0], parts[1], parts[2], parts[3]));
        }
    }
    None
}

/// 解析级联裁剪坐标映射（crop_coords_480p）
fn parse_crop_coords(
    config: &serde_json::Value,
    field: &str,
) -> HashMap<String, (i32, i32, i32, i32)> {
    let mut map = HashMap::new();
    let Some(obj) = config.get(field).and_then(|v| v.as_object()) else {
        return map;
    };
    for (k, v) in obj {
        let ratio = k.trim().to_ascii_lowercase();
        if let Some(coords) = parse_rect_coords(v) {
            map.insert(ratio, coords);
        }
    }
    map
}

/// 官方 Seedance 480p 各比例标准目标宽高
fn default_transcode_480p() -> HashMap<String, (i64, i64)> {
    HashMap::from([
        ("16:9".to_string(), (864, 496)),
        ("9:16".to_string(), (496, 864)),
        ("4:3".to_string(), (752, 560)),
        ("3:4".to_string(), (560, 752)),
        ("1:1".to_string(), (640, 640)),
        ("21:9".to_string(), (992, 432)),
    ])
}

/// 解析目标宽高（支持 "864x496"、"864, 496" 或 [864, 496]）
pub fn parse_wh_pair(val: &serde_json::Value) -> Option<(i64, i64)> {
    let (w, h) = match val {
        serde_json::Value::Array(arr) if arr.len() == 2 => (arr[0].as_i64()?, arr[1].as_i64()?),
        serde_json::Value::String(s) => {
            let mut it = s
                .split(['x', 'X', '×', '*', ',', ' ', ';'])
                .map(str::trim)
                .filter(|p| !p.is_empty());
            let (w, h) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?);
            if it.next().is_some() {
                return None;
            }
            (w, h)
        }
        _ => return None,
    };
    ((128..=4096).contains(&w) && (128..=4096).contains(&h)).then_some((w, h))
}

/// 解析 480p←720p 目标转码宽高映射（transcode_480p）；未落库该字段的老规则回退默认 6 大比例
fn parse_transcode_480p(config: &serde_json::Value) -> HashMap<String, (i64, i64)> {
    let Some(val) = config.get("transcode_480p") else {
        return default_transcode_480p();
    };
    val.as_object()
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| {
                    let ratio = k.trim().to_ascii_lowercase();
                    (!ratio.is_empty()).then_some(ratio).zip(parse_wh_pair(v))
                })
                .collect()
        })
        .unwrap_or_default()
}

// ── 默认转发配置（无规则时的 OpenAI 透传）─────────────────────

/// 构建 ResolvedForward，仅需指定 target_type / upstream_path / auth_type，
/// 其余字段自动继承 Default 值（asset_convert=false, poll_path=None 等）。
/// 新增字段只需更新 Default impl，无需修改此函数。
pub fn make_forward(target_type: &str, upstream_path: &str, auth_type: &str) -> ResolvedForward {
    ResolvedForward {
        target_type: target_type.to_string(),
        upstream_path: upstream_path.to_string(),
        auth_type: auth_type.to_string(),
        ..Default::default()
    }
}

/// 获取默认的 OpenAI 格式转发配置
pub fn default_openai_forward(entry_path: &str) -> ResolvedForward {
    make_forward("openai", entry_path, "bearer")
}

/// 为 `target_type = "tkeapi"` 原路径直通重写路径中嵌入的客户端模型名段为 `${model}` 占位符，
/// 仅匹配模型名位于 URL 路径的原生入口（Gemini `/v1/models/{m}:...`、`/v1beta/models/{m}:...`
/// 与可灵 `/text-to-video/{m}`、`/image-to-video/{m}`、`/omni-video/{m}`、`/draft-to-video/{m}`），避免误伤 `/v1/chat/completions` 等固定路径。
pub(crate) fn rewrite_tkeapi_path_model_placeholder(request_path: &str, client_model: &str) -> String {
    let model = client_model.trim();
    if model.is_empty() {
        return request_path.to_string();
    }
    for prefix in [
        "/v1beta/models/",
        "/v1/models/",
        "/text-to-video/",
        "/image-to-video/",
        "/omni-video/",
        "/draft-to-video/",
    ] {
        if let Some(rest) = request_path.strip_prefix(prefix) {
            if let Some(after) = rest.strip_prefix(model) {
                if after.is_empty() || after.starts_with(':') || after.starts_with('/') {
                    return format!("{prefix}${{model}}{after}");
                }
            }
        }
    }
    request_path.to_string()
}

/// 提取样片任务引用 ID（SSOT：依次读取 `draft_task_id`、`draft_id` 与 `content[].draft_task.id`）
#[inline]
pub fn extract_draft_task_id(body: &serde_json::Value) -> Option<&str> {
    body["draft_task_id"]
        .as_str()
        .or_else(|| body["draft_id"].as_str())
        .or_else(|| {
            body["content"].as_array()?.iter().find_map(|x| {
                (x["type"] == "draft_task").then(|| x["draft_task"]["id"].as_str())?
            })
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// 从转发规则的 config JSON 解析出 ResolvedForward。
///
/// 这是唯一需要随 ResolvedForward 字段新增而修改的解析入口。
/// 供 resolve_forward_rule() 与 test_channel 等场景共用。
///
/// - `category_path` : 类别 OpenAI 基准路径，供 path_rewrite old→new
/// - `request_path`  : 真实入口；path_passthrough 命中或 `target_type == "tkeapi"` 时作为上游路径
pub fn parse_forward_config(
    config: &serde_json::Value,
    category_path: &str,
    request_path: &str,
    eid: &str,
    mid: Option<String>,
) -> ResolvedForward {
    let target_type_cfg = config
        .get("target_type")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let is_tkeapi = target_type_cfg == Some("tkeapi");
    let is_passthrough = is_tkeapi || path_passthrough_hit(config, request_path);
    // Anthropic Messages 透传（含 MiniMax /anthropic/v1/messages）：统一 anthropic + x-api-key；
    // TKEAPI 模型源直通统一走上游网关 Bearer 鉴权，严禁切为云厂商专有鉴权头；
    // path_passthrough 命中时强制归属入口协议 default_tt（不被规则顶层 target_type 如 gemini 锁死），
    // 使单条规则可同时承载 OpenAI /v1/chat/completions 直通与厂商原生路由。
    let (default_tt, default_auth) = if is_tkeapi {
        ("tkeapi", "bearer")
    } else if is_passthrough && is_anthropic_messages_path(request_path) {
        ("anthropic", "x-api-key")
    } else {
        ("openai", "bearer")
    };

    let upstream_path = if is_passthrough {
        request_path.to_string()
    } else {
        let rewrites = collect_rewrites(config);
        if let Some((_, new)) = rewrites
            .iter()
            .find(|(old, new)| path_matches(request_path, new) || path_matches(request_path, old))
        {
            new.to_string()
        } else if let Some((old, new)) = rewrites
            .iter()
            .find(|(old, _)| !old.is_empty() && category_path.contains(*old))
        {
            category_path.replace(old, new)
        } else if let Some((_, new)) = rewrites.iter().find(|(_, new)| !new.is_empty()) {
            new.to_string()
        } else {
            category_path.to_string()
        }
    };

    ResolvedForward {
        target_type: if is_passthrough {
            default_tt
        } else {
            target_type_cfg.unwrap_or(default_tt)
        }
        .to_string(),
        upstream_path,
        magi_ark_path: (target_type_cfg == Some("magi_video"))
            .then(|| collect_rewrites(config))
            .and_then(|rw| {
                rw.into_iter()
                    .map(|(_, new)| new)
                    .find(|new| new.trim_end_matches('/').ends_with("/contents/generations/tasks"))
                    .map(str::to_string)
            }),
        auth_type: config
            .get("auth_type")
            .and_then(|v| v.as_str())
            .unwrap_or(default_auth)
            .to_string(),
        asset_convert: config
            .get("asset_convert")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        asset_convert_ns: config
            .get("asset_convert_ns")
            .and_then(|v| v.as_str())
            .unwrap_or("asset_manager")
            .to_string(),
        upstream_asset_convert: config
            .get("upstream_asset_convert")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        upstream_asset_binding_id: config
            .get("upstream_asset_binding_id")
            .and_then(|v| v.as_i64()),
        poll_path: config
            .get("poll_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| is_tkeapi.then(|| "/v1/tasks/${task_id}".to_string())),
        asset_moderation: config
            .get("moderation")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        skip_content_safety: config
            .get("skip_content_safety")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        eid: eid.to_string(),
        mid,
        is_cascade: config
            .get("is_cascade")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        cascade_token_mode: config
            .get("cascade_token_mode")
            .and_then(|v| v.as_str())
            .filter(|s| s.eq_ignore_ascii_case("pixel"))
            .map(|_| "pixel".to_string())
            .unwrap_or_else(|| "mul".to_string()),
        cascade_engine: config
            .get("cascade_engine")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| s == "tencent")
            .unwrap_or_else(|| "volc".to_string()),
        crop_480p: config
            .get("crop_480p")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        crop_timing: config.get("crop_timing").and_then(|v| v.as_str()).map(|s| s.trim().to_lowercase()).filter(|s| s == "post").unwrap_or_else(|| "pre".to_string()),
        crop_coords_720p: parse_crop_coords(config, "crop_coords_720p"),
        crop_coords_480p: parse_crop_coords(config, "crop_coords_480p"),
        transcode_480p: parse_transcode_480p(config),
        content_to_prompt: config
            .get("content_to_prompt")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        res_mul: parse_res_mul(config),
        #[cfg(feature = "commercial_plugins")]
        invalid_res_mul_keys: invalid_res_mul_keys(config),
        res_pixel_src: parse_res_str_map(config, "res_pixel_src"),
        res_enhance_enabled: parse_res_bool_map(config, "res_enhance_enabled"),
        res_enhance: parse_res_str_map(config, "res_enhance"),
        res_base: parse_res_str_map(config, "res_base"),
        res_scene: parse_res_str_map(config, "res_scene"),
        res_limit: parse_res_i64_map(config, "res_limit"),
        res_limit_fallback: config
            .get("res_limit_fallback")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "pro" | "standard" | "fast"))
            .unwrap_or_else(|| "pro".to_string()),
        s2_timeout_mins: config
            .get("s2_timeout_mins")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|n| n as i64)))
            .filter(|&m| m > 0)
            .unwrap_or(20),
        s2_fail_retry_max: config
            .get("s2_fail_retry_max")
            .and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|n| n as i64)))
            .map(|n| n.clamp(0, 30))
            .unwrap_or(12),
        fast_response: config
            .get("fast_response")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        image_options: config
            .get("image_options")
            .or_else(|| config.get("gpt_options_enabled"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        allowed_resolutions: config
            .get("allowed_resolutions")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        allowed_qualities: config
            .get("allowed_qualities")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        max_ref_images: config
            .get("max_ref_images")
            .and_then(|v| v.as_i64()),
        min_pixels: config
            .get("min_pixels")
            .and_then(|v| v.as_f64()),
        max_pixels: config
            .get("max_pixels")
            .and_then(|v| v.as_f64()),
        auto_downgrade: config
            .get("auto_downgrade")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        step: config
            .get("step")
            .and_then(|v| v.as_i64()),
        max_aspect_ratio: config
            .get("max_aspect_ratio")
            .and_then(|v| v.as_i64()),
    }
}

#[cfg(test)]
mod tests;


