/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 上游计费规则镜像同步/清理、专属直通转发规则保障与带源编号前缀的本地 MID 分配。

use chrono::Utc;
use serde_json::Value;
use sqlx::Row;

use crate::error::{AppError, AppResult};
use crate::AppState;

pub(crate) async fn ensure_named_class_id(
    state: &AppState,
    table: &str,
    name: &str,
) -> AppResult<Option<i64>> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        &state
            .db
            .format_query(&format!("SELECT id FROM {table} WHERE name = ? LIMIT 1")),
    )
    .bind(trimmed)
    .fetch_optional(&state.db.pool)
    .await?
    {
        return Ok(Some(id));
    }
    let sql = if table == "model_types" {
        format!(
            "INSERT INTO {table} (name, name_en, sort_order, is_active, default_features) VALUES (?, '', 0, 1, '[]') RETURNING id"
        )
    } else {
        format!(
            "INSERT INTO {table} (name, name_en, sort_order, is_active) VALUES (?, '', 0, 1) RETURNING id"
        )
    };
    let id: i64 = sqlx::query(&state.db.format_query(&sql))
        .bind(trimmed)
        .fetch_one(&state.db.pool)
        .await?
        .get("id");
    Ok(Some(id))
}

use super::pricing_guard::{
    sanitize_fx_rate, shift_billing_extended_config_timezone, LocalBillingSnapshot,
};

/// 判定某计费规则是否为指定上游源自动镜像维护的规则（`is_system == 0` 且 `pid = "{source_code}-..."`）。
pub(crate) fn is_source_owned_billing_pid(source_code: &str, pid: &str, is_system: i64) -> bool {
    if is_system != 0 {
        return false;
    }
    let code = source_code.trim().to_ascii_uppercase();
    if code.is_empty() {
        return false;
    }
    let Some((prefix, rest)) = pid.trim().split_once('-') else {
        return false;
    };
    !rest.trim().is_empty() && prefix.trim().eq_ignore_ascii_case(&code)
}

/// 从上游模型快照解析期望的本源镜像计费规则 PID（`{source_code}-{remote_pid}`，缺省回退 `{source_code}-{remote_mid}`）。
pub(crate) fn resolve_expected_source_billing_pid(
    source_code: &str,
    remote_model: &Value,
) -> String {
    let remote_mid = remote_model
        .get("mid")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let remote_pid = remote_model
        .pointer("/billing/pid")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    format_source_billing_pid(source_code, remote_pid, remote_mid)
}

/// 判定绑定模型当前挂载的活跃计费规则是否非本源自动镜像规则（即管理员在「模型列表」中手动切换为了其他计费规则）。
pub(crate) fn is_custom_billing_rule(
    source_code: &str,
    has_active_rule: bool,
    rule_pid: &str,
    rule_is_system: i64,
    remote_model: Option<&Value>,
) -> bool {
    if !has_active_rule || source_code.trim().is_empty() {
        return false;
    }
    if !is_source_owned_billing_pid(source_code, rule_pid, rule_is_system) {
        return true;
    }
    if let Some(rm) = remote_model {
        let expected_pid = resolve_expected_source_billing_pid(source_code, rm);
        if expected_pid.contains('-') && !rule_pid.trim().eq_ignore_ascii_case(&expected_pid) {
            return true;
        }
    }
    false
}

/// 本源镜像计费规则同步结果（明确区分「非本源规则」「同 PID 原位同步」与「上游切 PID 自动改绑」，杜绝跨模型覆写或跳过同步）。
#[derive(Debug, Clone)]
pub(crate) enum OwnedBillingSyncOutcome {
    /// 非本源镜像规则（本站自有 `6xxxx`、系统内置 `7xxxx`、其他源规则，或显式指定了不同 PID 规则），保持原样交由膨胀护栏核验
    NotSourceOwned,
    /// 本源同 PID 镜像规则已原位对齐上游最新计费明细（含停用态自动恢复），`snapshot` 为同步后最新快照
    SyncedInPlace {
        changed: bool,
        snapshot: LocalBillingSnapshot,
    },
    /// 本源规则但上游已将该模型切换至另一 `billing.pid`：不篡改原规则以保护同源共用模型，已幂等创建/刷新新 PID 规则并返回新 ID
    Rebound {
        new_billing_rule_id: i64,
        snapshot: LocalBillingSnapshot,
    },
}

/// 规整按跨币种汇率折算后的单价数值：消除 IEEE-754 浮点尾差（如 `3.0 * 6.8 = 20.400000000000002` -> `20.4`），
/// 常规单价保留 6 位小数，极小正单价（`< 0.0001`）保留 8 位小数防归零。
#[inline]
pub(crate) fn scale_billing_price(raw: f64, fx: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0.0;
    }
    if !fx.is_finite() || fx <= 0.0 || (fx - 1.0).abs() <= 1e-12 {
        return raw;
    }
    let val = raw * fx;
    let precision = if val >= 0.0001 {
        1_000_000.0
    } else {
        100_000_000.0
    };
    let rounded = (val * precision).round() / precision;
    if rounded.is_finite() && rounded > 0.0 {
        rounded
    } else {
        val
    }
}

fn scale_price_tree_json(val: &mut Value, fx: f64) {
    match val {
        Value::Number(n) => {
            if let Some(v) = n.as_f64().filter(|x| x.is_finite() && *x > 0.0) {
                *val = serde_json::json!(scale_billing_price(v, fx));
            }
        }
        Value::Object(map) => {
            for (k, child) in map.iter_mut() {
                if k.contains("discount") || k.contains("multiplier") {
                    continue;
                }
                scale_price_tree_json(child, fx);
            }
        }
        _ => {}
    }
}

fn scale_pricing_tiers_prices(raw_tiers: &str, fx: f64) -> String {
    if !fx.is_finite() || fx <= 0.0 || (fx - 1.0).abs() <= 1e-12 {
        return raw_tiers.to_string();
    }
    let Ok(mut val) = serde_json::from_str::<Value>(raw_tiers) else {
        return raw_tiers.to_string();
    };
    if let Some(arr) = val.as_array_mut() {
        for item in arr.iter_mut() {
            if let Some(obj) = item.as_object_mut() {
                for (k, v) in obj.iter_mut() {
                    if k == "rate" || k.ends_with("_rate") || k.starts_with("rate_") {
                        if let Some(n) = v.as_f64().filter(|x| x.is_finite() && *x > 0.0) {
                            *v = serde_json::json!(scale_billing_price(n, fx));
                        }
                    }
                }
            }
        }
        return val.to_string();
    }
    raw_tiers.to_string()
}

fn scale_extended_config_prices(raw_ext: &str, billing_rule: &str, fx: f64) -> String {
    if !fx.is_finite() || fx <= 0.0 || (fx - 1.0).abs() <= 1e-12 {
        return raw_ext.to_string();
    }
    let is_fal_ref = billing_rule.trim().eq_ignore_ascii_case("fal_ref_video");
    let mut val = match serde_json::from_str::<Value>(raw_ext) {
        Ok(v) if v.is_object() => v,
        _ if is_fal_ref => serde_json::json!({}),
        _ => return raw_ext.to_string(),
    };
    if let Some(obj) = val.as_object_mut() {
        for map_key in ["price_table", "resolution_rates"] {
            if let Some(tree) = obj.get_mut(map_key).filter(|v| v.is_object()) {
                scale_price_tree_json(tree, fx);
            }
        }
        if let Some(gc) = obj.get_mut("gpt_config").and_then(Value::as_object_mut) {
            for entry in gc.values_mut() {
                if let Some(rate_val) = entry.get_mut("rate") {
                    if let Some(n) = rate_val.as_f64().filter(|x| x.is_finite() && *x > 0.0) {
                        *rate_val = serde_json::json!(scale_billing_price(n, fx));
                    }
                }
            }
        }
        for (k, v) in obj.iter_mut() {
            if (k.ends_with("_rate") && k != "tax_rate") || k == "ref_token_rate_per_1k" {
                if let Some(n) = v.as_f64().filter(|x| x.is_finite() && *x > 0.0) {
                    *v = serde_json::json!(scale_billing_price(n, fx));
                }
            }
        }
        // fal_ref_video 中继缺省 ref_token_rate_per_1k 为 0.02（上游币种），跨币种时显式落盘折算值防止少收
        if is_fal_ref && !obj.contains_key("ref_token_rate_per_1k") {
            obj.insert(
                "ref_token_rate_per_1k".to_string(),
                serde_json::json!(scale_billing_price(0.02, fx)),
            );
        }
        return val.to_string();
    }
    raw_ext.to_string()
}

pub(crate) fn extract_upstream_billing_fields(
    b: &Value,
    remote_tz: &str,
    local_tz: &str,
    effective_fx: f64,
) -> LocalBillingSnapshot {
    let fx = sanitize_fx_rate(effective_fx, 1.0);
    let num = |k: &str| {
        let raw = b
            .get(k)
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0);
        scale_billing_price(raw, fx)
    };
    let billing_type = b
        .get("billing_type")
        .and_then(Value::as_str)
        .unwrap_or("tokens")
        .to_string();
    let billing_rule = b
        .get("billing_rule")
        .and_then(Value::as_str)
        .unwrap_or("standard")
        .to_string();
    let raw_pricing_tiers = match b.get("pricing_tiers") {
        Some(Value::String(s)) => s.clone(),
        Some(v) if !v.is_null() => v.to_string(),
        _ => "[]".to_string(),
    };
    let pricing_tiers = scale_pricing_tiers_prices(&raw_pricing_tiers, fx);
    let raw_extended_config = match b.get("extended_config") {
        Some(Value::String(s)) => s.clone(),
        Some(v) if !v.is_null() => v.to_string(),
        _ => "{}".to_string(),
    };
    let tz_shifted_ext =
        shift_billing_extended_config_timezone(&raw_extended_config, remote_tz, local_tz);
    let extended_config = scale_extended_config_prices(&tz_shifted_ext, &billing_rule, fx);
    LocalBillingSnapshot {
        billing_type,
        billing_rule,
        prompt_rate: num("prompt_rate"),
        completion_rate: num("completion_rate"),
        cached_rate: num("cached_rate"),
        claude_cache_creation_rate: num("claude_cache_creation_rate"),
        claude_cache_read_rate: num("claude_cache_read_rate"),
        fixed_rate: num("fixed_rate"),
        duration_rate: num("duration_rate"),
        pricing_tiers,
        extended_config,
    }
}

/// 生成带上游 2 位唯一源号前缀的本站计费规则 PID（如 `K0-73412`），与 `local_mid = "{source_code}-{remote_mid}"` 对称；
/// 若上游未返回 `billing.pid`，自动回退使用 `remote_mid`（如 `K0-308750`）。
pub(crate) fn format_source_billing_pid(
    source_code: &str,
    remote_pid: &str,
    remote_mid: &str,
) -> String {
    let suffix = if !remote_pid.trim().is_empty() {
        remote_pid.trim()
    } else {
        remote_mid.trim()
    };
    format_source_local_mid(source_code, suffix)
}

/// 巡检/再上架时刷新本源自动创建的镜像计费规则：
/// - 严格校验 `is_system = 0` 且 `pid` 属于本源前缀 `{source_code}-...`，绝不覆写本站自有/系统/他源规则；
/// - 若当前规则 `pid` 与上游最新 `expected_pid` 一致，原位更新全部 11 项计费字段并在停用时恢复 `is_active = 1`；
/// - 若上游将该模型切换到了另一条计费规则（`pid != expected_pid`），严禁原位篡改旧规则（以免写坏同源共用模型）：
///   `allow_rebind_on_pid_change = true` 时幂等创建/刷新新 `expected_pid` 规则并返回 `Rebound` 供调用方改绑模型，
///   `false` 时按 `NotSourceOwned` 交由膨胀护栏核验。
#[allow(clippy::too_many_arguments)]
pub(crate) async fn sync_source_owned_billing_rule_from_upstream(
    state: &AppState,
    source_code: &str,
    billing_rule_id: i64,
    known_rule_meta: Option<(&str, i64)>,
    remote_model: &Value,
    provider_id: Option<i64>,
    type_id: Option<i64>,
    local_tz: &str,
    effective_fx: f64,
    allow_rebind_on_pid_change: bool,
) -> AppResult<OwnedBillingSyncOutcome> {
    let code = source_code.trim().to_ascii_uppercase();
    if code.is_empty() {
        return Ok(OwnedBillingSyncOutcome::NotSourceOwned);
    }
    let Some(b) = remote_model.get("billing").filter(|v| v.is_object()) else {
        return Ok(OwnedBillingSyncOutcome::NotSourceOwned);
    };

    let (cur_pid, cur_is_system) = if let Some((pid, is_sys)) = known_rule_meta {
        (pid.trim().to_string(), is_sys)
    } else {
        let Some((pid, is_sys)) = sqlx::query_as::<_, (String, i64)>(&state.db.format_query(
            "SELECT COALESCE(pid, ''), COALESCE(is_system, 0) FROM billing_rules WHERE id = ?",
        ))
        .bind(billing_rule_id)
        .fetch_optional(&state.db.pool)
        .await?
        else {
            return Ok(OwnedBillingSyncOutcome::NotSourceOwned);
        };
        (pid.trim().to_string(), is_sys)
    };

    if !is_source_owned_billing_pid(&code, &cur_pid, cur_is_system) {
        return Ok(OwnedBillingSyncOutcome::NotSourceOwned);
    }

    let expected_pid = resolve_expected_source_billing_pid(&code, remote_model);
    if !expected_pid.contains('-') {
        return Ok(OwnedBillingSyncOutcome::NotSourceOwned);
    }

    let remote_tz = remote_model
        .pointer("/discounts/site_timezone")
        .and_then(Value::as_str)
        .unwrap_or("Asia/Shanghai");
    let f = extract_upstream_billing_fields(b, remote_tz, local_tz, effective_fx);

    if cur_pid.eq_ignore_ascii_case(&expected_pid) {
        let affected = sqlx::query(
            r#"UPDATE billing_rules SET
                   billing_type = $1, prompt_rate = $2, completion_rate = $3, cached_rate = $4,
                   claude_cache_creation_rate = $5, claude_cache_read_rate = $6,
                   fixed_rate = $7, duration_rate = $8, billing_rule = $9,
                   pricing_tiers = $10, extended_config = $11,
                   is_active = 1, updated_at = CURRENT_TIMESTAMP
               WHERE id = $12 AND is_system = 0 AND pid = $13
                 AND (billing_type, prompt_rate, completion_rate, cached_rate,
                      claude_cache_creation_rate, claude_cache_read_rate,
                      fixed_rate, duration_rate, billing_rule,
                      pricing_tiers, extended_config, is_active)
                     IS DISTINCT FROM ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, 1)"#,
        )
        .bind(&f.billing_type)
        .bind(f.prompt_rate)
        .bind(f.completion_rate)
        .bind(f.cached_rate)
        .bind(f.claude_cache_creation_rate)
        .bind(f.claude_cache_read_rate)
        .bind(f.fixed_rate)
        .bind(f.duration_rate)
        .bind(&f.billing_rule)
        .bind(&f.pricing_tiers)
        .bind(&f.extended_config)
        .bind(billing_rule_id)
        .bind(&cur_pid)
        .execute(&state.db.pool)
        .await?
        .rows_affected();
        return Ok(OwnedBillingSyncOutcome::SyncedInPlace {
            changed: affected > 0,
            snapshot: f,
        });
    }

    if !allow_rebind_on_pid_change {
        return Ok(OwnedBillingSyncOutcome::NotSourceOwned);
    }

    let (new_billing_rule_id, _) = upsert_local_billing_rule_from_upstream(
        state,
        &code,
        remote_model,
        provider_id,
        type_id,
        local_tz,
        effective_fx,
    )
    .await?;
    Ok(OwnedBillingSyncOutcome::Rebound {
        new_billing_rule_id,
        snapshot: f,
    })
}

/// 原子清理本源自动创建的计费规则（`pid LIKE '{source_code}-%' AND is_system = 0`）：
/// 1. 仅限该源号前缀且非系统内置规则，绝不触碰本站自有规则或历史无前缀规则；
/// 2. 只要 `models` 或 `model_library` 仍有任意引用（多源共享、同源其他模型共用、解绑保留、手工改绑），严禁删除；
/// 3. 强制解绑且仍有在途异步任务时跳过清理，保障在途任务回调结算不丢计费规则。
pub(crate) async fn cleanup_unused_source_billing_rules(
    db: &crate::db::Database,
    source_code: &str,
    skip_when_running_tasks: bool,
) -> AppResult<i64> {
    let code = source_code.trim().to_ascii_uppercase();
    if code.is_empty() || skip_when_running_tasks {
        return Ok(0);
    }
    let prefix_like = format!("{code}-%");
    let deleted = sqlx::query(&db.format_query(
        r#"DELETE FROM billing_rules br
           WHERE br.is_system = 0
             AND br.pid LIKE ?
             AND NOT EXISTS (SELECT 1 FROM models m WHERE m.billing_rule_id = br.id)
             AND NOT EXISTS (SELECT 1 FROM model_library ml WHERE ml.billing_rule_id = br.id)"#,
    ))
    .bind(&prefix_like)
    .execute(&db.pool)
    .await?
    .rows_affected() as i64;
    Ok(deleted)
}

/// 按 `{source_code}-{remote_pid}` 在本站幂等创建或复用本源独占计费规则（返回 `(rule_id, created_new)`）：
/// 同源多个模型共用同一上游 `billing.pid` 时自动复用并刷新最新原价，不制造重复僵尸规则。
pub(crate) async fn upsert_local_billing_rule_from_upstream(
    state: &AppState,
    source_code: &str,
    remote_model: &Value,
    provider_id: Option<i64>,
    type_id: Option<i64>,
    local_tz: &str,
    effective_fx: f64,
) -> AppResult<(i64, bool)> {
    let Some(b) = remote_model.get("billing").filter(|v| v.is_object()) else {
        return Err(AppError::BadRequest(
            "该上游模型未返回有效计费规则，请手动选择本站已有计费规则".to_string(),
        ));
    };
    let display_name = remote_model
        .get("display_name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .or_else(|| remote_model.get("model_id").and_then(Value::as_str))
        .unwrap_or("上游模型");
    let raw_name = b
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(display_name);

    let remote_mid = remote_model
        .get("mid")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let remote_pid = b
        .get("pid")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");

    let pid = {
        let formatted = format_source_billing_pid(source_code, remote_pid, remote_mid);
        if formatted.is_empty() {
            format!("tms_{}_{}", remote_mid, Utc::now().timestamp_millis() % 100_000)
        } else {
            formatted
        }
    };

    let remote_tz = remote_model
        .pointer("/discounts/site_timezone")
        .and_then(Value::as_str)
        .unwrap_or("Asia/Shanghai");
    let f = extract_upstream_billing_fields(b, remote_tz, local_tz, effective_fx);

    // 同源同 PID 已存在（非系统内置）：直接刷新上游最新原价并幂等复用
    if let Some(existing_id) = sqlx::query_scalar::<_, i64>(&state.db.format_query(
        "SELECT id FROM billing_rules WHERE pid = ? AND is_system = 0 LIMIT 1",
    ))
    .bind(&pid)
    .fetch_optional(&state.db.pool)
    .await?
    {
        sqlx::query(&state.db.format_query(
            r#"UPDATE billing_rules SET
                   billing_type = ?, prompt_rate = ?, completion_rate = ?, cached_rate = ?,
                   claude_cache_creation_rate = ?, claude_cache_read_rate = ?,
                   fixed_rate = ?, duration_rate = ?, billing_rule = ?,
                   pricing_tiers = ?, extended_config = ?,
                   is_active = 1, updated_at = CURRENT_TIMESTAMP
               WHERE id = ?"#,
        ))
        .bind(&f.billing_type)
        .bind(f.prompt_rate)
        .bind(f.completion_rate)
        .bind(f.cached_rate)
        .bind(f.claude_cache_creation_rate)
        .bind(f.claude_cache_read_rate)
        .bind(f.fixed_rate)
        .bind(f.duration_rate)
        .bind(&f.billing_rule)
        .bind(&f.pricing_tiers)
        .bind(&f.extended_config)
        .bind(existing_id)
        .execute(&state.db.pool)
        .await?;
        return Ok((existing_id, false));
    }

    // 确保唯一规则名称
    let mut final_name = raw_name.to_string();
    let name_exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM billing_rules WHERE name = ? LIMIT 1"),
    )
    .bind(&final_name)
    .fetch_optional(&state.db.pool)
    .await?;
    if name_exists.is_some() {
        final_name = format!("{raw_name} · {pid}");
    }

    let id: i64 = sqlx::query(&state.db.format_query(
        r#"INSERT INTO billing_rules
               (name, billing_type, prompt_rate, completion_rate, cached_rate,
                claude_cache_creation_rate, claude_cache_read_rate, fixed_rate, duration_rate,
                billing_rule, pricing_tiers, extended_config, is_active, is_system, pid,
                provider_id, type_id, pricing_type, sort_order)
           VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, 0, ?, ?, ?, 'custom', 0)
           RETURNING id"#,
    ))
    .bind(&final_name)
    .bind(&f.billing_type)
    .bind(f.prompt_rate)
    .bind(f.completion_rate)
    .bind(f.cached_rate)
    .bind(f.claude_cache_creation_rate)
    .bind(f.claude_cache_read_rate)
    .bind(f.fixed_rate)
    .bind(f.duration_rate)
    .bind(&f.billing_rule)
    .bind(&f.pricing_tiers)
    .bind(&f.extended_config)
    .bind(&pid)
    .bind(provider_id)
    .bind(type_id)
    .fetch_one(&state.db.pool)
    .await?
    .get("id");

    Ok((id, true))
}

const TKEAPI_PASSTHROUGH_FORWARD_RULE_NAME: &str = "TKEAPI 模型源直通";
const TKEAPI_PASSTHROUGH_FORWARD_RULE_DESC: &str = "供「TKEAPI模型源运营」上架模型使用的专属直通转发规则：原路径透传至上游 TKEAPI 网关（兼容 OpenAI 及各厂商原生协议，自动映射路径与请求体模型名），统一 Bearer 鉴权，异步任务统一走 /v1/tasks/${task_id} 轮询。";
const TKEAPI_PASSTHROUGH_FORWARD_RULE_CONFIG: &str =
    r#"{"target_type":"tkeapi","auth_type":"bearer","poll_path":"/v1/tasks/${task_id}"}"#;

/// 确保本站内置「TKEAPI 模型源直通」转发规则存在且启用，返回其主键 ID。
/// 彻底取代跨站随机 EID / 名称猜测匹配，消除异构站点撞号错绑、云签名冲突与二次级联问题。
pub(crate) async fn ensure_tkeapi_passthrough_forward_rule_id(state: &AppState) -> AppResult<i64> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(&state.db.format_query(
        "SELECT id FROM forward_rules WHERE name = ? AND is_active = 1 LIMIT 1",
    ))
    .bind(TKEAPI_PASSTHROUGH_FORWARD_RULE_NAME)
    .fetch_optional(&state.db.pool)
    .await?
    {
        return Ok(id);
    }
    if let Some(id) = sqlx::query_scalar::<_, i64>(&state.db.format_query(
        "SELECT id FROM forward_rules WHERE is_active = 1 AND config_json LIKE '%\"target_type\":\"tkeapi\"%' ORDER BY (is_system = 1) DESC, id ASC LIMIT 1",
    ))
    .fetch_optional(&state.db.pool)
    .await?
    {
        return Ok(id);
    }
    // 兼容被禁用或蓝绿切换尚未跑完新迁移的场景：存在同名记录则重新激活，否则幂等新建
    if let Some(existing_id) = sqlx::query_scalar::<_, i64>(&state.db.format_query(
        "SELECT id FROM forward_rules WHERE name = ? LIMIT 1",
    ))
    .bind(TKEAPI_PASSTHROUGH_FORWARD_RULE_NAME)
    .fetch_optional(&state.db.pool)
    .await?
    {
        sqlx::query(&state.db.format_query(
            "UPDATE forward_rules SET is_active = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(existing_id)
        .execute(&state.db.pool)
        .await?;
        return Ok(existing_id);
    }
    let eid = state
        .db
        .generate_unique_forward_eid()
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let id: i64 = sqlx::query(&state.db.format_query(
        r#"INSERT INTO forward_rules
               (name, rule_type, description, config_json, category, is_active, is_system, eid)
           VALUES (?, 'tkeapi', ?, ?, '通用', 1, 1, ?)
           RETURNING id"#,
    ))
    .bind(TKEAPI_PASSTHROUGH_FORWARD_RULE_NAME)
    .bind(TKEAPI_PASSTHROUGH_FORWARD_RULE_DESC)
    .bind(TKEAPI_PASSTHROUGH_FORWARD_RULE_CONFIG)
    .bind(&eid)
    .fetch_one(&state.db.pool)
    .await?
    .get("id");
    Ok(id)
}

pub(crate) async fn auto_match_local_billing_rule_id(
    state: &AppState,
    source_code: &str,
    remote_model: &Value,
    currency_same: bool,
) -> AppResult<Option<i64>> {
    let remote_mid = remote_model
        .get("mid")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let remote_pid = remote_model
        .pointer("/billing/pid")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    // 优先匹配本源带前缀 PID（严禁拿跨站随机裸 pid 盲撞本站无关计费规则）
    let scoped_pid = format_source_billing_pid(source_code, remote_pid, remote_mid);
    if !scoped_pid.is_empty() {
        if let Some(id) = sqlx::query_scalar::<_, i64>(&state.db.format_query(
            "SELECT id FROM billing_rules WHERE pid = ? AND is_active = 1 LIMIT 1",
        ))
        .bind(&scoped_pid)
        .fetch_optional(&state.db.pool)
        .await?
        {
            return Ok(Some(id));
        }
    }
    // 跨币种时严禁按裸名称盲绑本站已有不同币种计费规则（避免如上游 CNY 规则误绑本站 USD 规则导致汇率重复折算亏本）
    if !currency_same {
        return Ok(None);
    }
    if let Some(name) = remote_model
        .pointer("/billing/name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some((id, pid, rule_kind, is_system)) = sqlx::query_as::<_, (i64, String, String, i64)>(
            &state.db.format_query(
                "SELECT id, COALESCE(pid, ''), COALESCE(billing_rule, ''), COALESCE(is_system, 0) \
                 FROM billing_rules WHERE name = ? AND is_active = 1 LIMIT 1",
            ),
        )
        .bind(name)
        .fetch_optional(&state.db.pool)
        .await?
        {
            let volc_plugin_on = crate::api::plugins::is_plugin_compiled("volcengine_enhance")
                && crate::api::plugins::is_plugin_enabled(state, "volcengine_enhance").await;
            let commercial_presets_on =
                crate::api::billing_rules::is_commercial_preset_models_on(state).await;
            if crate::api::billing_rules::billing_rule_visible_for_plugins(
                name,
                &pid,
                &rule_kind,
                id,
                is_system,
                volc_plugin_on,
                commercial_presets_on,
                None,
            ) {
                return Ok(Some(id));
            }
        }
    }
    Ok(None)
}

/// 生成带上游 2 位唯一编号前缀的本站模型 MID（如 `A3-308750`），彻底隔离多上游与本站自有 MID 空间。
pub(crate) fn format_source_local_mid(source_code: &str, remote_mid: &str) -> String {
    let code = source_code.trim().to_ascii_uppercase();
    let rmid = remote_mid.trim();
    if code.is_empty() {
        rmid.to_string()
    } else if rmid.is_empty() {
        code
    } else {
        format!("{code}-{rmid}")
    }
}

async fn is_local_mid_taken(state: &AppState, mid: &str) -> AppResult<bool> {
    let taken: bool = sqlx::query_scalar(&state.db.format_query(
        "SELECT EXISTS(SELECT 1 FROM models WHERE mid = ?) OR EXISTS(SELECT 1 FROM model_library WHERE mid = ?)",
    ))
    .bind(mid)
    .bind(mid)
    .fetch_one(&state.db.pool)
    .await?;
    Ok(taken)
}

pub(crate) async fn allocate_local_mid(
    state: &AppState,
    source_code: &str,
    remote_mid: &str,
) -> AppResult<String> {
    let base = format_source_local_mid(source_code, remote_mid);
    if !base.is_empty() && !is_local_mid_taken(state, &base).await? {
        return Ok(base);
    }
    for seq in 2..=100_i64 {
        let candidate = format!("{base}-{seq}");
        if !is_local_mid_taken(state, &candidate).await? {
            return Ok(candidate);
        }
    }
    Ok(format!("{base}-{}", Utc::now().timestamp_millis() % 1_000_000))
}

