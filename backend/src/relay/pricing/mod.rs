/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

pub mod duration;
pub mod requests;
pub mod tokens;
pub mod types;
pub mod utils;

#[cfg(test)]
mod tests;

pub use tokens::{billing_rule_has_cache_read, billing_rule_has_cache_read_fields};
pub use types::*;
pub use utils::*;

/// 拆账计费结果（供缓存读取独立折扣与卡券部分抵扣折算共用，零二次算费）
#[derive(Debug, Clone)]
pub struct CostSplit {
    pub cost: f64,
    pub detail: String,
    /// 折前常规部分金额（不含显式缓存读取）
    pub regular_raw: f64,
    /// 折前显式缓存读取金额（仅在计费规则显式配置了 >0 读缓单价且本次产生读缓时 >0）
    pub cache_read_raw: f64,
}

/// 支持缓存读取独立倍率的统一计费逻辑（未舍入）；`cache_read_discount = None` 时与常规倍率完全一致
pub fn compute_cost_raw_split(
    _db_model: Option<&crate::models::Model>,
    db_rule: Option<&crate::models::BillingRule>,
    usage: &crate::relay::usage_extractor::UsageTokens,
    discount: f64,
    cache_read_discount: Option<f64>,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> CostSplit {
    let mut split = compute_unclamped_split(_db_model, db_rule, usage, discount, cache_read_discount, features);
    split.cost = split.cost.max(0.0);
    split
}

/// 商户结算在原始金额上校验负价与非有限值，再进入钱包事务。
pub(crate) fn compute_cost_unclamped(
    db_model: Option<&crate::models::Model>,
    db_rule: Option<&crate::models::BillingRule>,
    usage: &crate::relay::usage_extractor::UsageTokens,
    discount: f64,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> (f64, String) {
    let split = compute_unclamped_split(db_model, db_rule, usage, discount, None, features);
    (split.cost, split.detail)
}

fn compute_unclamped_split(
    _db_model: Option<&crate::models::Model>,
    db_rule: Option<&crate::models::BillingRule>,
    usage: &crate::relay::usage_extractor::UsageTokens,
    discount: f64,
    cache_read_discount: Option<f64>,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> CostSplit {
    let rule = match db_rule {
        Some(r) => r,
        None => {
            // 没有配置计费规则，走默认基础计费 1M 万字 = 1美金 等价
            let total = usage.prompt + usage.completion;
            let raw = total as f64 / 1_000_000.0;
            return CostSplit {
                cost: raw * discount,
                detail: format!(
                    "无规则默认计费: {}总Tokens * 1/1M * {:.2}倍率",
                    total, discount
                ),
                regular_raw: raw.max(0.0),
                cache_read_raw: 0.0,
            };
        }
    };

    match rule.billing_type.as_str() {
        "requests" | "duration" => {
            let (cost, detail) = if rule.billing_type == "requests" {
                requests::compute_requests_cost(rule, discount, features)
            } else {
                duration::compute_duration_cost(rule, discount, features)
            };
            CostSplit {
                cost,
                detail,
                regular_raw: if discount > 1e-9 { cost / discount } else { 0.0 },
                cache_read_raw: 0.0,
            }
        }
        _ => {
            tokens::compute_tokens_cost_split(
                rule,
                usage,
                discount,
                cache_read_discount,
                features,
            )
        }
    }
}

/// 统一计费逻辑（未舍入，供内部组合后再 round）
/// 单价处写 `¤` 占位货币单位，由 `calculate_relay_cost` / 渠道测试换成站点 `currency_unit`
pub fn compute_cost_raw(
    db_model: Option<&crate::models::Model>,
    db_rule: Option<&crate::models::BillingRule>,
    usage: &crate::relay::usage_extractor::UsageTokens,
    discount: f64,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> (f64, String) {
    let (cost, detail) = compute_cost_unclamped(db_model, db_rule, usage, discount, features);
    (if db_rule.is_some() { cost.max(0.0) } else { cost }, detail)
}

/// 统一计费逻辑（返回金额已 round 到 6 位小数）
/// 若 `db_rule.applied_multiplier` 已在请求开始锁定（或 features.time_multiplier 有快照），会后置乘时段倍率
/// 明细中的货币单位占位符 `¤` 由调用方换成站点 `currency_unit`
pub fn compute_cost(
    db_model: Option<&crate::models::Model>,
    db_rule: Option<&crate::models::BillingRule>,
    usage: &crate::relay::usage_extractor::UsageTokens,
    discount: f64,
    features: &crate::relay::usage_extractor::ExtractedFeatures,
) -> (f64, String) {
    let (cost, detail) = compute_cost_raw(db_model, db_rule, usage, discount, features);
    let (cost, detail) = if let Some(rule) = db_rule {
        let tm = features.time_multiplier.unwrap_or(rule.applied_multiplier);
        if (tm - 1.0).abs() > 0.00001 {
            (
                cost * tm,
                format!("{} * {}倍(时段倍率)", detail, crate::relay::fmt_discount_rate(tm)),
            )
        } else {
            (cost, detail)
        }
    } else {
        (cost, detail)
    };
    (crate::money::round_money(cost), detail)
}
