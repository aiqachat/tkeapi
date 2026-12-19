/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型卡券兑换码的预扣占用、结算调整与退回。
//! 预扣先按本模型可用卡券占用（账户只冻卡券盖不住的部分），最终结算把占用调到实付，
//! 多占的退回卡券、不足的继续占用，失败与取消整笔退回卡券。
//! Note: 见 .agents/notes/implemented/feature/2026-10-09-model-voucher-redemption.md

use std::collections::BTreeMap;

use sqlx::{Postgres, Transaction};

use crate::money::round_money;

#[derive(Debug, Clone)]
pub struct ActiveModelVoucher {
    pub remaining: f64,
    pub discount: f64,
}

pub fn resolve_voucher_discount(
    default_discount: f64,
    model_discounts_json: &str,
    candidate_names: &[String],
) -> f64 {
    let base = if default_discount.is_finite() && default_discount > 0.0 && default_discount <= 1.0
    {
        (default_discount * 10000.0).round() / 10000.0
    } else {
        1.0
    };
    let map: BTreeMap<String, f64> = serde_json::from_str(model_discounts_json).unwrap_or_default();
    if !map.is_empty() {
        for name in candidate_names {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(&d) = map.get(trimmed) {
                if d.is_finite() && d > 0.0 && d <= 1.0 {
                    return (d * 10000.0).round() / 10000.0;
                }
            }
        }
    }
    base
}

pub fn build_candidate_model_names(
    db_model: Option<&crate::models::Model>,
    requested_model: &str,
    resolved_model: &str,
) -> Vec<String> {
    let mut names = Vec::new();
    let mut push = |raw: &str| {
        let s = raw.trim();
        if !s.is_empty() && !names.iter().any(|existing| existing == s) {
            names.push(s.to_string());
        }
    };
    if let Some(m) = db_model {
        push(&m.mid);
        push(&m.model_id);
        push(&m.model_id_alias);
    }
    push(requested_model);
    push(resolved_model);
    names
}

/// `hold_log_id`：本笔日志在预扣时已占用的卡券额度计回剩余，避免计价时把自己的预扣当成已花掉。
pub async fn active_vouchers_for_model(
    db: &crate::db::Database,
    user_id: &str,
    db_model: Option<&crate::models::Model>,
    requested_model: &str,
    resolved_model: &str,
    hold_log_id: Option<i64>,
) -> Vec<ActiveModelVoucher> {
    if user_id.trim().is_empty() {
        return Vec::new();
    }
    let names = build_candidate_model_names(db_model, requested_model, resolved_model);
    if names.is_empty() {
        return Vec::new();
    }
    let rows: Vec<(f64, String, f64, String)> = if let Some(lid) = hold_log_id.filter(|&id| id > 0) {
        sqlx::query_as(&db.format_query(
            "SELECT v.remaining + COALESCE(h.held, 0), v.allowed_models, \
                    COALESCE(v.credit_discount, 1.0), COALESCE(v.model_discounts, '{}') \
             FROM user_model_vouchers v \
             LEFT JOIN (SELECT voucher_id, SUM(amount) AS held FROM user_model_voucher_holds \
                        WHERE log_id = ? GROUP BY voucher_id) h ON h.voucher_id = v.id \
             WHERE v.user_id = ? AND v.status = 1 AND COALESCE(v.voucher_type, 'amount') = 'amount' \
               AND v.remaining + COALESCE(h.held, 0) > 0 \
               AND (v.expires_at IS NULL OR v.expires_at > CURRENT_TIMESTAMP) \
             ORDER BY v.redeemed_at ASC, v.id ASC",
        ))
        .bind(lid)
        .bind(user_id)
        .fetch_all(&db.pool)
        .await
        .unwrap_or_default()
    } else {
        sqlx::query_as(&db.format_query(
            "SELECT v.remaining, v.allowed_models, \
                    COALESCE(v.credit_discount, 1.0), COALESCE(v.model_discounts, '{}') \
             FROM user_model_vouchers v \
             WHERE v.user_id = ? AND v.status = 1 AND COALESCE(v.voucher_type, 'amount') = 'amount' \
               AND v.remaining > 0 \
               AND (v.expires_at IS NULL OR v.expires_at > CURRENT_TIMESTAMP) \
             ORDER BY v.redeemed_at ASC, v.id ASC",
        ))
        .bind(user_id)
        .fetch_all(&db.pool)
        .await
        .unwrap_or_default()
    };

    let mut vouchers: Vec<ActiveModelVoucher> = rows
        .into_iter()
        .filter(|(_, allowed, _, _)| model_allowed(allowed, &names))
        .filter_map(
            |(remaining, _, credit_discount, model_discounts)| {
                let rem = round_money(remaining);
                if rem <= 0.0 {
                    return None;
                }
                let discount = resolve_voucher_discount(credit_discount, &model_discounts, &names);
                Some(ActiveModelVoucher {
                    remaining: rem,
                    discount,
                })
            },
        )
        .collect();
    vouchers.sort_by(|a, b| {
        a.discount
            .partial_cmp(&b.discount)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    vouchers
}

pub fn model_allowed(allowed_models_json: &str, names: &[String]) -> bool {
    let ids: Vec<String> = serde_json::from_str(allowed_models_json).unwrap_or_default();
    if ids.is_empty() || names.is_empty() {
        return false;
    }
    ids.iter().any(|id| {
        let id = id.trim();
        !id.is_empty() && names.iter().any(|name| name == id)
    })
}

/// 按次模型卡券适用模型判定：`allowed_models` 为空数组 `[]` 代表全站所有模型通用；非空则匹配指定模型。
pub fn count_model_allowed(allowed_models_json: &str, names: &[String]) -> bool {
    if names.is_empty() {
        return false;
    }
    let ids: Vec<String> = serde_json::from_str(allowed_models_json).unwrap_or_default();
    if ids.iter().all(|id| id.trim().is_empty()) {
        return true;
    }
    model_allowed(allowed_models_json, names)
}

/// 解析单模型调用次数 JSON 字典（`{"mid": 30}`），保留非负整数。
pub fn parse_model_counts_map(raw: &str) -> BTreeMap<String, i64> {
    let parsed: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(raw.trim()).unwrap_or_default();
    let mut out = BTreeMap::new();
    for (k, v) in parsed {
        let key = k.trim();
        if key.is_empty() {
            continue;
        }
        let n = v
            .as_i64()
            .or_else(|| v.as_f64().map(|f| f.round() as i64))
            .unwrap_or(-1);
        if n >= 0 {
            out.insert(key.to_string(), n);
        }
    }
    out
}

/// 检查按次卡券是否可用于当前请求模型，并检查单模型剩余次数。
/// - 返回 `None`：当前卡券不可用于该模型（不在适用模型列表，或该模型独立剩余次数已用尽 `< 1`）；
/// - 返回 `Some(None)`：可用，且该模型未配置单模型独立次数上限（仅扣减卡券总剩余次数）；
/// - 返回 `Some(Some(model_key))`：可用，且命中单模型独立次数配置键 `model_key`（需同时扣减 `model_remaining[model_key]` 与 `remaining`）。
pub fn match_count_model_and_remaining(
    allowed_models_json: &str,
    model_counts_json: &str,
    model_remaining_json: &str,
    total_unlimited: i64,
    names: &[String],
) -> Option<Option<String>> {
    if !count_model_allowed(allowed_models_json, names) {
        return None;
    }
    let counts_map = parse_model_counts_map(model_counts_json);
    if counts_map.is_empty() {
        if total_unlimited != 0 {
            return None;
        }
        return Some(None);
    }
    let matched_key = counts_map
        .keys()
        .find(|k| {
            let kt = k.trim();
            !kt.is_empty() && names.iter().any(|n| n == kt)
        })
        .cloned();
    if let Some(key) = matched_key {
        let limit = counts_map.get(&key).copied().unwrap_or(0);
        if limit < 1 {
            return None;
        }
        let rem_map = parse_model_counts_map(model_remaining_json);
        let rem = rem_map.get(&key).copied().unwrap_or(limit);
        if rem >= 1 {
            Some(Some(key))
        } else {
            None
        }
    } else if total_unlimited != 0 {
        None
    } else {
        Some(None)
    }
}

/// 扣减指定模型的剩余调用次数 1 次，返回更新后的 `model_remaining` JSON 字符串。
pub fn decrement_model_remaining_json(
    model_counts_json: &str,
    model_remaining_json: &str,
    model_key: &str,
) -> Option<String> {
    let key = model_key.trim();
    if key.is_empty() {
        return None;
    }
    let counts_map = parse_model_counts_map(model_counts_json);
    let limit = counts_map.get(key).copied().unwrap_or(0);
    if limit < 1 {
        return None;
    }
    let mut rem_map = parse_model_counts_map(model_remaining_json);
    for (k, &v) in &counts_map {
        rem_map.entry(k.clone()).or_insert(v);
    }
    let cur = rem_map.get(key).copied().unwrap_or(limit);
    if cur < 1 {
        return None;
    }
    rem_map.insert(key.to_string(), cur - 1);
    serde_json::to_string(&rem_map).ok()
}

/// 失败或取消时原路退回指定模型的剩余调用次数，上限不超过 `model_counts[model_key]`。
pub fn restore_model_remaining_json(
    model_counts_json: &str,
    model_remaining_json: &str,
    model_key: &str,
    add_count: i64,
) -> Option<String> {
    let key = model_key.trim();
    if key.is_empty() || add_count <= 0 {
        return None;
    }
    let counts_map = parse_model_counts_map(model_counts_json);
    let limit = counts_map.get(key).copied().unwrap_or(0);
    if limit < 1 {
        return None;
    }
    let mut rem_map = parse_model_counts_map(model_remaining_json);
    for (k, &v) in &counts_map {
        rem_map.entry(k.clone()).or_insert(v);
    }
    let cur = rem_map.get(key).copied().unwrap_or(0);
    let next = (cur + add_count).min(limit).max(0);
    rem_map.insert(key.to_string(), next);
    serde_json::to_string(&rem_map).ok()
}

/// 作废卡券时将所有单模型剩余次数清零。
pub fn zero_model_remaining_json(model_counts_json: &str, model_remaining_json: &str) -> String {
    let counts_map = parse_model_counts_map(model_counts_json);
    let rem_map = parse_model_counts_map(model_remaining_json);
    if counts_map.is_empty() && rem_map.is_empty() {
        return "{}".to_string();
    }
    let mut zeroed = BTreeMap::new();
    for k in counts_map.keys().chain(rem_map.keys()) {
        zeroed.insert(k.clone(), 0_i64);
    }
    serde_json::to_string(&zeroed).unwrap_or_else(|_| "{}".to_string())
}

/// 检查用户当前是否存在可用于本模型的按次卡券（总剩余次数 >= 1 且单模型剩余次数 >= 1）。
pub async fn has_available_count_voucher(
    db: &crate::db::Database,
    user_id: &str,
    db_model: Option<&crate::models::Model>,
    requested_model: &str,
    resolved_model: &str,
) -> bool {
    if user_id.trim().is_empty() {
        return false;
    }
    let names = build_candidate_model_names(db_model, requested_model, resolved_model);
    if names.is_empty() {
        return false;
    }
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(&db.format_query(
        "SELECT v.allowed_models, COALESCE(v.model_counts, '{}'), COALESCE(v.model_remaining, '{}'), COALESCE(v.total_unlimited, 0) \
         FROM user_model_vouchers v \
         WHERE v.user_id = ? AND v.status = 1 AND COALESCE(v.voucher_type, 'amount') = 'count' \
           AND v.remaining >= 1 \
           AND (v.expires_at IS NULL OR v.expires_at > CURRENT_TIMESTAMP) \
         ORDER BY CASE WHEN COALESCE(v.allowed_models, '[]') IN ('', '[]') THEN 1 ELSE 0 END ASC, v.redeemed_at ASC, v.id ASC",
    ))
    .bind(user_id)
    .fetch_all(&db.pool)
    .await
    .unwrap_or_default();
    rows.iter()
        .any(|(allowed, m_counts, m_rem, total_unlim)| {
            match_count_model_and_remaining(allowed, m_counts, m_rem, *total_unlim, &names).is_some()
        })
}

/// 尝试为本笔请求日志占用 1 次模型按次卡券。
/// 若命中可用按次卡券，扣减 `remaining` 1 次（若命中单模型独立限次则同步扣减 `model_remaining` 1 次）并写入 `user_model_voucher_holds (amount = 1, model_key)` 及 `logs.voucher_count_deduct = 1`，返回卡券名称。
pub async fn try_hold_count_for_log(
    db: &crate::db::Database,
    tx: &mut Transaction<'_, Postgres>,
    user_id: &str,
    log_id: i64,
    model: &str,
) -> Result<Option<String>, sqlx::Error> {
    if log_id <= 0 || user_id.trim().is_empty() {
        return Ok(None);
    }
    let has_any: Option<i64> = sqlx::query_scalar(&db.format_query(
        "SELECT id FROM user_model_vouchers \
         WHERE user_id = ? AND status = 1 AND COALESCE(voucher_type, 'amount') = 'count' \
           AND remaining >= 1 \
           AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
         LIMIT 1",
    ))
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    if has_any.is_none() {
        return Ok(None);
    }
    let names = equivalent_names(db, tx, log_id, model).await?;
    if names.is_empty() {
        return Ok(None);
    }
    lock_user(db, tx, user_id).await?;
    let rows: Vec<(i64, String, String, String, String, i64)> = sqlx::query_as(&db.format_query(
        "SELECT id, COALESCE(name, ''), allowed_models, COALESCE(model_counts, '{}'), COALESCE(model_remaining, '{}'), COALESCE(total_unlimited, 0) \
         FROM user_model_vouchers \
         WHERE user_id = ? AND status = 1 AND COALESCE(voucher_type, 'amount') = 'count' \
           AND remaining >= 1 \
           AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
         ORDER BY CASE WHEN COALESCE(allowed_models, '[]') IN ('', '[]') THEN 1 ELSE 0 END ASC, redeemed_at ASC, id ASC \
         FOR UPDATE",
    ))
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut selected: Option<(i64, String, String, Option<String>)> = None;
    for (vid, vname, allowed, m_counts, m_rem, total_unlim) in rows {
        if let Some(matched_key) =
            match_count_model_and_remaining(&allowed, &m_counts, &m_rem, total_unlim, &names)
        {
            let next_m_rem = if let Some(ref k) = matched_key {
                let Some(updated_json) = decrement_model_remaining_json(&m_counts, &m_rem, k)
                else {
                    continue;
                };
                updated_json
            } else {
                m_rem
            };
            selected = Some((vid, vname, next_m_rem, matched_key));
            break;
        }
    }
    let Some((voucher_id, voucher_name, next_model_remaining, matched_key)) = selected else {
        return Ok(None);
    };
    let touched = sqlx::query(&db.format_query(
        "UPDATE user_model_vouchers \
         SET remaining = CASE WHEN remaining - 1 <= 0.0000005 THEN 0 ELSE ROUND((remaining - 1)::numeric, 6)::double precision END, \
             model_remaining = ?, \
             updated_at = CURRENT_TIMESTAMP \
         WHERE id = ? AND status = 1 AND remaining >= 1",
    ))
    .bind(&next_model_remaining)
    .bind(voucher_id)
    .execute(&mut **tx)
    .await?
    .rows_affected();
    if touched == 0 {
        return Ok(None);
    }
    let hold_model_key = matched_key.unwrap_or_default();
    sqlx::query(&db.format_query(
        "INSERT INTO user_model_voucher_holds (voucher_id, log_id, amount, model_key) VALUES (?, ?, 1, ?)",
    ))
    .bind(voucher_id)
    .bind(log_id)
    .bind(&hold_model_key)
    .execute(&mut **tx)
    .await?;
    sqlx::query(&db.format_query(
        "UPDATE logs SET cost = 0, pre_deduct_gift = 0, coupon_deduct = 0, pre_deduct_voucher = 0, \
                         voucher_count_deduct = 1, billing_detail = '模型按次卡券预扣冻结: 1次' \
         WHERE id = ?",
    ))
    .bind(log_id)
    .execute(&mut **tx)
    .await?;
    Ok(Some(voucher_name))
}

/// 查询本笔日志已占用的按次卡券名称（用于结算写 billing_detail）。
pub async fn count_hold_voucher_name(
    db: &crate::db::Database,
    tx: &mut Transaction<'_, Postgres>,
    log_id: i64,
) -> Result<Option<String>, sqlx::Error> {
    if log_id <= 0 {
        return Ok(None);
    }
    sqlx::query_scalar(&db.format_query(
        "SELECT COALESCE(v.name, '') \
         FROM user_model_voucher_holds h \
         JOIN user_model_vouchers v ON v.id = h.voucher_id \
         WHERE h.log_id = ? AND COALESCE(v.voucher_type, 'amount') = 'count' \
         ORDER BY h.id ASC LIMIT 1",
    ))
    .bind(log_id)
    .fetch_optional(&mut **tx)
    .await
}

/// 按当前请求日志精准解析对应的唯一模型记录（优先匹配 mid、渠道绑定 mid、转发规则 eid、计费规则 pid），
/// 避免同 model_id 的不同 mid 模型互相串用卡券。
pub(crate) async fn equivalent_names(
    db: &crate::db::Database,
    tx: &mut Transaction<'_, Postgres>,
    log_id: i64,
    model: &str,
) -> Result<Vec<String>, sqlx::Error> {
    let model = model.trim();
    if model.is_empty() {
        return Ok(Vec::new());
    }
    let row: Option<(String, String, String)> = sqlx::query_as(&db.format_query(
        "SELECT m.model_id, COALESCE(m.mid, ''), COALESCE(m.model_id_alias, '') \
         FROM models m \
         LEFT JOIN logs l ON l.id = ? \
         LEFT JOIN channels c ON c.id = l.channel_id \
         WHERE m.mid = ? OR m.model_id = ? OR m.model_id_alias = ? \
         ORDER BY \
           CASE \
             WHEN m.mid = ? THEN 0 \
             WHEN c.models IS NOT NULL AND position('\"' || m.mid || '\"' in c.models) > 0 THEN 1 \
             WHEN l.forward_eid IS NOT NULL AND l.forward_eid <> '' \
                  AND EXISTS (SELECT 1 FROM forward_rules fr WHERE fr.eid = l.forward_eid AND COALESCE(m.forward_rule_ids, '') ~ ('\\m' || fr.id || '\\M')) THEN 2 \
             WHEN l.billing_pid IS NOT NULL AND l.billing_pid <> '' \
                  AND EXISTS (SELECT 1 FROM billing_rules br WHERE br.id = m.billing_rule_id AND br.pid = l.billing_pid) THEN 3 \
             ELSE 4 \
           END, \
           m.id DESC \
         LIMIT 1",
    ))
    .bind(log_id)
    .bind(model)
    .bind(model)
    .bind(model)
    .bind(model)
    .fetch_optional(&mut **tx)
    .await?;
    let mut names = vec![model.to_string()];
    if let Some((model_id, mid, alias)) = row {
        for name in [mid, model_id, alias] {
            let name = name.trim().to_string();
            if !name.is_empty() && !names.iter().any(|existing| existing == &name) {
                names.push(name);
            }
        }
    }
    Ok(names)
}

/// 按传入顺序占用。返回 `(实占, [(voucher_id, take)])`。
pub fn take_fifo(buckets: &[(i64, f64)], amount: f64) -> (f64, Vec<(i64, f64)>) {
    let amount = round_money(amount);
    let mut left = amount;
    let mut holds = Vec::new();
    if left <= 0.0 {
        return (0.0, holds);
    }
    for (id, remaining) in buckets {
        if left <= 0.0 {
            break;
        }
        let remaining = round_money(*remaining);
        if remaining <= 0.0 {
            continue;
        }
        let take = round_money(left.min(remaining));
        if take <= 0.0 {
            continue;
        }
        holds.push((*id, take));
        left = round_money(left - take);
    }
    (round_money(amount - left), holds)
}

/// 结算目标：能用卡券覆盖的部分，不超过已占用加仍可用余额。
pub fn voucher_target(settled: f64, held: f64, extra: f64) -> f64 {
    let cap = round_money(round_money(held).max(0.0) + round_money(extra).max(0.0));
    round_money(round_money(settled).max(0.0).min(cap))
}

/// 从后往前退占用，让先兑换的卡券继续承担。
/// holds 为 `(hold_id, voucher_id, amount)`，按占用先后排列。
pub fn plan_release(holds: &[(i64, i64, f64)], release: f64) -> Vec<(i64, i64, f64)> {
    let mut left = round_money(release);
    let mut plan = Vec::new();
    if left <= 0.0 {
        return plan;
    }
    for (hold_id, voucher_id, amount) in holds.iter().rev() {
        if left <= 0.0 {
            break;
        }
        let amount = round_money(*amount);
        if amount <= 0.0 {
            continue;
        }
        let give = round_money(left.min(amount));
        if give <= 0.0 {
            continue;
        }
        plan.push((*hold_id, *voucher_id, give));
        left = round_money(left - give);
    }
    plan
}

async fn lock_user(
    db: &crate::db::Database,
    tx: &mut Transaction<'_, Postgres>,
    user_id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(&db.format_query("SELECT id FROM users WHERE id = ? FOR UPDATE"))
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

async fn has_spendable_card(
    db: &crate::db::Database,
    tx: &mut Transaction<'_, Postgres>,
    user_id: &str,
) -> Result<bool, sqlx::Error> {
    let id: Option<i64> = sqlx::query_scalar(&db.format_query(
        "SELECT id FROM user_model_vouchers \
         WHERE user_id = ? AND status = 1 AND COALESCE(voucher_type, 'amount') = 'amount' \
           AND remaining > 0 \
           AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
         LIMIT 1",
    ))
    .bind(user_id)
    .fetch_optional(&mut **tx)
    .await?;
    Ok(id.is_some())
}

/// 把这笔日志占用的卡券全部退回。返回退回金额。
pub async fn release_holds(
    db: &crate::db::Database,
    tx: &mut Transaction<'_, Postgres>,
    user_id: &str,
    log_id: i64,
) -> Result<f64, sqlx::Error> {
    if log_id <= 0 {
        return Ok(0.0);
    }
    let pending: f64 = sqlx::query_scalar(&db.format_query(
        "SELECT COALESCE(SUM(amount), 0) FROM user_model_voucher_holds WHERE log_id = ?",
    ))
    .bind(log_id)
    .fetch_one(&mut **tx)
    .await?;
    if round_money(pending) <= 0.0 {
        return Ok(0.0);
    }
    lock_user(db, tx, user_id).await?;
    let holds: Vec<(i64, i64, f64, String)> = sqlx::query_as(&db.format_query(
        "SELECT id, voucher_id, amount, COALESCE(model_key, '') FROM user_model_voucher_holds \
         WHERE log_id = ? ORDER BY id ASC FOR UPDATE",
    ))
    .bind(log_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut total = 0.0;
    for (_hold_id, voucher_id, amount, model_key) in &holds {
        let amount = round_money(*amount);
        if amount <= 0.0 {
            continue;
        }
        if !model_key.trim().is_empty() {
            let vrow: Option<(String, String)> = sqlx::query_as(&db.format_query(
                "SELECT COALESCE(model_counts, '{}'), COALESCE(model_remaining, '{}') \
                 FROM user_model_vouchers WHERE id = ? AND status = 1 FOR UPDATE",
            ))
            .bind(voucher_id)
            .fetch_optional(&mut **tx)
            .await?;
            let next_m_rem = vrow.and_then(|(mc, mr)| {
                restore_model_remaining_json(&mc, &mr, model_key, amount.round() as i64)
            });
            if let Some(updated_m_rem) = next_m_rem {
                sqlx::query(&db.format_query(
                    "UPDATE user_model_vouchers \
                     SET remaining = LEAST(face_value, ROUND((remaining + ?)::numeric, 6)::double precision), \
                         model_remaining = ?, \
                         updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ? AND status = 1",
                ))
                .bind(amount)
                .bind(updated_m_rem)
                .bind(voucher_id)
                .execute(&mut **tx)
                .await?;
                total = round_money(total + amount);
                continue;
            }
        }
        sqlx::query(&db.format_query(
            "UPDATE user_model_vouchers \
             SET remaining = LEAST(face_value, ROUND((remaining + ?)::numeric, 6)::double precision), updated_at = CURRENT_TIMESTAMP \
             WHERE id = ? AND status = 1",
        ))
        .bind(amount)
        .bind(voucher_id)
        .execute(&mut **tx)
        .await?;
        total = round_money(total + amount);
    }
    if !holds.is_empty() {
        sqlx::query(&db.format_query(
            "DELETE FROM user_model_voucher_holds WHERE log_id = ?",
        ))
        .bind(log_id)
        .execute(&mut **tx)
        .await?;
    }
    sqlx::query(&db.format_query(
        "UPDATE logs SET pre_deduct_voucher = 0, voucher_count_deduct = 0 WHERE id = ?",
    ))
    .bind(log_id)
    .execute(&mut **tx)
    .await?;
    Ok(total)
}

/// 把占用调到最终应付。先兑换的卡券优先留下。返回 `(最终卡券, 调整前占用)`。
pub async fn retarget_for_log(
    db: &crate::db::Database,
    tx: &mut Transaction<'_, Postgres>,
    user_id: &str,
    log_id: i64,
    model: &str,
    settled: f64,
) -> Result<(f64, f64), sqlx::Error> {
    if log_id <= 0 {
        return Ok((0.0, 0.0));
    }
    let pending: f64 = sqlx::query_scalar(&db.format_query(
        "SELECT COALESCE(SUM(amount), 0) FROM user_model_voucher_holds WHERE log_id = ?",
    ))
    .bind(log_id)
    .fetch_one(&mut **tx)
    .await?;
    let pending = round_money(pending);
    let settled = round_money(settled.max(0.0));
    if pending <= 0.0 && (settled <= 0.0 || !has_spendable_card(db, tx, user_id).await?) {
        return Ok((0.0, 0.0));
    }
    let names = equivalent_names(db, tx, log_id, model).await?;
    lock_user(db, tx, user_id).await?;
    let holds: Vec<(i64, i64, f64)> = sqlx::query_as(&db.format_query(
        "SELECT id, voucher_id, amount FROM user_model_voucher_holds \
         WHERE log_id = ? ORDER BY id ASC FOR UPDATE",
    ))
    .bind(log_id)
    .fetch_all(&mut **tx)
    .await?;
    let held = round_money(holds.iter().map(|(_, _, amount)| *amount).sum());

    let rows: Vec<(i64, f64, String, f64, String)> = sqlx::query_as(&db.format_query(
        "SELECT id, remaining, allowed_models, COALESCE(credit_discount, 1.0), COALESCE(model_discounts, '{}') \
         FROM user_model_vouchers \
         WHERE user_id = ? AND status = 1 AND COALESCE(voucher_type, 'amount') = 'amount' \
           AND remaining > 0 \
           AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP) \
         ORDER BY redeemed_at ASC, id ASC \
         FOR UPDATE",
    ))
    .bind(user_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut mapped_buckets: Vec<(i64, f64, f64)> = rows
        .iter()
        .filter(|(_, _, allowed, _, _)| model_allowed(allowed, &names))
        .map(|(id, remaining, _, cd, md)| {
            let discount = resolve_voucher_discount(*cd, md, &names);
            (*id, *remaining, discount)
        })
        .collect();
    mapped_buckets.sort_by(|a, b| {
        a.2.partial_cmp(&b.2)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let buckets: Vec<(i64, f64)> = mapped_buckets
        .into_iter()
        .map(|(id, remaining, _)| (id, remaining))
        .collect();
    let extra = round_money(buckets.iter().map(|(_, remaining)| *remaining).sum());
    let target = voucher_target(settled, held, extra);

    if target < held {
        for (hold_id, voucher_id, give) in plan_release(&holds, round_money(held - target)) {
            sqlx::query(&db.format_query(
                "UPDATE user_model_vouchers \
                 SET remaining = ROUND((remaining + ?)::numeric, 6)::double precision, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ? AND status = 1",
            ))
            .bind(give)
            .bind(voucher_id)
            .execute(&mut **tx)
            .await?;
            sqlx::query(&db.format_query(
                "UPDATE user_model_voucher_holds \
                 SET amount = ROUND((amount - ?)::numeric, 6)::double precision WHERE id = ?",
            ))
            .bind(give)
            .bind(hold_id)
            .execute(&mut **tx)
            .await?;
        }
        sqlx::query(&db.format_query(
            "DELETE FROM user_model_voucher_holds WHERE log_id = ? AND amount <= 0",
        ))
        .bind(log_id)
        .execute(&mut **tx)
        .await?;
    } else if target > held {
        let (_taken, more) = take_fifo(&buckets, round_money(target - held));
        for (voucher_id, take) in more {
            let touched = sqlx::query(&db.format_query(
                "UPDATE user_model_vouchers \
                 SET remaining = CASE WHEN remaining - ? <= 0.0000005 THEN 0 ELSE ROUND((remaining - ?)::numeric, 6)::double precision END, \
                     updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ? AND status = 1 AND remaining + 0.000001 >= ?",
            ))
            .bind(take)
            .bind(take)
            .bind(voucher_id)
            .bind(take)
            .execute(&mut **tx)
            .await?
            .rows_affected();
            if touched == 0 {
                return Err(sqlx::Error::Protocol(
                    "model voucher remaining changed during settlement".into(),
                ));
            }
            sqlx::query(&db.format_query(
                "INSERT INTO user_model_voucher_holds (voucher_id, log_id, amount) VALUES (?, ?, ?)",
            ))
            .bind(voucher_id)
            .bind(log_id)
            .bind(take)
            .execute(&mut **tx)
            .await?;
        }
    }

    sqlx::query(&db.format_query(
        "UPDATE logs SET pre_deduct_voucher = ? WHERE id = ?",
    ))
    .bind(target)
    .bind(log_id)
    .execute(&mut **tx)
    .await?;
    Ok((target, held))
}

#[cfg(test)]
mod tests {
    use super::{
        count_model_allowed, decrement_model_remaining_json, match_count_model_and_remaining,
        model_allowed, plan_release, resolve_voucher_discount, restore_model_remaining_json,
        take_fifo, voucher_target, zero_model_remaining_json,
    };

    #[test]
    fn fifo_stops_at_the_first_cards() {
        let (taken, holds) = take_fifo(&[(1, 4.0), (2, 3.0), (3, 9.0)], 5.0);
        assert_eq!(taken, 5.0);
        assert_eq!(holds, vec![(1, 4.0), (2, 1.0)]);
    }

    #[test]
    fn empty_model_list_matches_nothing() {
        assert!(!model_allowed("[]", &["gpt-4o".to_string()]));
        assert!(model_allowed("[\"gpt-4o\"]", &["gpt-4o".to_string()]));
        assert!(model_allowed(
            "[\"gpt-4o\"]",
            &["alias".to_string(), "gpt-4o".to_string()]
        ));
        assert!(!model_allowed("[\"gpt-4o\"]", &["claude".to_string()]));
    }

    #[test]
    fn count_voucher_empty_model_list_matches_all_site_models() {
        assert!(count_model_allowed("[]", &["gpt-4o".to_string()]));
        assert!(count_model_allowed("", &["claude-3-7-sonnet".to_string()]));
        assert!(!count_model_allowed("[]", &[]));
        assert!(count_model_allowed("[\"gpt-4o\"]", &["gpt-4o".to_string()]));
        assert!(!count_model_allowed(
            "[\"gpt-4o\"]",
            &["claude".to_string()]
        ));
    }

    #[test]
    fn count_voucher_per_model_limits_and_restore_work_correctly() {
        let allowed = r#"["m-gpt4o", "m-claude"]"#;
        let counts = r#"{"m-gpt4o": 2}"#;
        let rem = r#"{"m-gpt4o": 2}"#;

        // 1. m-gpt4o has per-model limit 2 -> matches Some("m-gpt4o")
        assert_eq!(
            match_count_model_and_remaining(
                allowed,
                counts,
                rem,
                0,
                &["m-gpt4o".to_string(), "gpt-4o".to_string()]
            ),
            Some(Some("m-gpt4o".to_string()))
        );

        // 2. m-claude is in allowed_models without per-model limit, total_unlimited = 0 -> matches Some(None)
        assert_eq!(
            match_count_model_and_remaining(allowed, counts, rem, 0, &["m-claude".to_string()]),
            Some(None)
        );

        // 3. When total_unlimited = 1, a model without per-model limit in model_counts is rejected
        assert_eq!(
            match_count_model_and_remaining(allowed, counts, rem, 1, &["m-claude".to_string()]),
            None
        );

        // 4. Decrement m-gpt4o twice until exhausted
        let rem1 = decrement_model_remaining_json(counts, rem, "m-gpt4o").unwrap();
        assert_eq!(rem1, r#"{"m-gpt4o":1}"#);
        let rem0 = decrement_model_remaining_json(counts, &rem1, "m-gpt4o").unwrap();
        assert_eq!(rem0, r#"{"m-gpt4o":0}"#);
        assert!(decrement_model_remaining_json(counts, &rem0, "m-gpt4o").is_none());
        assert_eq!(
            match_count_model_and_remaining(allowed, counts, &rem0, 0, &["m-gpt4o".to_string()]),
            None
        );
        // m-claude still works via shared total pool when m-gpt4o is at 0
        assert_eq!(
            match_count_model_and_remaining(allowed, counts, &rem0, 0, &["m-claude".to_string()]),
            Some(None)
        );

        // 5. Restore 1 count on failure, capped at initial model_counts
        let restored = restore_model_remaining_json(counts, &rem0, "m-gpt4o", 1).unwrap();
        assert_eq!(restored, r#"{"m-gpt4o":1}"#);
        let capped = restore_model_remaining_json(counts, &restored, "m-gpt4o", 5).unwrap();
        assert_eq!(capped, r#"{"m-gpt4o":2}"#);
        assert_eq!(
            zero_model_remaining_json(counts, &capped),
            r#"{"m-gpt4o":0}"#
        );
    }

    #[test]
    fn settlement_keeps_the_earliest_hold() {
        let plan = plan_release(&[(10, 1, 4.0), (11, 2, 3.0)], 5.0);
        assert_eq!(plan, vec![(11, 2, 3.0), (10, 1, 2.0)]);
        assert_eq!(voucher_target(1.2, 0.4, 1.0), 1.2);
        assert_eq!(voucher_target(0.1, 0.4, 5.0), 0.1);
        assert_eq!(voucher_target(2.0, 0.4, 0.1), 0.5);
    }

    #[test]
    fn voucher_discount_prefers_per_model_override_and_falls_back_to_default() {
        let names = vec!["m-gpt4o".to_string(), "gpt-4o".to_string()];
        assert_eq!(
            resolve_voucher_discount(0.85, r#"{"m-gpt4o": 0.65}"#, &names),
            0.65
        );
        assert_eq!(
            resolve_voucher_discount(0.85, r#"{"other": 0.65}"#, &names),
            0.85
        );
        assert_eq!(resolve_voucher_discount(0.0, "{}", &names), 1.0);
    }
}
