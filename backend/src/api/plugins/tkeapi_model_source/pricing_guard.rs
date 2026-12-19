/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 汇率解析、成本/毛利与有效底价计算、上游涨价膨胀检测及同步后防亏护栏对账。

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use chrono::{Datelike, Offset, TimeZone, Utc};
use serde_json::{json, Value};

use super::billing_sync::{
    cleanup_unused_source_billing_rules, resolve_expected_source_billing_pid, scale_billing_price,
    sync_source_owned_billing_rule_from_upstream, OwnedBillingSyncOutcome,
};
use super::managed::{sync_managed_channel_with_row, sync_model_alias_for_local_model};
use super::remote_token::{allowed_models_match, parse_allowed_models};
use super::types::{
    SourceCurrencyContext, TkeapiModelSourceRow, AUTO_RAISE_BOTH_INHERIT, AUTO_RAISE_BOTH_OFF,
    AUTO_RAISE_BOTH_ON, BINDING_AUTO_SYNC_FOLLOW_SOURCE, BINDING_AUTO_SYNC_OFF, CURRENCY_MODE_AUTO,
    CURRENCY_MODE_MANUAL, MARKUP_ADD, MARKUP_FIXED, MARKUP_MUL, MARKUP_SYNC,
    PRICE_GUARD_AUTO_PAUSE, PRICE_GUARD_AUTO_RAISE, PRICE_GUARD_AUTO_RAISE_BOTH, PRICE_GUARD_WARN,
};
use crate::error::AppResult;
use crate::time_system::DbTs;
use crate::AppState;

/// 计算编辑已有绑定或调整折扣后的下一激活态：
/// - 若原本因成本倒挂被自动暂停且本次调价后不再倒挂，自动恢复激活；
/// - 手动软下架的绑定（`prev_cost_inverted == 0 && prev_active == 0`）保持暂停，不被意外重新上线。
#[inline]
pub(crate) fn resolve_next_binding_active_on_edit(
    prev_active: i64,
    prev_cost_inverted: i64,
    next_cost_inverted: i64,
) -> i64 {
    if prev_cost_inverted == 1 && next_cost_inverted == 0 {
        1
    } else {
        prev_active
    }
}

pub fn normalize_price_guard_mode(raw: Option<&str>) -> String {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some(PRICE_GUARD_AUTO_RAISE) => PRICE_GUARD_AUTO_RAISE.to_string(),
        Some(PRICE_GUARD_AUTO_RAISE_BOTH) => PRICE_GUARD_AUTO_RAISE_BOTH.to_string(),
        Some(PRICE_GUARD_AUTO_PAUSE) => PRICE_GUARD_AUTO_PAUSE.to_string(),
        _ => PRICE_GUARD_WARN.to_string(),
    }
}

/// 单模型最终生效的防亏护栏模式（单一事实来源 SSOT）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectivePriceGuard {
    Warn,
    AutoRaiseFloor,
    AutoRaiseBoth,
    AutoPause,
}

/// 是否为「价格同步(`sync`)」定价模式（1:1 实时跟随源站拿货成本双向自动同步）。
#[inline]
pub fn is_price_sync_mode(markup_mode: &str) -> bool {
    markup_mode == MARKUP_SYNC
}

/// 仅「加点(`add`)」和「系数(`mul`)」公式定价支持单独开关「自动提底价和销售价」（「价格同步」已始终自动同步）。
#[inline]
pub fn supports_auto_raise_both(markup_mode: &str) -> bool {
    matches!(markup_mode, MARKUP_ADD | MARKUP_MUL)
}

/// 规范化单模型「自动提底价和销售价」覆写模式：
/// 非加点/系数策略统一归零为 `0`（跟随上游源），避免在原价/手动模型上残留无效覆写态。
#[inline]
pub fn normalize_auto_raise_both_mode(raw: i64, markup_mode: &str) -> i64 {
    if !supports_auto_raise_both(markup_mode) {
        return AUTO_RAISE_BOTH_INHERIT;
    }
    match raw {
        AUTO_RAISE_BOTH_ON => AUTO_RAISE_BOTH_ON,
        AUTO_RAISE_BOTH_OFF => AUTO_RAISE_BOTH_OFF,
        _ => AUTO_RAISE_BOTH_INHERIT,
    }
}

/// 判定单模型是否实际生效「自动提底价和销售价」（驱动后端自动提价与列表标签展示的 SSOT）：
/// 仅当定价策略为 `add` / `mul` 时支持；优先级：单模型强制开启(`1`) > 单模型强制关闭(`2`) > 跟随上游源(`0`)。
#[inline]
pub fn is_auto_raise_both_effective(
    source_guard_mode: &str,
    markup_mode: &str,
    auto_raise_both_mode: i64,
) -> bool {
    if !supports_auto_raise_both(markup_mode) {
        return false;
    }
    match auto_raise_both_mode {
        AUTO_RAISE_BOTH_ON => true,
        AUTO_RAISE_BOTH_OFF => false,
        _ => source_guard_mode == PRICE_GUARD_AUTO_RAISE_BOTH,
    }
}

/// 解析单模型最终生效的防亏护栏策略：
/// - `markup_mode == "sync"`（价格同步） -> `AutoRaiseBoth`（无条件双向 1:1 同步源站成本，不受源级仅预警/自动暂停影响）；
/// - `is_auto_raise_both_effective == true` -> `AutoRaiseBoth`（按公式同步提底价和销售价）；
/// - 上游源为 `auto_raise_both` 但单模型显式关闭(`2`) -> `Warn`（不自动改底价与销售价，倒挂仅预警）；
/// - 上游源为 `auto_raise_both` 但模型为原价/手动(`fixed`) -> `AutoRaiseFloor`（不支持公式提销售价，倒挂按成本保本提底价防亏）；
/// - 其余场景遵循上游源护栏（`warn` / `auto_raise` / `auto_pause`）。
#[inline]
pub fn resolve_effective_price_guard(
    source_guard_mode: &str,
    markup_mode: &str,
    auto_raise_both_mode: i64,
) -> EffectivePriceGuard {
    if is_price_sync_mode(markup_mode)
        || is_auto_raise_both_effective(source_guard_mode, markup_mode, auto_raise_both_mode)
    {
        return EffectivePriceGuard::AutoRaiseBoth;
    }
    match source_guard_mode {
        PRICE_GUARD_AUTO_PAUSE => EffectivePriceGuard::AutoPause,
        PRICE_GUARD_AUTO_RAISE => EffectivePriceGuard::AutoRaiseFloor,
        PRICE_GUARD_AUTO_RAISE_BOTH => {
            if supports_auto_raise_both(markup_mode)
                && auto_raise_both_mode == AUTO_RAISE_BOTH_OFF
            {
                EffectivePriceGuard::Warn
            } else {
                EffectivePriceGuard::AutoRaiseFloor
            }
        }
        _ => EffectivePriceGuard::Warn,
    }
}

pub fn normalize_currency_rate_mode(raw: Option<&str>) -> String {
    match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some(CURRENCY_MODE_MANUAL) => CURRENCY_MODE_MANUAL.to_string(),
        _ => CURRENCY_MODE_AUTO.to_string(),
    }
}

/// 根据上游显式返回的符号与币种代码解析规范货币符号（优先显式符号，次按全站标准货币目录查找；未指定币种返回空串以便消费端按本站默认货币兜底）。
pub fn resolve_currency_symbol(explicit_symbol: &str, currency_code: &str) -> String {
    let explicit = explicit_symbol.trim();
    if !explicit.is_empty() {
        return explicit.to_string();
    }
    let code = currency_code.trim();
    if code.is_empty() {
        return String::new();
    }
    if let Some(meta) = crate::services::fx_rates::currency_meta(code) {
        return meta.symbol.to_string();
    }
    match code.to_ascii_uppercase().as_str() {
        "RMB" => "¥".to_string(),
        _ if code == "人民币" || code == "元" => "¥".to_string(),
        _ if code == "美元" || code == "$" => "$".to_string(),
        _ => String::new(),
    }
}

/// 规整跨币种汇率正数：常规汇率保留 4 位小数；极小正汇率（如 KRW/VND→USD < 0.01）保留 6~8 位有效小数，防止四舍五入归零后误回落为 1.0。
pub fn sanitize_fx_rate(raw: f64, fallback: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return fallback;
    }
    let scale = if raw >= 0.01 {
        10_000.0
    } else if raw >= 0.0001 {
        1_000_000.0
    } else {
        100_000_000.0
    };
    let rounded = (raw * scale).round() / scale;
    if rounded.is_finite() && rounded > 0.0 {
        rounded
    } else {
        raw
    }
}

/// 纯同步版「上游币种 → 本站币种」汇率上下文解析（SSOT：供插件视图、受管渠道同步与 `list_channel_configs` 共同复用）：
/// - 币种相同（或上游未返回币种）时恒为 1.0，无需任何手工汇率；
/// - 跨币种时自动读取管理后台「支付设置」的汇率配置与实时快照（优先 `effective_rate` 倒数，次选原始 `cross_rate`）；
/// - `currency_rate_mode == "auto"` 自动采用实时汇率；`"manual"` 采用管理员手动填写的 `manual_rate`。
pub fn resolve_currency_context_with_loaded(
    site_cfg: &crate::models::CurrencySettings,
    snap: Option<&crate::services::fx_rates::FxSnapshot>,
    remote_currency_raw: &str,
    mode_raw: &str,
    manual_rate: f64,
    now: i64,
) -> SourceCurrencyContext {
    let site_code = site_cfg.default_currency.trim().to_ascii_uppercase();
    let site_symbol = resolve_currency_symbol(&site_cfg.currency_symbol, &site_code);
    let remote_code = remote_currency_raw.trim().to_ascii_uppercase();
    let mode = normalize_currency_rate_mode(Some(mode_raw));

    let currency_same =
        remote_code.is_empty() || site_code.is_empty() || remote_code == site_code;
    if currency_same {
        return SourceCurrencyContext {
            site_currency: site_code,
            site_currency_symbol: site_symbol,
            remote_currency: remote_code,
            currency_same: true,
            currency_rate_mode: mode,
            fx_live_rate: Some(1.0),
            effective_currency_rate: 1.0,
        };
    }

    // effective_rate 口径为「1 本站货币 = r 上游货币」，取倒数得「1 上游货币 = (1/r) 本站货币」
    let fx_live_rate = crate::services::fx_rates::effective_rate(
        &site_cfg.fx,
        snap,
        &site_code,
        &remote_code,
        now,
    )
    .and_then(|er| (er.rate.is_finite() && er.rate > 0.0).then_some(1.0 / er.rate))
    .or_else(|| snap.and_then(|s| s.cross_rate(&remote_code, &site_code)))
    .map(|v| sanitize_fx_rate(v, 1.0));

    let effective_currency_rate = if mode == CURRENCY_MODE_MANUAL {
        sanitize_fx_rate(manual_rate, fx_live_rate.unwrap_or(1.0))
    } else {
        fx_live_rate.unwrap_or_else(|| sanitize_fx_rate(manual_rate, 1.0))
    };

    SourceCurrencyContext {
        site_currency: site_code,
        site_currency_symbol: site_symbol,
        remote_currency: remote_code,
        currency_same: false,
        currency_rate_mode: mode,
        fx_live_rate,
        effective_currency_rate,
    }
}

/// 统一按「上游币种 → 本站币种」解析汇率上下文（单一事实来源）：
pub async fn resolve_currency_context_for_pair(
    state: &AppState,
    remote_currency_raw: &str,
    mode_raw: &str,
    manual_rate: f64,
) -> SourceCurrencyContext {
    let site_cfg = crate::api::settings::get_currency_settings(state).await;
    let site_code = site_cfg.default_currency.trim().to_ascii_uppercase();
    let remote_code = remote_currency_raw.trim().to_ascii_uppercase();
    let snap = if !remote_code.is_empty() && !site_code.is_empty() && remote_code != site_code {
        crate::services::fx_rates::load_snapshot(state).await
    } else {
        None
    };
    resolve_currency_context_with_loaded(
        &site_cfg,
        snap.as_ref(),
        remote_currency_raw,
        mode_raw,
        manual_rate,
        Utc::now().timestamp(),
    )
}

pub async fn resolve_source_currency_context(
    state: &AppState,
    row: &TkeapiModelSourceRow,
) -> SourceCurrencyContext {
    resolve_currency_context_for_pair(
        state,
        &row.remote_currency,
        &row.currency_rate_mode,
        row.currency_rate,
    )
    .await
}

pub fn normalize_markup_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        MARKUP_SYNC => MARKUP_SYNC.to_string(),
        MARKUP_ADD => MARKUP_ADD.to_string(),
        MARKUP_MUL => MARKUP_MUL.to_string(),
        _ => MARKUP_FIXED.to_string(),
    }
}

pub fn sanitize_positive_f64(raw: f64, fallback: f64) -> f64 {
    if raw.is_finite() && raw > 0.0 {
        (raw * 10_000.0).round() / 10_000.0
    } else {
        fallback
    }
}

pub fn clamp_auto_sync_interval(raw: i64) -> i64 {
    if raw <= 0 {
        0
    } else {
        raw.clamp(1, 1_440)
    }
}

/// 规范化单模型定时价格同步策略：`-1` = 跟随源站；`0` = 此模型例外关闭自动同步；`> 0` = 单模型独立周期（1..=1440 分钟）。
#[inline]
pub fn normalize_binding_auto_sync_minutes(raw: i64) -> i64 {
    if raw < 0 {
        BINDING_AUTO_SYNC_FOLLOW_SOURCE
    } else if raw == 0 {
        BINDING_AUTO_SYNC_OFF
    } else {
        raw.clamp(1, 1_440)
    }
}

/// 解析单模型最终生效的定时同步周期（分钟）：`0` 表示此模型关闭自动同步（含单模型例外关闭或源站关闭且模型跟随源站）。
#[inline]
pub fn resolve_binding_effective_sync_minutes(
    binding_auto_sync_minutes: i64,
    source_auto_sync_minutes: i64,
) -> i64 {
    match normalize_binding_auto_sync_minutes(binding_auto_sync_minutes) {
        BINDING_AUTO_SYNC_OFF => 0,
        m if m > 0 => m,
        _ => clamp_auto_sync_interval(source_auto_sync_minutes),
    }
}

/// 判定后台定时巡检唤醒时某单模型绑定是否已到达自动价格同步窗口（预留 20 秒裕度避免同周期先后落库产生漏拍）。
#[inline]
pub fn is_binding_auto_sync_due(
    binding_auto_sync_minutes: i64,
    source_auto_sync_minutes: i64,
    last_price_synced_at: Option<chrono::DateTime<Utc>>,
    now: chrono::DateTime<Utc>,
) -> bool {
    let eff_min = resolve_binding_effective_sync_minutes(
        binding_auto_sync_minutes,
        source_auto_sync_minutes,
    );
    if eff_min <= 0 {
        return false;
    }
    match last_price_synced_at {
        None => true,
        Some(last) => {
            now.signed_duration_since(last).num_seconds()
                >= eff_min.saturating_mul(60).saturating_sub(20)
        }
    }
}

/// 判定上游源是否必须保持后台定时巡检开启：
/// 开启「全源自动价格同步」或任一自动防亏护栏（自动提底价 / 自动提底价和销售价 / 自动暂停）时必须开启定时巡检。
#[inline]
pub fn requires_auto_sync_patrol(auto_price_sync: i64, price_guard_mode: &str) -> bool {
    auto_price_sync == 1 || normalize_price_guard_mode(Some(price_guard_mode)) != PRICE_GUARD_WARN
}

/// 规范化上游源最终落库的后台定时巡检频率（分钟）：
/// 当必须开启定时巡检而请求传入 `<= 0`（关闭）时，自动保底为 `60` 分钟，杜绝“开启自动同步/自动护栏却关闭巡检”的配置冲突。
#[inline]
pub fn resolve_effective_auto_sync_interval(
    raw_minutes: i64,
    auto_price_sync: i64,
    price_guard_mode: &str,
) -> i64 {
    let clamped = clamp_auto_sync_interval(raw_minutes);
    if clamped == 0 && requires_auto_sync_patrol(auto_price_sync, price_guard_mode) {
        60
    } else {
        clamped
    }
}

/// 根据上游生效折扣与汇率换算为本站口径的拿货倍率（四舍五入保留 4 位小数）。
#[inline]
pub fn compute_local_cost_rate(remote_effective_discount: f64, currency_rate: f64) -> f64 {
    let disc = if remote_effective_discount.is_finite() && remote_effective_discount >= 0.0 {
        remote_effective_discount
    } else {
        1.0
    };
    let fx = sanitize_fx_rate(currency_rate, 1.0);
    ((disc * fx) * 10_000.0).round() / 10_000.0
}

#[derive(Clone, sqlx::FromRow)]
pub(crate) struct LocalPricingRow {
    pub(crate) site_discount: f64,
    pub(crate) site_discount_enabled: i64,
    pub(crate) global_discount: f64,
    pub(crate) global_discount_enabled: i64,
    pub(crate) discount_schedule: String,
    pub(crate) voucher_site_discount: f64,
    pub(crate) voucher_site_discount_enabled: i64,
}

impl LocalPricingRow {
    /// 模型当前在 Relay 结算中真实生效的最低底价倍率（未开限价返回 `0.0`，已开则综合时段/限时与独立卡券限价取最小）。
    pub(crate) fn effective_floor(&self, current_dt: chrono::NaiveDateTime, weekday: chrono::Weekday) -> f64 {
        if self.site_discount_enabled != 1 {
            return 0.0;
        }
        let (mut floor, _) = crate::models::effective_model_discounts_at_datetime(
            self.site_discount,
            self.global_discount,
            1,
            self.global_discount_enabled,
            &self.discount_schedule,
            current_dt,
            weekday,
            None,
        );
        if self.voucher_site_discount_enabled == 1 && self.voucher_site_discount >= 0.0 {
            floor = floor.min(self.voucher_site_discount);
        }
        floor
    }
}

/// 根据加价规则计算保底建议售价倍率。
pub fn compute_guarded_discount(cost_rate: f64, markup_mode: &str, markup_value: f64) -> f64 {
    let c = sanitize_positive_f64(cost_rate, 1.0);
    let mv = if markup_value.is_finite() && markup_value >= 0.0 {
        markup_value
    } else {
        0.0
    };
    let computed = match markup_mode {
        MARKUP_ADD => c + mv,
        MARKUP_MUL if mv > 0.0 => c * mv,
        _ => c,
    };
    sanitize_positive_f64(computed.max(c), c)
}

/// 计算模型在中继实际结算中的「硬托底倍率」（与 `relay::proxy::clamp_discount_floor` / `clamp_voucher_discount_floor` 同源）：
/// - 未开启 `site_discount_enabled` 时中继不执行托底钳制，任何高阶等级/专属折扣及跨币种 >1x 场景都可击穿成本，故返回 `None`；
/// - 开启 `site_discount_enabled` 时至少托底 `site_discount`；若同时开启独立卡券限价 `voucher_site_discount_enabled`，
///   则卡券用户的真实下界为 `min(site_discount, voucher_site_discount)`。
pub fn compute_effective_floor_rate(
    site_discount_enabled: i64,
    site_discount: f64,
    voucher_site_discount_enabled: i64,
    voucher_site_discount: f64,
) -> Option<f64> {
    if site_discount_enabled != 1 || !site_discount.is_finite() || site_discount <= 0.0 {
        return None;
    }
    if voucher_site_discount_enabled == 1
        && voucher_site_discount.is_finite()
        && voucher_site_discount > 0.0
    {
        Some(site_discount.min(voucher_site_discount))
    } else {
        Some(site_discount)
    }
}

/// 判定给定硬托底倍率是否会被拿货成本倒挂击穿（无硬托底且成本 > 0 一律视为有倒挂风险）。
#[inline]
pub fn is_floor_inverted(floor: Option<f64>, local_cost: f64) -> bool {
    match floor {
        Some(f) => f < local_cost - 1e-6,
        None => local_cost > 1e-6,
    }
}

/// 对比上游最新基础单价与本站关联 `billing_rules` 基础单价，计算上涨膨胀系数（>= 1.0）。
/// 若上游某项计费单价 > 0 而本站对应单价为 0，返回 `None` 表示倍率无法覆盖的倒挂。
#[cfg(test)]
pub fn compute_upstream_base_rate_inflation(
    remote_model: &Value,
    local_rates: Option<(f64, f64, f64, f64)>,
) -> Option<f64> {
    let Some((l_prompt, l_comp, l_fixed, l_dur)) = local_rates else {
        return Some(1.0);
    };
    let snap = LocalBillingSnapshot {
        prompt_rate: l_prompt,
        completion_rate: l_comp,
        fixed_rate: l_fixed,
        duration_rate: l_dur,
        ..Default::default()
    };
    compute_upstream_billing_inflation(remote_model, Some(&snap))
}

#[derive(Debug, Clone, Default)]
pub(crate) struct LocalBillingSnapshot {
    pub(crate) billing_type: String,
    pub(crate) billing_rule: String,
    pub(crate) prompt_rate: f64,
    pub(crate) completion_rate: f64,
    pub(crate) cached_rate: f64,
    pub(crate) claude_cache_creation_rate: f64,
    pub(crate) claude_cache_read_rate: f64,
    pub(crate) fixed_rate: f64,
    pub(crate) duration_rate: f64,
    pub(crate) pricing_tiers: String,
    pub(crate) extended_config: String,
}

impl LocalBillingSnapshot {
    /// 与中继 `relay::pricing::billing_rule_has_cache_read` 同源判定是否含显式配置（> 0）的缓存读取计费项。
    pub(crate) fn has_cache_read(&self) -> bool {
        crate::relay::pricing::billing_rule_has_cache_read_fields(
            &self.billing_type,
            &self.billing_rule,
            self.cached_rate,
            self.claude_cache_read_rate,
            &self.pricing_tiers,
            &self.extended_config,
        )
    }
}

fn parse_json_str(raw: &str) -> Option<Value> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "{}" || trimmed == "[]" || trimmed == "null" {
        return None;
    }
    serde_json::from_str::<Value>(trimmed).ok()
}

fn parse_json_value_or_str(raw: Option<&Value>) -> Option<Value> {
    match raw {
        Some(Value::String(s)) => parse_json_str(s),
        Some(v) if !v.is_null() => Some(v.clone()),
        _ => None,
    }
}

#[inline]
fn compare_rate_pair(remote: f64, local: f64, max_ratio: &mut f64) -> bool {
    if !remote.is_finite() || remote <= 1e-12 {
        return true;
    }
    if !local.is_finite() || local <= 1e-12 {
        return false;
    }
    let ratio = remote / local;
    if ratio > *max_ratio {
        *max_ratio = ratio;
    }
    true
}

fn lookup_object_ci<'a>(obj: &'a Value, key: &str) -> Option<&'a Value> {
    let map = obj.as_object()?;
    map.get(key).or_else(|| {
        map.iter()
            .find(|(lk, _)| lk.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    })
}

fn compare_price_tree(
    remote: &Value,
    local: Option<&Value>,
    r_disabled: &HashSet<String>,
    l_disabled: &HashSet<String>,
    is_root: bool,
    fx: f64,
    max_ratio: &mut f64,
) -> bool {
    match remote {
        Value::Number(_) => {
            let r = scale_billing_price(remote.as_f64().unwrap_or(0.0), fx);
            let l = local.and_then(Value::as_f64).unwrap_or(0.0);
            compare_rate_pair(r, l, max_ratio)
        }
        Value::Object(map) => {
            for (k, rv) in map {
                let k_low = k.to_ascii_lowercase();
                if (is_root && r_disabled.contains(&k_low))
                    || k.contains("discount")
                    || k.contains("multiplier")
                {
                    continue;
                }
                let lv = if is_root && l_disabled.contains(&k_low) {
                    None
                } else {
                    local.and_then(|v| lookup_object_ci(v, k))
                };
                if !compare_price_tree(rv, lv, r_disabled, l_disabled, false, fx, max_ratio) {
                    return false;
                }
            }
            true
        }
        _ => true,
    }
}

fn format_tier_key_number(n: &serde_json::Number) -> String {
    if let Some(f) = n.as_f64() {
        if f.is_finite() {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                return format!("{}", f as i64);
            }
            return f.to_string();
        }
    }
    n.to_string()
}

fn tier_identity_key(v: &Value, idx: usize) -> String {
    let mut parts = Vec::new();
    for k in [
        "resolution",
        "fps_range",
        "size",
        "max_prompt_tokens",
        "max_completion_tokens",
        "max_pixels_wan",
    ] {
        if let Some(val) = v.get(k) {
            let s = match val {
                Value::String(st) => st.trim().to_ascii_lowercase(),
                Value::Number(n) => format_tier_key_number(n),
                _ => String::new(),
            };
            if !s.is_empty() {
                parts.push(format!("{k}={s}"));
            }
        }
    }
    if parts.is_empty() {
        format!("#{idx}")
    } else {
        parts.join("|")
    }
}

#[inline]
fn is_tier_price_key(k: &str) -> bool {
    k == "rate" || k.ends_with("_rate") || k.starts_with("rate_")
}

#[inline]
fn ext_pos_f64(ext: Option<&Value>, key: &str, default: f64) -> f64 {
    ext.and_then(|v| v.get(key))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(default)
}

#[inline]
fn ext_nonneg_f64(ext: Option<&Value>, key: &str, default: f64) -> f64 {
    ext.and_then(|v| v.get(key))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(default)
}

#[inline]
fn ext_unit_discount(ext: Option<&Value>, key: &str) -> f64 {
    ext.and_then(|v| v.get(key))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0 && *v < 1.0)
        .unwrap_or(1.0)
}

fn resolve_size_tier_quality_rate(tier: Option<&Value>, quality_key: &str) -> f64 {
    let Some(t) = tier else {
        return 0.0;
    };
    let qp = t
        .get("quality_pricing")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let base = t
        .get("rate")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(0.0);
    if !qp {
        return base;
    }
    if let Some(q) = t
        .get(quality_key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0)
    {
        return q;
    }
    if base > 0.0 {
        return base;
    }
    ["rate_high", "rate_medium", "rate_low"]
        .into_iter()
        .filter_map(|k| t.get(k).and_then(Value::as_f64))
        .filter(|v| v.is_finite() && *v > 0.0)
        .fold(0.0_f64, f64::max)
}

fn collect_time_multiplier_checkpoints(ext: &Value, out: &mut Vec<u32>) {
    if let Some(arr) = ext.get("time_multipliers").and_then(Value::as_array) {
        for item in arr {
            for key in ["start", "end"] {
                if let Some(s) = item.get(key).and_then(Value::as_str) {
                    if let Some(m) = parse_hhmm_minutes(s) {
                        if (0..1440).contains(&m) {
                            out.push(m as u32);
                        }
                    }
                }
            }
        }
    }
}

/// 精确核验 `extended_config.time_multipliers`（仅在任一侧显式 `enable_time_multipliers: true` 时生效）：
/// 先将上游窗口平移至本站时区，再枚举全周全部半开边界点计算 `max(remote_mult / local_mult)`，
/// 对已镜像跨时区平移规则零误报，对上游新增高峰加价或取消谷时折扣 100% 检出。
fn compute_time_multiplier_inflation(
    r_ext_val: Option<&Value>,
    l_ext_val: Option<&Value>,
    local_ext_raw: &str,
    remote_tz: &str,
    local_tz: Option<&str>,
) -> Option<f64> {
    let r_en = r_ext_val
        .and_then(|v| v.get("enable_time_multipliers"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let l_en = l_ext_val
        .and_then(|v| v.get("enable_time_multipliers"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !r_en && !l_en {
        return Some(1.0);
    }
    let r_raw_shifted = match (r_ext_val, local_tz) {
        (Some(rv), Some(ltz)) if r_en => {
            shift_billing_extended_config_timezone(&rv.to_string(), remote_tz, ltz)
        }
        (Some(rv), None) if r_en => rv.to_string(),
        _ => String::new(),
    };
    let r_shifted_val = (!r_raw_shifted.is_empty())
        .then(|| serde_json::from_str::<Value>(&r_raw_shifted).ok())
        .flatten();
    let mut mins = vec![0_u32];
    if let Some(ref rv) = r_shifted_val {
        collect_time_multiplier_checkpoints(rv, &mut mins);
    }
    if let Some(lv) = l_ext_val {
        if l_en {
            collect_time_multiplier_checkpoints(lv, &mut mins);
        }
    }
    mins.sort_unstable();
    mins.dedup();

    let r_cfg = r_en
        .then(|| crate::models::parse_enabled_time_multiplier_config(&r_raw_shifted))
        .flatten();
    let l_cfg = l_en
        .then(|| crate::models::parse_enabled_time_multiplier_config(local_ext_raw))
        .flatten();

    let mut tm_max_ratio = 1.0_f64;
    for wd in [
        chrono::Weekday::Mon,
        chrono::Weekday::Tue,
        chrono::Weekday::Wed,
        chrono::Weekday::Thu,
        chrono::Weekday::Fri,
        chrono::Weekday::Sat,
        chrono::Weekday::Sun,
    ] {
        for &m in &mins {
            let Some(t) = chrono::NaiveTime::from_hms_opt(m / 60, m % 60, 0) else {
                continue;
            };
            let rm = r_cfg.as_ref().map_or(1.0, |c| c.multiplier_at(t, wd));
            let lm = l_cfg.as_ref().map_or(1.0, |c| c.multiplier_at(t, wd));
            if !compare_rate_pair(rm, lm, &mut tm_max_ratio) {
                return None;
            }
        }
    }
    Some(tm_max_ratio)
}

/// 完整对比上游计费快照与本站计费规则（默认同币种 `fx = 1.0` 且无跨时区偏移，供测试及同区场景调用）。
#[cfg(test)]
pub(crate) fn compute_upstream_billing_inflation(
    remote_model: &Value,
    local: Option<&LocalBillingSnapshot>,
) -> Option<f64> {
    compute_upstream_billing_inflation_with_fx(remote_model, local, None, 1.0)
}

/// 同币种（`fx = 1.0`）带时区偏移入口，供单测复用。
#[cfg(test)]
pub(crate) fn compute_upstream_billing_inflation_with_tz(
    remote_model: &Value,
    local: Option<&LocalBillingSnapshot>,
    local_tz: Option<&str>,
) -> Option<f64> {
    compute_upstream_billing_inflation_with_fx(remote_model, local, local_tz, 1.0)
}

/// 完整对比上游计费快照（所有货币金额项先按 `effective_fx` 折算为本站币种）与本站计费规则
/// （类型/规则口径、7 项基础单价、阶梯定价 `pricing_tiers` 含 `max_completion_tokens`/画质/图生图倍率、
/// `extended_config` 中的 `price_table`/`resolution_rates`/`gpt_config`/专项单价/服务档位倍率/离线折扣/免费额度及跨时区 `time_multipliers`），
/// 返回最大上涨膨胀系数（>= 1.0）；若类型/规则不匹配或上游收费项在本站缺失/为 0 则返回 `None`。
/// 因本源镜像计费规则已按 `effective_fx` 直接折算入库，同口径镜像规则返回 `Some(1.0)`；若管理员手工换绑本站偏低或未折算的规则，自动检出差价比率兜底防亏。
pub(crate) fn compute_upstream_billing_inflation_with_fx(
    remote_model: &Value,
    local: Option<&LocalBillingSnapshot>,
    local_tz: Option<&str>,
    effective_fx: f64,
) -> Option<f64> {
    let Some(local) = local else {
        return Some(1.0);
    };
    let Some(b) = remote_model.get("billing").filter(|v| v.is_object()) else {
        return Some(1.0);
    };
    let fx = sanitize_fx_rate(effective_fx, 1.0);

    let r_type = b
        .get("billing_type")
        .and_then(Value::as_str)
        .unwrap_or("tokens")
        .trim()
        .to_ascii_lowercase();
    let l_type = local.billing_type.trim().to_ascii_lowercase();
    if !r_type.is_empty() && !l_type.is_empty() && r_type != l_type {
        return None;
    }
    let r_rule = b
        .get("billing_rule")
        .and_then(Value::as_str)
        .unwrap_or("standard")
        .trim()
        .to_ascii_lowercase();
    let l_rule = local.billing_rule.trim().to_ascii_lowercase();
    if !r_rule.is_empty() && !l_rule.is_empty() && r_rule != l_rule {
        return None;
    }

    let r_ext_val = parse_json_value_or_str(b.get("extended_config"));
    let l_ext_val = parse_json_str(&local.extended_config);
    let ext_unit_div = |ext: Option<&Value>, key: &str, expected: &str, div: f64| -> f64 {
        if ext
            .and_then(|v| v.get(key))
            .and_then(Value::as_str)
            .is_some_and(|s| s.eq_ignore_ascii_case(expected))
        {
            div
        } else {
            1.0
        }
    };
    let r_dur_div =
        if r_type == "duration" && matches!(r_rule.as_str(), "" | "standard" | "video_quality") {
            ext_unit_div(r_ext_val.as_ref(), "duration_unit", "minute", 60.0)
        } else {
            1.0
        };
    let l_dur_div =
        if l_type == "duration" && matches!(l_rule.as_str(), "" | "standard" | "video_quality") {
            ext_unit_div(l_ext_val.as_ref(), "duration_unit", "minute", 60.0)
        } else {
            1.0
        };
    let r_req_div = if r_type == "requests" && matches!(r_rule.as_str(), "" | "standard" | "fixed")
    {
        ext_unit_div(r_ext_val.as_ref(), "request_unit", "per_1k", 1000.0)
    } else {
        1.0
    };
    let l_req_div = if l_type == "requests" && matches!(l_rule.as_str(), "" | "standard" | "fixed")
    {
        ext_unit_div(l_ext_val.as_ref(), "request_unit", "per_1k", 1000.0)
    } else {
        1.0
    };

    let num = |k: &str| {
        let raw = b
            .get(k)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.0);
        scale_billing_price(raw, fx)
    };
    let mut max_ratio = 1.0_f64;
    for (r, l) in [
        (num("prompt_rate"), local.prompt_rate),
        (num("completion_rate"), local.completion_rate),
        (num("cached_rate"), local.cached_rate),
        (
            num("claude_cache_creation_rate"),
            local.claude_cache_creation_rate,
        ),
        (num("claude_cache_read_rate"), local.claude_cache_read_rate),
        (num("fixed_rate") / r_req_div, local.fixed_rate / l_req_div),
        (
            num("duration_rate") / r_dur_div,
            local.duration_rate / l_dur_div,
        ),
    ] {
        if !compare_rate_pair(r, l, &mut max_ratio) {
            return None;
        }
    }

    // 阶梯定价（pricing_tiers）逐档核验（含 max_completion_tokens 防撞键、image_size_pixel 画质定价与图生图倍率）
    if let Some(Value::Array(r_tiers)) = parse_json_value_or_str(b.get("pricing_tiers")) {
        let l_tiers_val = parse_json_str(&local.pricing_tiers);
        let mut l_tier_map: HashMap<String, &Value> = HashMap::new();
        if let Some(Value::Array(ref l_tiers)) = l_tiers_val {
            for (idx, lt) in l_tiers.iter().enumerate() {
                if lt.get("enabled").and_then(Value::as_bool) == Some(false) {
                    continue;
                }
                l_tier_map.insert(tier_identity_key(lt, idx), lt);
            }
        }
        for (idx, rt) in r_tiers.iter().enumerate() {
            if rt.get("enabled").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            let Some(r_obj) = rt.as_object() else {
                continue;
            };
            let key = tier_identity_key(rt, idx);
            let lt = l_tier_map.get(&key).copied();
            if r_rule == "image_size_pixel" {
                let r_qp = rt
                    .get("quality_pricing")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if r_qp {
                    for qk in ["rate_low", "rate_medium", "rate_high"] {
                        let r = scale_billing_price(resolve_size_tier_quality_rate(Some(rt), qk), fx);
                        let l = resolve_size_tier_quality_rate(lt, qk);
                        if !compare_rate_pair(r, l, &mut max_ratio) {
                            return None;
                        }
                    }
                } else {
                    let r = scale_billing_price(
                        rt.get("rate").and_then(Value::as_f64).unwrap_or(0.0),
                        fx,
                    );
                    let l_qp = lt
                        .and_then(|v| v.get("quality_pricing"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let l = if l_qp {
                        ["rate_low", "rate_medium", "rate_high"]
                            .into_iter()
                            .map(|qk| resolve_size_tier_quality_rate(lt, qk))
                            .filter(|v| *v > 0.0)
                            .fold(f64::INFINITY, f64::min)
                    } else {
                        lt.and_then(|v| v.get("rate"))
                            .and_then(Value::as_f64)
                            .unwrap_or(0.0)
                    };
                    let l = if l.is_finite() { l } else { 0.0 };
                    if !compare_rate_pair(r, l, &mut max_ratio) {
                        return None;
                    }
                }
            } else if r_rule == "doubao_chat" {
                // 豆包聊天子档/缓存/音频为 0 时回退常规/当档输入价，按常规/fast/flex 实际生效单价核验，防取消折扣漏检或未开子档误熔断
                const SUB_KEYS: [[&str; 5]; 3] = [
                    ["prompt_rate", "completion_rate", "audio_prompt_rate", "cached_rate", "audio_cached_rate"],
                    ["fast_prompt_rate", "fast_completion_rate", "fast_audio_prompt_rate", "fast_cached_rate", "fast_audio_cached_rate"],
                    ["flex_prompt_rate", "flex_completion_rate", "flex_audio_prompt_rate", "flex_cached_rate", "flex_audio_cached_rate"],
                ];
                let fb = |a: f64, b: f64| if a > 0.0 { a } else { b };
                let raw5 = |t: Option<&Value>, sc: f64, ks: [&str; 5]| -> [f64; 5] {
                    ks.map(|k| scale_billing_price(t.and_then(|o| o.get(k)).and_then(Value::as_f64).unwrap_or(0.0), sc))
                };
                let eff5 = |s: [f64; 5], b: [f64; 5]| -> [f64; 5] {
                    let (p, c) = (fb(s[0], b[0]), fb(s[1], b[1]));
                    let ap = fb(fb(s[2], b[2]), p);
                    [p, c, ap, fb(fb(s[3], b[3]), p), fb(fb(s[4], b[4]), ap)]
                };
                let (rb, lb) = (raw5(Some(rt), fx, SUB_KEYS[0]), raw5(lt, 1.0, SUB_KEYS[0]));
                for ks in SUB_KEYS {
                    for (r, l) in eff5(raw5(Some(rt), fx, ks), rb).into_iter().zip(eff5(raw5(lt, 1.0, ks), lb)) {
                        if !compare_rate_pair(r, l, &mut max_ratio) {
                            return None;
                        }
                    }
                }
            } else {
                for (k, rv) in r_obj {
                    if !is_tier_price_key(k) {
                        continue;
                    }
                    let r = scale_billing_price(rv.as_f64().unwrap_or(0.0), fx) / r_dur_div;
                    if r <= 1e-12 {
                        continue;
                    }
                    let l = lt
                        .and_then(|v| v.get(k))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                        / l_dur_div;
                    if !compare_rate_pair(r, l, &mut max_ratio) {
                        return None;
                    }
                }
            }
            if matches!(r_rule.as_str(), "image_resolution" | "image_size_pixel") {
                let r_m = ext_pos_f64(Some(rt), "image_ref_multiplier", 1.0);
                let l_m = ext_pos_f64(lt, "image_ref_multiplier", 1.0);
                if !compare_rate_pair(r_m, l_m, &mut max_ratio) {
                    return None;
                }
            }
        }
    }

    let price_table_disabled_set = |ext: Option<&Value>| -> HashSet<String> {
        ext.and_then(|v| v.get("price_table_disabled"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_ascii_lowercase)
                    .collect()
            })
            .unwrap_or_default()
    };

    // 扩展配置（extended_config）逐项核验：price_table / resolution_rates / gpt_config / 专项 *_rate
    let l_disabled = price_table_disabled_set(l_ext_val.as_ref());

    if let Some(Value::Object(ref r_ext)) = r_ext_val {
        let r_disabled = price_table_disabled_set(r_ext_val.as_ref());

        for map_key in ["price_table", "resolution_rates"] {
            if let Some(r_map) = r_ext.get(map_key).filter(|v| v.is_object()) {
                let l_map = l_ext_val.as_ref().and_then(|v| v.get(map_key));
                if !compare_price_tree(
                    r_map,
                    l_map,
                    &r_disabled,
                    &l_disabled,
                    true,
                    fx,
                    &mut max_ratio,
                ) {
                    return None;
                }
            }
        }

        if let Some(Value::Object(r_gc)) = r_ext.get("gpt_config") {
            let l_gc = l_ext_val
                .as_ref()
                .and_then(|v| v.get("gpt_config"))
                .and_then(Value::as_object);
            for (k, rv) in r_gc {
                if rv.get("enabled").and_then(Value::as_bool) != Some(true) {
                    continue;
                }
                let r = scale_billing_price(
                    rv.get("rate").and_then(Value::as_f64).unwrap_or(0.0),
                    fx,
                );
                if r <= 1e-12 {
                    continue;
                }
                let l_entry = l_gc.and_then(|m| m.get(k));
                let l = if l_entry
                    .and_then(|e| e.get("enabled"))
                    .and_then(Value::as_bool)
                    == Some(true)
                {
                    l_entry
                        .and_then(|e| e.get("rate"))
                        .and_then(Value::as_f64)
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                if !compare_rate_pair(r, l, &mut max_ratio) {
                    return None;
                }
            }
        }

        for (k, rv) in r_ext {
            if !((k.ends_with("_rate") && k != "tax_rate") || k == "ref_token_rate_per_1k") {
                continue;
            }
            if let Some(prefix) = k.strip_suffix("_rate") {
                let en_key = format!("{prefix}_enabled");
                if r_ext.get(&en_key).and_then(Value::as_bool) == Some(false) {
                    continue;
                }
            }
            let r = scale_billing_price(rv.as_f64().unwrap_or(0.0), fx);
            let l = l_ext_val
                .as_ref()
                .and_then(|v| v.get(k))
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            if !compare_rate_pair(r, l, &mut max_ratio) {
                return None;
            }
        }
    }
    // fal_ref_video 上游未显式配置 ref_token_rate_per_1k 时中继缺省按 0.02（上游币种）计费，跨币种同步核验
    if r_type == "duration"
        && r_rule == "fal_ref_video"
        && r_ext_val
            .as_ref()
            .and_then(|v| v.get("ref_token_rate_per_1k"))
            .is_none()
    {
        let r = scale_billing_price(0.02, fx);
        let l = ext_pos_f64(l_ext_val.as_ref(), "ref_token_rate_per_1k", 0.02);
        if !compare_rate_pair(r, l, &mut max_ratio) {
            return None;
        }
    }

    // 规则专属倍率、离线/错峰折扣、免费额度与计费口径变化核验（上游移除折扣导致本地偏低同样检出）
    if r_ext_val.is_some() || l_ext_val.is_some() {
        let r_ref = r_ext_val.as_ref();
        let l_ref = l_ext_val.as_ref();
        if r_type == "requests"
            && matches!(
                r_rule.as_str(),
                "per_image" | "image_resolution" | "image_size_pixel"
            )
            && !compare_rate_pair(
                ext_pos_f64(r_ref, "prompt_extend_multiplier", 1.0),
                ext_pos_f64(l_ref, "prompt_extend_multiplier", 1.0),
                &mut max_ratio,
            )
        {
            return None;
        }
        if r_type == "requests"
            && r_rule == "per_image"
            && !compare_rate_pair(
                ext_pos_f64(r_ref, "image_ref_multiplier", 1.0),
                ext_pos_f64(l_ref, "image_ref_multiplier", 1.0),
                &mut max_ratio,
            )
        {
            return None;
        }
        if r_type == "tokens" && matches!(r_rule.as_str(), "gpt_chat" | "claude" | "gemini") {
            let def_fast = if r_rule == "gemini" { 1.8 } else { 2.0 };
            if !compare_rate_pair(
                ext_pos_f64(r_ref, "service_tier_fast_multiplier", def_fast),
                ext_pos_f64(l_ref, "service_tier_fast_multiplier", def_fast),
                &mut max_ratio,
            ) {
                return None;
            }
        }
        if r_type == "tokens"
            && matches!(r_rule.as_str(), "gpt_chat" | "gemini")
            && !compare_rate_pair(
                ext_pos_f64(r_ref, "service_tier_flex_multiplier", 0.5),
                ext_pos_f64(l_ref, "service_tier_flex_multiplier", 0.5),
                &mut max_ratio,
            )
        {
            return None;
        }
        if r_type == "tokens"
            && !matches!(
                r_rule.as_str(),
                "seedance2.0" | "doubao_chat" | "gpt_chat" | "gemini" | "multimodal" | "gpt_billing"
            )
            && !compare_rate_pair(
                ext_unit_discount(r_ref, "offline_discount"),
                ext_unit_discount(l_ref, "offline_discount"),
                &mut max_ratio,
            )
        {
            return None;
        }
        if r_type == "duration"
            && r_rule == "vidu_video"
            && !compare_rate_pair(
                ext_unit_discount(r_ref, "offpeak_discount"),
                ext_unit_discount(l_ref, "offpeak_discount"),
                &mut max_ratio,
            )
        {
            return None;
        }
        if r_type == "duration"
            && r_rule == "kling_video"
            && r_ref
                .and_then(|v| v.get("price_table"))
                .and_then(Value::as_object)
                .is_none_or(serde_json::Map::is_empty)
        {
            for mk in ["mode_multipliers", "sound_multipliers"] {
                let r_m = r_ref.and_then(|v| v.get(mk));
                let l_m = l_ref.and_then(|v| v.get(mk));
                let mut keys: HashSet<&str> = HashSet::new();
                if let Some(m) = r_m.and_then(Value::as_object) {
                    keys.extend(m.keys().map(String::as_str));
                }
                if let Some(m) = l_m.and_then(Value::as_object) {
                    keys.extend(m.keys().map(String::as_str));
                }
                for k in keys {
                    if !compare_rate_pair(
                        ext_pos_f64(r_m, k, 1.0),
                        ext_pos_f64(l_m, k, 1.0),
                        &mut max_ratio,
                    ) {
                        return None;
                    }
                }
            }
        }
        if matches!(
            r_rule.as_str(),
            "minimax_h3" | "video_seconds_io" | "video_seconds_ref" | "volc_seedream_pro"
        ) && num("prompt_rate") > 0.0
        {
            let def_free = if r_rule == "volc_seedream_pro" {
                1.0
            } else {
                5.0
            };
            let r_free = ext_nonneg_f64(r_ref, "free_image_count", def_free);
            let l_free = ext_nonneg_f64(l_ref, "free_image_count", def_free);
            if r_free + 1e-9 < l_free {
                return None;
            }
        }
        if r_type == "tokens"
            && r_rule == "gemini"
            && ext_pos_f64(r_ref, "web_search_rate", 0.0) > 0.0
        {
            let r_per_prompt = r_ref
                .and_then(|v| v.get("grounding_billing_mode"))
                .and_then(Value::as_str)
                == Some("per_prompt");
            let l_per_prompt = l_ref
                .and_then(|v| v.get("grounding_billing_mode"))
                .and_then(Value::as_str)
                == Some("per_prompt");
            if l_per_prompt && !r_per_prompt {
                return None;
            }
        }
        if r_type == "duration" && r_rule == "fal_ref_video" {
            let r_free = ext_nonneg_f64(r_ref, "free_ref_tokens", 4096.0);
            let l_free = ext_nonneg_f64(l_ref, "free_ref_tokens", 4096.0);
            if r_free + 1e-9 < l_free {
                return None;
            }
            for (k, def) in [
                ("image_tokens_default", 1024.0),
                ("audio_ref_tokens_per_sec", 80.0),
            ] {
                if !compare_rate_pair(
                    ext_pos_f64(r_ref, k, def),
                    ext_pos_f64(l_ref, k, def),
                    &mut max_ratio,
                ) {
                    return None;
                }
            }
            for (ptr, def) in [
                ("/video_ref_tokens_per_sec/480p", 2886.0),
                ("/video_ref_tokens_per_sec/768p", 7459.0),
            ] {
                let rv = r_ref
                    .and_then(|v| v.pointer(ptr))
                    .and_then(Value::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(def);
                let lv = l_ref
                    .and_then(|v| v.pointer(ptr))
                    .and_then(Value::as_f64)
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(def);
                if !compare_rate_pair(rv, lv, &mut max_ratio) {
                    return None;
                }
            }
        }

        let remote_tz = remote_model
            .pointer("/discounts/site_timezone")
            .and_then(Value::as_str)
            .unwrap_or("Asia/Shanghai");
        let tm_ratio = compute_time_multiplier_inflation(
            r_ref,
            l_ref,
            &local.extended_config,
            remote_tz,
            local_tz,
        )?;
        if tm_ratio > 1.0 {
            max_ratio *= tm_ratio;
        }
    }

    Some(max_ratio)
}

fn parse_schedule_end_naive(raw: &str) -> Option<chrono::NaiveDateTime> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M"))
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%dT%H:%M:%S"))
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(t).map(|dt| dt.naive_local()))
        .ok()
}

/// 扫描本地 `models.discount_schedule` 中尚未过期的分时段/限时底价下限，
/// 避免白天同步时漏检夜间手工活动或限时分辨率低价档位造成的延迟倒挂。
pub(crate) fn min_active_schedule_floor(
    schedule: &str,
    site_enabled: i64,
    site_discount: f64,
    now: chrono::NaiveDateTime,
) -> Option<f64> {
    if site_enabled != 1 {
        return None;
    }
    let val = parse_json_str(schedule)?;
    let obj = val.as_object()?;
    let mut min_floor: Option<f64> = None;
    let mut push = |f: f64| {
        if f.is_finite() && f >= 0.0 {
            min_floor = Some(match min_floor {
                Some(cur) => cur.min(f),
                None => f,
            });
        }
    };
    if let Some(lim) = obj.get("limited").and_then(Value::as_object) {
        if lim.get("enabled").and_then(Value::as_bool) == Some(true) {
            let expired = lim
                .get("end_at")
                .and_then(Value::as_str)
                .and_then(parse_schedule_end_naive)
                .is_some_and(|end| now >= end);
            if !expired {
                if let Some(sd) = lim.get("site_discount").and_then(Value::as_f64) {
                    push(sd);
                } else if site_discount.is_finite() && site_discount >= 0.0 {
                    push(site_discount);
                }
                if let Some(res_map) = lim
                    .get("resolution_site_discounts")
                    .and_then(Value::as_object)
                {
                    for v in res_map.values() {
                        if let Some(sd) = v.as_f64() {
                            push(sd);
                        }
                    }
                }
            }
        }
    }
    if obj.get("enabled").and_then(Value::as_bool) == Some(true) {
        let expired = obj
            .get("end_at")
            .and_then(Value::as_str)
            .and_then(parse_schedule_end_naive)
            .is_some_and(|end| now >= end);
        if !expired {
            if let Some(slots) = obj.get("slots").and_then(Value::as_array) {
                for s in slots {
                    if let Some(sd) = s.get("site_discount").and_then(Value::as_f64) {
                        push(sd);
                    }
                }
            }
        }
    }
    min_floor
}

#[derive(Debug, Clone)]
pub(crate) struct UpstreamDiscountSlot {
    pub(crate) all_day: bool,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) days: Vec<u8>,
    pub(crate) effective_discount: f64,
    pub(crate) public_discount: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct UpstreamLimitedDiscount {
    pub(crate) discount: Option<f64>,
    pub(crate) public_discount: Option<f64>,
    pub(crate) resolution_discounts: BTreeMap<String, f64>,
    pub(crate) public_resolution_discounts: BTreeMap<String, f64>,
    pub(crate) end_at: String,
}

/// 上游单模型针对当前绑定账号的完整折扣与分时段/限时画像（含公开刊例售价与本账号生效拿货价双轨 SSOT）。
#[derive(Debug, Clone)]
pub(crate) struct UpstreamDiscountProfile {
    pub(crate) current_effective_discount: f64,
    pub(crate) regular_effective_discount: f64,
    pub(crate) peak_effective_discount: f64,
    pub(crate) cache_read_effective_discount: f64,
    pub(crate) current_public_discount: f64,
    pub(crate) regular_public_discount: f64,
    pub(crate) peak_public_discount: f64,
    pub(crate) cache_read_public_discount: f64,
    pub(crate) remote_timezone: String,
    pub(crate) schedule_end_at: String,
    pub(crate) slots: Vec<UpstreamDiscountSlot>,
    pub(crate) limited: Option<UpstreamLimitedDiscount>,
}

impl UpstreamDiscountProfile {
    #[inline]
    pub(crate) fn has_dynamic_schedule(&self) -> bool {
        !self.slots.is_empty() || self.limited.is_some()
    }

    /// 根据是否开启「同步上游分时段/限时折扣」返回用于定价与底价基准的拿货倍率：
    /// - B 模式（`sync_schedule = true`）：常规非优惠时段按 `regular_effective_discount`，优惠时段写入 `discount_schedule`；
    /// - A 模式（`sync_schedule = false`）：按全周期峰值 `peak_effective_discount` 保底防亏，杜绝切回高价时段窗口期倒挂。
    #[cfg(test)]
    #[inline]
    pub(crate) fn base_cost_rate(&self, sync_schedule: bool, fx: f64) -> f64 {
        let rate = if sync_schedule {
            self.regular_effective_discount
        } else {
            self.peak_effective_discount
        };
        compute_local_cost_rate(rate, fx)
    }
}

#[inline]
fn round4_non_neg(v: f64) -> f64 {
    if v.is_finite() && v >= 0.0 {
        (v * 10_000.0).round() / 10_000.0
    } else {
        0.0
    }
}

fn parse_weekday_list(raw: Option<&Value>) -> Vec<u8> {
    let mut days: Vec<u8> = raw
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_u64().and_then(|n| u8::try_from(n).ok()))
                .map(|d| if d == 0 { 7 } else { d })
                .filter(|d| (1..=7).contains(d))
                .collect()
        })
        .unwrap_or_default();
    days.sort_unstable();
    days.dedup();
    if days.is_empty() {
        vec![1, 2, 3, 4, 5, 6, 7]
    } else {
        days
    }
}

/// 从上游模型快照提取当前账号的完整拿货折扣画像（兼容新老上游版本）。
pub(crate) fn extract_upstream_discount_profile(remote_model: &Value) -> UpstreamDiscountProfile {
    let d = remote_model.get("discounts");
    let num_opt = |k: &str| {
        d.and_then(|o| o.get(k))
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
    };
    let current_eff = num_opt("effective_discount").unwrap_or(1.0);
    let user_level_opt = num_opt("user_level_discount").filter(|v| *v > 0.0);
    let user_model_opt = num_opt("user_model_discount");
    let base_global_opt = num_opt("base_global_discount");
    let global_opt = num_opt("global_discount");
    let global_en = d
        .and_then(|o| o.get("global_discount_enabled"))
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let current_pub = if global_en == 1 {
        global_opt.unwrap_or(1.0)
    } else {
        1.0
    };
    let regular_pub = if global_en == 1 {
        base_global_opt.or(global_opt).unwrap_or(1.0)
    } else {
        1.0
    };

    let mut pub_res_map = BTreeMap::new();
    if let Some(obj) = d
        .and_then(|o| o.get("resolution_discounts"))
        .and_then(Value::as_object)
    {
        for (k, v) in obj {
            if let Some(rate) = v.as_f64().filter(|x| x.is_finite() && *x >= 0.0) {
                let rk = k.trim().to_ascii_lowercase();
                if !rk.is_empty() {
                    pub_res_map.insert(rk, rate);
                }
            }
        }
    }

    let pub_sched_raw = d
        .and_then(|o| o.get("discount_schedule"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let mut pub_sched_end_at = String::new();
    let mut pub_slots: Vec<(bool, String, String, Vec<u8>, f64)> = Vec::new();
    if let Some(pub_val) = (!pub_sched_raw.is_empty())
        .then(|| serde_json::from_str::<Value>(pub_sched_raw).ok())
        .flatten()
    {
        if pub_val.get("enabled").and_then(Value::as_bool) == Some(true) {
            pub_sched_end_at = pub_val
                .get("end_at")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if let Some(arr) = pub_val.get("slots").and_then(Value::as_array) {
                for s in arr {
                    let Some(slot_g) = s
                        .get("global_discount")
                        .and_then(Value::as_f64)
                        .filter(|x| x.is_finite() && *x >= 0.0)
                    else {
                        continue;
                    };
                    let all_day = s.get("all_day").and_then(Value::as_bool).unwrap_or(false);
                    let start = s
                        .get("start")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let end = s
                        .get("end")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !all_day && (start.is_empty() || end.is_empty()) {
                        continue;
                    }
                    pub_slots.push((
                        all_day,
                        start,
                        end,
                        parse_weekday_list(s.get("days")),
                        slot_g,
                    ));
                }
            }
        }
    }

    let mut remote_timezone = d
        .and_then(|o| o.get("site_timezone"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Asia/Shanghai")
        .to_string();

    let mut schedule_end_at = String::new();
    let mut slots: Vec<UpstreamDiscountSlot> = Vec::new();
    let mut limited: Option<UpstreamLimitedDiscount> = None;

    // 优先使用新版上游按本账号真实口径下发的 `effective_discount_schedule`
    let eff_sched_raw = d
        .and_then(|o| o.get("effective_discount_schedule"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if let Some(sched_val) = (!eff_sched_raw.is_empty())
        .then(|| serde_json::from_str::<Value>(eff_sched_raw).ok())
        .flatten()
    {
        if let Some(tz) = sched_val
            .get("timezone")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            remote_timezone = tz.to_string();
        }
        if let Some(lim) = sched_val
            .get("limited")
            .filter(|v| v.get("enabled").and_then(Value::as_bool) == Some(true))
        {
            let discount = lim
                .get("discount")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v >= 0.0);
            let mut resolution_discounts = BTreeMap::new();
            if let Some(obj) = lim.get("resolution_discounts").and_then(Value::as_object) {
                for (k, v) in obj {
                    if let Some(rate) = v.as_f64().filter(|x| x.is_finite() && *x >= 0.0) {
                        let key = k.trim().to_ascii_lowercase();
                        if !key.is_empty() {
                            resolution_discounts.insert(key, rate);
                        }
                    }
                }
            }
            let end_at = lim
                .get("end_at")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if discount.is_some() || !resolution_discounts.is_empty() {
                limited = Some(UpstreamLimitedDiscount {
                    discount,
                    public_discount: discount.map(|_| current_pub),
                    resolution_discounts,
                    public_resolution_discounts: pub_res_map,
                    end_at,
                });
            }
        } else if sched_val.get("enabled").and_then(Value::as_bool) == Some(true) {
            schedule_end_at = sched_val
                .get("end_at")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or("")
                .to_string();
            if let Some(arr) = sched_val.get("slots").and_then(Value::as_array) {
                for (idx, s) in arr.iter().enumerate() {
                    let Some(rate) = s
                        .get("global_discount")
                        .and_then(Value::as_f64)
                        .filter(|x| x.is_finite() && *x >= 0.0)
                    else {
                        continue;
                    };
                    let all_day = s.get("all_day").and_then(Value::as_bool).unwrap_or(false);
                    let start = s
                        .get("start")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let end = s
                        .get("end")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !all_day && (start.is_empty() || end.is_empty()) {
                        continue;
                    }
                    let days = parse_weekday_list(s.get("days"));
                    let matched_pub = pub_slots
                        .iter()
                        .find(|(ad, st, ed, ds, _)| {
                            *ad == all_day && st == &start && ed == &end && ds == &days
                        })
                        .or_else(|| {
                            pub_slots.get(idx).filter(|(ad, st, ed, _, _)| {
                                *ad == all_day && st == &start && ed == &end
                            })
                        })
                        .map(|(_, _, _, _, pg)| *pg)
                        .unwrap_or(regular_pub);
                    slots.push(UpstreamDiscountSlot {
                        all_day,
                        start,
                        end,
                        days,
                        effective_discount: rate,
                        public_discount: matched_pub,
                    });
                }
            }
        }
    } else {
        // 兼容老版上游，或新版上游本账号恒定专属折扣（effective_discount_schedule 为空）但存在公开分时段折扣
        let explicit_reg_eff = num_opt("regular_effective_discount");
        if !pub_slots.is_empty() {
            schedule_end_at = pub_sched_end_at;
            for (all_day, start, end, days, slot_g) in pub_slots {
                let eff_slot = if let Some(reg_eff) = explicit_reg_eff {
                    reg_eff
                } else {
                    let mut r = slot_g;
                    if let Some(lv) = user_level_opt {
                        r = r.min(lv);
                    }
                    if let Some(um) = user_model_opt {
                        r = r.min(um);
                    }
                    r
                };
                slots.push(UpstreamDiscountSlot {
                    all_day,
                    start,
                    end,
                    days,
                    effective_discount: eff_slot,
                    public_discount: slot_g,
                });
            }
        }
        // 老版上游分辨率折扣回退
        if slots.is_empty() {
            let mut res_map = BTreeMap::new();
            for key_name in ["resolution_discounts", "user_model_resolution_discounts"] {
                if let Some(obj) = d.and_then(|o| o.get(key_name)).and_then(Value::as_object) {
                    for (k, v) in obj {
                        if let Some(rate) = v.as_f64().filter(|x| x.is_finite() && *x >= 0.0) {
                            let rk = k.trim().to_ascii_lowercase();
                            if !rk.is_empty() {
                                let eff_r = user_level_opt.map_or(rate, |lv| rate.min(lv));
                                res_map
                                    .entry(rk)
                                    .and_modify(|cur: &mut f64| *cur = cur.min(eff_r))
                                    .or_insert(eff_r);
                            }
                        }
                    }
                }
            }
            if !res_map.is_empty() {
                let end_at = d
                    .and_then(|o| o.get("user_model_discount_end_at"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_string();
                limited = Some(UpstreamLimitedDiscount {
                    discount: None,
                    public_discount: None,
                    resolution_discounts: res_map,
                    public_resolution_discounts: pub_res_map,
                    end_at,
                });
            }
        }
    }

    let regular_eff = num_opt("regular_effective_discount").unwrap_or_else(|| {
        if let Some(base_g) = base_global_opt {
            let mut reg = base_g;
            if let Some(lv) = user_level_opt {
                reg = reg.min(lv);
            }
            if let Some(um) = user_model_opt {
                reg = reg.min(um);
            }
            reg.max(current_eff)
        } else if !slots.is_empty() && global_en == 1 {
            let base_g = global_opt.unwrap_or(1.0);
            let mut reg = base_g;
            if let Some(lv) = user_level_opt {
                reg = reg.min(lv);
            }
            if let Some(um) = user_model_opt {
                reg = reg.min(um);
            }
            reg.max(current_eff)
        } else {
            current_eff
        }
    });

    let peak_eff = num_opt("peak_effective_discount").unwrap_or_else(|| {
        let mut peak = current_eff.max(regular_eff);
        for s in &slots {
            peak = peak.max(s.effective_discount);
        }
        if let Some(ref lim) = limited {
            if let Some(ld) = lim.discount {
                peak = peak.max(ld);
            }
            for &v in lim.resolution_discounts.values() {
                peak = peak.max(v);
            }
        }
        peak
    });

    let cache_read_eff = num_opt("cache_read_effective_discount").unwrap_or(regular_eff);
    let mut peak_pub = current_pub.max(regular_pub);
    for s in &slots {
        peak_pub = peak_pub.max(s.public_discount);
    }
    if let Some(ref lim) = limited {
        if let Some(pd) = lim.public_discount {
            peak_pub = peak_pub.max(pd);
        }
        for &v in lim.public_resolution_discounts.values() {
            peak_pub = peak_pub.max(v);
        }
    }
    let cache_read_pub = num_opt("cache_read_global_discount").unwrap_or(regular_pub);

    UpstreamDiscountProfile {
        current_effective_discount: round4_non_neg(current_eff),
        regular_effective_discount: round4_non_neg(regular_eff),
        peak_effective_discount: round4_non_neg(peak_eff),
        cache_read_effective_discount: round4_non_neg(cache_read_eff),
        current_public_discount: round4_non_neg(current_pub),
        regular_public_discount: round4_non_neg(regular_pub),
        peak_public_discount: round4_non_neg(peak_pub),
        cache_read_public_discount: round4_non_neg(cache_read_pub),
        remote_timezone,
        schedule_end_at,
        slots,
        limited,
    }
}

/// 计算「价格同步(`sync`)」模式下的本站常规/峰值 `(限价底价 site_target, 公开销售价 global_target)`：
/// - `site_target` 对应本账号在源站的生效拿货折扣价格（保底防倒挂）；
/// - `global_target` 对应源站对外公开售价（源站未开全站折扣按 `1.0x` 刊例原价，开了全站折扣按源站全站公开折扣，始终 `>= site_target`）。
#[inline]
pub(crate) fn compute_price_sync_targets(
    profile: &UpstreamDiscountProfile,
    sync_sched: bool,
    base_inflation: f64,
    effective_fx: f64,
) -> (f64, f64) {
    let cost_base = if sync_sched {
        profile.regular_effective_discount
    } else {
        profile.peak_effective_discount
    };
    let pub_base = if sync_sched {
        profile.regular_public_discount
    } else {
        profile.peak_public_discount
    };
    let site_target =
        sanitize_positive_f64(compute_local_cost_rate(cost_base * base_inflation, effective_fx), 1.0);
    let pub_target =
        sanitize_positive_f64(compute_local_cost_rate(pub_base * base_inflation, effective_fx), 1.0);
    (site_target, pub_target.max(site_target))
}

/// 计算下游站点在聊天缓存读取维度不倒贴亏损的最低托底倍率：
/// - 真实拿货成本 `cr_cost = cache_read_effective_discount * max(1, base_inflation) * effective_fx`；
/// - 当跨币种/原价上涨使 `cr_cost > 1.0` 且护栏为 `AutoRaiseBoth` 时，同步叠加加成系数确保汇率毛利不丢失；
/// - 其余情况以 `cr_cost` 保本托底（同币种 `<= 1.0` 时不无故把默认 `1.0` 不打折抬过原价，又能在站长把读缓调低至 `< cr_cost` 时自动托回保本线）。
pub(crate) fn compute_cache_read_guard_floor(
    profile: &UpstreamDiscountProfile,
    base_inflation: Option<f64>,
    effective_fx: f64,
    eff_guard: EffectivePriceGuard,
    markup_mode: &str,
    markup_value: f64,
) -> f64 {
    let inf = base_inflation.unwrap_or(1.0).max(1.0);
    let cr_cost = compute_local_cost_rate(profile.cache_read_effective_discount * inf, effective_fx);
    if eff_guard == EffectivePriceGuard::AutoRaiseBoth && cr_cost > 1.0 + 1e-6 {
        compute_guarded_discount(cr_cost, markup_mode, markup_value)
    } else {
        sanitize_positive_f64(cr_cost, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SyncedCacheReadTargets {
    pub(crate) site_enabled: i64,
    pub(crate) site_discount: f64,
    pub(crate) global_enabled: i64,
    pub(crate) global_discount: f64,
}

/// 「价格同步(`sync`)」模式下聊天模型缓存读取双轨对齐目标：
/// - 缓存读限价对齐本账号在源站的缓存读生效拿货价（与常规限价不同则单独开启，相同则关闭跟随常规限价）；
/// - 缓存读销售价对齐源站公开缓存读售价（不低于缓存读限价；与常规销售价不同则单独开启，相同则关闭跟随常规销售价）。
#[inline]
pub(crate) fn compute_price_sync_cache_read_target(
    profile: &UpstreamDiscountProfile,
    base_inflation: f64,
    effective_fx: f64,
    regular_site_target: f64,
    regular_global_target: f64,
) -> SyncedCacheReadTargets {
    let inf = base_inflation.max(1.0);
    let cr_site = sanitize_positive_f64(
        compute_local_cost_rate(profile.cache_read_effective_discount * inf, effective_fx),
        1.0,
    );
    let cr_global = sanitize_positive_f64(
        compute_local_cost_rate(profile.cache_read_public_discount * inf, effective_fx),
        1.0,
    )
    .max(cr_site);
    let site_distinct = (cr_site - regular_site_target).abs() > 1e-6;
    let global_distinct = (cr_global - regular_global_target).abs() > 1e-6;
    SyncedCacheReadTargets {
        site_enabled: i64::from(site_distinct),
        site_discount: if site_distinct { cr_site } else { regular_site_target },
        global_enabled: i64::from(global_distinct),
        global_discount: if global_distinct { cr_global } else { regular_global_target },
    }
}

/// 统一计算写库/巡检使用的缓存读取托底三元组 `(cr_site_floor, cr_global_floor, cr_voucher_floor)`。
#[inline]
pub(crate) fn compute_cache_read_floors(
    site_disc: f64,
    site_en: i64,
    global_disc: f64,
    voucher_disc: f64,
    cr_guard: f64,
) -> (f64, f64, f64) {
    let cr_site = site_disc.max(cr_guard);
    let cr_global = global_disc.max(if site_en == 1 { cr_site } else { cr_guard });
    (cr_site, cr_global, voucher_disc.max(cr_guard))
}

/// 判断远端模型与本站计费快照是否构成「聊天模型 + 含显式缓存读取计费项」。
#[inline]
pub(crate) fn is_remote_chat_cache_read(
    rm: &Value,
    local_billing: &LocalBillingSnapshot,
) -> bool {
    rm.get("category")
        .and_then(Value::as_str)
        .is_none_or(|c| c.contains("聊天"))
        && local_billing.has_cache_read()
}

/// 按独立开关解析生效的缓存读取 `(API限价, 卡券限价)`：未单独开启时跟随常规对应限价。
#[inline]
pub(crate) fn effective_cache_read_floor_pair(
    pricing: &LocalPricingRow,
    cr_site: f64,
    cr_site_en: i64,
    cr_voucher: f64,
    cr_voucher_en: i64,
) -> (f64, f64) {
    let eff_site = if cr_site_en == 1 {
        crate::models::normalize_positive_discount(cr_site)
    } else {
        crate::models::normalize_positive_discount(pricing.site_discount)
    };
    let eff_voucher = if cr_voucher_en == 1 {
        crate::models::normalize_positive_discount(cr_voucher)
    } else {
        crate::models::normalize_positive_discount(pricing.voucher_site_discount)
    };
    (eff_site, eff_voucher)
}

/// 核验聊天模型的缓存读取最低生效限价是否低于折算本币后的上游缓存读成本（巡检与本地模型变更同源复用）。
#[inline]
pub(crate) fn is_chat_cache_read_floor_inverted(
    remote_model: &Value,
    local_billing: &LocalBillingSnapshot,
    profile: &UpstreamDiscountProfile,
    base_inflation: Option<f64>,
    effective_fx: f64,
    pricing: &LocalPricingRow,
    (cr_site, cr_voucher): (f64, f64),
) -> bool {
    if !remote_model.get("category").and_then(Value::as_str).is_none_or(|c| c.contains("聊天"))
        || !local_billing.has_cache_read()
    {
        return false;
    }
    let Some(inf) = base_inflation else { return true; };
    let cr_cost = compute_local_cost_rate(profile.cache_read_effective_discount * inf.max(1.0), effective_fx);
    let cr_floor = compute_effective_floor_rate(
        pricing.site_discount_enabled,
        crate::models::normalize_positive_discount(cr_site),
        pricing.voucher_site_discount_enabled,
        crate::models::normalize_positive_discount(cr_voucher),
    );
    is_floor_inverted(cr_floor, cr_cost)
}

/// 计算 `from_tz` 到 `to_tz` 在当前时刻的分钟偏移量（`to - from`）。
pub(crate) fn tz_offset_minutes_now(from_tz: &str, to_tz: &str) -> i32 {
    let from: chrono_tz::Tz = from_tz
        .trim()
        .parse()
        .unwrap_or(chrono_tz::Asia::Shanghai);
    let to: chrono_tz::Tz = to_tz.trim().parse().unwrap_or(chrono_tz::Asia::Shanghai);
    if from == to {
        return 0;
    }
    let now = Utc::now();
    let from_sec = now.with_timezone(&from).offset().fix().local_minus_utc();
    let to_sec = now.with_timezone(&to).offset().fix().local_minus_utc();
    (to_sec - from_sec) / 60
}

/// 将墙钟时间字符串（`"YYYY-MM-DD HH:mm:ss"` 或 `"YYYY-MM-DD HH:mm"`）从源站时区换算到本站运营时区。
pub(crate) fn shift_wall_datetime_between_tz(raw: &str, from_tz: &str, to_tz: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let from: chrono_tz::Tz = from_tz
        .trim()
        .parse()
        .unwrap_or(chrono_tz::Asia::Shanghai);
    let to: chrono_tz::Tz = to_tz.trim().parse().unwrap_or(chrono_tz::Asia::Shanghai);
    if from == to {
        return trimmed.to_string();
    }
    let has_seconds = trimmed.len() >= 19;
    let Some(naive) = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M"))
        .ok()
    else {
        return trimmed.to_string();
    };
    let Some(from_dt) = from.from_local_datetime(&naive).earliest() else {
        return trimmed.to_string();
    };
    let to_dt = from_dt.with_timezone(&to);
    if has_seconds {
        to_dt.format("%Y-%m-%d %H:%M:%S").to_string()
    } else {
        to_dt.format("%Y-%m-%d %H:%M").to_string()
    }
}

fn parse_hhmm_minutes(s: &str) -> Option<i32> {
    let mut parts = s.trim().split(':');
    let h: i32 = parts.next()?.parse().ok()?;
    let m: i32 = parts.next()?.parse().ok()?;
    if (0..=23).contains(&h) && (0..=59).contains(&m) {
        Some(h * 60 + m)
    } else {
        None
    }
}

fn format_hhmm_minutes(mins: i32) -> String {
    let m = mins.rem_euclid(1440);
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn shift_weekdays(days: &[u8], day_shift: i32) -> Vec<u8> {
    let mut out: Vec<u8> = days
        .iter()
        .copied()
        .filter(|d| (1..=7).contains(d))
        .map(|d| ((i32::from(d) - 1 + day_shift).rem_euclid(7) + 1) as u8)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// 将周循环时间窗口按 `delta_mins` 从源站时区换算到本站运营时区（与 `models::model::interval_matches` 半开跨天语义完全一致）。
pub(crate) fn shift_weekly_window(
    all_day: bool,
    start: &str,
    end: &str,
    days: &[u8],
    delta_mins: i32,
) -> Vec<(bool, String, String, Vec<u8>)> {
    let norm_days = if days.is_empty() {
        vec![1, 2, 3, 4, 5, 6, 7]
    } else {
        let mut d: Vec<u8> = days
            .iter()
            .copied()
            .map(|x| if x == 0 { 7 } else { x })
            .filter(|x| (1..=7).contains(x))
            .collect();
        d.sort_unstable();
        d.dedup();
        if d.is_empty() {
            vec![1, 2, 3, 4, 5, 6, 7]
        } else {
            d
        }
    };
    if delta_mins == 0 {
        return vec![(all_day, start.to_string(), end.to_string(), norm_days)];
    }
    if all_day {
        if norm_days.len() >= 7 {
            return vec![(true, String::new(), String::new(), vec![1, 2, 3, 4, 5, 6, 7])];
        }
        let s_new = delta_mins;
        let day_shift = s_new.div_euclid(1440);
        let s_mod = s_new.rem_euclid(1440);
        if s_mod == 0 {
            return vec![(
                true,
                String::new(),
                String::new(),
                shift_weekdays(&norm_days, day_shift),
            )];
        }
        // 非 24 小时整倍偏移的全天单日窗口拆为 `[s_mod, 00:00)`（当日）与 `[00:00, s_mod)`（次日），零遗漏且严格兼容 interval_matches
        let pivot = format_hhmm_minutes(s_mod);
        return vec![
            (
                false,
                pivot.clone(),
                "00:00".to_string(),
                shift_weekdays(&norm_days, day_shift),
            ),
            (
                false,
                "00:00".to_string(),
                pivot,
                shift_weekdays(&norm_days, day_shift + 1),
            ),
        ];
    }
    let (Some(s), Some(e)) = (parse_hhmm_minutes(start), parse_hhmm_minutes(end)) else {
        return vec![(false, start.to_string(), end.to_string(), norm_days)];
    };
    let s_new = s + delta_mins;
    let e_new = e + delta_mins;
    let day_shift = s_new.div_euclid(1440);
    vec![(
        false,
        format_hhmm_minutes(s_new),
        format_hhmm_minutes(e_new),
        shift_weekdays(&norm_days, day_shift),
    )]
}

/// 跨时区同步上游计费规则 `extended_config.time_multipliers`（同源复用周窗口平移算法）。
pub(crate) fn shift_billing_extended_config_timezone(
    raw_extended_config: &str,
    remote_tz: &str,
    local_tz: &str,
) -> String {
    let delta_mins = tz_offset_minutes_now(remote_tz, local_tz);
    if delta_mins == 0 || !raw_extended_config.contains("time_multipliers") {
        return raw_extended_config.to_string();
    }
    let Ok(mut val) = serde_json::from_str::<Value>(raw_extended_config) else {
        return raw_extended_config.to_string();
    };
    let Some(obj) = val.as_object_mut() else {
        return raw_extended_config.to_string();
    };
    let Some(arr) = obj.get("time_multipliers").and_then(Value::as_array) else {
        return raw_extended_config.to_string();
    };
    if arr.is_empty() {
        return raw_extended_config.to_string();
    }
    let mut shifted_items: Vec<Value> = Vec::with_capacity(arr.len());
    for item in arr {
        let all_day = item.get("all_day").and_then(Value::as_bool).unwrap_or(false);
        let start = item.get("start").and_then(Value::as_str).unwrap_or("");
        let end = item.get("end").and_then(Value::as_str).unwrap_or("");
        let days = parse_weekday_list(item.get("days"));
        for (s_all_day, s_start, s_end, s_days) in
            shift_weekly_window(all_day, start, end, &days, delta_mins)
        {
            let mut next = item.clone();
            if let Some(m) = next.as_object_mut() {
                m.insert("all_day".to_string(), json!(s_all_day));
                m.insert("start".to_string(), json!(s_start));
                m.insert("end".to_string(), json!(s_end));
                m.insert("days".to_string(), json!(s_days));
            }
            shifted_items.push(next);
        }
    }
    obj.insert("time_multipliers".to_string(), Value::Array(shifted_items));
    val.to_string()
}

/// 按同一加价规则为分时段/限时档位计算本站售价倍率（始终 `>= slot_cost` 防倒挂）。
pub(crate) fn compute_synced_slot_sell(
    slot_cost: f64,
    regular_cost: f64,
    regular_sell: f64,
    markup_mode: &str,
    markup_value: f64,
) -> f64 {
    let sc = round4_non_neg(slot_cost);
    let computed = match markup_mode {
        MARKUP_SYNC => sc,
        MARKUP_ADD => sc + markup_value.max(0.0),
        MARKUP_MUL if markup_value > 0.0 => sc * markup_value,
        _ => {
            // 手动固定倍率模式下，保持管理员设定的常规毛利差值，使优惠时段等差跟降且永不低于成本
            let spread = (regular_sell - regular_cost).max(0.0);
            sc + spread
        }
    };
    round4_non_neg(computed.max(sc))
}

/// 根据上游折扣画像与本站加价规则生成与 `models.discount_schedule` 100% 兼容的分时段/限时 JSON（带 `source_synced: true` 托管标记）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_local_discount_schedule_from_upstream(
    profile: &UpstreamDiscountProfile,
    fx: f64,
    base_inflation: f64,
    regular_site_disc: f64,
    regular_global_disc: f64,
    markup_mode: &str,
    markup_value: f64,
    local_tz: &str,
) -> String {
    if !profile.has_dynamic_schedule() {
        return String::new();
    }
    let inf = if base_inflation.is_finite() && base_inflation > 1.0 {
        base_inflation
    } else {
        1.0
    };
    let regular_cost = compute_local_cost_rate(profile.regular_effective_discount * inf, fx);
    let resolve_pair = |raw_rate: f64, pub_rate: f64| -> (f64, f64) {
        let cost = compute_local_cost_rate(raw_rate * inf, fx);
        if is_price_sync_mode(markup_mode) {
            let pub_sell = round4_non_neg(compute_local_cost_rate(pub_rate * inf, fx));
            let floor = round4_non_neg(cost);
            (floor, pub_sell.max(floor))
        } else {
            let floor = compute_synced_slot_sell(
                cost,
                regular_cost,
                regular_site_disc,
                markup_mode,
                markup_value,
            );
            let retail = compute_synced_slot_sell(
                cost,
                regular_cost,
                regular_global_disc,
                markup_mode,
                markup_value,
            )
            .max(floor);
            (floor, retail)
        }
    };

    if let Some(ref lim) = profile.limited {
        let mut lim_obj = json!({
            "enabled": true,
        });
        let end_shifted =
            shift_wall_datetime_between_tz(&lim.end_at, &profile.remote_timezone, local_tz);
        if !end_shifted.is_empty() {
            lim_obj["end_at"] = json!(end_shifted);
        }
        if let Some(d_rate) = lim.discount {
            let (lim_site, lim_global) = resolve_pair(
                d_rate,
                lim.public_discount.unwrap_or(profile.current_public_discount),
            );
            lim_obj["site_discount"] = json!(lim_site);
            lim_obj["discount"] = json!(lim_global);
        }
        if !lim.resolution_discounts.is_empty() {
            let mut res_global = serde_json::Map::new();
            let mut res_site = serde_json::Map::new();
            for (res_key, &rate) in &lim.resolution_discounts {
                let (tier_site, tier_global) = resolve_pair(
                    rate,
                    lim.public_resolution_discounts
                        .get(res_key)
                        .copied()
                        .unwrap_or(profile.regular_public_discount),
                );
                res_site.insert(res_key.clone(), json!(tier_site));
                res_global.insert(res_key.clone(), json!(tier_global));
            }
            lim_obj["resolution_site_discounts"] = Value::Object(res_site);
            lim_obj["resolution_discounts"] = Value::Object(res_global);
        }
        return json!({
            "enabled": false,
            "source_synced": true,
            "limited": lim_obj,
        })
        .to_string();
    }

    if !profile.slots.is_empty() {
        let delta_mins = tz_offset_minutes_now(&profile.remote_timezone, local_tz);
        let mut out_slots: Vec<Value> = Vec::with_capacity(profile.slots.len());
        for s in &profile.slots {
            let (slot_site, slot_global) = resolve_pair(s.effective_discount, s.public_discount);
            for (s_all_day, s_start, s_end, s_days) in
                shift_weekly_window(s.all_day, &s.start, &s.end, &s.days, delta_mins)
            {
                out_slots.push(json!({
                    "all_day": s_all_day,
                    "start": s_start,
                    "end": s_end,
                    "days": s_days,
                    "site_discount": slot_site,
                    "global_discount": slot_global,
                }));
            }
        }
        let mut sched = json!({
            "enabled": true,
            "source_synced": true,
            "slots": out_slots,
        });
        let end_shifted = shift_wall_datetime_between_tz(
            &profile.schedule_end_at,
            &profile.remote_timezone,
            local_tz,
        );
        if !end_shifted.is_empty() {
            sched["end_at"] = json!(end_shifted);
        }
        return sched.to_string();
    }

    String::new()
}

pub(crate) fn is_source_synced_schedule(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.contains("source_synced") {
        return false;
    }
    serde_json::from_str::<Value>(trimmed)
        .ok()
        .and_then(|v| v.get("source_synced").and_then(Value::as_bool))
        .unwrap_or(false)
}

/// 按 `billing_rule_id` 读取本站计费规则快照；未绑定或规则不存在时返回全 0 默认快照（用于防止 0 元放行）。
pub(crate) async fn load_local_billing_snapshot_by_id(
    db: &crate::db::Database,
    billing_rule_id: Option<i64>,
) -> AppResult<LocalBillingSnapshot> {
    let Some(br_id) = billing_rule_id else {
        return Ok(LocalBillingSnapshot::default());
    };
    #[derive(sqlx::FromRow)]
    struct BillingSnapRow {
        billing_type: String,
        billing_rule: String,
        prompt_rate: f64,
        completion_rate: f64,
        cached_rate: f64,
        claude_cache_creation_rate: f64,
        claude_cache_read_rate: f64,
        fixed_rate: f64,
        duration_rate: f64,
        pricing_tiers: String,
        extended_config: String,
    }
    let row: Option<BillingSnapRow> = sqlx::query_as(&db.format_query(
        r#"SELECT COALESCE(billing_type, '') AS billing_type,
                  COALESCE(billing_rule, '') AS billing_rule,
                  COALESCE(prompt_rate, 0.0) AS prompt_rate,
                  COALESCE(completion_rate, 0.0) AS completion_rate,
                  COALESCE(cached_rate, 0.0) AS cached_rate,
                  COALESCE(claude_cache_creation_rate, 0.0) AS claude_cache_creation_rate,
                  COALESCE(claude_cache_read_rate, 0.0) AS claude_cache_read_rate,
                  COALESCE(fixed_rate, 0.0) AS fixed_rate,
                  COALESCE(duration_rate, 0.0) AS duration_rate,
                  COALESCE(pricing_tiers, '') AS pricing_tiers,
                  COALESCE(extended_config, '') AS extended_config
           FROM billing_rules WHERE id = ? AND is_active = 1"#,
    ))
    .bind(br_id)
    .fetch_optional(&db.pool)
    .await?;

    Ok(match row {
        Some(r) => LocalBillingSnapshot {
            billing_type: r.billing_type,
            billing_rule: r.billing_rule,
            prompt_rate: r.prompt_rate,
            completion_rate: r.completion_rate,
            cached_rate: r.cached_rate,
            claude_cache_creation_rate: r.claude_cache_creation_rate,
            claude_cache_read_rate: r.claude_cache_read_rate,
            fixed_rate: r.fixed_rate,
            duration_rate: r.duration_rate,
            pricing_tiers: r.pricing_tiers,
            extended_config: r.extended_config,
        },
        None => LocalBillingSnapshot::default(),
    })
}

/// 统一防亏倒挂核验（单一事实来源 SSOT，供同步巡检、模型管理改价、上架发布与批量调价四处共用）：
/// - B 模式：核验常规底价 >= 常规成本 且 当前生效底价 >= 当前时刻成本；
/// - A 模式：严格按上游全周期峰值成本（`peak_effective_discount`）核验常规底价与当前生效底价，彻底消除切时段窗口期亏损；
/// - 叠加 `base_inflation`（本地计费规则偏低或清空/类型错配 `None`）与非插件同步手工分时段/限时活动的最低底价。
pub(crate) fn evaluate_local_pricing_guard(
    profile: &UpstreamDiscountProfile,
    sync_sched: bool,
    base_inflation: Option<f64>,
    effective_fx: f64,
    pricing: &LocalPricingRow,
    current_dt: chrono::NaiveDateTime,
    current_weekday: chrono::Weekday,
) -> (Option<f64>, Option<f64>, bool) {
    let guard_base_rate = if sync_sched {
        profile.regular_effective_discount
    } else {
        profile.peak_effective_discount
    };
    let effective_cost =
        base_inflation.map(|inf| compute_local_cost_rate(guard_base_rate * inf, effective_fx));
    let current_moment_cost = base_inflation.map(|inf| {
        let rate = if sync_sched {
            profile.current_effective_discount
        } else {
            profile.peak_effective_discount
        };
        compute_local_cost_rate(rate * inf, effective_fx)
    });
    let base_floor = compute_effective_floor_rate(
        pricing.site_discount_enabled,
        pricing.site_discount,
        pricing.voucher_site_discount_enabled,
        pricing.voucher_site_discount,
    );
    let current_floor = pricing.effective_floor(current_dt, current_weekday);
    let check_future_schedule_min =
        !(sync_sched && is_source_synced_schedule(&pricing.discount_schedule));
    let future_sched_floor = if check_future_schedule_min {
        min_active_schedule_floor(
            &pricing.discount_schedule,
            pricing.site_discount_enabled,
            pricing.site_discount,
            current_dt,
        )
    } else {
        None
    };
    let inverted = match (effective_cost, current_moment_cost) {
        (Some(base_c), Some(cur_c)) => {
            if pricing.site_discount_enabled != 1 {
                base_c > 1e-6 || cur_c > 1e-6
            } else {
                is_floor_inverted(base_floor, base_c)
                    || current_floor < cur_c - 1e-6
                    || future_sched_floor.is_some_and(|mf| mf < base_c - 1e-6)
            }
        }
        _ => true,
    };
    (effective_cost, current_moment_cost, inverted)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReconcilePricingOutcome {
    pub(crate) model_pricing_dirty: bool,
    pub(crate) next_active: i64,
    pub(crate) cost_inverted: i64,
}

/// 公式加价模式（`add`/`mul`）下当上游成本下调时，按同一公式同步下调本站底价与跟随底价的零售价/卡券底价（保留管理员高于原底价的零售溢价）。
#[inline]
fn apply_formula_discount_drop(pricing: &mut LocalPricingRow, target: f64) -> bool {
    let prev_site = pricing.site_discount;
    if target >= prev_site - 1e-6 {
        return false;
    }
    pricing.site_discount = target;
    if pricing.global_discount_enabled == 1
        && pricing.global_discount <= prev_site + 1e-6
        && (pricing.global_discount - target).abs() > 1e-6
    {
        pricing.global_discount = target;
    }
    if pricing.voucher_site_discount_enabled == 1
        && (pricing.voucher_site_discount - prev_site).abs() <= 1e-6
    {
        pricing.voucher_site_discount = target;
    }
    true
}

/// 单条绑定的纯对账护栏决策与调价计算（SSOT，便于核心单测直接覆盖所有模式与边界）：
/// - `AutoRaiseBoth`（仅加点/系数策略，通过源全量或单模型开启生效）：按加点/系数公式同步自动抬升底价与销售价（含卡券底价与托管分时段排期），不静默下砍高于公式的零售溢价；
/// - `AutoRaiseFloor`（`auto_raise` 源，或 `auto_raise_both` 源下的原价/手动模型）：仅在倒挂时按成本保本线 `eff_cost` 抬升底价（含卡券底价）防亏，不套用加点/系数溢价；原零售价 >= 成本时不改动，仅当已开启全站折扣且低于新底价时对齐至成本以维持 `global_discount >= site_discount` 系统约束；
/// - `AutoPause`：倒挂时自动暂停路由；
/// - `Warn`（`warn` 源，或 `auto_raise_both` 源下显式单独关闭的模型）：不自动修改底价与销售价，倒挂仅标记预警；
/// - `allow_price_drop = false` 用于多源共绑自动护栏模型只升不降，防双源价格乒乓振荡。
#[allow(clippy::too_many_arguments)]
pub(crate) fn reconcile_binding_pricing_step(
    source_guard_mode: &str,
    markup_mode: &str,
    markup_value: f64,
    auto_raise_both_mode: i64,
    sync_sched: bool,
    prev_active: i64,
    prev_cost_inverted: i64,
    profile: &UpstreamDiscountProfile,
    base_inflation: Option<f64>,
    effective_fx: f64,
    site_tz: &str,
    current_dt: chrono::NaiveDateTime,
    current_weekday: chrono::Weekday,
    allow_price_drop: bool,
    pricing: &mut LocalPricingRow,
) -> ReconcilePricingOutcome {
    let eff_guard =
        resolve_effective_price_guard(source_guard_mode, markup_mode, auto_raise_both_mode);
    let schedule_managed_or_empty = {
        let trimmed = pricing.discount_schedule.trim();
        trimmed.is_empty() || trimmed == "{}" || is_source_synced_schedule(trimmed)
    };

    let mut model_pricing_dirty = false;
    if let Some(inf) = base_inflation {
        let guard_base_rate = if sync_sched {
            profile.regular_effective_discount
        } else {
            profile.peak_effective_discount
        };
        let eff_base_cost = compute_local_cost_rate(guard_base_rate * inf, effective_fx);

        if is_price_sync_mode(markup_mode) {
            let (site_target, global_target) =
                compute_price_sync_targets(profile, sync_sched, inf, effective_fx);
            let prev_site = pricing.site_discount;
            if pricing.site_discount_enabled != 1
                || pricing.site_discount < site_target - 1e-6
                || (allow_price_drop && pricing.site_discount > site_target + 1e-6)
            {
                pricing.site_discount = site_target;
                pricing.site_discount_enabled = 1;
                model_pricing_dirty = true;
            }
            let eff_global_target = global_target.max(pricing.site_discount);
            if pricing.global_discount_enabled != 1
                || pricing.global_discount < eff_global_target - 1e-6
                || (allow_price_drop && pricing.global_discount > eff_global_target + 1e-6)
            {
                pricing.global_discount = eff_global_target;
                pricing.global_discount_enabled = 1;
                model_pricing_dirty = true;
            }
            if pricing.voucher_site_discount_enabled == 1
                && (pricing.voucher_site_discount < site_target - 1e-6
                    || (allow_price_drop
                        && (pricing.voucher_site_discount - prev_site).abs() <= 1e-6
                        && (pricing.voucher_site_discount - site_target).abs() > 1e-6))
            {
                pricing.voucher_site_discount = site_target;
                model_pricing_dirty = true;
            }
        } else if eff_guard == EffectivePriceGuard::AutoRaiseBoth {
            let target = compute_guarded_discount(eff_base_cost, markup_mode, markup_value);
            if pricing.site_discount_enabled != 1 || pricing.site_discount < target - 1e-6 {
                pricing.site_discount = target;
                pricing.site_discount_enabled = 1;
                model_pricing_dirty = true;
            } else if allow_price_drop && apply_formula_discount_drop(pricing, target) {
                model_pricing_dirty = true;
            }
            if pricing.voucher_site_discount_enabled == 1
                && pricing.voucher_site_discount < target - 1e-6
            {
                pricing.voucher_site_discount = target;
                model_pricing_dirty = true;
            }
            if pricing.global_discount_enabled != 1 {
                pricing.global_discount_enabled = 1;
                pricing.global_discount = target;
                model_pricing_dirty = true;
            } else if pricing.global_discount < target - 1e-6 {
                pricing.global_discount = target;
                model_pricing_dirty = true;
            }
        } else if supports_auto_raise_both(markup_mode) {
            // 非「自动提底价和销售价」的公式加价模型（B 模式常规成本 / A 模式峰值成本）：同步上游折扣下调，绝不绕过护栏静默抬价
            let base_floor = compute_effective_floor_rate(
                pricing.site_discount_enabled,
                pricing.site_discount,
                pricing.voucher_site_discount_enabled,
                pricing.voucher_site_discount,
            );
            let reg_inverted_now = is_floor_inverted(base_floor, eff_base_cost);
            if !reg_inverted_now && pricing.site_discount_enabled == 1 {
                let synced_reg =
                    compute_guarded_discount(eff_base_cost, markup_mode, markup_value);
                if allow_price_drop && apply_formula_discount_drop(pricing, synced_reg) {
                    model_pricing_dirty = true;
                }
            }
        }

        if sync_sched && allow_price_drop {
            let reg_global_for_sched = if pricing.global_discount_enabled == 1 {
                pricing.global_discount
            } else {
                pricing.site_discount
            };
            let next_sched = build_local_discount_schedule_from_upstream(
                profile,
                effective_fx,
                inf,
                pricing.site_discount,
                reg_global_for_sched,
                markup_mode,
                markup_value,
                site_tz,
            );
            if !next_sched.is_empty() && schedule_managed_or_empty {
                if pricing.global_discount_enabled != 1 {
                    pricing.global_discount_enabled = 1;
                    pricing.global_discount = pricing.site_discount;
                    model_pricing_dirty = true;
                }
                if pricing.discount_schedule != next_sched {
                    pricing.discount_schedule = next_sched;
                    model_pricing_dirty = true;
                }
            } else if next_sched.is_empty() && is_source_synced_schedule(&pricing.discount_schedule)
            {
                pricing.discount_schedule.clear();
                model_pricing_dirty = true;
            }
        }
    }

    // 防亏倒挂核验（统一走 evaluate_local_pricing_guard 单一事实来源）
    let (effective_cost, current_moment_cost, inverted) = evaluate_local_pricing_guard(
        profile,
        sync_sched,
        base_inflation,
        effective_fx,
        pricing,
        current_dt,
        current_weekday,
    );

    let (mut next_active, mut cost_inverted) = (prev_active, 0_i64);
    if inverted {
        match eff_guard {
            EffectivePriceGuard::AutoRaiseBoth | EffectivePriceGuard::AutoRaiseFloor => {
                let raise_sell = eff_guard == EffectivePriceGuard::AutoRaiseBoth;
                if let (Some(eff_cost), Some(cur_cost), Some(inf)) =
                    (effective_cost, current_moment_cost, base_inflation)
                {
                    // AutoRaiseBoth 按加点/系数公式同步提底价和销售价；
                    // AutoRaiseFloor 仅按成本保本线提底价防亏（原零售价高于成本则不动；若已开全站折扣且低于新底价，仅托平至成本以保证满足「全站折扣 >= API限价」模型校验约束）
                    let raised = if raise_sell {
                        compute_guarded_discount(eff_cost, markup_mode, markup_value)
                    } else {
                        sanitize_positive_f64(eff_cost, 1.0)
                    };
                    if raise_sell {
                        if pricing.global_discount_enabled != 1 {
                            pricing.global_discount_enabled = 1;
                            pricing.global_discount = raised;
                        } else if pricing.global_discount < raised {
                            pricing.global_discount = raised;
                        }
                    } else if pricing.global_discount_enabled == 1
                        && pricing.global_discount < raised
                    {
                        pricing.global_discount = raised;
                    }
                    if pricing.voucher_site_discount_enabled == 1
                        && pricing.voucher_site_discount < raised
                    {
                        pricing.voucher_site_discount = raised;
                    }
                    pricing.site_discount = raised;
                    pricing.site_discount_enabled = 1;
                    if sync_sched
                        && allow_price_drop
                        && profile.has_dynamic_schedule()
                        && schedule_managed_or_empty
                    {
                        if pricing.global_discount_enabled != 1 {
                            pricing.global_discount_enabled = 1;
                            pricing.global_discount = pricing.site_discount;
                        } else if pricing.global_discount < raised {
                            pricing.global_discount = raised;
                        }
                        let reg_global_for_sched = if pricing.global_discount_enabled == 1 {
                            pricing.global_discount
                        } else {
                            pricing.site_discount
                        };
                        pricing.discount_schedule = build_local_discount_schedule_from_upstream(
                            profile,
                            effective_fx,
                            inf,
                            pricing.site_discount,
                            reg_global_for_sched,
                            markup_mode,
                            markup_value,
                            site_tz,
                        );
                    }
                    let still_future_inverted = !(sync_sched
                        && is_source_synced_schedule(&pricing.discount_schedule))
                        && min_active_schedule_floor(
                            &pricing.discount_schedule,
                            pricing.site_discount_enabled,
                            pricing.site_discount,
                            current_dt,
                        )
                        .is_some_and(|mf| mf < eff_cost - 1e-6);
                    if pricing.effective_floor(current_dt, current_weekday) < cur_cost - 1e-6
                        || still_future_inverted
                    {
                        // 本站自定义限时/时段折扣仍在拉低底价：不破坏运营活动配置，直接暂停路由止损
                        next_active = 0;
                        cost_inverted = 1;
                    } else {
                        model_pricing_dirty = true;
                        cost_inverted = 0;
                        next_active =
                            resolve_next_binding_active_on_edit(prev_active, prev_cost_inverted, 0);
                    }
                } else {
                    // 本站计费规则对应单价为 0 或口径不匹配，无法通过抬高倍率兜底，强制标记倒挂并暂停
                    next_active = 0;
                    cost_inverted = 1;
                }
            }
            EffectivePriceGuard::AutoPause => {
                next_active = 0;
                cost_inverted = 1;
            }
            EffectivePriceGuard::Warn => {
                cost_inverted = 1;
            }
        }
    } else if prev_cost_inverted == 1 && prev_active == 0 {
        // 上游降价、活动到期或本站自动/手动调高售价后倒挂解除，对称恢复上架路由
        next_active = 1;
    }

    ReconcilePricingOutcome {
        model_pricing_dirty,
        next_active,
        cost_inverted,
    }
}

/// 将存量未折算计费单价时的手工 `discount_schedule` 倍率整体按 `factor`（即 `1 / effective_fx`）等比缩放，
/// 使历史跨币种模型在镜像计费规则折算为本站币种单价后，手工活动折扣的最终人民币售价保持 100% 等价。
pub(crate) fn rescale_discount_schedule_json(raw: &str, factor: f64) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !factor.is_finite()
        || factor <= 0.0
        || (factor - 1.0).abs() <= 1e-9
    {
        return raw.to_string();
    }
    let Ok(mut val) = serde_json::from_str::<Value>(trimmed) else {
        return raw.to_string();
    };
    let rescale_field = |obj: &mut serde_json::Map<String, Value>, key: &str| {
        if let Some(v) = obj.get(key).and_then(Value::as_f64) {
            if v.is_finite() && v > 0.0 {
                obj.insert(key.to_string(), json!(sanitize_positive_f64(v * factor, v)));
            }
        }
    };
    if let Some(obj) = val.as_object_mut() {
        if let Some(slots) = obj.get_mut("slots").and_then(Value::as_array_mut) {
            for s in slots.iter_mut() {
                if let Some(so) = s.as_object_mut() {
                    rescale_field(so, "site_discount");
                    rescale_field(so, "global_discount");
                }
            }
        }
        if let Some(lim) = obj.get_mut("limited").and_then(Value::as_object_mut) {
            rescale_field(lim, "site_discount");
            rescale_field(lim, "discount");
            for map_key in ["resolution_site_discounts", "resolution_discounts"] {
                if let Some(rmap) = lim.get_mut(map_key).and_then(Value::as_object_mut) {
                    for rv in rmap.values_mut() {
                        if let Some(v) = rv.as_f64().filter(|x| x.is_finite() && *x > 0.0) {
                            *rv = json!(sanitize_positive_f64(v * factor, v));
                        }
                    }
                }
            }
        }
        return val.to_string();
    }
    raw.to_string()
}

/// 一次性归一化存量跨币种绑定（`billing_currency_version = 0`）的旧汇率倍率：
/// 当本源镜像计费规则首次按 `effective_fx` 折算为本站币种单价后，将模型原先乘过 `effective_fx` 的各项折扣与加点同步除以 `effective_fx`，
/// 确保用户侧实付金额 100% 连续无跳变。
#[allow(clippy::too_many_arguments)]
pub(crate) fn normalize_legacy_fx_discounts(
    effective_fx: f64,
    pricing: &mut LocalPricingRow,
    markup_mode: &str,
    markup_value: &mut f64,
    cache_read_site_discount: &mut f64,
    cache_read_site_discount_enabled: i64,
    cache_read_global_discount: &mut f64,
    cache_read_global_discount_enabled: i64,
    cache_read_voucher_site_discount: &mut f64,
    cache_read_voucher_site_discount_enabled: i64,
) -> bool {
    if !effective_fx.is_finite() || effective_fx <= 0.0 || (effective_fx - 1.0).abs() <= 1e-6 {
        return false;
    }
    let inv_fx = 1.0 / effective_fx;
    let norm_disc = |en: i64, val: &mut f64| {
        if en == 1 || (effective_fx > 1.0 + 1e-6 && *val > 1.0 + 1e-6) {
            *val = sanitize_positive_f64(*val * inv_fx, 1.0);
        }
    };
    norm_disc(pricing.site_discount_enabled, &mut pricing.site_discount);
    norm_disc(pricing.global_discount_enabled, &mut pricing.global_discount);
    norm_disc(
        pricing.voucher_site_discount_enabled,
        &mut pricing.voucher_site_discount,
    );
    norm_disc(cache_read_site_discount_enabled, cache_read_site_discount);
    norm_disc(
        cache_read_global_discount_enabled,
        cache_read_global_discount,
    );
    norm_disc(
        cache_read_voucher_site_discount_enabled,
        cache_read_voucher_site_discount,
    );
    if markup_mode == MARKUP_ADD && markup_value.is_finite() && *markup_value > 0.0 {
        *markup_value = round4_non_neg(*markup_value * inv_fx);
    }
    if !pricing.discount_schedule.trim().is_empty()
        && !is_source_synced_schedule(&pricing.discount_schedule)
    {
        pricing.discount_schedule =
            rescale_discount_schedule_json(&pricing.discount_schedule, inv_fx);
    }
    true
}

/// 若该源仍存在可迁移的未归一化历史绑定（`billing_currency_version = 0` 且在架且已有快照），
/// 基于本地快照先完成一次全源原子迁移（0 上游 HTTP）。
pub(crate) async fn ensure_source_billing_currency_migrated(state: &Arc<AppState>, source_id: i64) {
    let has_legacy: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS( \
             SELECT 1 FROM tkeapi_model_source_bindings b \
             INNER JOIN tkeapi_model_sources s ON s.id = b.source_id \
             WHERE b.source_id = ? AND b.billing_currency_version = 0 AND b.remote_missing = 0 \
               AND TRIM(COALESCE(s.models_snapshot_json, '')) NOT IN ('', '[]') \
         )",
    ))
    .bind(source_id)
    .fetch_one(&state.db.pool)
    .await
    .unwrap_or(false);
    if has_legacy {
        reconcile_source_from_cached_snapshot(state, source_id).await;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReconcileTrigger {
    /// 后台定时巡检：按单模型 `auto_sync_minutes` 与 `last_price_synced_at` 判断是否执行自动调价（`0` 例外关闭跳过调价）
    AutoPatrol,
    /// 全源手动同步：对开启自动同步的模型立即对账，但对显式设为 `auto_sync_minutes = 0`（例外关闭）的模型不覆盖其折扣
    SourceSync,
    /// 本地源配置/汇率变更重算（0 上游 HTTP）：刷新镜像计费规则汇率折算，但对 `auto_sync_minutes = 0` 的模型不改写其折扣
    SourceConfigChange,
    /// 单模型手动刷新：管理员显式刷新该单模型，无条件执行完整对账并推进 `last_price_synced_at`
    SingleModelManual,
}

pub async fn reconcile_bindings_after_sync(
    state: &Arc<AppState>,
    source_id: i64,
    remote_models: &[Value],
) -> AppResult<()> {
    reconcile_bindings_after_sync_scoped(
        state,
        source_id,
        remote_models,
        None,
        ReconcileTrigger::SourceSync,
    )
    .await
}

pub(crate) async fn reconcile_bindings_after_patrol(
    state: &Arc<AppState>,
    source_id: i64,
    remote_models: &[Value],
) -> AppResult<()> {
    reconcile_bindings_after_sync_scoped(
        state,
        source_id,
        remote_models,
        None,
        ReconcileTrigger::AutoPatrol,
    )
    .await
}

pub(crate) async fn reconcile_single_binding_after_sync(
    state: &Arc<AppState>,
    source_id: i64,
    remote_models: &[Value],
    target_mid: &str,
    target_model_id: &str,
) -> AppResult<()> {
    // 若该源尚存历史未迁移的共用 PID 绑定，先全源对齐一次（防单模型提前放大共用规则导致兄弟模型倍率未同步缩小），再继续用本次最新远端数据对账目标模型
    ensure_source_billing_currency_migrated(state, source_id).await;
    reconcile_bindings_after_sync_scoped(
        state,
        source_id,
        remote_models,
        Some((target_mid, target_model_id)),
        ReconcileTrigger::SingleModelManual,
    )
    .await
}

/// 批量查询同时还绑定了其他已启用且开启自动防亏/自动价格同步上游源的本地模型集合（用于巡检期间收口为只升不降防双源价格乒乓）。
async fn load_shared_auto_raise_models(
    db: &crate::db::Database,
    source_id: i64,
    local_model_ids: &[i64],
) -> HashSet<i64> {
    let rows: Vec<(i64, String, String, i64)> = sqlx::query_as(&db.format_query(
        "SELECT b.local_model_id, \
                COALESCE(s.price_guard_mode, 'warn'), \
                COALESCE(b.markup_mode, 'fixed'), \
                COALESCE(b.auto_raise_both_mode, 0) \
         FROM tkeapi_model_source_bindings b \
         INNER JOIN tkeapi_model_sources s ON s.id = b.source_id \
         WHERE b.local_model_id = ANY(?) \
           AND b.source_id <> ? \
           AND COALESCE(s.is_enabled, 1) = 1 \
           AND COALESCE(b.remote_missing, 0) = 0",
    ))
    .bind(local_model_ids)
    .bind(source_id)
    .fetch_all(&db.pool)
    .await
    .unwrap_or_default();

    rows.into_iter()
        .filter(|(_, guard, mode, arb)| {
            matches!(
                resolve_effective_price_guard(guard, mode, *arb),
                EffectivePriceGuard::AutoRaiseFloor | EffectivePriceGuard::AutoRaiseBoth
            )
        })
        .map(|(local_model_id, ..)| local_model_id)
        .collect()
}

async fn reconcile_bindings_after_sync_scoped(
    state: &Arc<AppState>,
    source_id: i64,
    remote_models: &[Value],
    single_scope: Option<(&str, &str)>,
    trigger: ReconcileTrigger,
) -> AppResult<()> {
    let row = super::sources::load_source_by_id(state, source_id).await?;
    let currency_ctx = resolve_source_currency_context(state, &row).await;
    let effective_fx = currency_ctx.effective_currency_rate;
    #[derive(sqlx::FromRow)]
    struct BindingWithPricingRow {
        id: i64,
        remote_mid: String,
        remote_model_id: String,
        local_model_id: i64,
        markup_mode: String,
        markup_value: f64,
        last_remote_effective_discount: Option<f64>,
        cost_inverted: i64,
        remote_missing: i64,
        is_active: i64,
        #[sqlx(default)]
        sync_discount_schedule: i64,
        #[sqlx(default)]
        auto_raise_both_mode: i64,
        #[sqlx(default)]
        auto_sync_minutes: i64,
        #[sqlx(default)]
        last_price_synced_at: Option<DbTs>,
        #[sqlx(default)]
        billing_currency_version: i64,
        model_exists: Option<i64>,
        local_provider_id: Option<i64>,
        local_type_id: Option<i64>,
        billing_rule_id: Option<i64>,
        l_pid: Option<String>,
        l_is_system: Option<i64>,
        l_is_active: Option<i64>,
        l_billing_type: Option<String>,
        l_billing_rule: Option<String>,
        l_prompt: Option<f64>,
        l_comp: Option<f64>,
        l_cached: Option<f64>,
        l_claude_cc: Option<f64>,
        l_claude_cr: Option<f64>,
        l_fixed: Option<f64>,
        l_dur: Option<f64>,
        l_pricing_tiers: Option<String>,
        l_extended_config: Option<String>,
        #[sqlx(default)]
        cache_read_site_discount: f64,
        #[sqlx(default)]
        cache_read_site_discount_enabled: i64,
        #[sqlx(default)]
        cache_read_global_discount: f64,
        #[sqlx(default)]
        cache_read_global_discount_enabled: i64,
        #[sqlx(default)]
        cache_read_voucher_site_discount: f64,
        #[sqlx(default)]
        cache_read_voucher_site_discount_enabled: i64,
        #[sqlx(flatten)]
        pricing: LocalPricingRow,
    }

    let mut bindings: Vec<BindingWithPricingRow> = sqlx::query_as(&state.db.format_query(
        r#"SELECT b.id, b.remote_mid, b.remote_model_id, b.local_model_id,
                  b.markup_mode, b.markup_value, b.last_remote_effective_discount,
                  b.cost_inverted, b.remote_missing, b.is_active,
                  COALESCE(b.sync_discount_schedule, 1) AS sync_discount_schedule,
                  COALESCE(b.auto_raise_both_mode, 0) AS auto_raise_both_mode,
                  COALESCE(b.auto_sync_minutes, -1) AS auto_sync_minutes,
                  b.last_price_synced_at,
                  COALESCE(b.billing_currency_version, 0) AS billing_currency_version,
                  m.id AS model_exists,
                  m.provider_id AS local_provider_id,
                  m.type_id AS local_type_id,
                  m.billing_rule_id,
                  br.pid AS l_pid,
                  br.is_system AS l_is_system,
                  br.is_active AS l_is_active,
                  br.billing_type AS l_billing_type,
                  br.billing_rule AS l_billing_rule,
                  br.prompt_rate AS l_prompt,
                  br.completion_rate AS l_comp,
                  br.cached_rate AS l_cached,
                  br.claude_cache_creation_rate AS l_claude_cc,
                  br.claude_cache_read_rate AS l_claude_cr,
                  br.fixed_rate AS l_fixed,
                  br.duration_rate AS l_dur,
                  br.pricing_tiers AS l_pricing_tiers,
                  br.extended_config AS l_extended_config,
                  COALESCE(m.cache_read_site_discount, 1.0) AS cache_read_site_discount,
                  COALESCE(m.cache_read_site_discount_enabled, 0)::bigint AS cache_read_site_discount_enabled,
                  COALESCE(m.cache_read_global_discount, 1.0) AS cache_read_global_discount,
                  COALESCE(m.cache_read_global_discount_enabled, 0)::bigint AS cache_read_global_discount_enabled,
                  COALESCE(m.cache_read_voucher_site_discount, 1.0) AS cache_read_voucher_site_discount,
                  COALESCE(m.cache_read_voucher_site_discount_enabled, 0)::bigint AS cache_read_voucher_site_discount_enabled,
                  COALESCE(m.site_discount, 1.0) AS site_discount,
                  COALESCE(m.site_discount_enabled, 0) AS site_discount_enabled,
                  COALESCE(m.global_discount, 1.0) AS global_discount,
                  COALESCE(m.global_discount_enabled, 0) AS global_discount_enabled,
                  COALESCE(m.discount_schedule, '') AS discount_schedule,
                  COALESCE(m.voucher_site_discount, 1.0) AS voucher_site_discount,
                  COALESCE(m.voucher_site_discount_enabled, 0) AS voucher_site_discount_enabled
           FROM tkeapi_model_source_bindings b
           LEFT JOIN models m ON m.id = b.local_model_id
           LEFT JOIN billing_rules br ON br.id = m.billing_rule_id
           WHERE b.source_id = ?
           ORDER BY b.id ASC"#,
    ))
    .bind(source_id)
    .fetch_all(&state.db.pool)
    .await?;

    if let Some((t_mid, t_model_id)) = single_scope {
        let mid_needle = t_mid.trim();
        let id_needle = t_model_id.trim();
        bindings.retain(|b| {
            if !mid_needle.is_empty() {
                b.remote_mid.trim().eq_ignore_ascii_case(mid_needle)
            } else {
                !id_needle.is_empty() && b.remote_model_id.trim().eq_ignore_ascii_case(id_needle)
            }
        });
        if bindings.is_empty() {
            return Ok(());
        }
    } else if bindings.is_empty() {
        let _ = sync_managed_channel_with_row(state, &row).await;
        return Ok(());
    }

    let mut by_mid: HashMap<&str, &Value> = HashMap::with_capacity(remote_models.len());
    for m in remote_models {
        if let Some(mid) = m
            .get("mid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            by_mid.insert(mid, m);
        }
    }

    let allowed_models = parse_allowed_models(&row.llm_token_allowed_models);
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let current_dt = crate::models::site_now_naive(site_tz.as_ref());
    let current_weekday = current_dt.weekday();

    let local_model_ids: Vec<i64> = bindings.iter().map(|b| b.local_model_id).collect();
    let shared_auto_raise_models =
        load_shared_auto_raise_models(&state.db, source_id, &local_model_ids).await;

    let mut any_model_changed = false;
    let mut channel_dirty = single_scope.is_none();
    let mut any_br_rebound = false;
    let mut billing_changed_local_models: Vec<i64> = Vec::new();
    // 缓存本次巡检已原位同步的 (br_id, expected_pid) -> (changed, post_sync_snapshot)，
    // 严格按 PID 区分，避免上游将共用某规则的其中一个模型切换至新 PID 时被跳过或写坏旧规则。
    let mut synced_br_cache: HashMap<(i64, String), (bool, LocalBillingSnapshot)> = HashMap::new();
    for mut b in bindings {
        let b_mid = b.remote_mid.trim();
        let Some(rm) = by_mid.get(b_mid).copied().or_else(|| {
            (!b_mid.is_empty()).then(|| {
                remote_models.iter().find(|m| {
                    m.get("mid")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .is_some_and(|mid| mid.eq_ignore_ascii_case(b_mid))
                })
            })?
        }) else {
            if b.remote_missing != 1 {
                sqlx::query(&state.db.format_query(
                    "UPDATE tkeapi_model_source_bindings SET remote_missing = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                ))
                .bind(b.id)
                .execute(&state.db.pool)
                .await?;
                any_model_changed = true;
                channel_dirty = true;
            }
            continue;
        };

        let remote_model_id = rm
            .get("model_id")
            .and_then(Value::as_str)
            .unwrap_or(&b.remote_model_id)
            .trim();
        let billing_invalid = rm
            .get("billing_invalid")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let remote_missing =
            i64::from(billing_invalid || !allowed_models_match(&allowed_models, remote_model_id));

        let profile = extract_upstream_discount_profile(rm);
        let remote_eff = profile.current_effective_discount;

        // 若本地模型已被删除则顺手清理历史残留脏绑定
        if b.model_exists.is_none() {
            let _ = sqlx::query(
                &state
                    .db
                    .format_query("DELETE FROM tkeapi_model_source_bindings WHERE id = ?"),
            )
            .bind(b.id)
            .execute(&state.db.pool)
            .await;
            channel_dirty = true;
            continue;
        }

        let is_legacy_fx_migration = b.billing_currency_version == 0;
        let now_utc = Utc::now();
        let should_sync_pricing = match trigger {
            ReconcileTrigger::SingleModelManual => true,
            ReconcileTrigger::SourceSync | ReconcileTrigger::SourceConfigChange => {
                normalize_binding_auto_sync_minutes(b.auto_sync_minutes) != BINDING_AUTO_SYNC_OFF
            }
            ReconcileTrigger::AutoPatrol => is_binding_auto_sync_due(
                b.auto_sync_minutes,
                row.auto_sync_interval_minutes,
                b.last_price_synced_at.as_ref().and_then(|t| t.to_utc()),
                now_utc,
            ),
        };
        let should_sync_owned_br = should_sync_pricing
            || is_legacy_fx_migration
            || trigger == ReconcileTrigger::SourceConfigChange;

        // 若该模型使用的是本源镜像计费规则（is_system = 0 且 pid = "{source_code}-..."）：
        // - 同 PID 原位刷新上游最新原价/阶梯/扩展配置并恢复启用态；
        // - 上游将该模型切至另一 PID 时，不篡改旧规则，自动改绑至新 PID 规则保护同源共用模型；
        // - 单模型例外关闭自动同步或巡检未到期的绑定跳过镜像更新（首次币种归一化或源汇率改动除外）。
        let mut owned_br_synced = false;
        let mut post_sync_billing: Option<LocalBillingSnapshot> = None;
        if !billing_invalid {
            if let Some(br_id) = b.billing_rule_id {
                let expected_pid = resolve_expected_source_billing_pid(&row.source_code, rm);
                let cache_key = (br_id, expected_pid);
                if let Some((cached_changed, cached_snap)) = synced_br_cache.get(&cache_key) {
                    owned_br_synced = true;
                    post_sync_billing = Some(cached_snap.clone());
                    if *cached_changed {
                        billing_changed_local_models.push(b.local_model_id);
                    }
                } else if should_sync_owned_br {
                    let known_meta = b
                        .l_pid
                        .as_deref()
                        .map(|p| (p, b.l_is_system.unwrap_or(0)));
                    match sync_source_owned_billing_rule_from_upstream(
                        state,
                        &row.source_code,
                        br_id,
                        known_meta,
                        rm,
                        b.local_provider_id,
                        b.local_type_id,
                        site_tz.as_ref(),
                        effective_fx,
                        true,
                    )
                    .await?
                    {
                        OwnedBillingSyncOutcome::SyncedInPlace { changed, snapshot } => {
                            synced_br_cache.insert(cache_key, (changed, snapshot.clone()));
                            owned_br_synced = true;
                            post_sync_billing = Some(snapshot);
                            if changed {
                                any_model_changed = true;
                                billing_changed_local_models.push(b.local_model_id);
                            }
                        }
                        OwnedBillingSyncOutcome::Rebound {
                            new_billing_rule_id,
                            snapshot,
                        } => {
                            sqlx::query(&state.db.format_query(
                                "UPDATE models SET billing_rule_id = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                            ))
                            .bind(new_billing_rule_id)
                            .bind(b.local_model_id)
                            .execute(&state.db.pool)
                            .await?;
                            owned_br_synced = true;
                            any_br_rebound = true;
                            any_model_changed = true;
                            post_sync_billing = Some(snapshot);
                            billing_changed_local_models.push(b.local_model_id);
                        }
                        OwnedBillingSyncOutcome::NotSourceOwned => {}
                    }
                }
            }
        }

        // 统一使用同步后最新计费规则快照（非本源规则且本地规则已停用/清空时按全 0 快照比对，与中继 `is_active = 1` 契约一致）
        let effective_local_billing = if let Some(fresh) = post_sync_billing {
            fresh
        } else if b.billing_rule_id.is_some() && b.l_is_active == Some(1) {
            LocalBillingSnapshot {
                billing_type: b.l_billing_type.clone().unwrap_or_default(),
                billing_rule: b.l_billing_rule.clone().unwrap_or_default(),
                prompt_rate: b.l_prompt.unwrap_or(0.0),
                completion_rate: b.l_comp.unwrap_or(0.0),
                cached_rate: b.l_cached.unwrap_or(0.0),
                claude_cache_creation_rate: b.l_claude_cc.unwrap_or(0.0),
                claude_cache_read_rate: b.l_claude_cr.unwrap_or(0.0),
                fixed_rate: b.l_fixed.unwrap_or(0.0),
                duration_rate: b.l_dur.unwrap_or(0.0),
                pricing_tiers: b.l_pricing_tiers.clone().unwrap_or_default(),
                extended_config: b.l_extended_config.clone().unwrap_or_default(),
            }
        } else {
            LocalBillingSnapshot::default()
        };
        // 本源镜像计费规则已按 effective_fx 直接折算为本站币种单价，故同口径膨胀为 1.0；
        // 非本源自定义规则按「上游单价 × effective_fx vs 本站规则单价」核验，后续模型倍率统一回归纯折扣口径（fx = 1.0）。
        let base_inflation = if owned_br_synced {
            Some(1.0)
        } else {
            compute_upstream_billing_inflation_with_fx(
                rm,
                Some(&effective_local_billing),
                Some(site_tz.as_ref()),
                effective_fx,
            )
        };
        let legacy_pricing_dirty = if b.billing_currency_version == 0 && owned_br_synced {
            normalize_legacy_fx_discounts(
                effective_fx,
                &mut b.pricing,
                &b.markup_mode,
                &mut b.markup_value,
                &mut b.cache_read_site_discount,
                b.cache_read_site_discount_enabled,
                &mut b.cache_read_global_discount,
                b.cache_read_global_discount_enabled,
                &mut b.cache_read_voucher_site_discount,
                b.cache_read_voucher_site_discount_enabled,
            )
        } else {
            false
        };
        let force_sync_dirty = should_sync_pricing
            && row.auto_price_sync == 1
            && (b.markup_mode != MARKUP_SYNC
                || b.markup_value.abs() > 1e-9
                || b.sync_discount_schedule != 1
                || b.auto_raise_both_mode != AUTO_RAISE_BOTH_INHERIT);
        if force_sync_dirty {
            b.markup_mode = MARKUP_SYNC.to_string();
            b.markup_value = 0.0;
            b.sync_discount_schedule = 1;
            b.auto_raise_both_mode = AUTO_RAISE_BOTH_INHERIT;
        }
        let sync_sched = b.sync_discount_schedule == 1;

        let allow_price_drop = !shared_auto_raise_models.contains(&b.local_model_id);
        let (
            model_pricing_dirty,
            next_active,
            cost_inverted,
            cr_site_floor,
            cr_global_floor,
            eff_cr_site,
            eff_cr_global,
            eff_cr_voucher,
            eff_voucher_cr_floor,
            sync_cr_target,
            raise_cr_site,
            raise_cr_global,
            raise_cr_voucher,
            cache_read_needs_raise,
        ) = if should_sync_pricing {
            let ReconcilePricingOutcome {
                model_pricing_dirty,
                mut next_active,
                mut cost_inverted,
            } = reconcile_binding_pricing_step(
                &row.price_guard_mode,
                &b.markup_mode,
                b.markup_value,
                b.auto_raise_both_mode,
                sync_sched,
                b.is_active,
                b.cost_inverted,
                &profile,
                base_inflation,
                1.0,
                site_tz.as_ref(),
                current_dt,
                current_weekday,
                allow_price_drop,
                &mut b.pricing,
            );

            let eff_guard = resolve_effective_price_guard(
                &row.price_guard_mode,
                &b.markup_mode,
                b.auto_raise_both_mode,
            );
            let cr_guard = compute_cache_read_guard_floor(
                &profile,
                base_inflation,
                1.0,
                eff_guard,
                &b.markup_mode,
                b.markup_value,
            );
            let (cr_site_floor, cr_global_floor, cr_voucher_floor) = compute_cache_read_floors(
                b.pricing.site_discount,
                b.pricing.site_discount_enabled,
                b.pricing.global_discount,
                b.pricing.voucher_site_discount,
                cr_guard,
            );
            let is_chat_cr = is_remote_chat_cache_read(rm, &effective_local_billing);
            let (eff_cr_site, eff_cr_voucher) = effective_cache_read_floor_pair(
                &b.pricing,
                b.cache_read_site_discount,
                b.cache_read_site_discount_enabled,
                b.cache_read_voucher_site_discount,
                b.cache_read_voucher_site_discount_enabled,
            );
            let eff_cr_global = if b.cache_read_global_discount_enabled == 1 {
                crate::models::normalize_positive_discount(b.cache_read_global_discount)
            } else {
                crate::models::normalize_positive_discount(b.pricing.global_discount)
            };
            let sync_cr_target = (allow_price_drop && is_price_sync_mode(&b.markup_mode) && is_chat_cr)
                .then(|| {
                    base_inflation.map(|inf| {
                        compute_price_sync_cache_read_target(
                            &profile,
                            inf,
                            1.0,
                            b.pricing.site_discount,
                            b.pricing.global_discount,
                        )
                    })
                })
                .flatten();
            let is_auto_raise = matches!(
                eff_guard,
                EffectivePriceGuard::AutoRaiseBoth | EffectivePriceGuard::AutoRaiseFloor
            );
            let raise_cr_site = sync_cr_target.is_none()
                && is_auto_raise
                && is_chat_cr
                && b.pricing.site_discount_enabled == 1
                && eff_cr_site < cr_site_floor - 1e-6;
            let raise_cr_global = sync_cr_target.is_none()
                && is_auto_raise
                && is_chat_cr
                && b.pricing.global_discount_enabled == 1
                && eff_cr_global < cr_global_floor - 1e-6;
            let eff_voucher_cr_floor = sync_cr_target
                .map(|t| b.pricing.voucher_site_discount.max(t.site_discount))
                .unwrap_or(cr_voucher_floor);
            let raise_cr_voucher = is_auto_raise
                && is_chat_cr
                && b.pricing.voucher_site_discount_enabled == 1
                && eff_cr_voucher < eff_voucher_cr_floor - 1e-6;
            let sync_cr_dirty = sync_cr_target.is_some_and(|t| {
                b.cache_read_site_discount_enabled != t.site_enabled
                    || (b.cache_read_site_discount - t.site_discount).abs() > 1e-6
                    || b.cache_read_global_discount_enabled != t.global_enabled
                    || (b.cache_read_global_discount - t.global_discount).abs() > 1e-6
            });
            let cache_read_needs_raise =
                sync_cr_dirty || raise_cr_site || raise_cr_global || raise_cr_voucher;
            if cost_inverted == 0
                && matches!(eff_guard, EffectivePriceGuard::AutoPause | EffectivePriceGuard::Warn)
                && is_chat_cache_read_floor_inverted(
                    rm,
                    &effective_local_billing,
                    &profile,
                    base_inflation,
                    1.0,
                    &b.pricing,
                    (eff_cr_site, eff_cr_voucher),
                )
            {
                cost_inverted = 1;
                if eff_guard == EffectivePriceGuard::AutoPause {
                    next_active = 0;
                }
            }
            (
                model_pricing_dirty,
                next_active,
                cost_inverted,
                cr_site_floor,
                cr_global_floor,
                eff_cr_site,
                eff_cr_global,
                eff_cr_voucher,
                eff_voucher_cr_floor,
                sync_cr_target,
                raise_cr_site,
                raise_cr_global,
                raise_cr_voucher,
                cache_read_needs_raise,
            )
        } else {
            // 单模型例外关闭自动同步或未达独立同步周期：不自动修改任何售卖折扣，仅只读核验倒挂预警（源为 auto_pause 时保本止损）
            let (_, _, reg_inv) = evaluate_local_pricing_guard(
                &profile,
                sync_sched,
                base_inflation,
                1.0,
                &b.pricing,
                current_dt,
                current_weekday,
            );
            let (eff_cr_site, eff_cr_voucher) = effective_cache_read_floor_pair(
                &b.pricing,
                b.cache_read_site_discount,
                b.cache_read_site_discount_enabled,
                b.cache_read_voucher_site_discount,
                b.cache_read_voucher_site_discount_enabled,
            );
            let eff_cr_global = if b.cache_read_global_discount_enabled == 1 {
                crate::models::normalize_positive_discount(b.cache_read_global_discount)
            } else {
                crate::models::normalize_positive_discount(b.pricing.global_discount)
            };
            let inv = reg_inv
                || is_chat_cache_read_floor_inverted(
                    rm,
                    &effective_local_billing,
                    &profile,
                    base_inflation,
                    1.0,
                    &b.pricing,
                    (eff_cr_site, eff_cr_voucher),
                );
            let cost_inverted = i64::from(inv);
            let next_active = if cost_inverted == 1
                && normalize_price_guard_mode(Some(&row.price_guard_mode)) == PRICE_GUARD_AUTO_PAUSE
            {
                0_i64
            } else {
                resolve_next_binding_active_on_edit(b.is_active, b.cost_inverted, cost_inverted)
            };
            (
                false,
                next_active,
                cost_inverted,
                b.pricing.site_discount,
                b.pricing.global_discount,
                eff_cr_site,
                eff_cr_global,
                eff_cr_voucher,
                b.pricing.voucher_site_discount,
                None,
                false,
                false,
                false,
                false,
            )
        };

        if legacy_pricing_dirty || model_pricing_dirty || cache_read_needs_raise {
            let (next_cr_site_en, next_cr_site, next_cr_global_en, next_cr_global) =
                if let Some(t) = sync_cr_target {
                    (
                        t.site_enabled,
                        t.site_discount,
                        t.global_enabled,
                        t.global_discount,
                    )
                } else {
                    let s_en = if raise_cr_site {
                        1_i64
                    } else {
                        b.cache_read_site_discount_enabled
                    };
                    let s_val = if raise_cr_site {
                        eff_cr_site.max(cr_site_floor)
                    } else if s_en == 1 {
                        eff_cr_site
                    } else {
                        b.pricing.site_discount
                    };
                    let g_en = if raise_cr_global {
                        1_i64
                    } else {
                        b.cache_read_global_discount_enabled
                    };
                    let g_val = if raise_cr_global {
                        eff_cr_global.max(cr_global_floor)
                    } else if g_en == 1 {
                        eff_cr_global
                    } else {
                        b.pricing.global_discount
                    };
                    (s_en, s_val, g_en, g_val)
                };
            let next_cr_voucher_en = if raise_cr_voucher {
                1_i64
            } else {
                b.cache_read_voucher_site_discount_enabled
            };
            let next_cr_voucher = if raise_cr_voucher {
                eff_cr_voucher.max(eff_voucher_cr_floor)
            } else if next_cr_voucher_en == 1 {
                eff_cr_voucher
            } else {
                b.pricing.voucher_site_discount
            };
            sqlx::query(&state.db.format_query(
                "UPDATE models SET site_discount = ?, site_discount_enabled = ?, \
                        global_discount = ?, global_discount_enabled = ?, \
                        voucher_site_discount = ?, \
                        cache_read_site_discount = ?, cache_read_site_discount_enabled = ?, \
                        cache_read_global_discount = ?, cache_read_global_discount_enabled = ?, \
                        cache_read_voucher_site_discount = ?, cache_read_voucher_site_discount_enabled = ?, \
                        discount_schedule = ?, \
                        updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ?",
            ))
            .bind(b.pricing.site_discount)
            .bind(b.pricing.site_discount_enabled)
            .bind(b.pricing.global_discount)
            .bind(b.pricing.global_discount_enabled)
            .bind(b.pricing.voucher_site_discount)
            .bind(next_cr_site)
            .bind(next_cr_site_en)
            .bind(next_cr_global)
            .bind(next_cr_global_en)
            .bind(next_cr_voucher)
            .bind(next_cr_voucher_en)
            .bind(&b.pricing.discount_schedule)
            .bind(b.local_model_id)
            .execute(&state.db.pool)
            .await?;
            any_model_changed = true;
            billing_changed_local_models.push(b.local_model_id);
        }

        let stamp_price_synced_at = should_sync_pricing
            && matches!(
                trigger,
                ReconcileTrigger::AutoPatrol
                    | ReconcileTrigger::SourceSync
                    | ReconcileTrigger::SingleModelManual
            );
        let next_last_remote_disc = if should_sync_pricing || b.last_remote_effective_discount.is_none() {
            remote_eff
        } else {
            b.last_remote_effective_discount.unwrap_or(remote_eff)
        };
        let next_billing_currency_version = if billing_invalid {
            b.billing_currency_version
        } else {
            1_i64
        };
        let binding_unchanged = !force_sync_dirty
            && !legacy_pricing_dirty
            && !stamp_price_synced_at
            && b.billing_currency_version == next_billing_currency_version
            && b.remote_model_id == remote_model_id
            && b.last_remote_effective_discount
                .is_some_and(|v| (v - next_last_remote_disc).abs() <= 1e-9)
            && b.cost_inverted == cost_inverted
            && b.remote_missing == remote_missing
            && b.is_active == next_active;
        if !binding_unchanged {
            sqlx::query(&state.db.format_query(
                "UPDATE tkeapi_model_source_bindings SET \
                    remote_model_id = ?, markup_mode = ?, markup_value = ?, \
                    sync_discount_schedule = ?, auto_raise_both_mode = ?, \
                    last_remote_effective_discount = ?, \
                    cost_inverted = ?, remote_missing = ?, is_active = ?, \
                    billing_currency_version = ?, \
                    last_price_synced_at = CASE WHEN ? THEN CURRENT_TIMESTAMP ELSE last_price_synced_at END, \
                    updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ?",
            ))
            .bind(remote_model_id)
            .bind(&b.markup_mode)
            .bind(b.markup_value)
            .bind(b.sync_discount_schedule)
            .bind(b.auto_raise_both_mode)
            .bind(next_last_remote_disc)
            .bind(cost_inverted)
            .bind(remote_missing)
            .bind(next_active)
            .bind(next_billing_currency_version)
            .bind(stamp_price_synced_at)
            .bind(b.id)
            .execute(&state.db.pool)
            .await?;
            if b.remote_model_id != remote_model_id
                || b.remote_missing != remote_missing
                || b.is_active != next_active
            {
                channel_dirty = true;
            }
            if force_sync_dirty
                || b.remote_missing != remote_missing
                || b.is_active != next_active
            {
                any_model_changed = true;
            }
        }
        // 上游改名或存量重命名绑定自动同步 models.model_id_alias（仅单源唯一上游 ID 时写回）
        if sync_model_alias_for_local_model(&state.db, b.local_model_id, Some(&b.remote_model_id))
            .await?
        {
            any_model_changed = true;
            channel_dirty = true;
        }
    }

    if any_br_rebound {
        let _ = cleanup_unused_source_billing_rules(&state.db, &row.source_code, false).await;
    }
    // 多源共绑同一本地模型时：若本源变更了其计费规则原价、切绑了新规则或调低/同步了模型折扣底价，基于本地快照立即重算其他源的防亏状态
    reconcile_shared_other_sources_for_models(state, source_id, &billing_changed_local_models).await;

    if channel_dirty || any_model_changed {
        let _ = sync_managed_channel_with_row(state, &row).await?;
    }
    if any_model_changed {
        crate::api::plugins::notify_marketplace_data_changed(state).await;
    }
    Ok(())
}

/// 当指定模型源更新了本地 `models` 的计费规则或折扣限价后，若同一 `local_model_id` 还绑定了其他上游源，
/// 立即基于本地快照重算其他源绑定的防倒挂状态并同步受管渠道，杜绝多源共用模型因单源降价导致高成本源穿仓。
pub(crate) async fn reconcile_shared_other_sources_for_models(
    state: &Arc<AppState>,
    source_id: i64,
    touched_local_models: &[i64],
) {
    if touched_local_models.is_empty() {
        return;
    }
    let shared_other_sources: Vec<(i64, i64)> = sqlx::query_as(&state.db.format_query(
        "SELECT DISTINCT local_model_id, source_id FROM tkeapi_model_source_bindings \
         WHERE local_model_id = ANY(?) AND source_id <> ?",
    ))
    .bind(touched_local_models)
    .bind(source_id)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();
    if shared_other_sources.is_empty() {
        return;
    }
    let (affected_models, other_sids): (BTreeSet<i64>, BTreeSet<i64>) =
        shared_other_sources.into_iter().unzip();
    for mid in affected_models {
        reconcile_local_model_cost_guard(state, mid, None, Some(source_id)).await;
    }
    for sid in other_sids {
        let _ = super::managed::sync_managed_channel_for_source(state, sid).await;
    }
}

/// 当管理员在「模型管理」中修改本站模型的定价、计费规则或启停状态后，
/// 立即基于各上游源最近快照重算倒挂标记与绑定激活状态，实现双向实时防亏闭环。
pub(crate) async fn reconcile_local_model_cost_guard(
    state: &AppState,
    local_model_id: i64,
    explicit_active: Option<i64>,
    exclude_source_id: Option<i64>,
) {
    #[derive(sqlx::FromRow)]
    struct LocalModelGuardRow {
        is_active: i64,
        is_listed: i64,
        billing_rule_id: Option<i64>,
        l_billing_type: Option<String>,
        l_billing_rule: Option<String>,
        l_prompt: Option<f64>,
        l_comp: Option<f64>,
        l_cached: Option<f64>,
        l_claude_cc: Option<f64>,
        l_claude_cr: Option<f64>,
        l_fixed: Option<f64>,
        l_dur: Option<f64>,
        l_pricing_tiers: Option<String>,
        l_extended_config: Option<String>,
        cache_read_site_discount: f64,
        #[sqlx(default)]
        cache_read_site_discount_enabled: i64,
        cache_read_voucher_site_discount: f64,
        #[sqlx(default)]
        cache_read_voucher_site_discount_enabled: i64,
        #[sqlx(flatten)]
        pricing: LocalPricingRow,
    }

    let model_row: Option<LocalModelGuardRow> = match sqlx::query_as(&state.db.format_query(
        r#"SELECT COALESCE(m.is_active, 0) AS is_active,
                  COALESCE(m.is_listed, 0) AS is_listed,
                  m.billing_rule_id,
                  br.billing_type AS l_billing_type,
                  br.billing_rule AS l_billing_rule,
                  br.prompt_rate AS l_prompt,
                  br.completion_rate AS l_comp,
                  br.cached_rate AS l_cached,
                  br.claude_cache_creation_rate AS l_claude_cc,
                  br.claude_cache_read_rate AS l_claude_cr,
                  br.fixed_rate AS l_fixed,
                  br.duration_rate AS l_dur,
                  br.pricing_tiers AS l_pricing_tiers,
                  br.extended_config AS l_extended_config,
                  COALESCE(m.cache_read_site_discount, 1.0) AS cache_read_site_discount,
                  COALESCE(m.cache_read_site_discount_enabled, 0)::bigint AS cache_read_site_discount_enabled,
                  COALESCE(m.cache_read_voucher_site_discount, 1.0) AS cache_read_voucher_site_discount,
                  COALESCE(m.cache_read_voucher_site_discount_enabled, 0)::bigint AS cache_read_voucher_site_discount_enabled,
                  COALESCE(m.site_discount, 1.0) AS site_discount,
                  COALESCE(m.site_discount_enabled, 0) AS site_discount_enabled,
                  COALESCE(m.global_discount, 1.0) AS global_discount,
                  COALESCE(m.global_discount_enabled, 0) AS global_discount_enabled,
                  COALESCE(m.discount_schedule, '') AS discount_schedule,
                  COALESCE(m.voucher_site_discount, 1.0) AS voucher_site_discount,
                  COALESCE(m.voucher_site_discount_enabled, 0) AS voucher_site_discount_enabled
           FROM models m
           LEFT JOIN billing_rules br ON br.id = m.billing_rule_id AND br.is_active = 1
           WHERE m.id = ?"#,
    ))
    .bind(local_model_id)
    .fetch_optional(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(
                "[TkeapiModelSource] 模型变更读取定价快照失败(model_id={}): {}",
                local_model_id,
                e
            );
            return;
        }
    };
    let Some(m) = model_row else {
        return;
    };

    #[derive(sqlx::FromRow)]
    struct BindingSourceGuardRow {
        id: i64,
        remote_mid: String,
        is_active: i64,
        cost_inverted: i64,
        remote_missing: i64,
        #[sqlx(default)]
        sync_discount_schedule: i64,
        #[sqlx(default)]
        markup_mode: String,
        #[sqlx(default)]
        auto_raise_both_mode: i64,
        price_guard_mode: String,
        models_snapshot_json: String,
        remote_currency: String,
        currency_rate_mode: String,
        currency_rate: f64,
    }

    let bindings: Vec<BindingSourceGuardRow> = match sqlx::query_as(&state.db.format_query(
        r#"SELECT b.id, b.remote_mid, b.is_active, b.cost_inverted, b.remote_missing,
                  COALESCE(b.sync_discount_schedule, 1) AS sync_discount_schedule,
                  COALESCE(b.markup_mode, 'fixed') AS markup_mode,
                  COALESCE(b.auto_raise_both_mode, 0) AS auto_raise_both_mode,
                  COALESCE(s.price_guard_mode, 'warn') AS price_guard_mode,
                  COALESCE(s.models_snapshot_json, '[]') AS models_snapshot_json,
                  COALESCE(s.remote_currency, '') AS remote_currency,
                  COALESCE(s.currency_rate_mode, 'auto') AS currency_rate_mode,
                  COALESCE(s.currency_rate, 1.0) AS currency_rate
           FROM tkeapi_model_source_bindings b
           INNER JOIN tkeapi_model_sources s ON s.id = b.source_id
           WHERE b.local_model_id = ? AND b.source_id <> ?
           ORDER BY b.id ASC"#,
    ))
    .bind(local_model_id)
    .bind(exclude_source_id.unwrap_or(-1_i64))
    .fetch_all(&state.db.pool)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(
                "[TkeapiModelSource] 模型变更读取源绑定失败(model_id={}): {}",
                local_model_id,
                e
            );
            return;
        }
    };
    if bindings.is_empty() {
        return;
    }

    let local_billing = if m.billing_rule_id.is_some() && m.l_billing_type.is_some() {
        LocalBillingSnapshot {
            billing_type: m.l_billing_type.unwrap_or_default(),
            billing_rule: m.l_billing_rule.unwrap_or_default(),
            prompt_rate: m.l_prompt.unwrap_or(0.0),
            completion_rate: m.l_comp.unwrap_or(0.0),
            cached_rate: m.l_cached.unwrap_or(0.0),
            claude_cache_creation_rate: m.l_claude_cc.unwrap_or(0.0),
            claude_cache_read_rate: m.l_claude_cr.unwrap_or(0.0),
            fixed_rate: m.l_fixed.unwrap_or(0.0),
            duration_rate: m.l_dur.unwrap_or(0.0),
            pricing_tiers: m.l_pricing_tiers.unwrap_or_default(),
            extended_config: m.l_extended_config.unwrap_or_default(),
        }
    } else {
        LocalBillingSnapshot::default()
    };

    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let current_dt = crate::models::site_now_naive(site_tz.as_ref());
    let current_weekday = current_dt.weekday();

    for b in bindings {
        let remote_models = serde_json::from_str::<Vec<Value>>(&b.models_snapshot_json)
            .unwrap_or_default();
        let remote_opt = remote_models.iter().find(|rm| {
            rm.get("mid")
                .and_then(Value::as_str)
                .map(str::trim)
                .is_some_and(|mid| mid == b.remote_mid.trim())
        });

        let new_inv = if let Some(rm) = remote_opt {
            let fx_ctx = resolve_currency_context_for_pair(
                state,
                &b.remote_currency,
                &b.currency_rate_mode,
                b.currency_rate,
            )
            .await;
            let effective_fx = fx_ctx.effective_currency_rate;
            let profile = extract_upstream_discount_profile(rm);
            let sync_sched = b.sync_discount_schedule == 1;
            let base_inflation = compute_upstream_billing_inflation_with_fx(
                rm,
                Some(&local_billing),
                Some(site_tz.as_ref()),
                effective_fx,
            );
            let (_, _, reg_inv) = evaluate_local_pricing_guard(
                &profile,
                sync_sched,
                base_inflation,
                1.0,
                &m.pricing,
                current_dt,
                current_weekday,
            );
            let eff_cr_floors = effective_cache_read_floor_pair(
                &m.pricing,
                m.cache_read_site_discount,
                m.cache_read_site_discount_enabled,
                m.cache_read_voucher_site_discount,
                m.cache_read_voucher_site_discount_enabled,
            );
            let inv = reg_inv
                || is_chat_cache_read_floor_inverted(
                    rm, &local_billing, &profile, base_inflation, 1.0,
                    &m.pricing, eff_cr_floors,
                );
            i64::from(inv)
        } else {
            b.cost_inverted
        };

        let eff_guard = resolve_effective_price_guard(
            &b.price_guard_mode,
            &b.markup_mode,
            b.auto_raise_both_mode,
        );
        let next_active = if m.is_active == 0 || m.is_listed == 0 {
            0
        } else if new_inv == 1 && eff_guard != EffectivePriceGuard::Warn {
            // 除「仅预警」外，凡开启自动防亏护栏（自动暂停 / 自动提底价 / 自动提底价和销售价 / 价格同步）的绑定，
            // 因外部改价或他源降价陷入倒挂时立即暂停止损，防止下次巡检前持续倒挂接单亏损（倒挂解除后自动恢复）。
            0
        } else if b.cost_inverted == 1
            && new_inv == 0
            && b.is_active == 0
            && b.remote_missing == 0
        {
            1
        } else if explicit_active == Some(1) && new_inv == 0 && b.remote_missing == 0 {
            1
        } else {
            b.is_active
        };

        if new_inv != b.cost_inverted || next_active != b.is_active {
            if let Err(e) = sqlx::query(&state.db.format_query(
                "UPDATE tkeapi_model_source_bindings \
                 SET cost_inverted = ?, is_active = ?, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ?",
            ))
            .bind(new_inv)
            .bind(next_active)
            .bind(b.id)
            .execute(&state.db.pool)
            .await
            {
                tracing::warn!(
                    "[TkeapiModelSource] 模型变更写回防亏状态失败(binding_id={}): {}",
                    b.id,
                    e
                );
            }
        }
    }
}

/// 基于本地已存模型快照（0 上游 HTTP 请求）重算单源的跨币种汇率、防亏护栏并同步受管 `channel_configs`。
pub(crate) async fn reconcile_source_from_cached_snapshot(state: &Arc<AppState>, source_id: i64) {
    let snap_raw: Option<String> = sqlx::query_scalar(&state.db.format_query(
        "SELECT COALESCE(models_snapshot_json, '[]') FROM tkeapi_model_sources WHERE id = ?",
    ))
    .bind(source_id)
    .fetch_optional(&state.db.pool)
    .await
    .ok()
    .flatten();

    let cached_models: Vec<Value> = snap_raw
        .as_deref()
        .and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok())
        .unwrap_or_default();

    if !cached_models.is_empty() {
        let _ = reconcile_bindings_after_sync_scoped(
            state,
            source_id,
            &cached_models,
            None,
            ReconcileTrigger::SourceConfigChange,
        )
        .await;
    } else {
        let _ = super::managed::sync_managed_channel_for_source(state, source_id).await;
    }
}

/// 当站点默认货币或「支付设置」汇率更新后，异步基于本地快照重算全部 TKEAPI 模型源的汇率护栏与受管渠道预设。
pub async fn reconcile_all_sources_from_cached_snapshots(state: Arc<AppState>) {
    let ids: Vec<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM tkeapi_model_sources ORDER BY id ASC",
    ))
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    for sid in ids {
        reconcile_source_from_cached_snapshot(&state, sid).await;
    }
}


