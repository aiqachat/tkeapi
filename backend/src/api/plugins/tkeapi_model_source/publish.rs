/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 模型选品上架、软上下架（启停开关）、彻底移除、快捷调折扣、本地选项加载与后台定时巡检。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{Datelike, Utc};
use serde_json::{json, Value};
use sqlx::Row;

use super::billing_sync::{
    allocate_local_mid, auto_match_local_billing_rule_id, cleanup_unused_source_billing_rules,
    ensure_named_class_id, ensure_tkeapi_passthrough_forward_rule_id,
    extract_upstream_billing_fields, is_custom_billing_rule,
    sync_source_owned_billing_rule_from_upstream, upsert_local_billing_rule_from_upstream,
    OwnedBillingSyncOutcome,
};
use super::managed::{
    channel_models_cover_binding, count_running_async_tasks_for_mid, load_local_user_levels,
    load_managed_channel_ids_for_source, parse_group_list_json, resolve_effective_access_scope,
    sync_managed_channel_for_source, sync_managed_channel_with_row,
    sync_model_alias_for_local_model, validate_and_normalize_binding_access,
};
use super::pricing_guard::{
    build_local_discount_schedule_from_upstream, compute_cache_read_floors,
    compute_cache_read_guard_floor, compute_effective_floor_rate, compute_guarded_discount,
    compute_local_cost_rate, compute_price_sync_cache_read_target, compute_price_sync_targets,
    compute_upstream_billing_inflation_with_fx, ensure_source_billing_currency_migrated,
    evaluate_local_pricing_guard,
    extract_upstream_discount_profile, is_auto_raise_both_effective, is_floor_inverted,
    is_price_sync_mode, is_remote_chat_cache_read, is_source_synced_schedule,
    load_local_billing_snapshot_by_id, normalize_auto_raise_both_mode,
    normalize_binding_auto_sync_minutes, normalize_markup_mode,
    reconcile_shared_other_sources_for_models, reconcile_source_from_cached_snapshot,
    resolve_effective_price_guard, resolve_next_binding_active_on_edit,
    resolve_source_currency_context, sanitize_positive_f64, supports_auto_raise_both,
    EffectivePriceGuard, LocalBillingSnapshot, LocalPricingRow, SyncedCacheReadTargets,
    UpstreamDiscountProfile,
};
use super::remote_token::{allowed_models_match, parse_allowed_models};
use super::types::{
    BindingDetailView, BindingRow, CopyModelToLocalRequest, LocalClassificationOption,
    LocalClassificationsBundle, LocalUserLevelOption, PublishModelsRequest,
    SetBindingsAutoRaiseRequest, SetBindingsStatusRequest, SetBindingsUserGroupsRequest,
    SourceBindingCounts, TkeapiModelSourceRow, UnpublishModelsRequest,
    UpdateBindingsPricingRequest, AUTO_RAISE_BOTH_INHERIT, AUTO_RAISE_BOTH_OFF,
    AUTO_RAISE_BOTH_ON, BINDING_ACCESS_ALL, BINDING_ACCESS_INHERIT,
    BINDING_AUTO_SYNC_FOLLOW_SOURCE, BINDING_SELECT_COLS, COPY_MODE_BILLING_ONLY, COPY_MODE_FULL,
    COPY_MODE_MODEL_ONLY, CURRENCY_MODE_MANUAL, MARKUP_FIXED, MARKUP_SYNC, PLUGIN_NAME,
    SOURCE_SELECT_COLS,
};
use crate::api::plugins::manager::is_plugin_enabled;
use crate::error::{AppError, AppResult};
use crate::time_system::DbTs;
use crate::AppState;

macro_rules! cache_read_guard_set_sql {
    () => {
        "cache_read_site_discount_enabled = CASE WHEN ? THEN ? ELSE CASE WHEN ? THEN 1 ELSE COALESCE(cache_read_site_discount_enabled, 0) END END, \
         cache_read_site_discount = CASE WHEN ? THEN ? ELSE CASE WHEN (? OR COALESCE(cache_read_site_discount_enabled, 0) = 1) THEN GREATEST(CASE WHEN COALESCE(cache_read_site_discount_enabled, 0) = 1 THEN COALESCE(cache_read_site_discount, 1.0) ELSE ? END, ?) ELSE ? END END, \
         cache_read_global_discount_enabled = CASE WHEN ? THEN ? ELSE CASE WHEN ? THEN 1 ELSE COALESCE(cache_read_global_discount_enabled, 0) END END, \
         cache_read_global_discount = CASE WHEN ? THEN ? ELSE CASE WHEN (? OR COALESCE(cache_read_global_discount_enabled, 0) = 1) THEN GREATEST(CASE WHEN COALESCE(cache_read_global_discount_enabled, 0) = 1 THEN COALESCE(cache_read_global_discount, 1.0) ELSE ? END, ?) ELSE ? END END, \
         cache_read_voucher_site_discount_enabled = CASE WHEN ? THEN 1 ELSE COALESCE(cache_read_voucher_site_discount_enabled, 0) END, \
         cache_read_voucher_site_discount = CASE WHEN (? OR COALESCE(cache_read_voucher_site_discount_enabled, 0) = 1) THEN GREATEST(CASE WHEN COALESCE(cache_read_voucher_site_discount_enabled, 0) = 1 THEN COALESCE(cache_read_voucher_site_discount, 1.0) ELSE ? END, ?) ELSE ? END"
    };
}

fn bind_cache_read_guard<'q>(
    mut q: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>,
    is_chat_cr: bool,
    profile: Option<&UpstreamDiscountProfile>,
    base_inflation: Option<f64>,
    (fx, eff_guard): (f64, EffectivePriceGuard),
    (markup_mode, markup_value): (&str, f64),
    (site_disc, site_en, global_disc, global_en, voucher_disc): (f64, i64, f64, i64, f64),
) -> sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments> {
    let exact_sync = profile
        .zip(base_inflation)
        .filter(|_| is_chat_cr && is_price_sync_mode(markup_mode))
        .map(|(p, inf)| compute_price_sync_cache_read_target(p, inf, fx, site_disc, global_disc));
    let cr_guard = profile.filter(|_| is_chat_cr).map_or(0.0, |p| {
        compute_cache_read_guard_floor(p, base_inflation, fx, eff_guard, markup_mode, markup_value)
    });
    let (cr_site, cr_global, cr_voucher) =
        compute_cache_read_floors(site_disc, site_en, global_disc, voucher_disc, cr_guard);
    let force_voucher = is_chat_cr && cr_voucher > voucher_disc + 1e-6;
    let has_exact = exact_sync.is_some();
    let t = exact_sync.unwrap_or(SyncedCacheReadTargets {
        site_enabled: 0,
        site_discount: 1.0,
        global_enabled: 0,
        global_discount: 1.0,
    });
    for (exact_en, exact_rate, force, reg_disc, cr_floor) in [
        (
            t.site_enabled,
            t.site_discount,
            is_chat_cr && cr_site > site_disc + 1e-6,
            site_disc,
            cr_site,
        ),
        (
            t.global_enabled,
            t.global_discount,
            is_chat_cr && global_en == 1 && cr_global > global_disc + 1e-6,
            global_disc,
            cr_global,
        ),
    ] {
        q = q
            .bind(has_exact)
            .bind(exact_en)
            .bind(force)
            .bind(has_exact)
            .bind(exact_rate)
            .bind(force)
            .bind(reg_disc)
            .bind(cr_floor)
            .bind(reg_disc);
    }
    q.bind(force_voucher)
        .bind(force_voucher)
        .bind(voucher_disc)
        .bind(cr_voucher)
        .bind(voucher_disc)
}

/// B 模式写入同步生成的分时段/限时计划；关闭同步或上游无动态计划时仅清空插件托管生成的计划，保留管理员手工活动。
fn resolve_next_discount_schedule(
    profile: Option<&UpstreamDiscountProfile>,
    sync_sched: bool,
    old_schedule: String,
    (fx, base_inflation): (f64, f64),
    (markup_mode, markup_value): (&str, f64),
    (site_disc, global_en, global_disc): (f64, &mut i64, &mut f64),
    local_tz: &str,
) -> String {
    if sync_sched {
        let Some(p) = profile else {
            return old_schedule;
        };
        if p.has_dynamic_schedule() {
            // Relay 仅在 global_discount_enabled = 1 时生效 discount_schedule
            if *global_en != 1 {
                *global_en = 1;
                *global_disc = site_disc;
            }
            let synced = build_local_discount_schedule_from_upstream(
                p,
                fx,
                base_inflation,
                site_disc,
                *global_disc,
                markup_mode,
                markup_value,
                local_tz,
            );
            if !synced.is_empty() {
                return synced;
            }
        }
    }
    if is_source_synced_schedule(&old_schedule) {
        String::new()
    } else {
        old_schedule
    }
}

pub async fn load_source_binding_counts(
    state: &AppState,
) -> AppResult<HashMap<i64, SourceBindingCounts>> {
    let rows: Vec<(i64, i64, i64, i64, i64, i64)> = sqlx::query_as(&state.db.format_query(
        r#"SELECT b.source_id,
                  COUNT(*)::bigint AS bound_count,
                  COUNT(*) FILTER (WHERE b.is_active = 1)::bigint AS published_count,
                  COUNT(*) FILTER (WHERE COALESCE(b.markup_mode, 'fixed') = 'sync')::bigint AS price_sync_count,
                  COUNT(*) FILTER (WHERE b.cost_inverted = 1)::bigint AS inverted_count,
                  COUNT(*) FILTER (WHERE b.remote_missing = 1)::bigint AS missing_count
           FROM tkeapi_model_source_bindings b
           INNER JOIN models m ON m.id = b.local_model_id
           GROUP BY b.source_id"#,
    ))
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    let mut out = HashMap::with_capacity(rows.len());
    for (sid, bound_count, published_count, price_sync_count, inverted_count, missing_count) in rows
    {
        out.insert(
            sid,
            SourceBindingCounts {
                bound_count,
                published_count,
                price_sync_count,
                inverted_count,
                missing_count,
            },
        );
    }
    Ok(out)
}

/// 解析上架/更新绑定时的最终定价模式：
/// - 上游源开启「全源自动价格同步(`source_auto_price_sync == 1`)」时，强制统一锁定为 `sync`（价格同步），杜绝单模型混杂加价/手动冲突；
/// - 上游源关闭全源同步时：优先采用请求显式传入的 `markup_mode`，缺省时已上架绑定保留既有策略，新上架默认 `fixed`（手动原价）。
#[inline]
pub(crate) fn resolve_default_publish_markup_mode(
    explicit_mode: Option<&str>,
    prev_binding_mode: Option<&str>,
    source_auto_price_sync: i64,
) -> String {
    if source_auto_price_sync == 1 {
        return MARKUP_SYNC.to_string();
    }
    if let Some(m) = explicit_mode.map(str::trim).filter(|s| !s.is_empty()) {
        normalize_markup_mode(m)
    } else if let Some(prev) = prev_binding_mode.map(str::trim).filter(|s| !s.is_empty()) {
        normalize_markup_mode(prev)
    } else {
        MARKUP_FIXED.to_string()
    }
}

/// 加载某个源站的全部绑定详情（联表本站 models、分类维度与 billing_rules，实时返回本站品牌/分类/类型、售价、用户组生效权限、计费膨胀系数与计费规则名）。
pub async fn load_bindings_for_source(
    state: &AppState,
    source: &TkeapiModelSourceRow,
    source_price_guard_mode: &str,
    currency_rate: f64,
    remote_models: &[Value],
    local_levels: &[LocalUserLevelOption],
) -> AppResult<Vec<BindingDetailView>> {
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
    let src_allow = parse_group_list_json(&source.default_user_groups);
    let src_exclude = parse_group_list_json(&source.default_exclude_user_groups);

    let rows = sqlx::query(&state.db.format_query(
        r#"SELECT b.id, b.source_id, b.remote_mid, b.remote_model_id, b.local_model_id, b.local_mid,
                  b.markup_mode, b.markup_value, b.last_remote_effective_discount,
                  b.cost_inverted, b.remote_missing, b.is_active,
                  COALESCE(b.sync_discount_schedule, 1) AS sync_discount_schedule,
                  COALESCE(b.auto_raise_both_mode, 0) AS auto_raise_both_mode,
                  COALESCE(b.auto_sync_minutes, -1) AS auto_sync_minutes,
                  b.last_price_synced_at,
                  COALESCE(b.access_scope_mode, 0) AS access_scope_mode,
                  COALESCE(b.user_groups, '[]') AS user_groups,
                  COALESCE(b.exclude_user_groups, '[]') AS exclude_user_groups,
                  b.updated_at,
                  COALESCE(m.model_id, '') AS local_model_key,
                  COALESCE(m.name, '') AS local_model_name,
                  COALESCE(m.is_active, 0) AS local_is_active,
                  COALESCE(m.is_listed, 0) AS local_is_listed,
                  mp.id AS local_provider_id,
                  COALESCE(mp.name, '') AS local_provider_name,
                  map.id AS local_api_provider_id,
                  COALESCE(map.name, '') AS local_api_provider_name,
                  mt.id AS local_type_id,
                  COALESCE(mt.name, '') AS local_type_name,
                  m.billing_rule_id AS local_billing_rule_id,
                  br.id AS active_billing_rule_id,
                  COALESCE(br.name, '') AS local_billing_rule_name,
                  COALESCE(br.pid, '') AS local_billing_rule_pid,
                  COALESCE(br.is_system, 0) AS local_billing_rule_is_system,
                  COALESCE(br.billing_type, '') AS l_billing_type,
                  COALESCE(br.billing_rule, '') AS l_billing_rule,
                  COALESCE(br.prompt_rate, 0.0) AS l_prompt,
                  COALESCE(br.completion_rate, 0.0) AS l_comp,
                  COALESCE(br.cached_rate, 0.0) AS l_cached,
                  COALESCE(br.claude_cache_creation_rate, 0.0) AS l_claude_cc,
                  COALESCE(br.claude_cache_read_rate, 0.0) AS l_claude_cr,
                  COALESCE(br.fixed_rate, 0.0) AS l_fixed,
                  COALESCE(br.duration_rate, 0.0) AS l_dur,
                  COALESCE(br.pricing_tiers, '') AS l_pricing_tiers,
                  COALESCE(br.extended_config, '') AS l_extended_config,
                  COALESCE(m.site_discount, 1.0) AS local_site_discount,
                  COALESCE(m.site_discount_enabled, 0) AS local_site_discount_enabled,
                  COALESCE(m.global_discount, 1.0) AS local_global_discount,
                  COALESCE(m.global_discount_enabled, 0) AS local_global_discount_enabled,
                  COALESCE(m.discount_schedule, '') AS local_discount_schedule
           FROM tkeapi_model_source_bindings b
           INNER JOIN models m ON m.id = b.local_model_id
           LEFT JOIN model_providers mp ON mp.id = m.provider_id AND mp.is_active = 1
           LEFT JOIN model_api_providers map ON map.id = m.api_provider_id AND map.is_active = 1
           LEFT JOIN model_types mt ON mt.id = m.type_id AND mt.is_active = 1
           LEFT JOIN billing_rules br ON br.id = m.billing_rule_id AND br.is_active = 1
           WHERE b.source_id = ?
           ORDER BY b.id DESC"#,
    ))
    .bind(source.id)
    .fetch_all(&state.db.pool)
    .await?;

    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;

    Ok(rows
        .into_iter()
        .map(|r| {
            let remote_mid: String = r.get("remote_mid");
            let local_br_id: Option<i64> = r.try_get("local_billing_rule_id").ok().flatten();
            let active_br_id: Option<i64> = r.try_get("active_billing_rule_id").ok().flatten();
            let local_br_pid: String = r.try_get("local_billing_rule_pid").unwrap_or_default();
            let local_br_is_system: i64 = r.try_get("local_billing_rule_is_system").unwrap_or(0);
            let matched_remote = by_mid.get(remote_mid.trim()).copied();
            let custom_billing_rule = is_custom_billing_rule(
                &source.source_code,
                active_br_id.is_some(),
                &local_br_pid,
                local_br_is_system,
                matched_remote,
            );
            let last_disc: Option<f64> = r.try_get("last_remote_effective_discount").ok().flatten();
            let (billing_inflation, billing_mismatch, eff_cost) =
                if let Some(rm) = matched_remote {
                    let snap = if active_br_id.is_some() {
                        LocalBillingSnapshot {
                            billing_type: r.try_get("l_billing_type").unwrap_or_default(),
                            billing_rule: r.try_get("l_billing_rule").unwrap_or_default(),
                            prompt_rate: r.try_get("l_prompt").unwrap_or(0.0),
                            completion_rate: r.try_get("l_comp").unwrap_or(0.0),
                            cached_rate: r.try_get("l_cached").unwrap_or(0.0),
                            claude_cache_creation_rate: r.try_get("l_claude_cc").unwrap_or(0.0),
                            claude_cache_read_rate: r.try_get("l_claude_cr").unwrap_or(0.0),
                            fixed_rate: r.try_get("l_fixed").unwrap_or(0.0),
                            duration_rate: r.try_get("l_dur").unwrap_or(0.0),
                            pricing_tiers: r.try_get("l_pricing_tiers").unwrap_or_default(),
                            extended_config: r.try_get("l_extended_config").unwrap_or_default(),
                        }
                    } else {
                        LocalBillingSnapshot::default()
                    };
                    let inf_opt = compute_upstream_billing_inflation_with_fx(
                        rm,
                        Some(&snap),
                        Some(site_tz.as_ref()),
                        currency_rate,
                    );
                    let eff = match (last_disc, inf_opt) {
                        (Some(d), Some(inf)) => Some(compute_local_cost_rate(d * inf, 1.0)),
                        _ => None,
                    };
                    (inf_opt, inf_opt.is_none(), eff)
                } else {
                    (
                        Some(1.0),
                        false,
                        last_disc.map(|d| compute_local_cost_rate(d, 1.0)),
                    )
                };
            let updated_at: DbTs = r.get("updated_at");
            let markup_mode: String = r.try_get("markup_mode").unwrap_or_else(|_| MARKUP_FIXED.into());
            let auto_raise_both_mode = normalize_auto_raise_both_mode(
                r.try_get("auto_raise_both_mode").unwrap_or(AUTO_RAISE_BOTH_INHERIT),
                &markup_mode,
            );
            let auto_raise_both_effective = is_auto_raise_both_effective(
                source_price_guard_mode,
                &markup_mode,
                auto_raise_both_mode,
            );
            let access_scope_mode: i64 = r
                .try_get("access_scope_mode")
                .unwrap_or(BINDING_ACCESS_INHERIT);
            let user_groups = parse_group_list_json(
                &r.try_get::<String, _>("user_groups").unwrap_or_default(),
            );
            let exclude_user_groups = parse_group_list_json(
                &r.try_get::<String, _>("exclude_user_groups")
                    .unwrap_or_default(),
            );
            let eff_scope = resolve_effective_access_scope(
                source.default_access_mode,
                &src_allow,
                &src_exclude,
                access_scope_mode,
                &user_groups,
                &exclude_user_groups,
                local_levels,
            );
            let (effective_access_mode, effective_user_groups, effective_exclude_user_groups) =
                eff_scope.as_view_fields();
            BindingDetailView {
                id: r.get("id"),
                source_id: r.get("source_id"),
                remote_mid,
                remote_model_id: r.get("remote_model_id"),
                local_model_id: r.get("local_model_id"),
                local_mid: r.get("local_mid"),
                local_model_key: r.try_get("local_model_key").unwrap_or_default(),
                local_model_name: r.try_get("local_model_name").unwrap_or_default(),
                local_is_active: r.try_get("local_is_active").unwrap_or(0),
                local_is_listed: r.try_get("local_is_listed").unwrap_or(0),
                local_provider_id: r.try_get("local_provider_id").ok().flatten(),
                local_provider_name: r.try_get("local_provider_name").unwrap_or_default(),
                local_api_provider_id: r.try_get("local_api_provider_id").ok().flatten(),
                local_api_provider_name: r.try_get("local_api_provider_name").unwrap_or_default(),
                local_type_id: r.try_get("local_type_id").ok().flatten(),
                local_type_name: r.try_get("local_type_name").unwrap_or_default(),
                local_billing_rule_id: local_br_id,
                local_billing_rule_name: r.try_get("local_billing_rule_name").unwrap_or_default(),
                local_billing_rule_pid: local_br_pid,
                custom_billing_rule,
                local_site_discount: r.try_get("local_site_discount").unwrap_or(1.0),
                local_site_discount_enabled: r.try_get("local_site_discount_enabled").unwrap_or(0),
                local_global_discount: r.try_get("local_global_discount").unwrap_or(1.0),
                local_global_discount_enabled: r
                    .try_get("local_global_discount_enabled")
                    .unwrap_or(0),
                local_discount_schedule: r.try_get("local_discount_schedule").unwrap_or_default(),
                sync_discount_schedule: r.try_get("sync_discount_schedule").unwrap_or(1),
                auto_raise_both_mode,
                auto_raise_both_effective,
                auto_sync_minutes: normalize_binding_auto_sync_minutes(
                    r.try_get("auto_sync_minutes")
                        .unwrap_or(BINDING_AUTO_SYNC_FOLLOW_SOURCE),
                ),
                last_price_synced_at: r
                    .try_get::<Option<DbTs>, _>("last_price_synced_at")
                    .ok()
                    .flatten()
                    .map(DbTs::into_string),
                access_scope_mode,
                user_groups,
                exclude_user_groups,
                effective_access_mode,
                effective_user_groups,
                effective_exclude_user_groups,
                markup_mode,
                markup_value: r.try_get("markup_value").unwrap_or(0.0),
                last_remote_effective_discount: last_disc,
                effective_cost_rate: eff_cost,
                billing_inflation,
                billing_mismatch,
                cost_inverted: r.try_get("cost_inverted").unwrap_or(0),
                remote_missing: r.try_get("remote_missing").unwrap_or(0),
                is_active: r.try_get("is_active").unwrap_or(1),
                updated_at: updated_at.into_string(),
            }
        })
        .collect())
}

async fn query_active_class_table(
    db: &crate::db::Database,
    table: &str,
) -> AppResult<Vec<LocalClassificationOption>> {
    let sql = format!(
        "SELECT id, name, COALESCE(name_en, '') AS name_en, is_active, sort_order \
         FROM {table} WHERE is_active = 1 ORDER BY sort_order DESC, id ASC"
    );
    let rows = sqlx::query(&db.format_query(&sql))
        .fetch_all(&db.pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| LocalClassificationOption {
            id: r.get("id"),
            name: r.get("name"),
            name_en: r.try_get("name_en").unwrap_or_default(),
            is_active: r.try_get("is_active").unwrap_or(1),
            sort_order: r.try_get("sort_order").unwrap_or(0),
        })
        .collect())
}

/// 加载本站当前启用的模型品牌（`model_providers`）、API服务商（`model_api_providers`）与模型类型（`model_types`）。
pub async fn load_local_classifications(
    db: &crate::db::Database,
) -> AppResult<LocalClassificationsBundle> {
    let (providers, api_providers, types) = tokio::try_join!(
        query_active_class_table(db, "model_providers"),
        query_active_class_table(db, "model_api_providers"),
        query_active_class_table(db, "model_types"),
    )?;
    Ok(LocalClassificationsBundle {
        providers,
        api_providers,
        types,
    })
}

async fn resolve_class_id_for_publish(
    state: &AppState,
    table: &str,
    label: &str,
    override_opt: Option<Option<i64>>,
    existing_opt: Option<Option<i64>>,
    upstream_name: &str,
) -> AppResult<Option<i64>> {
    match override_opt {
        Some(None) => Ok(None),
        Some(Some(cid)) => {
            let sql = format!("SELECT id FROM {table} WHERE id = ? AND is_active = 1 LIMIT 1");
            let valid: Option<i64> = sqlx::query_scalar(&state.db.format_query(&sql))
                .bind(cid)
                .fetch_optional(&state.db.pool)
                .await?;
            if valid.is_none() {
                return Err(AppError::BadRequest(format!(
                    "所选{label}(id={cid})不存在或已禁用"
                )));
            }
            Ok(valid)
        }
        None => match existing_opt {
            Some(old_id) => Ok(old_id),
            None => ensure_named_class_id(state, table, upstream_name).await,
        },
    }
}

/// 加载本站计费规则、转发规则、模型与币种信息，供上架弹窗智能匹配与选择。
pub async fn load_local_publish_options(state: &AppState) -> AppResult<Value> {
    let volc_plugin_on = crate::api::plugins::is_plugin_compiled("volcengine_enhance")
        && crate::api::plugins::is_plugin_enabled(state, "volcengine_enhance").await;
    let commercial_presets_on =
        crate::api::billing_rules::is_commercial_preset_models_on(state).await;
    let billing_rows = sqlx::query(&state.db.format_query(
        "SELECT id, COALESCE(pid, '') AS pid, name, billing_type, billing_rule, \
                COALESCE(is_system, 0) AS is_system, \
                prompt_rate, completion_rate, fixed_rate, duration_rate \
         FROM billing_rules WHERE is_active = 1 ORDER BY sort_order DESC, id DESC",
    ))
    .fetch_all(&state.db.pool)
    .await?;
    let billing_rules: Vec<Value> = billing_rows
        .into_iter()
        .filter(|r| {
            let id: i64 = r.get("id");
            let pid: String = r.try_get("pid").unwrap_or_default();
            let name: String = r.get("name");
            let billing_rule: String = r.try_get("billing_rule").unwrap_or_default();
            let is_system: i64 = r.try_get("is_system").unwrap_or(0);
            crate::api::billing_rules::billing_rule_visible_for_plugins(
                &name,
                &pid,
                &billing_rule,
                id,
                is_system,
                volc_plugin_on,
                commercial_presets_on,
                None,
            )
        })
        .map(|r| {
            json!({
                "id": r.get::<i64, _>("id"),
                "pid": r.try_get::<String, _>("pid").unwrap_or_default(),
                "name": r.get::<String, _>("name"),
                "billing_type": r.get::<String, _>("billing_type"),
                "billing_rule": r.try_get::<String, _>("billing_rule").unwrap_or_default(),
                "prompt_rate": r.try_get::<f64, _>("prompt_rate").unwrap_or(0.0),
                "completion_rate": r.try_get::<f64, _>("completion_rate").unwrap_or(0.0),
                "fixed_rate": r.try_get::<f64, _>("fixed_rate").unwrap_or(0.0),
                "duration_rate": r.try_get::<f64, _>("duration_rate").unwrap_or(0.0),
            })
        })
        .collect();

    let fr_rows = sqlx::query(&state.db.format_query(
        "SELECT id, COALESCE(eid, '') AS eid, name, COALESCE(rule_type, '') AS rule_type, \
                COALESCE(category, '') AS category \
         FROM forward_rules WHERE is_active = 1 ORDER BY id ASC",
    ))
    .fetch_all(&state.db.pool)
    .await?;
    let forward_rules: Vec<Value> = fr_rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.get::<i64, _>("id"),
                "eid": r.try_get::<String, _>("eid").unwrap_or_default(),
                "name": r.get::<String, _>("name"),
                "rule_type": r.try_get::<String, _>("rule_type").unwrap_or_default(),
                "category": r.try_get::<String, _>("category").unwrap_or_default(),
            })
        })
        .collect();

    let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
    let model_sql = format!(
        "SELECT id, COALESCE(mid, '') AS mid, model_id, name, billing_rule_id, \
                COALESCE(forward_rule_ids, '[]') AS forward_rule_ids, \
                COALESCE(site_discount, 1.0) AS site_discount, \
                COALESCE(site_discount_enabled, 0) AS site_discount_enabled, \
                COALESCE(global_discount, 1.0) AS global_discount, \
                COALESCE(global_discount_enabled, 0) AS global_discount_enabled, \
                COALESCE(is_listed, 1) AS is_listed, COALESCE(is_active, 1) AS is_active \
         FROM models WHERE 1 = 1{volc_filter} ORDER BY is_listed DESC, sort_order DESC, id DESC"
    );
    let model_rows = sqlx::query(&state.db.format_query(&model_sql))
        .fetch_all(&state.db.pool)
        .await?;
    let models: Vec<Value> = model_rows
        .into_iter()
        .map(|r| {
            let fwd_raw: String = r.try_get("forward_rule_ids").unwrap_or_default();
            let fwd_ids: Vec<i64> = serde_json::from_str(&fwd_raw).unwrap_or_default();
            json!({
                "id": r.get::<i64, _>("id"),
                "mid": r.try_get::<String, _>("mid").unwrap_or_default(),
                "model_id": r.get::<String, _>("model_id"),
                "name": r.get::<String, _>("name"),
                "billing_rule_id": r.try_get::<Option<i64>, _>("billing_rule_id").ok().flatten(),
                "forward_rule_ids": fwd_ids,
                "site_discount": r.try_get::<f64, _>("site_discount").unwrap_or(1.0),
                "site_discount_enabled": r.try_get::<i64, _>("site_discount_enabled").unwrap_or(0),
                "global_discount": r.try_get::<f64, _>("global_discount").unwrap_or(1.0),
                "global_discount_enabled": r.try_get::<i64, _>("global_discount_enabled").unwrap_or(0),
                "is_listed": r.try_get::<i64, _>("is_listed").unwrap_or(1),
                "is_active": r.try_get::<i64, _>("is_active").unwrap_or(1),
            })
        })
        .collect();

    let currency = crate::api::settings::get_currency_settings(state).await;
    let classifications = load_local_classifications(&state.db).await?;
    let user_levels = load_local_user_levels(&state.db).await?;

    Ok(json!({
        "billing_rules": billing_rules,
        "forward_rules": forward_rules,
        "models": models,
        "classifications": classifications,
        "user_levels": user_levels,
        "site_currency": {
            "currency": currency.default_currency,
            "symbol": currency.currency_symbol,
            "unit": currency.currency_unit,
        },
    }))
}

/// 当生效策略为 `AutoRaiseBoth`（加点/系数）时，提交保存阶段即刻将低于公式目标的底价、销售价与卡券底价抬升对齐（保留高于公式的零售溢价）。
#[allow(clippy::too_many_arguments)]
fn align_pricing_for_auto_raise_both(
    eff_guard: EffectivePriceGuard,
    profile: &UpstreamDiscountProfile,
    sync_sched: bool,
    base_inflation: Option<f64>,
    markup_mode: &str,
    markup_value: f64,
    site_disc: &mut f64,
    site_en: &mut i64,
    global_disc: &mut f64,
    global_en: &mut i64,
    voucher_disc: &mut f64,
    voucher_en: i64,
) {
    if eff_guard != EffectivePriceGuard::AutoRaiseBoth {
        return;
    }
    let Some(inf) = base_inflation else {
        return;
    };
    let base_rate = if sync_sched {
        profile.regular_effective_discount
    } else {
        profile.peak_effective_discount
    };
    let eff_cost = compute_local_cost_rate(base_rate * inf, 1.0);
    let target = compute_guarded_discount(eff_cost, markup_mode, markup_value);
    if is_price_sync_mode(markup_mode) {
        let (site_target, global_target) =
            compute_price_sync_targets(profile, sync_sched, inf, 1.0);
        let prev_site = *site_disc;
        *site_en = 1;
        *site_disc = site_target;
        *global_en = 1;
        *global_disc = global_target;
        if voucher_en == 1
            && (*voucher_disc < site_target - 1e-6 || (*voucher_disc - prev_site).abs() <= 1e-6)
        {
            *voucher_disc = site_target;
        }
        return;
    }
    if *site_en != 1 || *site_disc < target - 1e-6 {
        *site_disc = target;
        *site_en = 1;
    }
    if *global_en != 1 {
        *global_en = 1;
        *global_disc = target;
    } else if *global_disc < target - 1e-6 {
        *global_disc = target;
    }
    if voucher_en == 1 && *voucher_disc < target - 1e-6 {
        *voucher_disc = target;
    }
}

pub async fn publish_source_models(
    state: &Arc<AppState>,
    source_id: i64,
    req: PublishModelsRequest,
) -> AppResult<Value> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("请至少选择一个要上架的模型".to_string()));
    }
    let mut row = super::sources::load_source_by_id(state, source_id).await?;
    let source_code = super::sources::ensure_source_code(state, &mut row).await?;
    ensure_source_billing_currency_migrated(state, source_id).await;
    let currency_ctx = resolve_source_currency_context(state, &row).await;
    let effective_fx = currency_ctx.effective_currency_rate;
    if row.llm_api_key.trim().is_empty() || row.llm_key_verified != 1 {
        return Err(AppError::BadRequest(
            "专用调用密钥未就绪或已失效，请先刷新模型源同步密钥状态".to_string(),
        ));
    }

    let snapshot: Vec<Value> =
        serde_json::from_str(&row.models_snapshot_json).unwrap_or_default();
    let mut snap_by_mid: HashMap<String, &Value> = HashMap::with_capacity(snapshot.len());
    for m in &snapshot {
        if let Some(mid) = m
            .get("mid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            snap_by_mid.insert(mid.to_string(), m);
        }
    }

    let allowed_models = parse_allowed_models(&row.llm_token_allowed_models);
    let local_levels = load_local_user_levels(&state.db).await?;
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let current_dt = crate::models::site_now_naive(site_tz.as_ref());
    let current_weekday = current_dt.weekday();
    let mut published = 0_i64;
    let mut created_local_models = 0_i64;
    let mut created_billing_rules = 0_i64;
    let mut any_br_rebound = false;
    let mut warnings: Vec<String> = Vec::new();
    let mut renamed_local_model_ids: Vec<i64> = Vec::new();
    let mut touched_existing_model_ids: Vec<i64> = Vec::new();

    for item in &req.items {
        let remote_mid = item.remote_mid.trim();
        if remote_mid.is_empty() {
            continue;
        }
        let Some(rm) = snap_by_mid.get(remote_mid) else {
            warnings.push(format!("上游快照中未找到 MID={remote_mid}，已跳过"));
            continue;
        };
        let remote_model_id = rm
            .get("model_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if remote_model_id.is_empty() {
            continue;
        }
        if rm
            .get("billing_invalid")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            warnings.push(format!("模型 {remote_model_id} 上游计费无效，已跳过"));
            continue;
        }
        if !allowed_models_match(&allowed_models, &remote_model_id) {
            warnings.push(format!(
                "模型 {remote_model_id} 不在已绑定调用密钥的模型白名单中，已跳过"
            ));
            continue;
        }

        let profile = extract_upstream_discount_profile(rm);
        let remote_eff = profile.current_effective_discount;
        let sync_sched = row.auto_price_sync == 1 || item.sync_discount_schedule;
        let mut site_disc = sanitize_positive_f64(item.site_discount, 1.0);
        let mut site_en = i64::from(item.site_discount_enabled);
        let mut global_disc = sanitize_positive_f64(item.global_discount, 1.0);
        let mut global_en = i64::from(item.global_discount_enabled);
        let cost_inverted: i64;

        let provider_name = rm.get("provider").and_then(Value::as_str).unwrap_or("");
        let api_provider_name = rm.get("api_provider").and_then(Value::as_str).unwrap_or("");
        let category_name = rm.get("category").and_then(Value::as_str).unwrap_or("");

        // 1. 解析目标本站模型：显式指定 target_local_model_id > 同源已有绑定 > 新建独立模型（MID = "{source_code}-{remote_mid}"）
        //    严禁拿跨站 remote_mid 盲匹配本站 models.mid，避免与本站原有模型或其他上游源撞号覆盖。
        #[derive(sqlx::FromRow)]
        struct ExistingPublishBindingRow {
            local_model_id: i64,
            remote_model_id: String,
            is_active: i64,
            cost_inverted: i64,
            auto_raise_both_mode: i64,
            auto_sync_minutes: i64,
            access_scope_mode: i64,
            user_groups: String,
            exclude_user_groups: String,
            markup_mode: String,
        }
        let existing_binding: Option<ExistingPublishBindingRow> =
            sqlx::query_as(&state.db.format_query(
                "SELECT local_model_id, COALESCE(remote_model_id, '') AS remote_model_id, is_active, \
                        cost_inverted, COALESCE(auto_raise_both_mode, 0) AS auto_raise_both_mode, \
                        COALESCE(auto_sync_minutes, -1) AS auto_sync_minutes, \
                        COALESCE(access_scope_mode, 0) AS access_scope_mode, \
                        COALESCE(user_groups, '[]') AS user_groups, \
                        COALESCE(exclude_user_groups, '[]') AS exclude_user_groups, \
                        COALESCE(markup_mode, 'fixed') AS markup_mode \
                 FROM tkeapi_model_source_bindings \
                 WHERE source_id = ? AND remote_mid = ?",
            ))
            .bind(row.id)
            .bind(remote_mid)
            .fetch_optional(&state.db.pool)
            .await?;

        let prev_markup_mode = existing_binding.as_ref().map(|eb| eb.markup_mode.as_str());
        let markup_mode = resolve_default_publish_markup_mode(
            item.markup_mode.as_deref(),
            prev_markup_mode,
            row.auto_price_sync,
        );
        let markup_value = if is_price_sync_mode(&markup_mode) {
            0.0
        } else if item.markup_value.is_finite() && item.markup_value >= 0.0 {
            (item.markup_value * 10_000.0).round() / 10_000.0
        } else {
            0.0
        };

        let prev_remote_model_id = existing_binding
            .as_ref()
            .map(|eb| eb.remote_model_id.clone());
        let prev_binding_state = existing_binding
            .as_ref()
            .map(|eb| (eb.is_active, eb.cost_inverted));
        let prev_auto_raise_mode = existing_binding
            .as_ref()
            .map(|eb| eb.auto_raise_both_mode)
            .unwrap_or(AUTO_RAISE_BOTH_INHERIT);
        let prev_auto_sync_minutes = existing_binding
            .as_ref()
            .map(|eb| eb.auto_sync_minutes)
            .unwrap_or(BINDING_AUTO_SYNC_FOLLOW_SOURCE);
        let auto_sync_minutes = normalize_binding_auto_sync_minutes(
            item.auto_sync_minutes.unwrap_or(prev_auto_sync_minutes),
        );
        let (access_scope_mode, user_groups_json, exclude_user_groups_json) =
            if let Some(req_access_mode) = item.access_scope_mode {
                validate_and_normalize_binding_access(
                    req_access_mode,
                    item.user_groups.as_deref().unwrap_or(&[]),
                    item.exclude_user_groups.as_deref().unwrap_or(&[]),
                    &local_levels,
                )?
            } else if let Some(eb) = existing_binding.as_ref() {
                (
                    eb.access_scope_mode,
                    eb.user_groups.clone(),
                    eb.exclude_user_groups.clone(),
                )
            } else {
                (
                    BINDING_ACCESS_ALL,
                    "[]".to_string(),
                    "[]".to_string(),
                )
            };
        let auto_raise_both_mode = normalize_auto_raise_both_mode(
            item.auto_raise_both_mode.unwrap_or(prev_auto_raise_mode),
            &markup_mode,
        );
        let eff_guard = resolve_effective_price_guard(
            &row.price_guard_mode,
            &markup_mode,
            auto_raise_both_mode,
        );
        let explicit_target = item.target_local_model_id.is_some();
        let mut target_local_id = if let Some(tid) = item.target_local_model_id {
            Some(tid)
        } else {
            existing_binding.map(|eb| eb.local_model_id)
        };

        #[derive(sqlx::FromRow)]
        struct ExistingLocalModelRow {
            mid: String,
            name: String,
            model_id: String,
            provider_id: Option<i64>,
            api_provider_id: Option<i64>,
            type_id: Option<i64>,
            billing_rule_id: Option<i64>,
            forward_rule_ids: Option<String>,
            voucher_site_discount: f64,
            voucher_site_discount_enabled: i64,
            is_active: i64,
            discount_schedule: String,
        }

        // 若旧绑定指向的本站模型已在「模型管理」中被删除（且非显式指定目标），自动清理死绑定并转入新建；
        // 同时联表核验原计费规则记录是否仍存在（若已被删则按 NULL 处理以便按上游重建，已停用的本源规则保留 ID 原位激活）
        let existing_model_row: Option<ExistingLocalModelRow> = if let Some(lid) = target_local_id {
            let found: Option<ExistingLocalModelRow> = sqlx::query_as(&state.db.format_query(
                "SELECT COALESCE(m.mid, '') AS mid, COALESCE(m.name, '') AS name, \
                        COALESCE(m.model_id, '') AS model_id, \
                        m.provider_id, m.api_provider_id, m.type_id, \
                        br.id AS billing_rule_id, m.forward_rule_ids, \
                        COALESCE(m.voucher_site_discount, 1.0) AS voucher_site_discount, \
                        COALESCE(m.voucher_site_discount_enabled, 0) AS voucher_site_discount_enabled, \
                        COALESCE(m.is_active, 1) AS is_active, \
                        COALESCE(m.discount_schedule, '') AS discount_schedule \
                 FROM models m \
                 LEFT JOIN billing_rules br ON br.id = m.billing_rule_id \
                 WHERE m.id = ?",
            ))
            .bind(lid)
            .fetch_optional(&state.db.pool)
            .await?;
            if found.is_none() {
                if explicit_target {
                    return Err(AppError::NotFound(format!("指定的本站模型 id={lid} 不存在")));
                }
                let _ = sqlx::query(&state.db.format_query(
                    "DELETE FROM tkeapi_model_source_bindings WHERE source_id = ? AND remote_mid = ?",
                ))
                .bind(row.id)
                .bind(remote_mid)
                .execute(&state.db.pool)
                .await;
                target_local_id = None;
            }
            found
        } else {
            None
        };

        let existing_provider_opt = existing_model_row.as_ref().map(|m| m.provider_id);
        let existing_api_provider_opt = existing_model_row.as_ref().map(|m| m.api_provider_id);
        let existing_type_opt = existing_model_row.as_ref().map(|m| m.type_id);
        let provider_id = resolve_class_id_for_publish(
            state,
            "model_providers",
            "官方服务商",
            item.provider_id,
            existing_provider_opt,
            provider_name,
        )
        .await?;
        let api_provider_id = resolve_class_id_for_publish(
            state,
            "model_api_providers",
            "API服务商",
            item.api_provider_id,
            existing_api_provider_opt,
            api_provider_name,
        )
        .await?;
        let type_id = resolve_class_id_for_publish(
            state,
            "model_types",
            "模型类型",
            item.type_id,
            existing_type_opt,
            category_name,
        )
        .await?;

        // 2. 解析/创建本站运营模型与计费规则（已存在绑定或模型且已有计费规则时默认复用，避免编辑重复建规则）
        let sync_owned = |br_id: i64, allow_rebind: bool| {
            sync_source_owned_billing_rule_from_upstream(
                state,
                &source_code,
                br_id,
                None,
                rm,
                provider_id,
                type_id,
                site_tz.as_ref(),
                effective_fx,
                allow_rebind,
            )
        };
        let upsert_owned = || {
            upsert_local_billing_rule_from_upstream(
                state,
                &source_code,
                rm,
                provider_id,
                type_id,
                site_tz.as_ref(),
                effective_fx,
            )
        };
        let (local_model_id, local_mid, final_model_key, next_binding_active, is_new_local_model) =
            if let (Some(lid), Some(existing_model)) = (target_local_id, existing_model_row) {
                let ExistingLocalModelRow {
                    mid: lmid,
                    name: old_name,
                    model_id: old_model_id,
                    billing_rule_id: old_br,
                    forward_rule_ids: old_fwd,
                    voucher_site_discount: mut voucher_disc,
                    voucher_site_discount_enabled: voucher_en,
                    is_active: old_local_active,
                    discount_schedule: old_discount_schedule,
                    ..
                } = existing_model;
            let final_br = if let Some(explicit_br_id) = item.billing_rule_id {
                let _ = sync_owned(explicit_br_id, false).await?;
                Some(explicit_br_id)
            } else if let Some(old_br_id) = old_br {
                // 若复用的是本源镜像计费规则：同 PID 原位刷新最新原价，上游切 PID 时安全改绑至新规则不破坏共用旧规则
                match sync_owned(old_br_id, true).await? {
                    OwnedBillingSyncOutcome::Rebound {
                        new_billing_rule_id,
                        ..
                    } => {
                        any_br_rebound = true;
                        Some(new_billing_rule_id)
                    }
                    _ => Some(old_br_id),
                }
            } else if item.billing_mode == "create_from_upstream" {
                let (br_id, created) = upsert_owned().await?;
                if created {
                    created_billing_rules += 1;
                }
                Some(br_id)
            } else {
                let matched = auto_match_local_billing_rule_id(
                    state,
                    &source_code,
                    rm,
                    currency_ctx.currency_same,
                )
                .await?;
                if let Some(br_id) = matched {
                    let _ = sync_owned(br_id, false).await?;
                    Some(br_id)
                } else {
                    let (br_id, created) = upsert_owned().await?;
                    if created {
                        created_billing_rules += 1;
                    }
                    Some(br_id)
                }
            };
            let local_billing_snap =
                load_local_billing_snapshot_by_id(&state.db, final_br).await?;
            let base_inflation = compute_upstream_billing_inflation_with_fx(
                rm,
                Some(&local_billing_snap),
                Some(site_tz.as_ref()),
                effective_fx,
            );
            align_pricing_for_auto_raise_both(
                eff_guard,
                &profile,
                sync_sched,
                base_inflation,
                &markup_mode,
                markup_value,
                &mut site_disc,
                &mut site_en,
                &mut global_disc,
                &mut global_en,
                &mut voucher_disc,
                voucher_en,
            );
            // 镜像计费已按 effective_fx 折成本站币种单价，排期与折扣按纯倍率（fx = 1.0）写入。
            let next_discount_schedule = resolve_next_discount_schedule(
                Some(&profile),
                sync_sched,
                old_discount_schedule,
                (1.0, base_inflation.unwrap_or(1.0)),
                (&markup_mode, markup_value),
                (site_disc, &mut global_en, &mut global_disc),
                site_tz.as_ref(),
            );
            let pricing_for_guard = LocalPricingRow {
                site_discount: site_disc,
                site_discount_enabled: site_en,
                global_discount: global_disc,
                global_discount_enabled: global_en,
                discount_schedule: next_discount_schedule.clone(),
                voucher_site_discount: voucher_disc,
                voucher_site_discount_enabled: voucher_en,
            };
            let (_, _, inv) = evaluate_local_pricing_guard(
                &profile,
                sync_sched,
                base_inflation,
                1.0,
                &pricing_for_guard,
                current_dt,
                current_weekday,
            );
            cost_inverted = i64::from(inv);
            // 首次绑定到已有模型默认开启（若倒挂且生效策略为 auto_pause 则立即暂停止损）；
            // 编辑已有绑定时保持软下架状态（倒挂解除自动恢复，新增倒挂且 auto_pause 立即暂停）
            let next_active = if cost_inverted == 1 && eff_guard == EffectivePriceGuard::AutoPause {
                0_i64
            } else {
                match prev_binding_state {
                    Some((prev_active, prev_inv)) => {
                        resolve_next_binding_active_on_edit(prev_active, prev_inv, cost_inverted)
                    }
                    None => 1_i64,
                }
            };
            let next_local_active = if prev_binding_state.is_some() {
                if next_active == 1 && prev_binding_state.is_some_and(|(a, inv)| a == 0 && inv == 1) {
                    1_i64
                } else {
                    old_local_active
                }
            } else {
                1_i64
            };
            let final_name = item
                .local_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&old_name);
            let final_model_id = item
                .local_model_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&old_model_id);
            let final_fwd = if let Some(ref fwd_vec) = item.forward_rule_ids {
                if fwd_vec.is_empty() {
                    old_fwd
                } else {
                    Some(serde_json::to_string(fwd_vec).unwrap_or_else(|_| "[]".into()))
                }
            } else {
                // 绑定已有模型时，保留既有转发规则并自动补齐「TKEAPI 模型源直通」ID（配合渠道感知路由，官方渠道与托管渠道互不干扰）
                let tkeapi_fwd_id = ensure_tkeapi_passthrough_forward_rule_id(state).await?;
                let mut existing_ids: Vec<i64> = old_fwd
                    .as_deref()
                    .and_then(|s| serde_json::from_str::<Vec<i64>>(s).ok())
                    .unwrap_or_default();
                if !existing_ids.contains(&tkeapi_fwd_id) {
                    existing_ids.push(tkeapi_fwd_id);
                }
                Some(serde_json::to_string(&existing_ids).unwrap_or_else(|_| "[]".into()))
            };
            // 更新本站模型的展示名称、对外 model_id、品牌/分类/类型、计费规则、转发规则与折扣限价（保留编辑前的软下架状态）
            let is_chat_cr = is_remote_chat_cache_read(rm, &local_billing_snap);
            bind_cache_read_guard(
                sqlx::query(&state.db.format_query(concat!(
                    "UPDATE models SET \
                        name = ?, model_id = ?, \
                        provider_id = ?, api_provider_id = ?, type_id = ?, \
                        billing_rule_id = ?, forward_rule_ids = ?, \
                        site_discount = ?, site_discount_enabled = ?, \
                        global_discount = ?, global_discount_enabled = ?, \
                        voucher_site_discount = ?, ",
                    cache_read_guard_set_sql!(),
                    ", discount_schedule = ?, \
                        is_active = ?, is_listed = 1, updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?"
                )))
                .bind(final_name)
                .bind(final_model_id)
                .bind(provider_id)
                .bind(api_provider_id)
                .bind(type_id)
                .bind(final_br)
                .bind(&final_fwd)
                .bind(site_disc)
                .bind(site_en)
                .bind(global_disc)
                .bind(global_en)
                .bind(voucher_disc),
                is_chat_cr,
                Some(&profile),
                base_inflation,
                (1.0, eff_guard),
                (&markup_mode, markup_value),
                (site_disc, site_en, global_disc, global_en, voucher_disc),
            )
            .bind(&next_discount_schedule)
            .bind(next_local_active)
            .bind(lid)
            .execute(&state.db.pool)
            .await?;
            if final_model_id != old_model_id {
                crate::api::plugins::lock_pg2026_model_scheme_by_mid(
                    state,
                    lid,
                    &lmid,
                    None,
                    &old_model_id,
                )
                .await;
                let mut retarget_conn = state.db.pool.acquire().await?;
                crate::api::models::retarget_channels_after_model_id_change(
                    state,
                    &mut retarget_conn,
                    lid,
                    &lmid,
                    &old_model_id,
                    final_model_id,
                )
                .await?;
                renamed_local_model_ids.push(lid);
            }
            (lid, lmid, final_model_id.to_string(), next_active, false)
        } else {
            let mut billing_rule_id = item.billing_rule_id;
            if let Some(explicit_br_id) = billing_rule_id {
                let _ = sync_owned(explicit_br_id, false).await?;
            } else if item.billing_mode == "create_from_upstream" {
                let (br_id, created) = upsert_owned().await?;
                billing_rule_id = Some(br_id);
                if created {
                    created_billing_rules += 1;
                }
            } else {
                billing_rule_id = auto_match_local_billing_rule_id(
                    state,
                    &source_code,
                    rm,
                    currency_ctx.currency_same,
                )
                .await?;
                if let Some(matched_br_id) = billing_rule_id {
                    let _ = sync_owned(matched_br_id, false).await?;
                } else {
                    let (br_id, created) = upsert_owned().await?;
                    billing_rule_id = Some(br_id);
                    if created {
                        created_billing_rules += 1;
                    }
                }
            }
            let local_billing_snap =
                load_local_billing_snapshot_by_id(&state.db, billing_rule_id).await?;
            let base_inflation = compute_upstream_billing_inflation_with_fx(
                rm,
                Some(&local_billing_snap),
                Some(site_tz.as_ref()),
                effective_fx,
            );
            let mut new_voucher_disc = 1.0_f64;
            align_pricing_for_auto_raise_both(
                eff_guard,
                &profile,
                sync_sched,
                base_inflation,
                &markup_mode,
                markup_value,
                &mut site_disc,
                &mut site_en,
                &mut global_disc,
                &mut global_en,
                &mut new_voucher_disc,
                0,
            );
            let synced_schedule = if sync_sched && profile.has_dynamic_schedule() {
                if global_en != 1 {
                    global_en = 1;
                    global_disc = site_disc;
                }
                build_local_discount_schedule_from_upstream(
                    &profile,
                    1.0,
                    base_inflation.unwrap_or(1.0),
                    site_disc,
                    global_disc,
                    &markup_mode,
                    markup_value,
                    site_tz.as_ref(),
                )
            } else {
                String::new()
            };
            let pricing_for_guard = LocalPricingRow {
                site_discount: site_disc,
                site_discount_enabled: site_en,
                global_discount: global_disc,
                global_discount_enabled: global_en,
                discount_schedule: synced_schedule.clone(),
                voucher_site_discount: 1.0,
                voucher_site_discount_enabled: 0,
            };
            let (_, _, inv) = evaluate_local_pricing_guard(
                &profile,
                sync_sched,
                base_inflation,
                1.0,
                &pricing_for_guard,
                current_dt,
                current_weekday,
            );
            cost_inverted = i64::from(inv);
            let new_mid = allocate_local_mid(state, &source_code, remote_mid).await?;
            let local_name = item
                .local_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| rm.get("display_name").and_then(Value::as_str))
                .unwrap_or(&remote_model_id)
                .to_string();
            let local_model_key = item
                .local_model_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&remote_model_id)
                .to_string();
            let original_id = rm
                .get("original_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            // 跨币种时将预扣基准同步折算为本站币种口径，防止高价/视频模型预扣不足穿仓
            let raw_pre_deduction = rm
                .get("pre_deduction")
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(1.0);
            let pre_deduction =
                sanitize_positive_f64(raw_pre_deduction * effective_fx, raw_pre_deduction);
            let logo = rm
                .get("logo")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);
            let description = rm
                .get("description")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);
            let feature_attributes = rm
                .get("feature_attributes")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string);

            let fwd_ids = match item.forward_rule_ids.as_ref() {
                Some(v) if !v.is_empty() => v.clone(),
                _ => vec![ensure_tkeapi_passthrough_forward_rule_id(state).await?],
            };
            let fwd_json = Some(serde_json::to_string(&fwd_ids).unwrap_or_else(|_| "[]".into()));

            let initial_model_id_alias = if local_model_key != remote_model_id {
                remote_model_id.as_str()
            } else {
                ""
            };
            let is_chat_cr = is_remote_chat_cache_read(rm, &local_billing_snap);
            let cr_voucher_init = 1.0_f64;
            let (cr_site_en, cr_site_init, cr_global_en, cr_global_init) =
                if is_price_sync_mode(&markup_mode) && is_chat_cr {
                    if let Some(inf) = base_inflation {
                        let t = compute_price_sync_cache_read_target(
                            &profile,
                            inf,
                            1.0,
                            site_disc,
                            global_disc,
                        );
                        (
                            t.site_enabled,
                            t.site_discount,
                            t.global_enabled,
                            t.global_discount,
                        )
                    } else {
                        (0_i64, site_disc, 0_i64, global_disc)
                    }
                } else {
                    let cr_guard = if is_chat_cr {
                        compute_cache_read_guard_floor(
                            &profile,
                            base_inflation,
                            1.0,
                            eff_guard,
                            &markup_mode,
                            markup_value,
                        )
                    } else {
                        0.0
                    };
                    let need_cr_site = is_chat_cr && cr_guard > site_disc + 1e-6;
                    let cr_s_en = i64::from(need_cr_site);
                    let cr_s_init = if need_cr_site {
                        site_disc.max(cr_guard)
                    } else {
                        site_disc
                    };
                    let cr_global_target = if site_en == 1 && need_cr_site {
                        global_disc.max(cr_s_init)
                    } else {
                        global_disc.max(cr_guard)
                    };
                    let need_cr_global =
                        is_chat_cr && global_en == 1 && cr_global_target > global_disc + 1e-6;
                    let cr_g_en = i64::from(need_cr_global);
                    let cr_g_init = if need_cr_global {
                        cr_global_target
                    } else {
                        global_disc
                    };
                    (cr_s_en, cr_s_init, cr_g_en, cr_g_init)
                };
            let lid: i64 = sqlx::query(&state.db.format_query(
                r#"INSERT INTO models
                       (mid, name, model_id, original_id, model_id_alias, provider_id, api_provider_id,
                        type_id, forward_rule_ids, billing_rule_id, pre_deduction,
                        site_discount, site_discount_enabled, global_discount, global_discount_enabled,
                        cache_read_site_discount, cache_read_site_discount_enabled,
                        cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled,
                        cache_read_global_discount, cache_read_global_discount_enabled,
                        discount_schedule,
                        is_active, enable_log_content, is_listed, sort_order,
                        logo, remark, description, feature_attributes)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 1, 0, 1, 0, ?, ?, ?, ?)
                   RETURNING id"#,
            ))
            .bind(&new_mid)
            .bind(&local_name)
            .bind(&local_model_key)
            .bind(&original_id)
            .bind(initial_model_id_alias)
            .bind(provider_id)
            .bind(api_provider_id)
            .bind(type_id)
            .bind(&fwd_json)
            .bind(billing_rule_id)
            .bind(pre_deduction)
            .bind(site_disc)
            .bind(site_en)
            .bind(global_disc)
            .bind(global_en)
            .bind(cr_site_init)
            .bind(cr_site_en)
            .bind(cr_voucher_init)
            .bind(0_i64)
            .bind(cr_global_init)
            .bind(cr_global_en)
            .bind(&synced_schedule)
            .bind(&logo)
            .bind(Some(format!("源自 TKEAPI 模型源「{}」", row.name)))
            .bind(&description)
            .bind(&feature_attributes)
            .fetch_one(&state.db.pool)
            .await?
            .get("id");
            crate::api::plugins::lock_pg2026_model_scheme_by_mid(
                state,
                lid,
                &new_mid,
                None,
                &local_model_key,
            )
            .await;
            created_local_models += 1;
            let initial_binding_active =
                if cost_inverted == 1 && eff_guard == EffectivePriceGuard::AutoPause {
                    0_i64
                } else {
                    1_i64
                };
            (lid, new_mid, local_model_key, initial_binding_active, true)
        };

        // 同源/跨源同对外 model_id 非阻塞提醒：允许自由改名与零停机替换（按唯一 mid 独立映射不互覆盖），仅在存在其他启用的同名模型时提示
        let same_source_active_dup: Option<(String, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT b.local_mid, b.remote_model_id \
             FROM tkeapi_model_source_bindings b \
             JOIN models m ON m.id = b.local_model_id \
             WHERE b.source_id = ? AND b.local_model_id != ? \
               AND b.is_active = 1 AND b.remote_missing = 0 \
               AND m.model_id = ? AND m.is_active = 1 AND m.is_listed = 1 \
               AND (?::bigint IS NULL OR m.type_id IS NOT DISTINCT FROM ?::bigint) \
             LIMIT 1",
        ))
        .bind(row.id)
        .bind(local_model_id)
        .bind(&final_model_key)
        .bind(type_id)
        .bind(type_id)
        .fetch_optional(&state.db.pool)
        .await?;
        if let Some((other_mid, other_remote)) = same_source_active_dup {
            warnings.push(format!(
                "提示：同上游源下已有启用模型「{other_remote}」(本站 MID={other_mid}) 使用相同对外 model_id「{final_model_key}」；已按各自 MID 独立映射不互覆盖，如需让新模型接管流量请关闭旧模型的售卖开关"
            ));
        } else {
            let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
            let dup_sql = format!(
                "SELECT id FROM models \
                 WHERE id != ? AND model_id = ? AND is_active = 1 AND is_listed = 1{volc_filter} \
                   AND (?::bigint IS NULL OR type_id IS NOT DISTINCT FROM ?::bigint) \
                 LIMIT 1"
            );
            let dup_other_exists: Option<i64> = sqlx::query_scalar(&state.db.format_query(&dup_sql))
                .bind(local_model_id)
                .bind(&final_model_key)
                .bind(type_id)
                .bind(type_id)
                .fetch_optional(&state.db.pool)
                .await?;
            if dup_other_exists.is_some() {
                warnings.push(format!(
                    "提示：本站已有同名上架模型「{final_model_key}」，多源同名模型将各自按独立价格随机分流（不会跨源故障转移），如需区分调用建议修改「本站对外 model_id」"
                ));
            }
        }

        // 3. Upsert tkeapi_model_source_bindings
        sqlx::query(&state.db.format_query(
            r#"INSERT INTO tkeapi_model_source_bindings
                   (source_id, remote_mid, remote_model_id, local_model_id, local_mid,
                    markup_mode, markup_value, last_remote_effective_discount,
                    cost_inverted, remote_missing, is_active, sync_discount_schedule,
                    auto_raise_both_mode, auto_sync_minutes, last_price_synced_at,
                    access_scope_mode, user_groups, exclude_user_groups,
                    billing_currency_version)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, CURRENT_TIMESTAMP, ?, ?, ?, 1)
               ON CONFLICT (source_id, remote_mid) DO UPDATE SET
                   remote_model_id = EXCLUDED.remote_model_id,
                   local_model_id = EXCLUDED.local_model_id,
                   local_mid = EXCLUDED.local_mid,
                   markup_mode = EXCLUDED.markup_mode,
                   markup_value = EXCLUDED.markup_value,
                   last_remote_effective_discount = EXCLUDED.last_remote_effective_discount,
                   cost_inverted = EXCLUDED.cost_inverted,
                   remote_missing = 0,
                   is_active = EXCLUDED.is_active,
                   sync_discount_schedule = EXCLUDED.sync_discount_schedule,
                   auto_raise_both_mode = EXCLUDED.auto_raise_both_mode,
                   auto_sync_minutes = EXCLUDED.auto_sync_minutes,
                   last_price_synced_at = CURRENT_TIMESTAMP,
                   access_scope_mode = EXCLUDED.access_scope_mode,
                   user_groups = EXCLUDED.user_groups,
                   exclude_user_groups = EXCLUDED.exclude_user_groups,
                   billing_currency_version = 1,
                   updated_at = CURRENT_TIMESTAMP"#,
        ))
        .bind(row.id)
        .bind(remote_mid)
        .bind(&remote_model_id)
        .bind(local_model_id)
        .bind(&local_mid)
        .bind(&markup_mode)
        .bind(markup_value)
        .bind(remote_eff)
        .bind(cost_inverted)
        .bind(next_binding_active)
        .bind(i64::from(sync_sched))
        .bind(auto_raise_both_mode)
        .bind(auto_sync_minutes)
        .bind(access_scope_mode)
        .bind(&user_groups_json)
        .bind(&exclude_user_groups_json)
        .execute(&state.db.pool)
        .await?;

        if !is_new_local_model {
            touched_existing_model_ids.push(local_model_id);
            sync_model_alias_for_local_model(
                &state.db,
                local_model_id,
                prev_remote_model_id.as_deref(),
            )
            .await?;
        }

        published += 1;
    }

    reconcile_shared_other_sources_for_models(state, row.id, &touched_existing_model_ids).await;
    sync_managed_channel_with_row(state, &row).await?;
    if !renamed_local_model_ids.is_empty() {
        let other_source_ids: Vec<i64> = sqlx::query_scalar(&state.db.format_query(
            "SELECT DISTINCT source_id FROM tkeapi_model_source_bindings \
             WHERE local_model_id = ANY(?) AND source_id != ?",
        ))
        .bind(&renamed_local_model_ids)
        .bind(row.id)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default();
        for sid in other_source_ids {
            if let Err(e) = sync_managed_channel_for_source(state, sid).await {
                tracing::warn!(
                    "[TkeapiModelSource] 模型改名联动刷新同绑定其他源托管渠道失败(source_id={}): {}",
                    sid,
                    e
                );
            }
        }
        crate::relay::router::invalidate_channel_cache();
    }
    if any_br_rebound {
        let _ = cleanup_unused_source_billing_rules(&state.db, &source_code, false).await;
    }
    crate::api::plugins::notify_marketplace_data_changed(state).await;

    Ok(json!({
        "ok": true,
        "published": published,
        "created_local_models": created_local_models,
        "created_billing_rules": created_billing_rules,
        "warnings": warnings,
    }))
}

pub(crate) fn normalize_copy_mode(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        COPY_MODE_FULL => Some(COPY_MODE_FULL),
        COPY_MODE_MODEL_ONLY => Some(COPY_MODE_MODEL_ONLY),
        COPY_MODE_BILLING_ONLY => Some(COPY_MODE_BILLING_ONLY),
        _ => None,
    }
}

/// 跨币种自动汇率模式下若实时汇率缺失且无手动备份汇率（仍停在兜底 `1.0`），拒绝折算入库以防严重少收。
pub(crate) fn is_auto_fx_unresolved(
    currency_same: bool,
    currency_rate_mode: &str,
    fx_live_rate: Option<f64>,
    effective_fx: f64,
) -> bool {
    !currency_same
        && currency_rate_mode != CURRENCY_MODE_MANUAL
        && fx_live_rate.is_none()
        && (effective_fx - 1.0).abs() <= 1e-6
}

/// 按上游 `forward_rules`（`eid` 优先、名称兜底）匹配本站启用的非托管转发规则 ID（去重保序）。
pub(crate) fn match_local_forward_rule_ids_from_upstream(
    remote_rules: &[Value],
    local_rules: &[(i64, String, String, String)],
) -> Vec<i64> {
    let mut matched = Vec::new();
    let mut seen = HashSet::new();
    for item in remote_rules {
        let remote_eid = item
            .get("eid")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let remote_name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let found = local_rules
            .iter()
            .find(|(_, eid, _, rule_type)| {
                !rule_type.trim().eq_ignore_ascii_case("tkeapi")
                    && !remote_eid.is_empty()
                    && !eid.trim().is_empty()
                    && eid.trim().eq_ignore_ascii_case(remote_eid)
            })
            .or_else(|| {
                local_rules.iter().find(|(_, _, name, rule_type)| {
                    !rule_type.trim().eq_ignore_ascii_case("tkeapi")
                        && !remote_name.is_empty()
                        && name.trim() == remote_name
                })
            });
        if let Some((id, _, _, _)) = found {
            if seen.insert(*id) {
                matched.push(*id);
            }
        }
    }
    matched
}

/// 在本站创建一条完全独立的 `6xxxx` 计费规则（`is_system = 0`，不归属任何模型源，不受同步/解绑影响）。
async fn create_independent_billing_rule_from_upstream(
    state: &AppState,
    remote_model: &Value,
    requested_name: Option<&str>,
    fallback_name: &str,
    provider_id: Option<i64>,
    type_id: Option<i64>,
    local_tz: &str,
    effective_fx: f64,
) -> AppResult<(i64, String, String, String)> {
    let Some(b) = remote_model.get("billing").filter(|v| v.is_object()) else {
        return Err(AppError::BadRequest(
            "该上游模型未返回有效计费规则，无法复制计费规则".to_string(),
        ));
    };
    let raw_name = requested_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            b.get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .unwrap_or(fallback_name);

    let remote_tz = remote_model
        .pointer("/discounts/site_timezone")
        .and_then(Value::as_str)
        .unwrap_or("Asia/Shanghai");
    let f = extract_upstream_billing_fields(b, remote_tz, local_tz, effective_fx);
    let pid = crate::api::billing_rules::allocate_custom_billing_pid(state).await?;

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

    Ok((id, pid, raw_name.to_string(), final_name))
}

/// 将上游模型快照复制为本站独立运营模型和/或独立 `6xxxx` 计费规则（不建立 `tkeapi_model_source_bindings` 绑定）。
pub async fn copy_source_model_to_local(
    state: &Arc<AppState>,
    source_id: i64,
    req: CopyModelToLocalRequest,
) -> AppResult<Value> {
    let Some(mode) = normalize_copy_mode(&req.mode) else {
        return Err(AppError::BadRequest(
            "无效的复制模式，仅支持完整复制、只复制模型或只复制计费规则".to_string(),
        ));
    };
    let need_model = mode != COPY_MODE_BILLING_ONLY;
    let need_new_billing = mode != COPY_MODE_MODEL_ONLY;

    if need_model {
        super::mirror::reject_if_mirror_blocks_local_model_mutation(
            &state.db,
            "复制创建新的运营上架模型",
        )
        .await?;
    }

    let remote_mid = req.remote_mid.trim();
    if remote_mid.is_empty() {
        return Err(AppError::BadRequest("缺少上游模型 MID".to_string()));
    }

    let row = super::sources::load_source_by_id(state, source_id).await?;
    let currency_ctx = resolve_source_currency_context(state, &row).await;
    let effective_fx = currency_ctx.effective_currency_rate;
    if is_auto_fx_unresolved(
        currency_ctx.currency_same,
        &currency_ctx.currency_rate_mode,
        currency_ctx.fx_live_rate,
        effective_fx,
    ) {
        return Err(AppError::BadRequest(
            "当前上游源为跨币种自动汇率模式，但尚未获取到实时汇率且未设置手动汇率，请先刷新汇率或改用手动汇率后再复制"
                .to_string(),
        ));
    }

    let snapshot: Vec<Value> =
        serde_json::from_str(&row.models_snapshot_json).unwrap_or_default();
    let Some(rm) = snapshot.iter().find(|m| {
        m.get("mid")
            .and_then(Value::as_str)
            .map(str::trim)
            == Some(remote_mid)
    }) else {
        return Err(AppError::NotFound(format!(
            "上游快照中未找到 MID={remote_mid}，请先刷新模型源数据"
        )));
    };

    if need_new_billing
        && (rm
            .get("billing_invalid")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || rm.get("billing").filter(|v| v.is_object()).is_none())
    {
        return Err(AppError::BadRequest(
            "该上游模型计费规则无效，无法复制计费规则".to_string(),
        ));
    }

    if mode == COPY_MODE_MODEL_ONLY {
        crate::api::models::ensure_active_billing_rule(state, req.billing_rule_id).await?;
    }

    let remote_model_id = rm
        .get("model_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let fallback_display_name = rm
        .get("display_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(remote_model_id);
    let final_local_name = req
        .local_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_display_name)
        .to_string();
    let final_local_model_id = req
        .local_model_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(remote_model_id)
        .to_string();
    if need_model && (final_local_name.is_empty() || final_local_model_id.is_empty()) {
        return Err(AppError::BadRequest(
            "模型展示名称与对外 model_id 不能为空".to_string(),
        ));
    }

    let provider_name = rm.get("provider").and_then(Value::as_str).unwrap_or("");
    let api_provider_name = rm.get("api_provider").and_then(Value::as_str).unwrap_or("");
    let category_name = rm.get("category").and_then(Value::as_str).unwrap_or("");

    let provider_id = resolve_class_id_for_publish(
        state,
        "model_providers",
        "官方服务商",
        req.provider_id,
        None,
        provider_name,
    )
    .await?;
    let api_provider_id = if need_model {
        resolve_class_id_for_publish(
            state,
            "model_api_providers",
            "API服务商",
            req.api_provider_id,
            None,
            api_provider_name,
        )
        .await?
    } else {
        None
    };
    let type_id = resolve_class_id_for_publish(
        state,
        "model_types",
        "模型类型",
        req.type_id,
        None,
        category_name,
    )
    .await?;

    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let mut warnings: Vec<String> = Vec::new();

    let (created_br_id, created_br_pid, created_br_name) = if need_new_billing {
        let (br_id, br_pid, raw_br_name, final_br_name) =
            create_independent_billing_rule_from_upstream(
                state,
                rm,
                req.billing_rule_name.as_deref(),
                if fallback_display_name.is_empty() {
                    "复制模型"
                } else {
                    fallback_display_name
                },
                provider_id,
                type_id,
                site_tz.as_ref(),
                effective_fx,
            )
            .await?;
        if final_br_name != raw_br_name {
            warnings.push(format!(
                "计费规则名称「{raw_br_name}」已存在，已自动命名为「{final_br_name}」"
            ));
        }
        (Some(br_id), Some(br_pid), Some(final_br_name))
    } else {
        (req.billing_rule_id, None, None)
    };

    let (created_model_row_id, created_mid) = if need_model {
        let fwd_json = if req.forward_rule_ids.is_some() {
            crate::api::models::valid_forward_rule_ids(state, req.forward_rule_ids.as_deref())
                .await?
        } else {
            let remote_fr = rm
                .get("forward_rules")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let ids = if remote_fr.is_empty() {
                Vec::new()
            } else {
                let local_rules: Vec<(i64, String, String, String)> = sqlx::query_as(
                    &state.db.format_query(
                        "SELECT id, COALESCE(eid, ''), COALESCE(name, ''), COALESCE(rule_type, '') \
                         FROM forward_rules WHERE is_active = 1 ORDER BY id ASC",
                    ),
                )
                .fetch_all(&state.db.pool)
                .await?;
                match_local_forward_rule_ids_from_upstream(remote_fr, &local_rules)
            };
            Some(serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into()))
        };

        let raw_pre_deduction = rm
            .get("pre_deduction")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(1.0);
        let pre_deduction =
            sanitize_positive_f64(raw_pre_deduction * effective_fx, raw_pre_deduction);
        let original_id = rm
            .get("original_id")
            .and_then(Value::as_str)
            .unwrap_or("");
        let logo = rm
            .get("logo")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty());
        let description = rm
            .get("description")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty());
        let feature_attributes = rm
            .get("feature_attributes")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty());
        let new_mid = crate::api::models::allocate_listed_mid(state).await?;
        let remark = format!("复制自 TKEAPI 模型源「{}」（{}）", row.name, remote_mid);

        // 复制为独立运营模型时不带入上游采购折扣（避免误将渠道特价当零售底价造成亏损），统一按 1.0 原价初始化
        let insert_res = sqlx::query(&state.db.format_query(
            r#"INSERT INTO models
                   (mid, name, model_id, original_id, model_id_alias,
                    provider_id, api_provider_id, type_id, forward_rule_ids, billing_rule_id,
                    pre_deduction, site_discount, site_discount_enabled,
                    voucher_site_discount, voucher_site_discount_enabled,
                    global_discount, global_discount_enabled,
                    cache_read_site_discount, cache_read_site_discount_enabled,
                    cache_read_voucher_site_discount, cache_read_voucher_site_discount_enabled,
                    cache_read_global_discount, cache_read_global_discount_enabled,
                    discount_schedule, cache_hit_policy,
                    is_active, enable_log_content, library_mid, is_listed,
                    logo, remark, description, feature_attributes, sort_order)
               VALUES (?, ?, ?, ?, '', ?, ?, ?, ?, ?, ?, 1.0, 1, 1.0, 0, 1.0, 0, 1.0, 0, 1.0, 0, 1.0, 0, '', '', ?, 0, NULL, 1, ?, ?, ?, ?, 0)
               RETURNING id"#,
        ))
        .bind(&new_mid)
        .bind(&final_local_name)
        .bind(&final_local_model_id)
        .bind(original_id)
        .bind(provider_id)
        .bind(api_provider_id)
        .bind(type_id)
        .bind(&fwd_json)
        .bind(created_br_id)
        .bind(pre_deduction)
        .bind(i64::from(req.is_active))
        .bind(logo)
        .bind(Some(remark))
        .bind(description)
        .bind(feature_attributes)
        .fetch_one(&state.db.pool)
        .await;

        let lid: i64 = match insert_res {
            Ok(r) => r.get("id"),
            Err(e) => {
                // full 模式下模型写入失败时清理刚创建的独立计费规则，避免遗留孤立规则
                if need_new_billing {
                    if let Some(br_id) = created_br_id {
                        let _ = sqlx::query(
                            &state
                                .db
                                .format_query("DELETE FROM billing_rules WHERE id = ? AND is_system = 0"),
                        )
                        .bind(br_id)
                        .execute(&state.db.pool)
                        .await;
                    }
                }
                return Err(e.into());
            }
        };

        crate::api::plugins::lock_pg2026_model_scheme_by_mid(
            state,
            lid,
            &new_mid,
            None,
            &final_local_model_id,
        )
        .await;

        let volc_filter = crate::api::models::volc_preset_hide_sql(state, "mid", true).await;
        let dup_sql = format!(
            "SELECT id FROM models \
             WHERE id != ? AND model_id = ? AND is_active = 1 AND is_listed = 1{volc_filter} \
               AND (?::bigint IS NULL OR type_id IS NOT DISTINCT FROM ?::bigint) \
             LIMIT 1"
        );
        let dup_exists: Option<i64> = sqlx::query_scalar(&state.db.format_query(&dup_sql))
            .bind(lid)
            .bind(&final_local_model_id)
            .bind(type_id)
            .bind(type_id)
            .fetch_optional(&state.db.pool)
            .await?;
        if dup_exists.is_some() {
            warnings.push(format!(
                "提示：本站已有启用中的同名模型「{final_local_model_id}」，启用新模型前请核对渠道与定价区分"
            ));
        }
        (Some(lid), Some(new_mid))
    } else {
        (None, None)
    };

    if need_new_billing {
        crate::api::logs::invalidate_billing_tax_cache();
    }
    crate::api::plugins::notify_marketplace_data_changed(state).await;

    Ok(json!({
        "ok": true,
        "mode": mode,
        "model_id": created_model_row_id,
        "mid": created_mid,
        "local_name": need_model.then_some(final_local_name),
        "local_model_id": need_model.then_some(final_local_model_id),
        "billing_rule_id": created_br_id,
        "billing_rule_created": need_new_billing,
        "billing_rule_pid": created_br_pid,
        "billing_rule_name": created_br_name,
        "is_active": req.is_active,
        "warnings": warnings,
    }))
}

/// 取消售卖（摘除该上游源的路由绑定；当本站无其他可用渠道时：
/// - 源自模型源创建的本地模型直接从站点 `models` 表删除，不进入模型仓库（删除前拦截在途异步任务防结算串价）；
/// - 若原本来自系统模型仓库（`library_mid` 非空），则退回模型仓库 `is_listed = 0`）。
pub async fn unpublish_source_models(
    state: &Arc<AppState>,
    source_id: i64,
    req: UnpublishModelsRequest,
) -> AppResult<Value> {
    if req.remote_mids.is_empty() {
        return Err(AppError::BadRequest("请至少选择一个要下架的模型".to_string()));
    }
    let row = super::sources::load_source_by_id(state, source_id).await?;

    struct PendingUnpublish {
        binding_id: i64,
        local_model_id: i64,
        local_mid: String,
        local_model_key: String,
        local_name: String,
        from_library: bool,
        model_exists: bool,
    }

    let mut targets: Vec<PendingUnpublish> = Vec::new();
    let mut seen_mids: HashSet<String> = HashSet::new();
    for raw_mid in &req.remote_mids {
        let mid = raw_mid.trim();
        if mid.is_empty() || !seen_mids.insert(mid.to_string()) {
            continue;
        }
        let existing: Option<(i64, i64, String, String, String, String, bool)> =
            sqlx::query_as(&state.db.format_query(
                "SELECT b.id, b.local_model_id, \
                        COALESCE(NULLIF(TRIM(m.mid), ''), b.local_mid) AS local_mid, \
                        COALESCE(m.model_id, '') AS local_model_key, \
                        COALESCE(m.name, '') AS local_name, \
                        COALESCE(m.library_mid, '') AS library_mid, \
                        (m.id IS NOT NULL) AS model_exists \
                 FROM tkeapi_model_source_bindings b \
                 LEFT JOIN models m ON m.id = b.local_model_id \
                 WHERE b.source_id = ? AND b.remote_mid = ?",
            ))
            .bind(row.id)
            .bind(mid)
            .fetch_optional(&state.db.pool)
            .await?;
        if let Some((
            binding_id,
            local_model_id,
            local_mid,
            local_model_key,
            local_name,
            library_mid,
            model_exists,
        )) = existing
        {
            targets.push(PendingUnpublish {
                binding_id,
                local_model_id,
                local_mid,
                local_model_key,
                local_name,
                from_library: !library_mid.trim().is_empty(),
                model_exists,
            });
        }
    }

    // 若将同步删除无其他可用渠道的孤儿本地模型，先做全量在途异步任务前置校验，避免半截状态
    let mut orphan_ids_to_delete: Vec<i64> = Vec::new();
    let mut orphan_ids_to_unlist: Vec<i64> = Vec::new();
    if req.unlist_local_if_orphan && !targets.is_empty() {
        let managed_ch_ids =
            load_managed_channel_ids_for_source(&state.db, row.id, row.managed_channel_id).await?;
        let other_active_channels: Vec<(String,)> = sqlx::query_as(
            "SELECT COALESCE(models, '[]') FROM channels WHERE status = 1 AND NOT (id = ANY($1))",
        )
        .bind(&managed_ch_ids)
        .fetch_all(&state.db.pool)
        .await?;
        let other_source_bound_ids: HashSet<i64> = sqlx::query_scalar::<_, i64>(
            &state.db.format_query(
                "SELECT DISTINCT local_model_id FROM tkeapi_model_source_bindings WHERE source_id != ?",
            ),
        )
        .bind(row.id)
        .fetch_all(&state.db.pool)
        .await?
        .into_iter()
        .collect();

        let mut blocked: Vec<String> = Vec::new();
        for t in &targets {
            if !t.model_exists {
                continue;
            }
            let still_served = other_source_bound_ids.contains(&t.local_model_id)
                || other_active_channels.iter().any(|(mjson,)| {
                    channel_models_cover_binding(
                        mjson,
                        &row.source_code,
                        &t.local_mid,
                        &t.local_model_key,
                    )
                });
            if still_served {
                continue;
            }
            let running = count_running_async_tasks_for_mid(&state.db, &t.local_mid).await?;
            if running > 0 {
                let label = if !t.local_name.is_empty() {
                    t.local_name.as_str()
                } else if !t.local_model_key.is_empty() {
                    t.local_model_key.as_str()
                } else {
                    t.local_mid.as_str()
                };
                blocked.push(format!("{label}（{running} 个在途任务）"));
            } else if t.from_library {
                if !orphan_ids_to_unlist.contains(&t.local_model_id) {
                    orphan_ids_to_unlist.push(t.local_model_id);
                }
            } else if !orphan_ids_to_delete.contains(&t.local_model_id) {
                orphan_ids_to_delete.push(t.local_model_id);
            }
        }
        if !blocked.is_empty() {
            return Err(AppError::BadRequest(format!(
                "以下模型存在未结算的在途异步任务，为保障结算准确暂不可删除：{}。请先在模型列表禁用停止接新单，待任务完成后再下架",
                blocked.join("、")
            )));
        }
    }

    let mut removed = 0_i64;
    for t in &targets {
        sqlx::query(
            &state
                .db
                .format_query("DELETE FROM tkeapi_model_source_bindings WHERE id = ?"),
        )
        .bind(t.binding_id)
        .execute(&state.db.pool)
        .await?;
        removed += 1;
    }

    sync_managed_channel_with_row(state, &row).await?;

    let mut deleted_local = 0_i64;
    for lid in orphan_ids_to_delete {
        let affected = sqlx::query(&state.db.format_query("DELETE FROM models WHERE id = ?"))
            .bind(lid)
            .execute(&state.db.pool)
            .await?
            .rows_affected();
        if affected > 0 {
            deleted_local += 1;
        }
    }

    let source_code_upper = row.source_code.trim().to_ascii_uppercase();
    let source_pid_like = (!source_code_upper.is_empty()).then(|| format!("{source_code_upper}-%"));
    let mut unlisted_local = 0_i64;
    for lid in orphan_ids_to_unlist {
        let affected = if let Some(ref pid_like) = source_pid_like {
            sqlx::query(&state.db.format_query(
                "UPDATE models SET is_listed = 0, \
                        billing_rule_id = CASE \
                            WHEN billing_rule_id IN (SELECT id FROM billing_rules WHERE is_system = 0 AND pid LIKE ?) \
                            THEN NULL ELSE billing_rule_id END, \
                        updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ?",
            ))
            .bind(pid_like)
            .bind(lid)
            .execute(&state.db.pool)
            .await?
            .rows_affected()
        } else {
            sqlx::query(&state.db.format_query(
                "UPDATE models SET is_listed = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ))
            .bind(lid)
            .execute(&state.db.pool)
            .await?
            .rows_affected()
        };
        if affected > 0 {
            unlisted_local += 1;
        }
    }

    let deleted_billing_rules =
        cleanup_unused_source_billing_rules(&state.db, &row.source_code, false).await?;

    crate::api::plugins::notify_marketplace_data_changed(state).await;
    Ok(json!({
        "ok": true,
        "removed": removed,
        "deleted_local": deleted_local,
        "unlisted_local": unlisted_local,
        "deleted_billing_rules": deleted_billing_rules,
    }))
}

/// 快捷调整已上架模型的本站折扣、限价、分时段同步策略或绑定的本站计费规则，并重新评估倒挂状态。
pub async fn update_bindings_pricing(
    state: &Arc<AppState>,
    source_id: i64,
    req: UpdateBindingsPricingRequest,
) -> AppResult<Value> {
    if req.items.is_empty() {
        return Err(AppError::BadRequest("请提供至少一条待调价记录".to_string()));
    }
    let row = super::sources::load_source_by_id(state, source_id).await?;
    if row.auto_price_sync == 1 {
        let has_conflicting_pricing = req.items.iter().any(|item| {
            item.markup_mode
                .as_deref()
                .is_some_and(|m| !is_price_sync_mode(&normalize_markup_mode(m)))
                || item.sync_discount_schedule == Some(false)
        });
        if has_conflicting_pricing {
            return Err(AppError::BadRequest(
                "当前上游源已开启「全源自动价格同步」，所有销售模型统一锁定价格同步；如需单模型独立调价，请先在编辑上游源中关闭全源自动价格同步".to_string(),
            ));
        }
    }
    let local_levels = load_local_user_levels(&state.db).await?;
    ensure_source_billing_currency_migrated(state, source_id).await;
    let currency_ctx = resolve_source_currency_context(state, &row).await;
    let effective_fx = currency_ctx.effective_currency_rate;
    let site_tz = crate::relay::relay_settings::get_cached_site_timezone(&state.db).await;
    let current_dt = crate::models::site_now_naive(site_tz.as_ref());
    let current_weekday = current_dt.weekday();
    let snapshot: Vec<Value> =
        serde_json::from_str(&row.models_snapshot_json).unwrap_or_default();
    let mut snap_by_mid: HashMap<String, &Value> = HashMap::with_capacity(snapshot.len());
    for m in &snapshot {
        if let Some(mid) = m
            .get("mid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            snap_by_mid.insert(mid.to_string(), m);
        }
    }
    let mut updated = 0_i64;
    let mut any_br_rebound = false;
    let mut touched_local_model_ids: Vec<i64> = Vec::new();

    for item in &req.items {
        let remote_mid = item.remote_mid.trim();
        if remote_mid.is_empty() {
            continue;
        }
        let binding_sql = format!(
            "SELECT {BINDING_SELECT_COLS} FROM tkeapi_model_source_bindings WHERE source_id = ? AND remote_mid = ?"
        );
        let binding: Option<BindingRow> = sqlx::query_as(&state.db.format_query(&binding_sql))
            .bind(row.id)
            .bind(remote_mid)
            .fetch_optional(&state.db.pool)
            .await?;
        let Some(b) = binding else {
            continue;
        };

        let mut site_disc = sanitize_positive_f64(item.site_discount, 1.0);
        let mut site_en = i64::from(item.site_discount_enabled);
        let mut global_disc = sanitize_positive_f64(item.global_discount, 1.0);
        let mut global_en = i64::from(item.global_discount_enabled);
        let next_markup_mode = if row.auto_price_sync == 1 {
            MARKUP_SYNC.to_string()
        } else {
            item.markup_mode
                .as_deref()
                .map(normalize_markup_mode)
                .unwrap_or(b.markup_mode)
        };
        let next_markup_val = if is_price_sync_mode(&next_markup_mode) {
            0.0
        } else {
            item.markup_value
                .filter(|v| v.is_finite() && *v >= 0.0)
                .map(|v| (v * 10_000.0).round() / 10_000.0)
                .unwrap_or(b.markup_value)
        };
        let next_sync_sched = if row.auto_price_sync == 1 {
            true
        } else {
            item.sync_discount_schedule
                .unwrap_or(b.sync_discount_schedule == 1)
        };
        let next_auto_raise_both_mode = normalize_auto_raise_both_mode(
            item.auto_raise_both_mode.unwrap_or(b.auto_raise_both_mode),
            &next_markup_mode,
        );
        let next_auto_sync_minutes = normalize_binding_auto_sync_minutes(
            item.auto_sync_minutes.unwrap_or(b.auto_sync_minutes),
        );
        let (next_access_scope_mode, next_user_groups_json, next_exclude_user_groups_json) =
            if let Some(req_access_mode) = item.access_scope_mode {
                validate_and_normalize_binding_access(
                    req_access_mode,
                    item.user_groups.as_deref().unwrap_or(&[]),
                    item.exclude_user_groups.as_deref().unwrap_or(&[]),
                    &local_levels,
                )?
            } else {
                (b.access_scope_mode, b.user_groups, b.exclude_user_groups)
            };
        let eff_guard = resolve_effective_price_guard(
            &row.price_guard_mode,
            &next_markup_mode,
            next_auto_raise_both_mode,
        );

        let model_info: Option<(f64, i64, String, Option<i64>, Option<i64>, Option<i64>)> =
            sqlx::query_as(&state.db.format_query(
                "SELECT COALESCE(voucher_site_discount, 1.0), COALESCE(voucher_site_discount_enabled, 0), \
                        COALESCE(discount_schedule, ''), billing_rule_id, provider_id, type_id \
                 FROM models WHERE id = ?",
            ))
            .bind(b.local_model_id)
            .fetch_optional(&state.db.pool)
            .await?;
        let (mut voucher_disc, voucher_en, old_discount_schedule, old_br, local_prov, local_type) =
            model_info.unwrap_or((1.0, 0, String::new(), None, None, None));
        let mut effective_br = item.billing_rule_id.or(old_br);
        let mut next_billing_rule_id = item.billing_rule_id;

        let rm_opt = snap_by_mid.get(remote_mid).copied();
        let mut base_inflation_opt = Some(1.0);
        let mut is_chat_cr = false;
        if let Some(rm) = rm_opt {
            if let Some(br_id) = effective_br {
                if let OwnedBillingSyncOutcome::Rebound {
                    new_billing_rule_id,
                    ..
                } = sync_source_owned_billing_rule_from_upstream(
                    state,
                    &row.source_code,
                    br_id,
                    None,
                    rm,
                    local_prov,
                    local_type,
                    site_tz.as_ref(),
                    effective_fx,
                    item.billing_rule_id.is_none(),
                )
                .await?
                {
                    effective_br = Some(new_billing_rule_id);
                    next_billing_rule_id = Some(new_billing_rule_id);
                    any_br_rebound = true;
                }
            }
            let local_billing_snap =
                load_local_billing_snapshot_by_id(&state.db, effective_br).await?;
            is_chat_cr = is_remote_chat_cache_read(rm, &local_billing_snap);
            base_inflation_opt = compute_upstream_billing_inflation_with_fx(
                rm,
                Some(&local_billing_snap),
                Some(site_tz.as_ref()),
                effective_fx,
            );
        }

        let profile_opt = rm_opt.map(extract_upstream_discount_profile);
        if let Some(ref profile) = profile_opt {
            align_pricing_for_auto_raise_both(
                eff_guard,
                profile,
                next_sync_sched,
                base_inflation_opt,
                &next_markup_mode,
                next_markup_val,
                &mut site_disc,
                &mut site_en,
                &mut global_disc,
                &mut global_en,
                &mut voucher_disc,
                voucher_en,
            );
        }
        let next_discount_schedule = resolve_next_discount_schedule(
            profile_opt.as_ref(),
            next_sync_sched,
            old_discount_schedule,
            (1.0, base_inflation_opt.unwrap_or(1.0)),
            (&next_markup_mode, next_markup_val),
            (site_disc, &mut global_en, &mut global_disc),
            site_tz.as_ref(),
        );

        bind_cache_read_guard(
            sqlx::query(&state.db.format_query(concat!(
                "UPDATE models SET billing_rule_id = COALESCE(?, billing_rule_id), \
                        site_discount = ?, site_discount_enabled = ?, \
                        global_discount = ?, global_discount_enabled = ?, voucher_site_discount = ?, ",
                cache_read_guard_set_sql!(),
                ", discount_schedule = ?, updated_at = CURRENT_TIMESTAMP \
                 WHERE id = ?"
            )))
            .bind(next_billing_rule_id)
            .bind(site_disc)
            .bind(site_en)
            .bind(global_disc)
            .bind(global_en)
            .bind(voucher_disc),
            is_chat_cr,
            profile_opt.as_ref(),
            base_inflation_opt,
            (1.0, eff_guard),
            (&next_markup_mode, next_markup_val),
            (site_disc, site_en, global_disc, global_en, voucher_disc),
        )
        .bind(&next_discount_schedule)
        .bind(b.local_model_id)
        .execute(&state.db.pool)
        .await?;

        let cost_inverted = if let Some(ref profile) = profile_opt {
            let pricing_for_guard = LocalPricingRow {
                site_discount: site_disc,
                site_discount_enabled: site_en,
                global_discount: global_disc,
                global_discount_enabled: global_en,
                discount_schedule: next_discount_schedule,
                voucher_site_discount: voucher_disc,
                voucher_site_discount_enabled: voucher_en,
            };
            let (_, _, inv) = evaluate_local_pricing_guard(
                profile,
                next_sync_sched,
                base_inflation_opt,
                1.0,
                &pricing_for_guard,
                current_dt,
                current_weekday,
            );
            i64::from(inv)
        } else {
            let fallback_cost = compute_local_cost_rate(
                b.last_remote_effective_discount.unwrap_or(1.0),
                1.0,
            );
            i64::from(is_floor_inverted(
                compute_effective_floor_rate(site_en, site_disc, voucher_en, voucher_disc),
                fallback_cost,
            ))
        };
        // 若倒挂且生效策略为 auto_pause 立即暂停止损；否则若此前因倒挂被暂停且现在解除倒挂则自动恢复（手动软下架保持暂停）
        let next_active = if cost_inverted == 1 && eff_guard == EffectivePriceGuard::AutoPause {
            0_i64
        } else {
            resolve_next_binding_active_on_edit(b.is_active, b.cost_inverted, cost_inverted)
        };

        sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_source_bindings SET \
                markup_mode = ?, markup_value = ?, cost_inverted = ?, is_active = ?, \
                sync_discount_schedule = ?, auto_raise_both_mode = ?, \
                auto_sync_minutes = ?, last_price_synced_at = CURRENT_TIMESTAMP, \
                access_scope_mode = ?, user_groups = ?, exclude_user_groups = ?, \
                billing_currency_version = 1, \
                updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        ))
        .bind(&next_markup_mode)
        .bind(next_markup_val)
        .bind(cost_inverted)
        .bind(next_active)
        .bind(i64::from(next_sync_sched))
        .bind(next_auto_raise_both_mode)
        .bind(next_auto_sync_minutes)
        .bind(next_access_scope_mode)
        .bind(&next_user_groups_json)
        .bind(&next_exclude_user_groups_json)
        .bind(b.id)
        .execute(&state.db.pool)
        .await?;

        touched_local_model_ids.push(b.local_model_id);
        updated += 1;
    }

    if any_br_rebound {
        let _ = cleanup_unused_source_billing_rules(&state.db, &row.source_code, false).await;
    }
    reconcile_shared_other_sources_for_models(state, row.id, &touched_local_model_ids).await;
    sync_managed_channel_with_row(state, &row).await?;
    crate::api::plugins::notify_marketplace_data_changed(state).await;
    Ok(json!({ "ok": true, "updated": updated }))
}


fn clean_remote_mids(raw: Vec<String>) -> AppResult<Vec<String>> {
    let clean: Vec<String> = raw
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if clean.is_empty() {
        return Err(AppError::BadRequest("请至少选择一个已上架模型".to_string()));
    }
    Ok(clean)
}

pub async fn set_bindings_active_status(
    state: &Arc<AppState>,
    source_id: i64,
    req: SetBindingsStatusRequest,
) -> AppResult<Value> {
    let clean_mids = clean_remote_mids(req.remote_mids)?;
    let next_active = if req.is_active == 0 { 0_i64 } else { 1_i64 };
    let row = super::sources::load_source_by_id(state, source_id).await?;

    let other_active_channels: Vec<(String,)> = if next_active == 0 {
        let managed_ch_ids =
            load_managed_channel_ids_for_source(&state.db, row.id, row.managed_channel_id)
                .await
                .unwrap_or_default();
        sqlx::query_as(
            "SELECT COALESCE(models, '[]') FROM channels WHERE status = 1 AND NOT (id = ANY($1))",
        )
        .bind(&managed_ch_ids)
        .fetch_all(&state.db.pool)
        .await
        .unwrap_or_default()
    } else {
        Vec::new()
    };

    let mut updated = 0_i64;
    let mut skipped_missing = 0_i64;
    let mut skipped_inverted = 0_i64;

    for remote_mid in &clean_mids {
        let target: Option<(i64, i64, String, String, i64, i64, String, i64)> = sqlx::query_as(
            &state.db.format_query(
                "SELECT b.id, b.local_model_id, \
                        COALESCE(NULLIF(TRIM(m.mid), ''), b.local_mid) AS local_mid, \
                        COALESCE(m.model_id, ''), b.remote_missing, b.cost_inverted, \
                        COALESCE(b.markup_mode, 'fixed'), COALESCE(b.auto_raise_both_mode, 0) \
                 FROM tkeapi_model_source_bindings b \
                 JOIN models m ON m.id = b.local_model_id \
                 WHERE b.source_id = ? AND b.remote_mid = ?",
            ),
        )
        .bind(row.id)
        .bind(remote_mid)
        .fetch_optional(&state.db.pool)
        .await?;

        let Some((
            binding_id,
            local_model_id,
            local_mid,
            local_model_key,
            remote_missing,
            cost_inverted,
            markup_mode,
            auto_raise_both_mode,
        )) = target
        else {
            continue;
        };

        if next_active == 1 && remote_missing == 1 {
            skipped_missing += 1;
            continue;
        }
        // 防亏门禁：当前绑定生效「自动暂停」护栏且仍处于成本倒挂时，禁止强行打开售卖开关（须先调高售价底价）
        let eff_guard = resolve_effective_price_guard(
            &row.price_guard_mode,
            &markup_mode,
            auto_raise_both_mode,
        );
        if next_active == 1 && cost_inverted == 1 && eff_guard == EffectivePriceGuard::AutoPause {
            skipped_inverted += 1;
            continue;
        }

        sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_source_bindings SET is_active = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(next_active)
        .bind(binding_id)
        .execute(&state.db.pool)
        .await?;

        if next_active == 1 {
            sqlx::query(&state.db.format_query(
                "UPDATE models SET is_active = 1, is_listed = 1, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ))
            .bind(local_model_id)
            .execute(&state.db.pool)
            .await?;
        } else {
            // 多源共享或另有活跃手动渠道覆盖时，仅停用当前源绑定，不误伤其他渠道的本站模型售卖
            let has_other_active_binding: bool = sqlx::query_scalar(&state.db.format_query(
                "SELECT EXISTS(SELECT 1 FROM tkeapi_model_source_bindings \
                 WHERE local_model_id = ? AND source_id != ? AND is_active = 1)",
            ))
            .bind(local_model_id)
            .bind(row.id)
            .fetch_one(&state.db.pool)
            .await
            .unwrap_or(false);
            let covered_by_other_channel = other_active_channels.iter().any(|(mjson,)| {
                channel_models_cover_binding(
                    mjson,
                    &row.source_code,
                    &local_mid,
                    &local_model_key,
                )
            });
            if !has_other_active_binding && !covered_by_other_channel {
                sqlx::query(&state.db.format_query(
                    "UPDATE models SET is_active = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                ))
                .bind(local_model_id)
                .execute(&state.db.pool)
                .await?;
            }
        }
        updated += 1;
    }

    if updated > 0 {
        sync_managed_channel_with_row(state, &row).await?;
        crate::api::plugins::notify_marketplace_data_changed(state).await;
    }

    Ok(json!({
        "ok": true,
        "updated": updated,
        "is_active": next_active,
        "skipped_missing": skipped_missing,
        "skipped_inverted": skipped_inverted,
    }))
}

/// 批量设置已上架模型的「自动提底价和销售价」覆写模式（0=跟随上游源，1=单独开启，2=单独关闭），
/// 不覆盖各模型既有加点/系数值；非加点/系数策略模型自动跳过并计数，变更后基于本地快照即时重算护栏。
pub async fn set_bindings_auto_raise_mode(
    state: &Arc<AppState>,
    source_id: i64,
    req: SetBindingsAutoRaiseRequest,
) -> AppResult<Value> {
    let clean_mids = clean_remote_mids(req.remote_mids)?;
    let next_mode = match req.auto_raise_both_mode {
        AUTO_RAISE_BOTH_ON => AUTO_RAISE_BOTH_ON,
        AUTO_RAISE_BOTH_OFF => AUTO_RAISE_BOTH_OFF,
        _ => AUTO_RAISE_BOTH_INHERIT,
    };
    let row = super::sources::load_source_by_id(state, source_id).await?;
    if row.auto_price_sync == 1 {
        return Err(AppError::BadRequest(
            "当前上游源已开启「全源自动价格同步」，所有销售模型实时双向同步价格，无需单独设置自动提价".to_string(),
        ));
    }

    let mut updated = 0_i64;
    let mut skipped_unsupported = 0_i64;

    for remote_mid in &clean_mids {
        let target: Option<(i64, String)> = sqlx::query_as(&state.db.format_query(
            "SELECT id, COALESCE(markup_mode, 'fixed') \
             FROM tkeapi_model_source_bindings \
             WHERE source_id = ? AND remote_mid = ?",
        ))
        .bind(row.id)
        .bind(remote_mid)
        .fetch_optional(&state.db.pool)
        .await?;

        let Some((binding_id, markup_mode)) = target else {
            continue;
        };
        if !supports_auto_raise_both(&markup_mode) {
            skipped_unsupported += 1;
            continue;
        }

        sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_source_bindings \
             SET auto_raise_both_mode = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        ))
        .bind(next_mode)
        .bind(binding_id)
        .execute(&state.db.pool)
        .await?;
        updated += 1;
    }

    if updated > 0 {
        reconcile_source_from_cached_snapshot(state, row.id).await;
    }

    Ok(json!({
        "ok": true,
        "updated": updated,
        "skipped_unsupported": skipped_unsupported,
        "auto_raise_both_mode": next_mode,
    }))
}

/// 批量设置已上架模型的访问用户组范围（0=跟随上游源，1=仅允许指定用户组，2=排除指定用户组，3=全员可用），
/// 不改动各模型定价公式与折扣，提交后立即按新权限签名自动重分桶受管模型渠道分组并刷新路由缓存。
pub async fn set_bindings_user_groups(
    state: &Arc<AppState>,
    source_id: i64,
    req: SetBindingsUserGroupsRequest,
) -> AppResult<Value> {
    let clean_mids = clean_remote_mids(req.remote_mids)?;
    let row = super::sources::load_source_by_id(state, source_id).await?;
    let local_levels = load_local_user_levels(&state.db).await?;
    let (next_mode, allow_json, exclude_json) = validate_and_normalize_binding_access(
        req.access_scope_mode,
        &req.user_groups,
        &req.exclude_user_groups,
        &local_levels,
    )?;

    let updated = sqlx::query(
        "UPDATE tkeapi_model_source_bindings \
         SET access_scope_mode = $1, user_groups = $2, exclude_user_groups = $3, \
             updated_at = CURRENT_TIMESTAMP \
         WHERE source_id = $4 AND remote_mid = ANY($5)",
    )
    .bind(next_mode)
    .bind(&allow_json)
    .bind(&exclude_json)
    .bind(row.id)
    .bind(&clean_mids)
    .execute(&state.db.pool)
    .await?
    .rows_affected() as i64;

    if updated > 0 {
        sync_managed_channel_with_row(state, &row).await?;
        crate::api::plugins::notify_marketplace_data_changed(state).await;
    }

    Ok(json!({
        "ok": true,
        "updated": updated,
        "access_scope_mode": next_mode,
    }))
}

/// 后台定时巡检任务（每 60 秒由 `workers/mod.rs` 唤醒，按各模型源的 `auto_sync_interval_minutes` 执行）。
pub async fn run_auto_patrol_tick(state: Arc<AppState>) {
    if !is_plugin_enabled(&state, PLUGIN_NAME).await {
        return;
    }

    // 若全站处于「源站镜像」模式：仅按镜像源周期异步触发单飞镜像同步，跳过其余所有模型源（防复活/省资源）
    if let Some(active_mirror) = super::mirror::find_active_mirror_source(&state.db).await {
        if let Ok(mirror_row) = super::sources::load_source_by_id(&state, active_mirror.source_id).await {
            if mirror_row.is_enabled == 1 && mirror_row.mirror_enabled == 1 {
                let wake_interval =
                    super::mirror::clamp_mirror_sync_interval(mirror_row.auto_sync_interval_minutes);
                let now = Utc::now();
                let elapsed_ok = if mirror_row.last_sync_status == "error" {
                    let cooldown = wake_interval.max(5);
                    match mirror_row.updated_at.to_utc() {
                        None => true,
                        Some(last_err) => {
                            now.signed_duration_since(last_err).num_minutes() >= cooldown
                        }
                    }
                } else {
                    match mirror_row.last_synced_at.as_ref().and_then(|t| t.to_utc()) {
                        None => true,
                        Some(last) => now.signed_duration_since(last).num_minutes() >= wake_interval,
                    }
                };
                if elapsed_ok {
                    if let Err(e) = super::mirror::trigger_mirror_sync(
                        &state,
                        mirror_row.id,
                        "patrol",
                        false,
                    )
                    .await
                    {
                        tracing::warn!(
                            "[TkeapiModelSource][Mirror] 定时巡检触发镜像同步失败(source_id={}): {}",
                            mirror_row.id,
                            e
                        );
                    }
                }
            }
        }
        return;
    }

    // 一次性自动归一化存量未按汇率折算计费单价的历史绑定（纯本地快照 0 上游 HTTP，仅处理在架且已有快照的源）
    if let Ok(legacy_sids) = sqlx::query_scalar::<_, i64>(&state.db.format_query(
        "SELECT DISTINCT b.source_id \
         FROM tkeapi_model_source_bindings b \
         INNER JOIN tkeapi_model_sources s ON s.id = b.source_id \
         WHERE b.billing_currency_version = 0 AND b.remote_missing = 0 \
           AND TRIM(COALESCE(s.models_snapshot_json, '')) NOT IN ('', '[]')",
    ))
    .fetch_all(&state.db.pool)
    .await
    {
        for sid in legacy_sids {
            reconcile_source_from_cached_snapshot(&state, sid).await;
        }
    }
    let min_binding_intervals: HashMap<i64, i64> = sqlx::query_as::<_, (i64, i64)>(
        "SELECT source_id, MIN(auto_sync_minutes)::bigint \
         FROM tkeapi_model_source_bindings \
         WHERE is_active = 1 AND remote_missing = 0 AND COALESCE(auto_sync_minutes, -1) > 0 \
         GROUP BY source_id",
    )
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default()
    .into_iter()
    .collect();

    let patrol_sql = format!(
        "SELECT {SOURCE_SELECT_COLS} FROM tkeapi_model_sources \
         WHERE is_enabled = 1 \
           AND (auto_sync_interval_minutes > 0 \
                OR EXISTS (SELECT 1 FROM tkeapi_model_source_bindings b \
                           WHERE b.source_id = tkeapi_model_sources.id \
                             AND b.is_active = 1 AND b.remote_missing = 0 \
                             AND COALESCE(b.auto_sync_minutes, -1) > 0)) \
         ORDER BY sort_order DESC, id DESC"
    );
    let rows: Vec<TkeapiModelSourceRow> = match sqlx::query_as(&state.db.format_query(&patrol_sql))
        .fetch_all(&state.db.pool)
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!("[TkeapiModelSource] 巡检查询模型源失败: {e}");
            return;
        }
    };

    let now = Utc::now();
    for mut row in rows {
        let src_min = row.auto_sync_interval_minutes;
        let bind_min = min_binding_intervals.get(&row.id).copied().unwrap_or(0);
        let wake_interval = match (src_min > 0, bind_min > 0) {
            (true, true) => src_min.min(bind_min),
            (true, false) => src_min,
            (false, true) => bind_min,
            (false, false) => continue,
        };
        super::sources::decrypt_source_row_secrets(&mut row);
        // 上次同步失败时按 updated_at 退避（至少冷却 5 分钟），避免故障上游被每 60 秒反复刷爆
        let elapsed_ok = if row.last_sync_status == "error" {
            let cooldown = wake_interval.max(5);
            match row.updated_at.to_utc() {
                None => true,
                Some(last_err) => now.signed_duration_since(last_err).num_minutes() >= cooldown,
            }
        } else {
            match row.last_synced_at.as_ref().and_then(|t| t.to_utc()) {
                None => true,
                Some(last) => {
                    now.signed_duration_since(last).num_minutes() >= wake_interval
                }
            }
        };
        if !elapsed_ok {
            continue;
        }
        if let Err(e) = super::sources::sync_source_record_with_mode(&state, &row, true).await {
            tracing::warn!(
                "[TkeapiModelSource] 定时巡检同步模型源 {}({}) 失败: {}",
                row.name,
                row.id,
                e
            );
        }
    }
}
