/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 级联增强编排中枢（S1 规格门禁与底座准备 + S2 提交/轮询/退避熔断 + 像素计费 + 对外视图脱敏）。

#[cfg(feature = "commercial_plugins")]
#[path = "../cascade_billing.rs"]
pub(crate) mod billing;

mod backoff;
mod format;
mod s1;
mod stage2;
mod usage;
#[cfg(test)]
mod tests;

pub(crate) use backoff::{
    cascade_is_s2_backoff_waiting, cascade_maybe_resubmit_s2, cascade_s2_backoff_target,
    cascade_s2_fail_or_backoff, S2ErrKind, S2_MANUAL_RESUBMIT_COOLDOWN_SECS,
};
pub(crate) use format::{
    cascade_format_completed_resp, cascade_s2_client_processing, cascade_sanitize_for_user,
};
pub(crate) use s1::{
    cascade_check_resolution, cascade_check_video_quality_fps,
    collect_s1_ref_video_urls, prepare_s1, probe_s1_input_duration, CascadeS1PrepareCtx,
};
#[cfg_attr(not(feature = "plugin_volcengine_enhance"), allow(unused_imports))]
pub(crate) use s1::resolve_cascade_res_limit;
#[cfg(feature = "commercial_plugins")]
pub(crate) use stage2::CascadePollTarget;
pub(crate) use stage2::{
    cascade_on_s2_succeeded, cascade_persist_s2_fail, cascade_prepare_poll, cascade_s2_poll,
    cascade_scrub_and_update_log_tag, cascade_stage2_submit, CascadePollPlan, CascadeS2PollErr,
    CascadeS2PollOk, CascadeS2SubmitCtx,
};
pub(crate) use usage::cascade_apply_s1_res_mul;

#[cfg(test)]
pub(crate) use format::cascade_scrub_plugin_tag_for_user;
pub(crate) use s1::cascade_resolve_base;
#[cfg(feature = "commercial_plugins")]
pub(crate) use s1::{merchant_cascade_pricing_from_tag, restore_merchant_cascade_pricing};
#[cfg(all(test, feature = "commercial_plugins"))]
use s1::merchant_cascade_pricing_at_submission;
#[cfg(feature = "commercial_plugins")]
pub(crate) use usage::merchant_cascade_usage_scale_valid;
#[cfg(feature = "commercial_plugins")]
use usage::is_merchant_cascade;
use crate::relay::forward;
use super::proxy;
use crate::relay::response_formatter;

#[inline]
pub(super) fn tag_is_tencent(v: &serde_json::Value) -> bool {
    cascade_json_ptr_in(v, "/cascade/engine", true).is_some_and(|s| s == "tencent")
}

#[inline]
pub(super) fn parse_tag_json(plugin_tag: &str) -> Option<serde_json::Value> {
    serde_json::from_str::<serde_json::Value>(plugin_tag).ok()
}

pub(super) fn cascade_json_ptr_in(v: &serde_json::Value, pointer: &str, lower: bool) -> Option<String> {
    v.pointer(pointer)?
        .as_str()
        .map(|s| {
            let t = s.trim();
            if lower { t.to_ascii_lowercase() } else { t.to_string() }
        })
        .filter(|s| !s.is_empty())
}

#[inline]
pub(crate) fn cascade_json_str(json: &str, pointer: &str) -> Option<String> {
    parse_tag_json(json).and_then(|v| cascade_json_ptr_in(&v, pointer, true))
}

pub(super) fn cascade_json_root_str<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty())
}

pub(crate) fn cascade_is_skip_s2(plugin_tag: &str) -> bool {
    plugin_tag.contains("\"skip_s2\"")
        && parse_tag_json(plugin_tag)
            .and_then(|v| v.pointer("/cascade/skip_s2")?.as_bool())
            .unwrap_or(false)
}

pub(super) fn s2_first_video_url(s2: &serde_json::Value) -> Option<String> {
    response_formatter::find_urls(s2).into_iter().next().filter(|s| !s.is_empty())
}

/// 写入 `cascade.s1_task_id`（仅内部）。对外任务号沿用 POST 受理时的系统号。
pub(crate) fn cascade_remember_s1(plugin_tag: &mut Option<String>, upstream_s1_id: &str) {
    let upstream_s1_id = upstream_s1_id.trim();
    if upstream_s1_id.is_empty() {
        return;
    }
    let mut v = plugin_tag.as_deref().and_then(parse_tag_json).unwrap_or_else(|| serde_json::json!({}));
    let Some(obj) = v.as_object_mut() else { return };
    if let Some(c) = obj.entry("cascade").or_insert_with(|| serde_json::json!({})).as_object_mut() {
        c.insert("s1_task_id".into(), serde_json::json!(upstream_s1_id));
        *plugin_tag = Some(v.to_string());
    }
}

/// 级联落库：stage1 + stage2 原始串直接拼进 combined，不经 Value 重排
pub(crate) fn cascade_combine_stages(s1_raw: &str, s2_raw: &str) -> String {
    let s1 = if s1_raw.trim().is_empty() { "{}" } else { s1_raw };
    let s2 = if serde_json::from_str::<serde::de::IgnoredAny>(s2_raw).is_ok() {
        std::borrow::Cow::Borrowed(s2_raw)
    } else {
        std::borrow::Cow::Owned(serde_json::json!(s2_raw).to_string())
    };
    format!(r#"{{"stage1":{s1},"stage2":{s2}}}"#)
}

/// S2 时从 response_content 取 stage1 原文（无 stage1 或空对象则整包即扁平 S1）
pub(crate) fn cascade_s1_raw_from_log(content: &str) -> &str {
    if content.is_empty() {
        return "{}";
    }
    match response_formatter::json_root_raw_value(content, "stage1") {
        Some(s1) if s1.trim_start().starts_with('{') && s1.contains('"') => s1,
        _ => content,
    }
}

/// plugin_tag 含 cascade（S1 扁平体时靠此识别）
#[inline]
pub(crate) fn cascade_plugin_tag_present(plugin_tag: &str) -> bool {
    plugin_tag.contains("\"cascade\"")
        && parse_tag_json(plugin_tag).is_some_and(|v| v.get("cascade").is_some())
}

/// 从级联 stage2 节点提取失败文案（字符串 / 错误体 / 兜底）
pub(crate) fn cascade_stage2_err_text(stage2: &serde_json::Value, fallback: &str) -> String {
    let raw = stage2
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| response_formatter::extract_error_message_from_value(stage2).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| fallback.to_string());
    proxy::sanitize_error_message(&raw)
}

/// 进程内互斥：占位成功则持有，Drop 时自动 remove（S2 提交 / 终态收敛结算共用）
pub(crate) struct CascadeS2InflightGuard<'a> {
    map: &'a dashmap::DashMap<i64, ()>,
    id: i64,
}

impl<'a> CascadeS2InflightGuard<'a> {
    pub(crate) fn try_acquire(map: &'a dashmap::DashMap<i64, ()>, id: i64) -> Option<Self> {
        if map.insert(id, ()).is_some() {
            return None;
        }
        Some(Self { map, id })
    }
}

impl Drop for CascadeS2InflightGuard<'_> {
    fn drop(&mut self) {
        self.map.remove(&self.id);
    }
}

pub(crate) fn cascade_stage2_failure(stage2: &serde_json::Value) -> (String, u16) {
    let status = match stage2 {
        serde_json::Value::String(s) if !s.trim().is_empty() => proxy::infer_error_status_code_from_str(s),
        serde_json::Value::Object(m) if !m.is_empty() => proxy::infer_error_status_code(stage2),
        serde_json::Value::Array(a) if !a.is_empty() => proxy::infer_error_status_code(stage2),
        _ => 500,
    };
    (cascade_stage2_err_text(stage2, "S2 无任务 ID"), status)
}

fn cascade_s2_ready(plugin_tag: &str) -> Option<(String, String)> {
    let v = serde_json::from_str::<serde_json::Value>(plugin_tag).ok()?;
    let (s1, s2) = s2_ready_bodies(&v)?;
    Some((s1.to_owned(), s2.to_owned()))
}

fn s2_ready_bodies(tag: &serde_json::Value) -> Option<(&str, &str)> {
    let ready = tag.pointer("/cascade/s2_ready")?;
    Some((ready.get("s1")?.as_str()?, ready.get("s2")?.as_str()?))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_s2_binding(post_response: &str, s1_source: &str, s2_task_id: &str) -> Option<serde_json::Value> {
    use sha2::{Digest, Sha256};
    let post: serde_json::Value = serde_json::from_str(post_response).ok()?;
    if s2_task_id.is_empty() || response_formatter::find_id(post.get("stage2")?) != s2_task_id { return None; }
    Some(serde_json::json!({"version": 1, "task_id": s2_task_id,
        "post_hash": hex::encode(Sha256::digest(post_response.as_bytes())),
        "s1_hash": hex::encode(Sha256::digest(s1_source.as_bytes()))}))
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_s2_binding_matches(tag: &serde_json::Value, post_response: &str, s1_source: &str) -> bool {
    let Some(binding) = tag.pointer("/cascade/s2_ready/binding") else { return false; };
    let Some(task_id) = binding.get("task_id").and_then(serde_json::Value::as_str) else { return false; };
    merchant_s2_binding(post_response, s1_source, task_id).as_ref() == Some(binding)
}

#[cfg(feature = "commercial_plugins")]
fn merchant_ready_usage_mac(
    key: &str, identity: &billing::CascadeCostIdentity<'_>, billing_features: &str,
    ready: &serde_json::Value,
) -> Option<hmac::Hmac<sha2::Sha256>> {
    use hmac::Mac;
    if key.is_empty() { return None; }
    let mut mac = hmac::Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).ok()?;
    mac.update(b"tokensbyte:cascade-ready-usage:v1");
    mac.update(&identity.log_id.to_be_bytes());
    mac.update(&identity.merchant_id.to_be_bytes());
    let binding = ready.get("binding")?.to_string();
    for field in [identity.user_id, identity.gateway_task_id, billing_features, binding.as_str(),
        ready.get("s1")?.as_str()?, ready.get("s2")?.as_str()?]
    {
        mac.update(&(field.len() as u64).to_be_bytes());
        mac.update(field.as_bytes());
    }
    Some(mac)
}

#[cfg(feature = "commercial_plugins")]
fn merchant_ready_usage_seal(
    key: &str, identity: &billing::CascadeCostIdentity<'_>, billing_features: &str,
    ready: &mut serde_json::Value,
) -> Option<()> {
    use hmac::Mac;
    let authenticated = merchant_ready_usage_mac(key, identity, billing_features, ready)?.finalize().into_bytes();
    ready["usage_mac"] = serde_json::json!(hex::encode(authenticated));
    Some(())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_s1_observed(plugin_tag: &str) -> bool {
    match serde_json::from_str::<serde_json::Value>(plugin_tag) {
        Ok(tag) => tag.pointer("/cascade/mc_s1_observed").is_some(),
        Err(_) => plugin_tag.contains("\"mc_s1_observed\""),
    }
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_cascade_refund_requires_review(plugin_tag: &str, status_code: i64) -> bool {
    if merchant_s1_observed(plugin_tag) { return true; }
    if status_code == 0 { return false; }
    match serde_json::from_str::<serde_json::Value>(plugin_tag) {
        Ok(tag) => tag.get("cascade").is_some(),
        Err(_) => plugin_tag.contains("\"cascade\""),
    }
}

/// Select the sealed local-completion branch; the S2 success handler verifies
/// the MAC and the settlement transaction rechecks the media bindings.
#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_sealed_s2_ready_task(plugin_tag: &str, post_response: &str, source_response: &str) -> Option<String> {
    let tag: serde_json::Value = serde_json::from_str(plugin_tag).ok()?;
    if cascade_is_skip_s2(plugin_tag) || tag.pointer("/cascade/s2_postprocessing").is_some()
        || !merchant_s2_binding_matches(&tag, post_response, cascade_s1_raw_from_log(source_response))
    { return None; }
    let (_, s2) = s2_ready_bodies(&tag)?;
    if !merchant_s2_body_deliverable(s2) { return None; }
    let ready = tag.pointer("/cascade/s2_ready")?;
    ready.get("usage_mac")?.as_str().filter(|mac| !mac.is_empty())?;
    Some(ready.pointer("/binding/task_id")?.as_str()?.to_string())
}

#[cfg(feature = "commercial_plugins")]
pub(crate) fn merchant_s2_ready_requires_review(merchant_id: i64, plugin_tag: &str, post_response: &str, source_response: &str) -> bool {
    if merchant_id <= 0 { return false; }
    let Ok(tag) = serde_json::from_str::<serde_json::Value>(plugin_tag) else { return false; };
    tag.pointer("/cascade/s2_ready").is_some()
        && (s2_ready_bodies(&tag).is_none_or(|(_, s2)| !merchant_s2_body_deliverable(s2))
            || !merchant_s2_binding_matches(&tag, post_response, cascade_s1_raw_from_log(source_response)))
}

#[cfg(any(feature = "commercial_plugins", feature = "plugin_volcengine_enhance"))]
pub(crate) fn merchant_s2_video_url(s2: &serde_json::Value) -> Option<String> {
    s2_first_video_url(s2).filter(|url| merchant_s2_url_deliverable(url))
}

#[cfg(any(feature = "commercial_plugins", feature = "plugin_volcengine_enhance", feature = "plugin_tencent_enhance"))]
pub(crate) fn merchant_s2_url_deliverable(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|parsed| matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some())
}

#[cfg(feature = "commercial_plugins")]
fn merchant_s2_body_deliverable(s2: &str) -> bool {
    serde_json::from_str(s2).ok().and_then(|value| merchant_s2_video_url(&value)).is_some()
}
