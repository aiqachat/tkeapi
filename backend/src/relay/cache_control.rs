/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 聊天模型缓存命中控制（默认关闭，仅对上游真实读缓超过上限的请求生效）。
//!
//! - 读缓存（单价低于输入价）上限封顶：真实读缓比例 ≤ 当前生效上限时原样放行，超出按上限封顶，差额归入未缓存输入（只降不升，平台零亏损）；
//! - 支持固定上限（`{"read_max_pct":50}`）与动态区间随机（`{"read_min_pct":40,"read_max_pct":50,"refresh_min_calls":20,"refresh_max_calls":30}`）：
//!   动态模式下按模型维度在区间内随机抽取上限并保持固定，每累计达到随机刷新调用次数（默认 20~30 次）后重新抽取一次，配置变更即刻生效；
//! - 缓存写入（单价普遍高于输入价，压低即亏、抬高即虚增）一律原样透传；
//! - 总输入与总 Token 严格守恒；BYOK 自用托管豁免；未触发时零改写、零快照落库。

use crate::models::{Channel, Model};
use crate::relay::usage_extractor::{parse_usage_from_value, UsageTokens};
use rand::Rng;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// 流式行快速筛选关键字：仅当行内包含读缓字段时才解析 JSON（普通 delta 帧与 OpenAI `"usage":null` 心跳帧零解析直通）
const CACHE_READ_KEYS: [&str; 4] = [
    "cached_tokens",
    "cache_read_input_tokens",
    "prompt_cache_hit_tokens",
    "cachedContentTokenCount",
];

/// 动态区间模式下的默认随机刷新调用次数区间（每 20~30 次调用重新随机一次）
pub const DEFAULT_REFRESH_MIN_CALLS: i64 = 20;
pub const DEFAULT_REFRESH_MAX_CALLS: i64 = 30;
const MAX_REFRESH_CALLS: i64 = 100_000;

/// 持久化于 `models.cache_hit_policy` 的 JSON 契约（向后兼容历史 `{"read_max_pct":N}`）
#[derive(Debug, Clone, Copy, Deserialize)]
struct CacheHitPolicyConfig {
    #[serde(default)]
    read_min_pct: Option<f64>,
    read_max_pct: f64,
    #[serde(default)]
    refresh_min_calls: Option<i64>,
    #[serde(default)]
    refresh_max_calls: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct DynamicPolicySpec {
    /// 已校验在 `0.0..=100.0`（无 NaN），直接作为配置指纹，后台修改区间后下一次请求立即重抽
    min_pct: f64,
    max_pct: f64,
    refresh_min_calls: i64,
    refresh_max_calls: i64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ParsedPolicy {
    Fixed(f64),
    Dynamic(DynamicPolicySpec),
}

#[derive(Debug, Clone, Copy)]
struct DynamicCapSlot {
    spec: DynamicPolicySpec,
    active_pct: f64,
    remaining_calls: i64,
}

/// 按模型 ID 维护动态区间上限的内存态：仅开启动态区间的模型占用条目，单次读取仅微秒级自旋锁
static DYNAMIC_CAP_STATE: OnceLock<Mutex<HashMap<i64, DynamicCapSlot>>> = OnceLock::new();

/// 统一解析并校验 `cache_hit_policy` JSON（保存校验与运行时读取共用单一事实来源）
fn parse_policy_config(raw: &str) -> Result<Option<ParsedPolicy>, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let cfg: CacheHitPolicyConfig =
        serde_json::from_str(s).map_err(|_| "缓存命中控制配置 JSON 格式无效".to_string())?;
    let max_pct = cfg.read_max_pct + 0.0;
    if !max_pct.is_finite() || !(0.0..=100.0).contains(&max_pct) {
        return Err("缓存读取上限比例必须在 0 到 100 之间".to_string());
    }
    let Some(raw_min) = cfg.read_min_pct else {
        return Ok(Some(ParsedPolicy::Fixed(max_pct)));
    };
    let min_pct = raw_min + 0.0;
    if !min_pct.is_finite() || !(0.0..=100.0).contains(&min_pct) {
        return Err("缓存读取上限比例必须在 0 到 100 之间".to_string());
    }
    if min_pct > max_pct {
        return Err("缓存读取上限最小值不能大于最大值".to_string());
    }
    let (refresh_min, refresh_max) = match (cfg.refresh_min_calls, cfg.refresh_max_calls) {
        (None, None) => (DEFAULT_REFRESH_MIN_CALLS, DEFAULT_REFRESH_MAX_CALLS),
        (Some(a), None) => (a, a),
        (None, Some(b)) => (b, b),
        (Some(a), Some(b)) => (a, b),
    };
    if !(1..=MAX_REFRESH_CALLS).contains(&refresh_min)
        || !(1..=MAX_REFRESH_CALLS).contains(&refresh_max)
    {
        return Err(format!(
            "随机刷新调用次数必须在 1 到 {} 之间",
            MAX_REFRESH_CALLS
        ));
    }
    if refresh_min > refresh_max {
        return Err("随机刷新最小调用次数不能大于最大调用次数".to_string());
    }
    // 上下限相等退化为固定上限，免除运行时随机态与锁开销
    if (max_pct - min_pct).abs() <= f64::EPSILON {
        return Ok(Some(ParsedPolicy::Fixed(max_pct)));
    }
    Ok(Some(ParsedPolicy::Dynamic(DynamicPolicySpec {
        min_pct,
        max_pct,
        refresh_min_calls: refresh_min,
        refresh_max_calls: refresh_max,
    })))
}

#[inline]
fn sample_pct_in_range<R: Rng + ?Sized>(rng: &mut R, min_pct: f64, max_pct: f64) -> f64 {
    let raw = rng.gen_range(min_pct..=max_pct);
    ((raw * 100.0).round() / 100.0).clamp(min_pct, max_pct)
}

fn resolve_dynamic_pct_with<R: Rng + ?Sized>(
    map: &mut HashMap<i64, DynamicCapSlot>,
    model_id: i64,
    spec: DynamicPolicySpec,
    rng: &mut R,
) -> f64 {
    if let Some(slot) = map
        .get_mut(&model_id)
        .filter(|s| s.spec == spec && s.remaining_calls > 0)
    {
        slot.remaining_calls -= 1;
        return slot.active_pct;
    }
    let active_pct = sample_pct_in_range(rng, spec.min_pct, spec.max_pct);
    let window = if spec.refresh_min_calls == spec.refresh_max_calls {
        spec.refresh_min_calls
    } else {
        rng.gen_range(spec.refresh_min_calls..=spec.refresh_max_calls)
    };
    map.insert(
        model_id,
        DynamicCapSlot {
            spec,
            active_pct,
            remaining_calls: window - 1,
        },
    );
    active_pct
}

fn resolve_dynamic_pct(model_id: i64, spec: DynamicPolicySpec) -> f64 {
    let state = DYNAMIC_CAP_STATE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = state.lock().unwrap_or_else(|e| e.into_inner());
    let mut rng = rand::thread_rng();
    resolve_dynamic_pct_with(&mut map, model_id, spec, &mut rng)
}

/// 单次聊天请求的缓存命中控制上下文（关闭或豁免时为 `None`，全程零开销；单次流式响应内所有帧复用同一已解析上限，绝不帧间抖动）
#[derive(Debug, Clone, Copy)]
pub struct CachePolicyCtx {
    /// 本次请求生效的缓存读取上限百分比 (0~100)
    read_max_pct: f64,
}

/// 校验并规范化入参：空串归一为关闭；固定模式归一为 `{"read_max_pct":N}`；区间模式归一为完整四字段 JSON
pub fn validate_cache_hit_policy(raw: &str) -> Result<String, String> {
    match parse_policy_config(raw)? {
        None => Ok(String::new()),
        Some(ParsedPolicy::Fixed(pct)) => Ok(json!({ "read_max_pct": pct }).to_string()),
        Some(ParsedPolicy::Dynamic(spec)) => Ok(json!({
            "read_min_pct": spec.min_pct,
            "read_max_pct": spec.max_pct,
            "refresh_min_calls": spec.refresh_min_calls,
            "refresh_max_calls": spec.refresh_max_calls,
        })
        .to_string()),
    }
}

impl CachePolicyCtx {
    /// 关闭、非聊天模型、未配置合法比例或 BYOK 自用托管一律返回 `None`
    pub fn new(db_model: Option<&Model>, channel: &Channel) -> Option<Self> {
        if channel.is_self_hosting() {
            return None;
        }
        let model = db_model?;
        if model
            .type_name
            .as_deref()
            .is_some_and(|t| !t.contains("聊天"))
        {
            return None;
        }
        let policy = parse_policy_config(&model.cache_hit_policy).ok()??;
        let read_max_pct = match policy {
            ParsedPolicy::Fixed(pct) => pct,
            ParsedPolicy::Dynamic(spec) => resolve_dynamic_pct(model.id, spec),
        };
        Some(Self { read_max_pct })
    }

    /// 按读缓上限重算对外用量；真实读缓未超上限（含 0 缓存）返回 `None`（零改动短路）
    pub fn apply(&self, real: &UsageTokens) -> Option<UsageTokens> {
        let total_in = real.context_input_tokens().max(0);
        let cap = ((total_in as f64) * self.read_max_pct / 100.0).floor() as i32;
        if real.cached <= cap {
            return None;
        }
        let moved = real.cached - cap;
        let mut user = real.clone();
        user.cached = cap;
        // 音频读缓同比例缩放，差额归入未缓存音频输入，保证音频总量守恒
        if real.audio_cached_tokens > 0 {
            let scaled = scale_sub_tokens(real.audio_cached_tokens, cap, real.cached);
            user.audio_tokens = real.audio_tokens + (real.audio_cached_tokens - scaled);
            user.audio_cached_tokens = scaled;
        }
        // 分离语义（上游未回 total，如 Anthropic）：差额回填未缓存输入，确保 context_input_tokens() 恒等于总输入
        if !real.has_total_tokens {
            user.prompt = real.prompt + moved;
        }
        Some(user)
    }

    /// 非流式 JSON 响应改写：仅当真正改写成功才返回 `Some((对外用量, 改写后响应体))`，否则按上游原样计费（杜绝扣费与响应不一致）
    pub fn rewrite_json_body(
        &self,
        body_str: &str,
        real: &UsageTokens,
    ) -> Option<(UsageTokens, String)> {
        let user = self.apply(real)?;
        let mut val: Value = serde_json::from_str(body_str).ok()?;
        if !rewrite_usage_in_value(&mut val, &user, real) {
            return None;
        }
        Some((user, serde_json::to_string(&val).ok()?))
    }

    /// 流式 SSE 单行处理：不含读缓键的增量帧 / `"usage":null` 心跳帧零解析直通；
    /// 命中帧先累加真实用量至 `real_acc`，触发改写则返回改写后的完整行（保留 `data:` 前缀与行尾换行）
    pub fn rewrite_sse_line(&self, raw_line: &str, real_acc: &mut UsageTokens) -> Option<String> {
        if !CACHE_READ_KEYS.iter().any(|k| raw_line.contains(k)) {
            return None;
        }
        let (start, end) = (raw_line.find('{')?, raw_line.rfind('}')?);
        if start >= end {
            return None;
        }
        let mut val: Value = serde_json::from_str(&raw_line[start..=end]).ok()?;
        // 先提取本帧并同步累加到全流真实用量（无读缓或 usage:null 帧直接零改动短路）
        let mut frame_real = UsageTokens::default();
        if !parse_usage_from_value(&mut frame_real, &val) || frame_real.cached <= 0 {
            return None;
        }
        parse_usage_from_value(real_acc, &val);

        let user = self.apply(real_acc)?;
        if !rewrite_usage_in_value(&mut val, &user, real_acc) {
            return None;
        }
        let rewritten = serde_json::to_string(&val).ok()?;
        Some(format!(
            "{}{}{}",
            &raw_line[..start],
            rewritten,
            &raw_line[end + 1..]
        ))
    }
}

#[inline]
fn scale_sub_tokens(orig_sub: i32, new_total: i32, orig_total: i32) -> i32 {
    if orig_sub <= 0 || new_total <= 0 || orig_total <= 0 {
        return 0;
    }
    (((orig_sub as f64) * (new_total as f64) / (orig_total as f64)).round() as i32)
        .clamp(0, new_total)
}

/// 仅当字段已存在时覆写（不新增协议外字段），返回是否改写
fn set_if_present(obj: &mut Map<String, Value>, key: &str, v: i32) -> bool {
    match obj.get_mut(key) {
        Some(slot) => {
            *slot = json!(v);
            true
        }
        None => false,
    }
}

/// 跨协议改写 JSON 中的 usage / usageMetadata 缓存字段（保持总输入与总输出严格不变）
pub fn rewrite_usage_in_value(root: &mut Value, user: &UsageTokens, real: &UsageTokens) -> bool {
    if let Some(arr) = root.as_array_mut() {
        let mut changed = false;
        for item in arr {
            changed |= rewrite_usage_in_value(item, user, real);
        }
        return changed;
    }
    let Some(obj) = root.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    for key in ["usage", "tokenhub_usage"] {
        if let Some(Value::Object(u)) = obj.get_mut(key) {
            changed |= rewrite_usage_object(u, user, real);
        }
    }
    if let Some(Value::Object(msg)) = obj.get_mut("message") {
        if let Some(Value::Object(u)) = msg.get_mut("usage") {
            changed |= rewrite_usage_object(u, user, real);
        }
    }
    for key in ["response", "interaction", "data"] {
        if let Some(Value::Object(sub)) = obj.get_mut(key) {
            if let Some(Value::Object(u)) = sub.get_mut("usage") {
                changed |= rewrite_usage_object(u, user, real);
            }
        }
    }
    if let Some(Value::Object(meta)) = obj.get_mut("usageMetadata") {
        changed |= rewrite_gemini_metadata(meta, user, real);
    }
    changed
}

fn rewrite_usage_object(
    u: &mut Map<String, Value>,
    user: &UsageTokens,
    real: &UsageTokens,
) -> bool {
    let mut changed = false;
    // 分离语义（上游未回 total，如 Anthropic）：差额回填未缓存输入，与计费解析口径一致
    if !real.has_total_tokens {
        let updated_in = set_if_present(u, "input_tokens", user.prompt);
        let updated_pr = set_if_present(u, "prompt_tokens", user.prompt);
        if updated_in || updated_pr {
            changed = true;
        } else if user.prompt > 0 && u.contains_key("cache_read_input_tokens") {
            // 100% 读缓时部分兼容上游省略 input_tokens=0，压低读缓后须补写 input_tokens 防流式少计
            u.insert("input_tokens".to_string(), json!(user.prompt));
            changed = true;
        }
    }
    // Anthropic 读缓 / DeepSeek·GLM 命中（hit + miss 恒等于总输入）/ Gemini Interactions
    changed |= set_if_present(u, "cache_read_input_tokens", user.cached);
    changed |= set_if_present(u, "prompt_cache_hit_tokens", user.cached);
    changed |= set_if_present(
        u,
        "prompt_cache_miss_tokens",
        real.context_input_tokens() - user.cached,
    );
    changed |= set_if_present(u, "total_cached_tokens", user.cached);
    // OpenAI Chat / Responses / 火山 / 阿里 details 子对象
    for key in ["prompt_tokens_details", "input_tokens_details"] {
        if let Some(Value::Object(d)) = u.get_mut(key) {
            changed |= set_if_present(d, "cached_tokens", user.cached);
            let has_audio_cached = d.contains_key("audio_cached_tokens");
            changed |= set_if_present(d, "audio_cached_tokens", user.audio_cached_tokens);
            if real.audio_cached_tokens != user.audio_cached_tokens {
                if set_if_present(d, "audio_tokens", user.audio_tokens) {
                    changed = true;
                } else if has_audio_cached {
                    // 全缓存音频上游可能省略 audio_tokens=0，压缩后差额必须写回 audio_tokens 防流式结算按文本低价漏计
                    d.insert("audio_tokens".to_string(), json!(user.audio_tokens));
                    changed = true;
                }
            }
        }
    }
    changed
}

fn rewrite_gemini_metadata(
    meta: &mut Map<String, Value>,
    user: &UsageTokens,
    real: &UsageTokens,
) -> bool {
    let mut changed = set_if_present(meta, "cachedContentTokenCount", user.cached);
    if let Some(Value::Array(arr)) = meta.get_mut("cacheTokensDetails") {
        let mut sum = 0i32;
        let mut max_item: Option<(usize, i32)> = None;
        for (idx, item) in arr.iter_mut().enumerate() {
            let Some(obj) = item.as_object_mut() else {
                continue;
            };
            let Some(orig) = obj.get("tokenCount").and_then(Value::as_i64) else {
                continue;
            };
            let scaled = scale_sub_tokens(orig as i32, user.cached, real.cached);
            obj.insert("tokenCount".to_string(), json!(scaled));
            sum += scaled;
            if max_item.is_none_or(|(_, max_v)| scaled > max_v) {
                max_item = Some((idx, scaled));
            }
            changed = true;
        }
        // 将四舍五入尾差归拢至最大模态项，确保明细之和严格等于 cachedContentTokenCount
        let delta = user.cached - sum;
        if delta != 0 {
            if let Some((idx, cur)) = max_item {
                if let Some(obj) = arr.get_mut(idx).and_then(Value::as_object_mut) {
                    obj.insert("tokenCount".to_string(), json!((cur + delta).max(0)));
                }
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relay::usage_extractor::parse_usage;

    #[test]
    fn test_validate_policy_bounds_and_empty() {
        assert_eq!(validate_cache_hit_policy("").unwrap(), "");
        let ok = validate_cache_hit_policy(r#"{"read_max_pct":50}"#).unwrap();
        assert!(ok.contains("\"read_max_pct\":50"));
        let legacy = validate_cache_hit_policy(r#"{"enabled":true,"read_max_pct":50}"#).unwrap();
        assert!(legacy.contains("\"read_max_pct\":50"));
        assert!(validate_cache_hit_policy("{}").is_err());
        assert!(validate_cache_hit_policy(r#"{"enabled":true}"#).is_err());
        assert!(validate_cache_hit_policy(r#"{"read_max_pct":120}"#).is_err());
        assert!(validate_cache_hit_policy(r#"{"read_max_pct":-1}"#).is_err());
        assert!(validate_cache_hit_policy("not-json").is_err());
    }

    #[test]
    fn test_read_cap_skips_low_hit_and_caps_high_hit_openai() {
        let ctx = CachePolicyCtx { read_max_pct: 50.0 };
        // 真实 10% ≤ 50%：不处理，返回 None，不抬高绝不亏
        let low = UsageTokens {
            prompt: 1000,
            completion: 200,
            total: 1200,
            has_total_tokens: true,
            cached: 100,
            ..Default::default()
        };
        assert!(ctx.apply(&low).is_none());

        // 真实 0%：绝不凭空造缓存
        let zero = UsageTokens {
            prompt: 1000,
            completion: 200,
            total: 1200,
            has_total_tokens: true,
            cached: 0,
            ..Default::default()
        };
        assert!(ctx.apply(&zero).is_none());

        // 真实 80% > 50%：压到 50%，总输入与总 token 守恒
        let high = UsageTokens {
            prompt: 1000,
            completion: 200,
            total: 1200,
            has_total_tokens: true,
            cached: 800,
            ..Default::default()
        };
        let u = ctx.apply(&high).unwrap();
        assert_eq!(u.prompt, 1000);
        assert_eq!(u.cached, 500);
        assert_eq!(u.completion, 200);
        assert_eq!(u.total, 1200);
    }

    #[test]
    fn test_anthropic_separate_tokens_write_passthrough() {
        let ctx = CachePolicyCtx { read_max_pct: 30.0 };
        // Anthropic 总输入 = 100 + 800(read) + 100(write) = 1000；写缓原样透传
        let real = UsageTokens {
            prompt: 100,
            completion: 50,
            total: 150,
            has_total_tokens: false,
            cached: 800,
            cache_creation: 100,
            cache_creation_1h: 40,
            ..Default::default()
        };
        let u = ctx.apply(&real).unwrap();
        assert_eq!(u.cached, 300);
        assert_eq!(u.cache_creation, 100);
        assert_eq!(u.cache_creation_1h, 40);
        assert_eq!(u.prompt, 600);
        assert_eq!(u.context_input_tokens(), 1000);

        let raw = r#"{"id":"msg_1","type":"message","usage":{"input_tokens":100,"output_tokens":50,"cache_read_input_tokens":800,"cache_creation_input_tokens":100,"cache_creation":{"ephemeral_5m_input_tokens":60,"ephemeral_1h_input_tokens":40}}}"#;
        let (_, rewritten) = ctx.rewrite_json_body(raw, &real).unwrap();
        let v: Value = serde_json::from_str(&rewritten).unwrap();
        assert_eq!(v["usage"]["input_tokens"], 600);
        assert_eq!(v["usage"]["cache_read_input_tokens"], 300);
        assert_eq!(v["usage"]["cache_creation_input_tokens"], 100);
        assert_eq!(v["usage"]["cache_creation"]["ephemeral_1h_input_tokens"], 40);
        assert_eq!(v["usage"]["cache_creation"]["ephemeral_5m_input_tokens"], 60);
        let parsed = parse_usage(&rewritten);
        assert_eq!(parsed.context_input_tokens(), 1000);
        assert_eq!(parsed.cached, 300);
    }

    #[test]
    fn test_sse_line_rewrite_openai_and_gemini_and_fast_skip() {
        let ctx = CachePolicyCtx { read_max_pct: 40.0 };
        let mut real_acc = UsageTokens::default();

        // 普通 delta 行与 OpenAI "usage":null 心跳帧零解析短路
        let delta = "data: {\"choices\":[{\"delta\":{\"content\":\"你好\"}}]}\n\n";
        assert!(ctx.rewrite_sse_line(delta, &mut real_acc).is_none());
        let null_usage = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}],\"usage\":null}\n";
        assert!(ctx.rewrite_sse_line(null_usage, &mut real_acc).is_none());
        assert_eq!(real_acc.cached, 0);

        // DeepSeek / OpenAI usage 行：800 读缓 → 400 读缓，hit+miss 守恒
        let ds_line = "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":1000,\"completion_tokens\":50,\"total_tokens\":1050,\"prompt_tokens_details\":{\"cached_tokens\":800},\"prompt_cache_hit_tokens\":800,\"prompt_cache_miss_tokens\":200}}\n";
        let out = ctx.rewrite_sse_line(ds_line, &mut real_acc).unwrap();
        assert!(out.starts_with("data: ") && out.ends_with("}\n"));
        assert_eq!(real_acc.cached, 800);
        let v: Value = serde_json::from_str(out.strip_prefix("data: ").unwrap().trim()).unwrap();
        assert_eq!(v["usage"]["prompt_tokens"], 1000);
        assert_eq!(v["usage"]["total_tokens"], 1050);
        assert_eq!(v["usage"]["prompt_tokens_details"]["cached_tokens"], 400);
        assert_eq!(v["usage"]["prompt_cache_hit_tokens"], 400);
        assert_eq!(v["usage"]["prompt_cache_miss_tokens"], 600);

        // Gemini usageMetadata 帧：明细总和守恒
        let mut g_acc = UsageTokens::default();
        let g_line = "data: {\"usageMetadata\":{\"promptTokenCount\":1000,\"candidatesTokenCount\":100,\"totalTokenCount\":1100,\"cachedContentTokenCount\":800,\"cacheTokensDetails\":[{\"modality\":\"TEXT\",\"tokenCount\":600},{\"modality\":\"AUDIO\",\"tokenCount\":200}]}}\n";
        let g_out = ctx.rewrite_sse_line(g_line, &mut g_acc).unwrap();
        assert_eq!(g_acc.cached, 800);
        let gv: Value = serde_json::from_str(g_out.strip_prefix("data: ").unwrap().trim()).unwrap();
        assert_eq!(gv["usageMetadata"]["promptTokenCount"], 1000);
        assert_eq!(gv["usageMetadata"]["cachedContentTokenCount"], 400);
        let details = gv["usageMetadata"]["cacheTokensDetails"].as_array().unwrap();
        let sum: i64 = details.iter().map(|d| d["tokenCount"].as_i64().unwrap()).sum();
        assert_eq!(sum, 400);
    }

    #[test]
    fn test_no_total_openai_keeps_context_and_unrewritable_body_skips() {
        let ctx = CachePolicyCtx { read_max_pct: 30.0 };
        let body = r#"{"usage":{"prompt_tokens":200,"completion_tokens":10,"prompt_tokens_details":{"cached_tokens":800}}}"#;
        let real = parse_usage(body);
        assert_eq!(real.context_input_tokens(), 1000);

        let (u, rewritten) = ctx.rewrite_json_body(body, &real).unwrap();
        assert_eq!(u.prompt, 700);
        assert_eq!(u.cached, 300);
        let v: Value = serde_json::from_str(&rewritten).unwrap();
        assert_eq!(v["usage"]["prompt_tokens"], 700);
        assert_eq!(v["usage"]["prompt_tokens_details"]["cached_tokens"], 300);
        assert_eq!(parse_usage(&rewritten).context_input_tokens(), 1000);

        // 不可改写或非 JSON 响应必须返回 None，由调用方按上游原样计费
        assert!(ctx.rewrite_json_body("not json", &real).is_none());
        assert!(ctx.rewrite_json_body(r#"{"foo":1}"#, &real).is_none());
    }

    #[test]
    fn test_validate_dynamic_range_policy_and_bounds() {
        // 默认刷新周期补齐为 20~30 次
        let norm = validate_cache_hit_policy(r#"{"read_min_pct":40,"read_max_pct":50}"#).unwrap();
        let v: Value = serde_json::from_str(&norm).unwrap();
        assert_eq!(v["read_min_pct"], 40.0);
        assert_eq!(v["read_max_pct"], 50.0);
        assert_eq!(v["refresh_min_calls"], DEFAULT_REFRESH_MIN_CALLS);
        assert_eq!(v["refresh_max_calls"], DEFAULT_REFRESH_MAX_CALLS);

        // 自定义刷新周期与上下限相等退化为固定上限
        let custom = validate_cache_hit_policy(
            r#"{"read_min_pct":35.5,"read_max_pct":45.5,"refresh_min_calls":10,"refresh_max_calls":25}"#,
        )
        .unwrap();
        let cv: Value = serde_json::from_str(&custom).unwrap();
        assert_eq!(cv["read_min_pct"], 35.5);
        assert_eq!(cv["read_max_pct"], 45.5);
        assert_eq!(cv["refresh_min_calls"], 10);
        assert_eq!(cv["refresh_max_calls"], 25);

        let collapsed =
            validate_cache_hit_policy(r#"{"read_min_pct":40,"read_max_pct":40}"#).unwrap();
        let col_v: Value = serde_json::from_str(&collapsed).unwrap();
        assert_eq!(col_v["read_max_pct"], 40.0);
        assert!(col_v.get("read_min_pct").is_none());

        // 非法区间与刷新次数拦截
        assert!(validate_cache_hit_policy(r#"{"read_min_pct":60,"read_max_pct":50}"#).is_err());
        assert!(validate_cache_hit_policy(r#"{"read_min_pct":-1,"read_max_pct":50}"#).is_err());
        assert!(validate_cache_hit_policy(
            r#"{"read_min_pct":40,"read_max_pct":50,"refresh_min_calls":0,"refresh_max_calls":30}"#
        )
        .is_err());
        assert!(validate_cache_hit_policy(
            r#"{"read_min_pct":40,"read_max_pct":50,"refresh_min_calls":35,"refresh_max_calls":30}"#
        )
        .is_err());
        assert!(validate_cache_hit_policy(
            r#"{"read_min_pct":40,"read_max_pct":50,"refresh_min_calls":1,"refresh_max_calls":100001}"#
        )
        .is_err());
    }

    #[test]
    fn test_dynamic_range_holds_window_refreshes_and_invalidates_on_config_change() {
        use rand::rngs::StdRng;
        use rand::SeedableRng;

        let mut map = HashMap::new();
        let mut rng = StdRng::seed_from_u64(20261203);
        let spec = match parse_policy_config(
            r#"{"read_min_pct":40,"read_max_pct":50,"refresh_min_calls":20,"refresh_max_calls":30}"#,
        )
        .unwrap()
        .unwrap()
        {
            ParsedPolicy::Dynamic(s) => s,
            ParsedPolicy::Fixed(_) => panic!("expected dynamic policy"),
        };

        // 连续 300 次调用：每次值严格落在 [40, 50]，且每段连续保持次数严格落在 [20, 30]
        let mut samples = Vec::with_capacity(300);
        for _ in 0..300 {
            let pct = resolve_dynamic_pct_with(&mut map, 101, spec, &mut rng);
            assert!((40.0..=50.0).contains(&pct), "out of bounds: {pct}");
            samples.push(pct);
        }
        let mut runs: Vec<(f64, usize)> = Vec::new();
        for pct in samples {
            if let Some(last) = runs.last_mut().filter(|(v, _)| (*v - pct).abs() < 1e-9) {
                last.1 += 1;
            } else {
                runs.push((pct, 1));
            }
        }
        assert!(runs.len() >= 10, "expected periodic refreshes, got {runs:?}");
        // 除最后一段未走完外，前面每段窗口长度必须严格 ≥20 且 ≤30（偶发连续抽到完全同值可为整数倍）
        for &(_, len) in &runs[..runs.len() - 1] {
            assert!(len >= 20, "refreshed too early: run len {len}");
            assert!(len <= 60, "window unexpectedly stuck: run len {len}");
        }

        // 后台修改配置区间后，下一次调用立即失效重抽，绝不沿用旧区间值
        let new_spec = match parse_policy_config(
            r#"{"read_min_pct":10,"read_max_pct":20,"refresh_min_calls":20,"refresh_max_calls":30}"#,
        )
        .unwrap()
        .unwrap()
        {
            ParsedPolicy::Dynamic(s) => s,
            ParsedPolicy::Fixed(_) => panic!("expected dynamic policy"),
        };
        let next_pct = resolve_dynamic_pct_with(&mut map, 101, new_spec, &mut rng);
        assert!(
            (10.0..=20.0).contains(&next_pct),
            "config update did not invalidate slot: {next_pct}"
        );

        // 不同 model.id 相互隔离
        let other_pct = resolve_dynamic_pct_with(&mut map, 202, spec, &mut rng);
        assert!((40.0..=50.0).contains(&other_pct));
    }

    #[test]
    fn test_doubao_all_cached_audio_backfills_audio_tokens_on_rewrite() {
        let ctx = CachePolicyCtx { read_max_pct: 40.0 };
        // 上游全缓存音频省略 audio_tokens=0：1000 输入中 800 读缓含 400 音频读缓
        let sse = "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":1000,\"completion_tokens\":50,\"total_tokens\":1050,\"prompt_tokens_details\":{\"cached_tokens\":800,\"audio_cached_tokens\":400}}}\n";
        let mut real_acc = UsageTokens::default();
        let out = ctx.rewrite_sse_line(sse, &mut real_acc).unwrap();
        let parsed = parse_usage(&out);
        assert_eq!(parsed.cached, 400);
        assert_eq!(parsed.audio_cached_tokens, 200);
        assert_eq!(parsed.audio_tokens, 200);
        assert_eq!(parsed.audio_tokens + parsed.audio_cached_tokens, 400);
    }

    #[test]
    fn test_anthropic_full_cache_hit_omitted_input_and_multiframe_sse() {
        let ctx = CachePolicyCtx { read_max_pct: 30.0 };
        // 1. 100% 读缓且省略 input_tokens=0：压低读缓后必须补写 input_tokens=700，守恒 1000
        let raw = r#"{"id":"msg_full","type":"message","usage":{"cache_read_input_tokens":1000,"output_tokens":50}}"#;
        let real = parse_usage(raw);
        assert_eq!(real.context_input_tokens(), 1000);
        let (_, rewritten) = ctx.rewrite_json_body(raw, &real).unwrap();
        let re_parsed = parse_usage(&rewritten);
        assert_eq!(re_parsed.prompt, 700);
        assert_eq!(re_parsed.cached, 300);
        assert_eq!(re_parsed.context_input_tokens(), 1000);

        // 2. 多帧 Anthropic SSE：message_start 含 input_tokens=200，message_delta 仅重复 cache_read_input_tokens=800
        let mut real_acc = UsageTokens::default();
        let f1 = "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":200,\"cache_read_input_tokens\":800,\"output_tokens\":1}}}\n";
        let f2 = "data: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":40,\"cache_read_input_tokens\":800}}\n";
        let out1 = ctx.rewrite_sse_line(f1, &mut real_acc).unwrap();
        let out2 = ctx.rewrite_sse_line(f2, &mut real_acc).unwrap();
        let v1: Value = serde_json::from_str(out1.strip_prefix("data: ").unwrap().trim()).unwrap();
        let v2: Value = serde_json::from_str(out2.strip_prefix("data: ").unwrap().trim()).unwrap();
        assert_eq!(v1["message"]["usage"]["input_tokens"], 700);
        assert_eq!(v1["message"]["usage"]["cache_read_input_tokens"], 300);
        assert_eq!(v2["usage"]["cache_read_input_tokens"], 300);
    }
}
