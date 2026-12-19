/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 上游模型源 CRUD、2 位源编号分配、同步编排与全部管理端路由 Handler。

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use axum::{
    extract::{Extension, Path, Query, State},
    http::HeaderMap,
    Json,
};
use rand::Rng;
use serde_json::{json, Value};

use super::client::{
    fetch_remote_account, fetch_remote_account_single, fetch_remote_models,
    fetch_remote_models_single, fetch_remote_price_history, fetch_remote_single_model,
    mask_source_key, normalize_account_api_key, normalize_name, normalize_remark,
    normalize_tkeapi_backup_origins, normalize_tkeapi_origin, sanitize_min_balance_pause,
    validate_tkeapi_origins,
};
use super::managed::{
    cleanup_source_managed_resources, inspect_delete_impact, load_local_user_levels,
    validate_and_normalize_source_access,
};
use super::mirror::{
    clamp_mirror_sync_interval, disable_mirror, enable_mirror, find_active_mirror_source,
    get_mirror_status, is_mirror_job_running, load_active_mirror_job_global,
    normalize_mirror_pricing_mode, preview_mirror, reject_if_mirror_locks_other_source,
    set_mirror_excluded_models, trigger_mirror_sync, update_mirror_config,
};
use super::pricing_guard::{
    ensure_source_billing_currency_migrated, normalize_currency_rate_mode,
    normalize_price_guard_mode, reconcile_bindings_after_patrol, reconcile_bindings_after_sync,
    reconcile_single_binding_after_sync, reconcile_source_from_cached_snapshot,
    resolve_currency_context_for_pair, resolve_effective_auto_sync_interval,
    resolve_source_currency_context, sanitize_fx_rate,
};
use super::publish::{
    copy_source_model_to_local, load_bindings_for_source, load_local_classifications,
    load_local_publish_options, load_source_binding_counts, publish_source_models,
    set_bindings_active_status, set_bindings_auto_raise_mode,
    set_bindings_user_groups as apply_bindings_user_groups, unpublish_source_models,
};
use super::remote_token::{
    ensure_remote_model_source_token, ensure_verified_same_account, get_remote_llm_token_detail,
    normalize_llm_api_key, parse_remote_token_expires_at, persist_provisioned_llm_key,
    provision_remote_model_source_token, reset_remote_llm_token_key, reset_remote_llm_token_usage,
    update_remote_llm_token, verify_remote_llm_api_key,
};
use super::types::{
    CopyModelToLocalRequest, CreateSourceRequest, DeleteSourceOptions, DeleteSourceQuery,
    DisableMirrorRequest, EnableMirrorRequest, GenerateLlmKeyRequest, PublishModelsRequest,
    RefreshSingleModelRequest, RemoteAccountFetch, RemoteLlmTokenDetail,
    ResetRemoteLlmTokenUsageRequest, SetBindingsAutoRaiseRequest, SetBindingsStatusRequest,
    SetBindingsUserGroupsRequest, SetMirrorExcludedRequest, SourceBindingCounts,
    SourceModelsQuery, SourcePriceHistoryQuery, TestConnectionRequest, TkeapiModelSourceRow,
    TkeapiModelSourceView, TriggerMirrorSyncRequest, UnpublishModelsRequest,
    UpdateBindingsPricingRequest, UpdateMirrorConfigRequest, UpdateRemoteLlmTokenRequest,
    UpdateSourceRequest, AUTO_RAISE_BOTH_INHERIT, CURRENCY_MODE_AUTO, MARKUP_SYNC, MAX_SOURCES,
    PLUGIN_NAME, SOURCE_ACCESS_ALL, SOURCE_SELECT_COLS,
};
use crate::api::plugins::manager::{
    is_plugin_enabled, require_plugin_admin_edit, require_plugin_admin_view,
};
use crate::error::{AppError, AppResult};
use crate::{auth, AppState};

/// 上游源 2 位编号字符集：首位强制大写字母（避开易混淆 I/O），次位大写字母+数字（避开 I/O），
/// 共 24 × 34 = 816 个组合；以字母开头天然避开本站纯数字 300000~399999 模型 MID。
const SOURCE_CODE_FIRST_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
const SOURCE_CODE_SECOND_CHARS: &[u8] = b"0123456789ABCDEFGHJKLMNPQRSTUVWXYZ";

pub(crate) fn random_source_code() -> String {
    let mut rng = rand::thread_rng();
    let c1 = SOURCE_CODE_FIRST_CHARS[rng.gen_range(0..SOURCE_CODE_FIRST_CHARS.len())] as char;
    let c2 = SOURCE_CODE_SECOND_CHARS[rng.gen_range(0..SOURCE_CODE_SECOND_CHARS.len())] as char;
    format!("{c1}{c2}")
}

async fn is_source_code_taken(state: &AppState, code: &str) -> AppResult<bool> {
    let in_sources: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM tkeapi_model_sources WHERE source_code = ? LIMIT 1",
    ))
    .bind(code)
    .fetch_optional(&state.db.pool)
    .await?;
    if in_sources.is_some() {
        return Ok(true);
    }
    // 同时避开本站 models / billing_rules 表中已占用 "{code}-%" 前缀的历史残留记录（例如旧源解绑时保留了本地模型或计费规则）
    let prefix_like = format!("{code}-%");
    let in_models: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM models WHERE mid LIKE ? LIMIT 1",
    ))
    .bind(&prefix_like)
    .fetch_optional(&state.db.pool)
    .await?;
    if in_models.is_some() {
        return Ok(true);
    }
    let in_billing: Option<i64> = sqlx::query_scalar(&state.db.format_query(
        "SELECT id FROM billing_rules WHERE pid LIKE ? LIMIT 1",
    ))
    .bind(&prefix_like)
    .fetch_optional(&state.db.pool)
    .await?;
    Ok(in_billing.is_some())
}

pub(crate) async fn allocate_source_code(state: &AppState) -> AppResult<String> {
    for _ in 0..64 {
        let candidate = random_source_code();
        if !is_source_code_taken(state, &candidate).await? {
            return Ok(candidate);
        }
    }
    // 兜底确定性全量遍历，确保在 816 个组合未耗尽前必能找到空闲编号
    for &b1 in SOURCE_CODE_FIRST_CHARS {
        for &b2 in SOURCE_CODE_SECOND_CHARS {
            let candidate = format!("{}{}", b1 as char, b2 as char);
            if !is_source_code_taken(state, &candidate).await? {
                return Ok(candidate);
            }
        }
    }
    Err(AppError::BadRequest(
        "上游模型源 2 位编号已全部占用，请清理无用历史源后重试".to_string(),
    ))
}

/// 确保上游源拥有持久化且唯一的 2 位编号（自动为存量老源或蓝绿切换期间旧槽位新建的源补齐）。
pub(crate) async fn ensure_source_code(
    state: &AppState,
    row: &mut TkeapiModelSourceRow,
) -> AppResult<String> {
    let existing = row.source_code.trim();
    if !existing.is_empty() {
        return Ok(existing.to_string());
    }
    for _ in 0..8 {
        let candidate = allocate_source_code(state).await?;
        let res = sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_sources SET source_code = ?, updated_at = CURRENT_TIMESTAMP \
             WHERE id = ? AND source_code = ''",
        ))
        .bind(&candidate)
        .bind(row.id)
        .execute(&state.db.pool)
        .await;
        match res {
            Ok(_) => {
                // 回查数据库当前值，兼容并发请求已先一步写入的情况
                let current: String = sqlx::query_scalar(&state.db.format_query(
                    "SELECT COALESCE(source_code, '') FROM tkeapi_model_sources WHERE id = ?",
                ))
                .bind(row.id)
                .fetch_optional(&state.db.pool)
                .await?
                .unwrap_or(candidate);
                row.source_code = current.clone();
                return Ok(current);
            }
            Err(_) => continue,
        }
    }
    Err(AppError::Internal("分配上游模型源唯一编号失败，请重试".to_string()))
}

async fn build_source_view(
    state: &AppState,
    mut row: TkeapiModelSourceRow,
    counts: Option<&SourceBindingCounts>,
    active_mirror_id: Option<i64>,
) -> TkeapiModelSourceView {
    let _ = ensure_source_code(state, &mut row).await;
    let fx = resolve_source_currency_context(state, &row).await;
    TkeapiModelSourceView::from_row_with_fx(row, counts, Some(&fx))
        .with_active_mirror(active_mirror_id)
}

pub(crate) fn decrypt_source_row_secrets(row: &mut TkeapiModelSourceRow) {
    row.account_api_key = crate::auth::upstream_crypto::decrypt_secret(&row.account_api_key);
    row.llm_api_key = crate::auth::upstream_crypto::decrypt_secret(&row.llm_api_key);
}

async fn load_source_raw_by_id(state: &AppState, id: i64) -> AppResult<TkeapiModelSourceRow> {
    let sql = format!("SELECT {SOURCE_SELECT_COLS} FROM tkeapi_model_sources WHERE id = ?");
    sqlx::query_as::<_, TkeapiModelSourceRow>(&state.db.format_query(&sql))
        .bind(id)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("模型源不存在".to_string()))
}

pub(crate) async fn load_source_by_id(state: &AppState, id: i64) -> AppResult<TkeapiModelSourceRow> {
    let mut row = load_source_raw_by_id(state, id).await?;
    decrypt_source_row_secrets(&mut row);
    Ok(row)
}

pub(crate) async fn sync_source_record(
    state: &Arc<AppState>,
    row: &TkeapiModelSourceRow,
) -> AppResult<TkeapiModelSourceRow> {
    sync_source_record_with_mode(state, row, false).await
}

/// 拉取上游账户、全量模型与插件专用调用密钥校验并落库快照（供常规同步与源站镜像异步引擎共同复用，消除重复代码）。
/// 返回 `Ok(Some(models))` 表示模型快照已刷新，`Ok(None)` 表示 `/models` 拉取失败（账户与错误状态已落盘）。
pub(crate) async fn fetch_and_persist_source_remote_snapshot(
    state: &Arc<AppState>,
    row: &TkeapiModelSourceRow,
) -> AppResult<Option<Vec<Value>>> {
    if row.account_api_key.trim().is_empty() {
        return Err(AppError::BadRequest("该模型源尚未配置账户权限密钥".to_string()));
    }
    let origin = normalize_tkeapi_origin(&row.base_url)?;
    let backups = normalize_tkeapi_backup_origins(&origin, &row.parsed_backup_base_urls())?;
    let origins = validate_tkeapi_origins(None, &origin, &backups).await?;

    let has_llm_key = !row.llm_api_key.trim().is_empty();

    // 优先单独拉取 /account：上游对穿仓欠费或低余额账户硬锁 max_inflight = 1，
    // 先探测账户状态可避免 3 路并发互撞 429 导致穿仓熔断失效。
    let mut acct_res = fetch_remote_account(&origins, &row.account_api_key).await;
    if let RemoteAccountFetch::Err(ref e) = acct_res {
        if e.contains("429") {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            acct_res = fetch_remote_account(&origins, &row.account_api_key).await;
        }
    }
    let serial_upstream = match &acct_res {
        RemoteAccountFetch::Ok(info) => {
            info.cash_in_arrears == 1 || info.available_funds.is_some_and(|f| f <= 0.0)
        }
        RemoteAccountFetch::Err(_) => true,
        RemoteAccountFetch::Unsupported => false,
    };

    let (models_res, llm_verify_res) = if serial_upstream {
        let m = fetch_remote_models(&origins, &row.account_api_key).await;
        let v = if has_llm_key {
            Some(verify_remote_llm_api_key(&origins, &row.account_api_key, &row.llm_api_key).await)
        } else {
            None
        };
        (m, v)
    } else {
        let llm_verify_fut = async {
            if has_llm_key {
                Some(
                    verify_remote_llm_api_key(&origins, &row.account_api_key, &row.llm_api_key)
                        .await,
                )
            } else {
                None
            }
        };
        tokio::join!(
            fetch_remote_models(&origins, &row.account_api_key),
            llm_verify_fut,
        )
    };

    // 同步刷新插件专用密钥的活跃态、白名单与到期时间；若尚未绑定或上游旧密钥已被删除，则自动向源站补建专用密钥
    if !has_llm_key {
        if let Ok(provisioned) =
            provision_remote_model_source_token(&origins, &row.account_api_key, &row.name).await
        {
            let _ = persist_provisioned_llm_key(state, row.id, &provisioned).await;
        }
    } else if let Some(Ok(vres)) = llm_verify_res {
        if vres.supported && vres.same_account && vres.usable {
            if let Some(tok) = vres.token {
                let allowed_json =
                    serde_json::to_string(&tok.allowed_models).unwrap_or_else(|_| "[]".into());
                let exp_ts = parse_remote_token_expires_at(tok.expires_at.as_deref());
                let tok_kid = tok.kid.as_deref().map(str::trim).unwrap_or("");
                let _ = sqlx::query(&state.db.format_query(
                    "UPDATE tkeapi_model_sources SET \
                        llm_key_verified = 1, \
                        llm_token_id = CASE WHEN ? > 0 THEN ? ELSE llm_token_id END, \
                        llm_token_kid = CASE WHEN ? <> '' THEN ? ELSE llm_token_kid END, \
                        llm_token_name = ?, \
                        llm_token_allowed_models = ?, llm_token_expires_at = ?, \
                        updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?",
                ))
                .bind(tok.id)
                .bind(tok.id)
                .bind(tok_kid)
                .bind(tok_kid)
                .bind(&tok.name)
                .bind(&allowed_json)
                .bind(&exp_ts)
                .bind(row.id)
                .execute(&state.db.pool)
                .await;
            }
        } else if vres.supported && !vres.exists {
            if let Ok(provisioned) =
                provision_remote_model_source_token(&origins, &row.account_api_key, &row.name).await
            {
                let _ = persist_provisioned_llm_key(state, row.id, &provisioned).await;
            } else {
                let _ = sqlx::query(&state.db.format_query(
                    "UPDATE tkeapi_model_sources SET llm_key_verified = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                ))
                .bind(row.id)
                .execute(&state.db.pool)
                .await;
            }
        } else if !vres.supported || !vres.same_account || !vres.usable {
            let _ = sqlx::query(&state.db.format_query(
                "UPDATE tkeapi_model_sources SET llm_key_verified = 0, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
            ))
            .bind(row.id)
            .execute(&state.db.pool)
            .await;
        }
    }

    let (acct_opt, account_api_supported, acct_err) = match acct_res {
        RemoteAccountFetch::Ok(info) => (Some(info), 1_i64, None),
        RemoteAccountFetch::Unsupported => (
            None,
            0_i64,
            Some("上游站点暂未升级 /api/open/v1/account 账户接口，已同步运营模型定价".to_string()),
        ),
        RemoteAccountFetch::Err(e) => (None, row.account_api_supported, Some(e)),
    };

    match models_res {
        Ok(models) => {
            let model_count = models.len() as i64;
            let snapshot_json = serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string());
            let (sync_status, sync_error) = match acct_err {
                None => ("ok".to_string(), String::new()),
                Some(msg) => ("partial".to_string(), msg),
            };
            if let Some(info) = acct_opt {
                sqlx::query(&state.db.format_query(
                    "UPDATE tkeapi_model_sources SET \
                        remote_site_name = ?, remote_user_id = ?, remote_uid = ?, remote_username = ?, \
                        remote_level_name = ?, remote_level_discount = ?, \
                        remote_balance = ?, remote_gift_balance = ?, remote_credit_limit = ?, \
                        remote_available_funds = ?, remote_cash_in_arrears = ?, remote_used_quota = ?, \
                        remote_currency = ?, remote_currency_symbol = ?, remote_currency_unit = ?, \
                        account_api_supported = ?, model_count = ?, models_snapshot_json = ?, \
                        last_sync_status = ?, last_sync_error = ?, \
                        last_synced_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?",
                ))
                .bind(&info.site_name)
                .bind(&info.user_id)
                .bind(&info.uid)
                .bind(&info.username)
                .bind(&info.level_name)
                .bind(info.level_discount)
                .bind(info.balance)
                .bind(info.gift_balance)
                .bind(info.credit_limit)
                .bind(info.available_funds)
                .bind(info.cash_in_arrears)
                .bind(info.used_quota)
                .bind(&info.currency)
                .bind(&info.currency_symbol)
                .bind(&info.currency_unit)
                .bind(account_api_supported)
                .bind(model_count)
                .bind(&snapshot_json)
                .bind(&sync_status)
                .bind(&sync_error)
                .bind(row.id)
                .execute(&state.db.pool)
                .await?;
            } else {
                sqlx::query(&state.db.format_query(
                    "UPDATE tkeapi_model_sources SET \
                        account_api_supported = ?, model_count = ?, models_snapshot_json = ?, \
                        last_sync_status = ?, last_sync_error = ?, \
                        last_synced_at = CURRENT_TIMESTAMP, updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?",
                ))
                .bind(account_api_supported)
                .bind(model_count)
                .bind(&snapshot_json)
                .bind(&sync_status)
                .bind(&sync_error)
                .bind(row.id)
                .execute(&state.db.pool)
                .await?;
            }
            Ok(Some(models))
        }
        Err(model_err) => {
            if let Some(info) = acct_opt {
                // 模型接口失败但账户接口成功：同步最新账户余额，同时保留原模型快照并标记 partial/error
                sqlx::query(&state.db.format_query(
                    "UPDATE tkeapi_model_sources SET \
                        remote_site_name = ?, remote_user_id = ?, remote_uid = ?, remote_username = ?, \
                        remote_level_name = ?, remote_level_discount = ?, \
                        remote_balance = ?, remote_gift_balance = ?, remote_credit_limit = ?, \
                        remote_available_funds = ?, remote_cash_in_arrears = ?, remote_used_quota = ?, \
                        remote_currency = ?, remote_currency_symbol = ?, remote_currency_unit = ?, \
                        account_api_supported = 1, last_sync_status = 'error', last_sync_error = ?, \
                        updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?",
                ))
                .bind(&info.site_name)
                .bind(&info.user_id)
                .bind(&info.uid)
                .bind(&info.username)
                .bind(&info.level_name)
                .bind(info.level_discount)
                .bind(info.balance)
                .bind(info.gift_balance)
                .bind(info.credit_limit)
                .bind(info.available_funds)
                .bind(info.cash_in_arrears)
                .bind(info.used_quota)
                .bind(&info.currency)
                .bind(&info.currency_symbol)
                .bind(&info.currency_unit)
                .bind(&model_err)
                .bind(row.id)
                .execute(&state.db.pool)
                .await?;
            } else {
                let combined_err = match acct_err {
                    Some(a) if account_api_supported == 1 => format!("{model_err}；账户接口：{a}"),
                    _ => model_err,
                };
                sqlx::query(&state.db.format_query(
                    "UPDATE tkeapi_model_sources SET \
                        account_api_supported = ?, last_sync_status = 'error', last_sync_error = ?, \
                        updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?",
                ))
                .bind(account_api_supported)
                .bind(&combined_err)
                .bind(row.id)
                .execute(&state.db.pool)
                .await?;
            }
            Ok(None)
        }
    }
}

pub(crate) async fn sync_source_record_with_mode(
    state: &Arc<AppState>,
    row: &TkeapiModelSourceRow,
    is_auto_patrol: bool,
) -> AppResult<TkeapiModelSourceRow> {
    let synced_models = fetch_and_persist_source_remote_snapshot(state, row).await?;

    if let Some(ref models) = synced_models {
        let rec_res = if is_auto_patrol {
            reconcile_bindings_after_patrol(state, row.id, models).await
        } else {
            reconcile_bindings_after_sync(state, row.id, models).await
        };
        if let Err(e) = rec_res {
            tracing::warn!(
                "[TkeapiModelSource] 同步后对账绑定与防亏护栏失败(source_id={}): {}",
                row.id,
                e
            );
        }
    } else {
        reconcile_source_from_cached_snapshot(state, row.id).await;
    }

    load_source_by_id(state, row.id).await
}

/// 管理员：获取已绑定的 TKEAPI 模型源列表
pub(crate) async fn list_sources(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let plugin_enabled = is_plugin_enabled(&state, PLUGIN_NAME).await;
    let sql = format!(
        "SELECT {SOURCE_SELECT_COLS} FROM tkeapi_model_sources ORDER BY sort_order DESC, id DESC"
    );
    let rows: Vec<TkeapiModelSourceRow> = sqlx::query_as(&state.db.format_query(&sql))
        .fetch_all(&state.db.pool)
        .await?;
    let counts = load_source_binding_counts(&state).await?;
    let active_mirror = find_active_mirror_source(&state.db).await;
    let active_mirror_id = active_mirror.as_ref().map(|m| m.source_id);
    let active_mirror_job = load_active_mirror_job_global(&state.db).await;
    let mut sources: Vec<TkeapiModelSourceView> = Vec::with_capacity(rows.len());
    for mut r in rows {
        decrypt_source_row_secrets(&mut r);
        let sid = r.id;
        sources.push(build_source_view(&state, r, counts.get(&sid), active_mirror_id).await);
    }
    let site_cfg = crate::api::settings::get_currency_settings(&state).await;
    let user_levels = load_local_user_levels(&state.db).await?;
    let total = sources.len() as i64;
    Ok(Json(json!({
        "plugin_enabled": plugin_enabled,
        "sources": sources,
        "total": total,
        "active_mirror": active_mirror,
        "active_mirror_job": active_mirror_job,
        "user_levels": user_levels,
        "site_currency": {
            "currency": site_cfg.default_currency,
            "symbol": site_cfg.currency_symbol,
            "unit": site_cfg.currency_unit,
        },
    })))
}

/// 管理员：新增 TKEAPI 模型源绑定（支持同时绑定并强校验同账号大模型调用密钥）
pub(crate) async fn create_source(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: HeaderMap,
    Json(req): Json<CreateSourceRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;

    let count: i64 = sqlx::query_scalar(&state.db.format_query(
        "SELECT COUNT(*)::bigint FROM tkeapi_model_sources",
    ))
    .fetch_one(&state.db.pool)
    .await?;
    if count >= MAX_SOURCES {
        return Err(AppError::BadRequest(format!(
            "最多支持绑定 {MAX_SOURCES} 个 TKEAPI 模型源"
        )));
    }

    let name = normalize_name(&req.name)?;
    let base_url = normalize_tkeapi_origin(&req.base_url)?;
    let backup_urls =
        normalize_tkeapi_backup_origins(&base_url, req.backup_base_urls.as_deref().unwrap_or(&[]))?;
    let origins = validate_tkeapi_origins(Some(&headers), &base_url, &backup_urls).await?;
    let backup_urls_json = serde_json::to_string(&backup_urls).unwrap_or_else(|_| "[]".to_string());
    let api_key = normalize_account_api_key(&req.account_api_key)?;
    let key_masked = mask_source_key(&api_key);
    let remark = normalize_remark(&req.remark)?;
    let active_mirror = find_active_mirror_source(&state.db).await;
    let active_mirror_id = active_mirror.as_ref().map(|m| m.source_id);
    // 全站处于源站镜像模式时，新绑定的备用上游源默认置为禁用失效态（支持后续切换镜像）
    let is_enabled = if active_mirror_id.is_some() || req.is_enabled == 0 {
        0_i64
    } else {
        1_i64
    };
    let currency_rate = sanitize_fx_rate(req.currency_rate.unwrap_or(1.0), 1.0);
    let currency_rate_mode =
        normalize_currency_rate_mode(req.currency_rate_mode.as_deref());
    let price_guard_mode = normalize_price_guard_mode(req.price_guard_mode.as_deref());
    let auto_price_sync = i64::from(req.auto_price_sync == Some(1));
    let auto_sync_interval = resolve_effective_auto_sync_interval(
        req.auto_sync_interval_minutes.unwrap_or(0),
        auto_price_sync,
        &price_guard_mode,
    );
    let min_balance_pause = sanitize_min_balance_pause(req.min_balance_pause);
    let local_levels = load_local_user_levels(&state.db).await?;
    let (default_access_mode, default_user_groups_json, default_exclude_user_groups_json) =
        validate_and_normalize_source_access(
            req.default_access_mode.unwrap_or(SOURCE_ACCESS_ALL),
            req.default_user_groups.as_deref().unwrap_or(&[]),
            req.default_exclude_user_groups.as_deref().unwrap_or(&[]),
            &local_levels,
        )?;

    // 优先兼容显式传入的调用密钥；默认自动在上游同账号下获取或创建「TKEAPI模型源」插件专用密钥
    let provided_llm_key = normalize_llm_api_key(req.llm_api_key.as_deref().unwrap_or(""))?;
    let (
        llm_api_key,
        llm_key_masked,
        llm_key_verified,
        llm_token_id,
        llm_token_kid,
        llm_token_name,
        llm_token_allowed_models,
        llm_token_expires_at,
    ) = if !provided_llm_key.is_empty() {
        let vres = verify_remote_llm_api_key(&origins, &api_key, &provided_llm_key).await?;
        let tok = ensure_verified_same_account(&vres)?;
        (
            provided_llm_key.clone(),
            mask_source_key(&provided_llm_key),
            1_i64,
            (tok.id > 0).then_some(tok.id),
            tok.kid.clone().unwrap_or_default().trim().to_string(),
            tok.name.clone(),
            serde_json::to_string(&tok.allowed_models).unwrap_or_else(|_| "[]".into()),
            parse_remote_token_expires_at(tok.expires_at.as_deref()),
        )
    } else {
        let provisioned = provision_remote_model_source_token(&origins, &api_key, &name).await?;
        (
            provisioned.plain_key,
            provisioned.key_masked,
            provisioned.verified,
            provisioned.token_id,
            provisioned.token_kid,
            provisioned.token_name,
            provisioned.allowed_models_json,
            provisioned.expires_at,
        )
    };

    let source_code = allocate_source_code(&state).await?;
    let enc_account_key = crate::auth::upstream_crypto::encrypt_secret(&api_key)?;
    let enc_llm_key = crate::auth::upstream_crypto::encrypt_secret(&llm_api_key)?;
    let id: i64 = sqlx::query_scalar(&state.db.format_query(
        "INSERT INTO tkeapi_model_sources \
            (source_code, name, base_url, backup_base_urls, account_api_key, key_masked, \
             llm_api_key, llm_key_masked, llm_key_verified, llm_token_id, llm_token_kid, llm_token_name, \
             llm_token_allowed_models, llm_token_expires_at, \
             currency_rate, currency_rate_mode, auto_sync_interval_minutes, price_guard_mode, auto_price_sync, min_balance_pause, \
             default_access_mode, default_user_groups, default_exclude_user_groups, \
             remark, is_enabled, sort_order, created_at, updated_at) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP) \
         RETURNING id",
    ))
    .bind(&source_code)
    .bind(&name)
    .bind(&base_url)
    .bind(&backup_urls_json)
    .bind(&enc_account_key)
    .bind(&key_masked)
    .bind(&enc_llm_key)
    .bind(&llm_key_masked)
    .bind(llm_key_verified)
    .bind(llm_token_id)
    .bind(&llm_token_kid)
    .bind(&llm_token_name)
    .bind(&llm_token_allowed_models)
    .bind(&llm_token_expires_at)
    .bind(currency_rate)
    .bind(&currency_rate_mode)
    .bind(auto_sync_interval)
    .bind(&price_guard_mode)
    .bind(auto_price_sync)
    .bind(min_balance_pause)
    .bind(default_access_mode)
    .bind(&default_user_groups_json)
    .bind(&default_exclude_user_groups_json)
    .bind(&remark)
    .bind(is_enabled)
    .bind(req.sort_order)
    .fetch_one(&state.db.pool)
    .await?;

    let mut row = load_source_by_id(&state, id).await?;
    if row.is_enabled == 1 && req.auto_sync {
        match sync_source_record(&state, &row).await {
            Ok(synced) => row = synced,
            Err(_) => {
                reconcile_source_from_cached_snapshot(&state, row.id).await;
                row = load_source_by_id(&state, id).await?;
            }
        }
    } else {
        reconcile_source_from_cached_snapshot(&state, row.id).await;
        row = load_source_by_id(&state, id).await?;
    }

    let counts = load_source_binding_counts(&state).await?;
    let sid = row.id;
    Ok(Json(json!({
        "source": build_source_view(&state, row, counts.get(&sid), active_mirror_id).await,
    })))
}

/// 当上游源开启「全源自动价格同步(`auto_price_sync = 1`)」时，将该源全部已上架绑定统一锁定为「价格同步(`sync`)」并开启活动排期同步。
async fn apply_price_sync_to_source_bindings(
    db: &crate::db::Database,
    source_id: i64,
) -> AppResult<i64> {
    let affected = sqlx::query(&db.format_query(
        "UPDATE tkeapi_model_source_bindings \
         SET markup_mode = ?, markup_value = 0.0, sync_discount_schedule = 1, \
             auto_raise_both_mode = ?, updated_at = CURRENT_TIMESTAMP \
         WHERE source_id = ? \
           AND (COALESCE(markup_mode, '') <> ? \
                OR ABS(COALESCE(markup_value, 0.0)) > 1e-9 \
                OR COALESCE(sync_discount_schedule, 0) <> 1 \
                OR COALESCE(auto_raise_both_mode, 0) <> ?)",
    ))
    .bind(MARKUP_SYNC)
    .bind(AUTO_RAISE_BOTH_INHERIT)
    .bind(source_id)
    .bind(MARKUP_SYNC)
    .bind(AUTO_RAISE_BOTH_INHERIT)
    .execute(&db.pool)
    .await?
    .rows_affected() as i64;
    Ok(affected)
}

/// 校验待请求的全部域名（主域名 + 全部备用域名）是否都属于该源已登记域名池（防止通过新增陌生备域绕过防泄漏门禁窃取已存明文密钥）。
fn all_origins_known(existing: &TkeapiModelSourceRow, origins: &[String]) -> bool {
    let known_keys: HashSet<String> = crate::relay::domain_pool::combine_base_urls(
        &existing.base_url,
        &existing.parsed_backup_base_urls(),
    )
    .iter()
    .map(|u| crate::relay::domain_pool::canonical_base_url_key(u))
    .collect();
    !origins.is_empty()
        && origins
            .iter()
            .all(|u| known_keys.contains(&crate::relay::domain_pool::canonical_base_url_key(u)))
}

/// 管理员：更新 TKEAPI 模型源绑定（未传新密钥时保留原密钥；新增陌生主/备站点须重填密钥防外泄；更换密钥自动同步专用调用密钥）
pub(crate) async fn update_source(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<UpdateSourceRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let mut existing = load_source_raw_by_id(&state, id).await?;
    // 保留原始密文快照，防止主密钥异常解密为空后保存其它字段时永久抹除库内原密文
    let raw_account_key = existing.account_api_key.clone();
    let raw_llm_key = existing.llm_api_key.clone();
    decrypt_source_row_secrets(&mut existing);

    let name = normalize_name(&req.name)?;
    let base_url = normalize_tkeapi_origin(&req.base_url)?;
    let existing_backups = existing.parsed_backup_base_urls();
    let known_origin_keys: HashSet<String> = crate::relay::domain_pool::combine_base_urls(
        &existing.base_url,
        &existing_backups,
    )
    .iter()
    .map(|u| crate::relay::domain_pool::canonical_base_url_key(u))
    .collect();
    let switched_to_unknown_origin =
        !known_origin_keys.contains(&crate::relay::domain_pool::canonical_base_url_key(&base_url));
    // 换到陌生主站且未传备用域名时，不沿用旧站备域避免跨站混池
    let backup_urls = match req.backup_base_urls.as_deref() {
        Some(raw) => normalize_tkeapi_backup_origins(&base_url, raw)?,
        None if switched_to_unknown_origin => Vec::new(),
        None => normalize_tkeapi_backup_origins(&base_url, &existing_backups)?,
    };
    let origins = validate_tkeapi_origins(Some(&headers), &base_url, &backup_urls).await?;
    let backup_urls_json = serde_json::to_string(&backup_urls).unwrap_or_else(|_| "[]".to_string());
    let remark = normalize_remark(&req.remark)?;
    let is_enabled = if req.is_enabled == 0 { 0_i64 } else { 1_i64 };
    let active_mirror = find_active_mirror_source(&state.db).await;
    let active_mirror_id = active_mirror.as_ref().map(|m| m.source_id);
    if existing.mirror_enabled == 1 && is_enabled == 0 {
        return Err(AppError::BadRequest(
            "该模型源正在运行「源站镜像」，请先关闭源站镜像后再停用".to_string(),
        ));
    }
    if is_enabled == 1 {
        reject_if_mirror_locks_other_source(&state.db, id).await?;
    }

    // 复用库内已存密钥时，要求主域名与全部备用域名均在既有域名池内；新增陌生主/备域名须重填密钥防泄漏
    let has_unknown_origin = !all_origins_known(&existing, &origins);

    let next_key_raw = req
        .account_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if has_unknown_origin && next_key_raw.is_none() {
        return Err(AppError::BadRequest(
            "修改站点地址或新增未登记的备用域名时，须重新填写对应站点的账户权限密钥".to_string(),
        ));
    }
    let account_key_changed = next_key_raw.is_some();
    let (api_key, key_masked, enc_account_key) = match next_key_raw {
        Some(raw) => {
            let clean = normalize_account_api_key(raw)?;
            let masked = mask_source_key(&clean);
            let enc = crate::auth::upstream_crypto::encrypt_secret(&clean)?;
            (clean, masked, enc)
        }
        None => (
            existing.account_api_key.clone(),
            existing.key_masked.clone(),
            crate::auth::upstream_crypto::encrypt_secret(&raw_account_key)?,
        ),
    };

    let next_llm_raw = req
        .llm_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let (
        enc_llm_key,
        llm_key_masked,
        llm_key_verified,
        llm_token_id,
        llm_token_kid,
        llm_token_name,
        llm_token_allowed_models,
        llm_token_expires_at,
    ) = if req.clear_llm_api_key {
        (
            String::new(),
            String::new(),
            0_i64,
            None,
            String::new(),
            String::new(),
            "[]".to_string(),
            None,
        )
    } else if let Some(raw_llm) = next_llm_raw {
        let clean_llm = normalize_llm_api_key(raw_llm)?;
        let vres = verify_remote_llm_api_key(&origins, &api_key, &clean_llm).await?;
        let tok = ensure_verified_same_account(&vres)?;
        (
            crate::auth::upstream_crypto::encrypt_secret(&clean_llm)?,
            mask_source_key(&clean_llm),
            1_i64,
            (tok.id > 0).then_some(tok.id),
            tok.kid.clone().unwrap_or_default().trim().to_string(),
            tok.name.clone(),
            serde_json::to_string(&tok.allowed_models).unwrap_or_else(|_| "[]".into()),
            parse_remote_token_expires_at(tok.expires_at.as_deref()),
        )
    } else if is_enabled == 1
        && (switched_to_unknown_origin
            || account_key_changed
            || (existing.llm_api_key.trim().is_empty()
                && !crate::auth::upstream_crypto::is_undecryptable_secret(&raw_llm_key)))
    {
        // 更换上游站点/账户权限密钥，或历史未绑定调用密钥时，自动向源站获取或创建「TKEAPI模型源」插件专用密钥
        let provisioned = provision_remote_model_source_token(&origins, &api_key, &name).await?;
        (
            crate::auth::upstream_crypto::encrypt_secret(&provisioned.plain_key)?,
            provisioned.key_masked,
            provisioned.verified,
            provisioned.token_id,
            provisioned.token_kid,
            provisioned.token_name,
            provisioned.allowed_models_json,
            provisioned.expires_at,
        )
    } else if switched_to_unknown_origin || account_key_changed {
        // 停用状态下换源或换密钥：清空旧调用密钥，待重新启用时自动签发，避免故障源阻塞停用保存
        (
            String::new(),
            String::new(),
            0_i64,
            None,
            String::new(),
            String::new(),
            "[]".to_string(),
            None,
        )
    } else {
        (
            crate::auth::upstream_crypto::encrypt_secret(&raw_llm_key)?,
            existing.llm_key_masked.clone(),
            existing.llm_key_verified,
            existing.llm_token_id,
            existing.llm_token_kid.clone(),
            existing.llm_token_name.clone(),
            existing.llm_token_allowed_models.clone(),
            existing.llm_token_expires_at.clone(),
        )
    };

    let currency_rate = sanitize_fx_rate(
        req.currency_rate.unwrap_or(existing.currency_rate),
        1.0,
    );
    let currency_rate_mode = match req.currency_rate_mode.as_deref() {
        Some(m) => normalize_currency_rate_mode(Some(m)),
        None => normalize_currency_rate_mode(Some(&existing.currency_rate_mode)),
    };
    let price_guard_mode = match req.price_guard_mode.as_deref() {
        Some(m) => normalize_price_guard_mode(Some(m)),
        None => normalize_price_guard_mode(Some(&existing.price_guard_mode)),
    };
    let prev_auto_price_sync = i64::from(existing.auto_price_sync == 1);
    let auto_price_sync = if existing.mirror_enabled == 1 {
        i64::from(
            normalize_mirror_pricing_mode(Some(&existing.mirror_pricing_mode)) == MARKUP_SYNC,
        )
    } else {
        match req.auto_price_sync {
            Some(v) => i64::from(v == 1),
            None => prev_auto_price_sync,
        }
    };
    let auto_sync_interval = if existing.mirror_enabled == 1 {
        clamp_mirror_sync_interval(
            req.auto_sync_interval_minutes
                .unwrap_or(existing.auto_sync_interval_minutes),
        )
    } else {
        resolve_effective_auto_sync_interval(
            req.auto_sync_interval_minutes
                .unwrap_or(existing.auto_sync_interval_minutes),
            auto_price_sync,
            &price_guard_mode,
        )
    };
    let min_balance_pause = if req.clear_min_balance_pause {
        None
    } else if req.min_balance_pause.is_some() {
        sanitize_min_balance_pause(req.min_balance_pause)
    } else {
        existing.min_balance_pause
    };
    let (default_access_mode, default_user_groups_json, default_exclude_user_groups_json) =
        if let Some(req_access_mode) = req.default_access_mode {
            let local_levels = load_local_user_levels(&state.db).await?;
            validate_and_normalize_source_access(
                req_access_mode,
                req.default_user_groups.as_deref().unwrap_or(&[]),
                req.default_exclude_user_groups.as_deref().unwrap_or(&[]),
                &local_levels,
            )?
        } else {
            (
                existing.default_access_mode,
                existing.default_user_groups.clone(),
                existing.default_exclude_user_groups.clone(),
            )
        };
    let default_access_changed = default_access_mode != existing.default_access_mode
        || default_user_groups_json != existing.default_user_groups
        || default_exclude_user_groups_json != existing.default_exclude_user_groups;

    // 若存量绑定尚未完成币种单价归一口径，先按旧汇率完成一次性归一化，避免本次同时改动汇率导致历史折扣按新汇率除偏
    ensure_source_billing_currency_migrated(&state, id).await;

    sqlx::query(&state.db.format_query(
        "UPDATE tkeapi_model_sources SET \
            name = ?, base_url = ?, backup_base_urls = ?, account_api_key = ?, key_masked = ?, \
            llm_api_key = ?, llm_key_masked = ?, llm_key_verified = ?, llm_token_id = ?, llm_token_kid = ?, \
            llm_token_name = ?, llm_token_allowed_models = ?, llm_token_expires_at = ?, \
            currency_rate = ?, currency_rate_mode = ?, auto_sync_interval_minutes = ?, price_guard_mode = ?, \
            auto_price_sync = ?, min_balance_pause = ?, default_access_mode = ?, default_user_groups = ?, \
            default_exclude_user_groups = ?, remark = ?, is_enabled = ?, sort_order = ?, \
            updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?",
    ))
    .bind(&name)
    .bind(&base_url)
    .bind(&backup_urls_json)
    .bind(&enc_account_key)
    .bind(&key_masked)
    .bind(&enc_llm_key)
    .bind(&llm_key_masked)
    .bind(llm_key_verified)
    .bind(llm_token_id)
    .bind(&llm_token_kid)
    .bind(&llm_token_name)
    .bind(&llm_token_allowed_models)
    .bind(&llm_token_expires_at)
    .bind(currency_rate)
    .bind(&currency_rate_mode)
    .bind(auto_sync_interval)
    .bind(&price_guard_mode)
    .bind(auto_price_sync)
    .bind(min_balance_pause)
    .bind(default_access_mode)
    .bind(&default_user_groups_json)
    .bind(&default_exclude_user_groups_json)
    .bind(&remark)
    .bind(is_enabled)
    .bind(req.sort_order)
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    // 换源或更换账户密钥时清空旧站远端余额、欠费熔断与模型快照，避免未同步或瞬时失败时继承旧账号状态
    if switched_to_unknown_origin || account_key_changed {
        sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_sources SET \
                remote_site_name = '', remote_user_id = '', remote_uid = '', remote_username = '', \
                remote_level_name = '', remote_level_discount = NULL, \
                remote_balance = NULL, remote_gift_balance = NULL, remote_credit_limit = NULL, \
                remote_available_funds = NULL, remote_cash_in_arrears = 0, remote_used_quota = NULL, \
                remote_currency = '', remote_currency_symbol = '', remote_currency_unit = '', \
                paused_by_balance = 0, model_count = 0, models_snapshot_json = '[]', \
                last_sync_status = '', last_sync_error = '', updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        ))
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }

    // 清除旧/新域名的内存冷却，使更新后的多域名列表立即以健康态生效
    let mut clear_urls = crate::relay::domain_pool::combine_base_urls(&existing.base_url, &existing_backups);
    clear_urls.extend(origins);
    crate::relay::domain_pool::clear_health(&clear_urls);

    let switched_bindings_to_sync = if auto_price_sync == 1 {
        apply_price_sync_to_source_bindings(&state.db, id).await?
    } else {
        0
    };

    let mut row = load_source_by_id(&state, id).await?;
    let mut mirror_job = None;
    if row.mirror_enabled == 1 {
        if req.auto_sync {
            if let Ok((j, _)) = trigger_mirror_sync(&state, row.id, "manual", false).await {
                mirror_job = Some(j);
            }
        } else {
            let _ = super::managed::sync_managed_channel_with_row(&state, &row).await;
        }
    } else if row.is_enabled == 1 && req.auto_sync {
        match sync_source_record(&state, &row).await {
            Ok(synced) => row = synced,
            Err(_) => {
                reconcile_source_from_cached_snapshot(&state, row.id).await;
                row = load_source_by_id(&state, id).await?;
            }
        }
    } else {
        reconcile_source_from_cached_snapshot(&state, row.id).await;
        row = load_source_by_id(&state, id).await?;
    }
    if default_access_changed || switched_bindings_to_sync > 0 {
        crate::api::plugins::notify_marketplace_data_changed(&state).await;
    }

    let counts = load_source_binding_counts(&state).await?;
    let sid = row.id;
    Ok(Json(json!({
        "source": build_source_view(&state, row, counts.get(&sid), active_mirror_id).await,
        "mirror_job": mirror_job,
    })))
}

/// 管理员：删除/解绑前预检影响范围（孤儿模型、多源兜底数、在途异步任务数与手动渠道引用）
pub(crate) async fn get_source_delete_preview(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let row = load_source_by_id(&state, id).await?;
    let preview = inspect_delete_impact(&state, &row).await?;
    Ok(Json(json!(preview)))
}

/// 管理员：安全删除 TKEAPI 模型源绑定（在途任务拦截保护、孤儿模型默认自动下架、受管渠道安全回收与缓存即时失效）
pub(crate) async fn delete_source(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Query(query): Query<DeleteSourceQuery>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let row = load_source_by_id(&state, id).await?;
    if row.mirror_enabled == 1 && is_mirror_job_running() {
        return Err(AppError::BadRequest(
            "当前有源站镜像后台任务正在执行，请等待任务完成后再解绑".to_string(),
        ));
    }
    let opts = DeleteSourceOptions {
        orphan_model_action: match query
            .orphan_model_action
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("keep") => "keep".to_string(),
            _ => "unlist".to_string(),
        },
        force_with_running_tasks: query.force_with_running_tasks == 1,
        revoke_remote_llm_token: query.revoke_remote_llm_token == 1,
    };
    let summary = cleanup_source_managed_resources(&state, &row, &opts).await?;
    Ok(Json(json!({
        "deleted": true,
        "summary": summary,
    })))
}

/// 管理员：立即同步单个模型源的账户余额、同账号密钥状态、运营模型定价与防亏对账
pub(crate) async fn sync_source(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    reject_if_mirror_locks_other_source(&state.db, id).await?;
    let row = load_source_by_id(&state, id).await?;
    if row.mirror_enabled == 1 {
        let (job, already_running) = trigger_mirror_sync(&state, row.id, "manual", false).await?;
        let counts = load_source_binding_counts(&state).await?;
        let sid = row.id;
        return Ok(Json(json!({
            "source": build_source_view(&state, row, counts.get(&sid), Some(sid)).await,
            "mirror_job": job,
            "already_running": already_running,
        })));
    }
    let updated = sync_source_record(&state, &row).await?;
    let counts = load_source_binding_counts(&state).await?;
    let sid = updated.id;
    Ok(Json(json!({
        "source": build_source_view(&state, updated, counts.get(&sid), None).await,
    })))
}

/// 管理员：批量同步全部已启用的模型源
pub(crate) async fn sync_all_sources(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let active_mirror = find_active_mirror_source(&state.db).await;
    let active_mirror_id = active_mirror.as_ref().map(|m| m.source_id);

    if let Some(ref mirror) = active_mirror {
        let (job, already_running) =
            trigger_mirror_sync(&state, mirror.source_id, "manual", false).await?;
        let all_sql = format!(
            "SELECT {SOURCE_SELECT_COLS} FROM tkeapi_model_sources ORDER BY sort_order DESC, id DESC"
        );
        let all_rows: Vec<TkeapiModelSourceRow> = sqlx::query_as(&state.db.format_query(&all_sql))
            .fetch_all(&state.db.pool)
            .await?;
        let counts = load_source_binding_counts(&state).await?;
        let mut sources: Vec<TkeapiModelSourceView> = Vec::with_capacity(all_rows.len());
        for mut r in all_rows {
            decrypt_source_row_secrets(&mut r);
            let sid = r.id;
            sources.push(build_source_view(&state, r, counts.get(&sid), active_mirror_id).await);
        }
        return Ok(Json(json!({
            "sources": sources,
            "active_mirror": active_mirror,
            "mirror_job": job,
            "already_running": already_running,
            "summary": {
                "total": 1_i64,
                "success": 1_i64,
                "partial": 0_i64,
                "failed": 0_i64,
            }
        })));
    }

    let enabled_sql = format!(
        "SELECT {SOURCE_SELECT_COLS} FROM tkeapi_model_sources WHERE is_enabled = 1 ORDER BY sort_order DESC, id DESC"
    );
    let rows: Vec<TkeapiModelSourceRow> = sqlx::query_as(&state.db.format_query(&enabled_sql))
        .fetch_all(&state.db.pool)
        .await?;

    let total = rows.len() as i64;
    let mut success_count: i64 = 0;
    let mut partial_count: i64 = 0;
    let mut failed_count: i64 = 0;

    for mut row in rows {
        decrypt_source_row_secrets(&mut row);
        match sync_source_record(&state, &row).await {
            Ok(updated) => match updated.last_sync_status.as_str() {
                "ok" => success_count += 1,
                "partial" => partial_count += 1,
                _ => failed_count += 1,
            },
            Err(_) => failed_count += 1,
        }
    }

    let all_sql = format!(
        "SELECT {SOURCE_SELECT_COLS} FROM tkeapi_model_sources ORDER BY sort_order DESC, id DESC"
    );
    let all_rows: Vec<TkeapiModelSourceRow> = sqlx::query_as(&state.db.format_query(&all_sql))
        .fetch_all(&state.db.pool)
        .await?;
    let counts = load_source_binding_counts(&state).await?;
    let mut sources: Vec<TkeapiModelSourceView> = Vec::with_capacity(all_rows.len());
    for mut r in all_rows {
        decrypt_source_row_secrets(&mut r);
        let sid = r.id;
        sources.push(build_source_view(&state, r, counts.get(&sid), None).await);
    }

    Ok(Json(json!({
        "sources": sources,
        "summary": {
            "total": total,
            "success": success_count,
            "partial": partial_count,
            "failed": failed_count,
        }
    })))
}

/// 管理员：获取指定模型源的运营模型、定价明细与本站专卖上架绑定（支持 `?refresh=1` 触发实时拉取）
pub(crate) async fn get_source_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Query(query): Query<SourceModelsQuery>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let active_mirror = find_active_mirror_source(&state.db).await;
    let active_mirror_id = active_mirror.as_ref().map(|m| m.source_id);
    let mut row = load_source_by_id(&state, id).await?;
    let mut triggered_mirror_job = None;
    if query.refresh == 1 {
        require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
        reject_if_mirror_locks_other_source(&state.db, id).await?;
        if row.mirror_enabled == 1 {
            let (job, _) = trigger_mirror_sync(&state, row.id, "manual", false).await?;
            triggered_mirror_job = Some(job);
        } else {
            row = sync_source_record(&state, &row).await?;
        }
    } else {
        ensure_source_billing_currency_migrated(&state, row.id).await;
    }
    let _ = ensure_source_code(&state, &mut row).await;
    let models: Vec<Value> = serde_json::from_str(&row.models_snapshot_json).unwrap_or_default();
    let total = models.len() as i64;
    let fx_ctx = resolve_source_currency_context(&state, &row).await;
    let source_guard_mode = normalize_price_guard_mode(Some(&row.price_guard_mode));
    let user_levels = load_local_user_levels(&state.db).await?;
    let bindings = load_bindings_for_source(
        &state,
        &row,
        &source_guard_mode,
        fx_ctx.effective_currency_rate,
        &models,
        &user_levels,
    )
    .await?;
    let local_classifications = load_local_classifications(&state.db).await?;
    let counts = load_source_binding_counts(&state).await?;
    let active_mirror_job = if triggered_mirror_job.is_some() {
        triggered_mirror_job
    } else {
        load_active_mirror_job_global(&state.db).await
    };
    let sid = row.id;
    Ok(Json(json!({
        "source": TkeapiModelSourceView::from_row_with_fx(row, counts.get(&sid), Some(&fx_ctx))
            .with_active_mirror(active_mirror_id),
        "active_mirror": active_mirror,
        "active_mirror_job": active_mirror_job,
        "models": models,
        "bindings": bindings,
        "local_classifications": local_classifications,
        "user_levels": user_levels,
        "total": total,
    })))
}

/// 管理员：针对指定模型源中的单个模型实时向上游拉取最新计费、折扣与可用状态并执行单模型防亏对账
pub(crate) async fn refresh_single_source_model(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<RefreshSingleModelRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    reject_if_mirror_locks_other_source(&state.db, id).await?;
    let target_mid = req.remote_mid.as_deref().map(str::trim).unwrap_or("");
    let target_model_id = req.remote_model_id.as_deref().map(str::trim).unwrap_or("");
    if target_mid.is_empty() && target_model_id.is_empty() {
        return Err(AppError::BadRequest(
            "请提供要刷新的上游模型 MID 或模型 ID".to_string(),
        ));
    }

    let mut row = load_source_by_id(&state, id).await?;
    if row.account_api_key.trim().is_empty() {
        return Err(AppError::BadRequest("该模型源尚未配置账户权限密钥".to_string()));
    }
    let _ = ensure_source_code(&state, &mut row).await;
    let origin = normalize_tkeapi_origin(&row.base_url)?;
    let backups = normalize_tkeapi_backup_origins(&origin, &row.parsed_backup_base_urls())?;
    let origins = validate_tkeapi_origins(None, &origin, &backups).await?;

    let fetched = fetch_remote_single_model(
        &origins,
        &row.account_api_key,
        target_mid,
        target_model_id,
    )
    .await
    .map_err(AppError::BadRequest)?;

    let effective_mid = fetched
        .as_ref()
        .and_then(|m| m.get("mid").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(target_mid)
        .to_string();
    let effective_model_id = fetched
        .as_ref()
        .and_then(|m| m.get("model_id").and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(target_model_id)
        .to_string();

    let mut models: Vec<Value> = serde_json::from_str(&row.models_snapshot_json).unwrap_or_default();
    let existing_idx = models.iter().position(|m| {
        if !effective_mid.is_empty() {
            m.get("mid")
                .and_then(Value::as_str)
                .map(str::trim)
                .is_some_and(|mid| mid.eq_ignore_ascii_case(&effective_mid))
        } else {
            m.get("model_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .is_some_and(|mid_id| mid_id.eq_ignore_ascii_case(&effective_model_id))
        }
    });

    match fetched {
        Some(ref fresh_model) => {
            if let Some(pos) = existing_idx {
                models[pos] = fresh_model.clone();
            } else {
                models.push(fresh_model.clone());
            }
        }
        None => {
            if let Some(pos) = existing_idx {
                models.remove(pos);
            }
        }
    }

    let model_count = models.len() as i64;
    let snapshot_json = serde_json::to_string(&models).unwrap_or_else(|_| "[]".to_string());
    let synced_level_discount = fetched
        .as_ref()
        .and_then(|m| m.pointer("/discounts/user_level_discount"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && *v > 0.0);

    sqlx::query(&state.db.format_query(
        "UPDATE tkeapi_model_sources SET \
            model_count = ?, models_snapshot_json = ?, \
            remote_level_discount = COALESCE(?, remote_level_discount), \
            last_synced_at = COALESCE(last_synced_at, CURRENT_TIMESTAMP), \
            updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?",
    ))
    .bind(model_count)
    .bind(&snapshot_json)
    .bind(synced_level_discount)
    .bind(row.id)
    .execute(&state.db.pool)
    .await?;

    if let Err(e) = reconcile_single_binding_after_sync(
        &state,
        row.id,
        &models,
        &effective_mid,
        &effective_model_id,
    )
    .await
    {
        tracing::warn!(
            "[TkeapiModelSource] 单模型刷新后对账绑定失败(source_id={}, mid={}): {}",
            row.id,
            effective_mid,
            e
        );
    }

    row = load_source_by_id(&state, id).await?;
    let fx_ctx = resolve_source_currency_context(&state, &row).await;
    let source_guard_mode = normalize_price_guard_mode(Some(&row.price_guard_mode));
    let user_levels = load_local_user_levels(&state.db).await?;
    let bindings = load_bindings_for_source(
        &state,
        &row,
        &source_guard_mode,
        fx_ctx.effective_currency_rate,
        &models,
        &user_levels,
    )
    .await?;
    let counts = load_source_binding_counts(&state).await?;
    let active_mirror_id = find_active_mirror_source(&state.db)
        .await
        .map(|m| m.source_id);
    let sid = row.id;

    Ok(Json(json!({
        "ok": true,
        "found": fetched.is_some(),
        "model": fetched,
        "removed_mid": if fetched.is_none() { effective_mid } else { String::new() },
        "removed_model_id": if fetched.is_none() { effective_model_id } else { String::new() },
        "source": TkeapiModelSourceView::from_row_with_fx(row, counts.get(&sid), Some(&fx_ctx))
            .with_active_mirror(active_mirror_id),
        "bindings": bindings,
    })))
}

/// 管理员：获取本站计费规则、转发规则、模型列表与币种，供上架弹窗智能匹配
pub(crate) async fn get_local_options(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let payload = load_local_publish_options(&state).await?;
    Ok(Json(payload))
}

/// 管理员：一键在上游同账号下创建专用大模型调用密钥（`sk-...`）
pub(crate) async fn generate_llm_key(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: HeaderMap,
    Json(req): Json<GenerateLlmKeyRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let origin = normalize_tkeapi_origin(&req.base_url)?;
    let existing_opt = if let Some(sid) = req.source_id {
        Some(load_source_by_id(&state, sid).await?)
    } else {
        None
    };
    let raw_backups = match req.backup_base_urls.as_deref() {
        Some(list) => list.to_vec(),
        None => existing_opt
            .as_ref()
            .map(TkeapiModelSourceRow::parsed_backup_base_urls)
            .unwrap_or_default(),
    };
    let backups = normalize_tkeapi_backup_origins(&origin, &raw_backups)?;
    let origins = validate_tkeapi_origins(Some(&headers), &origin, &backups).await?;
    let api_key = match req
        .account_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => normalize_account_api_key(raw)?,
        None => {
            let Some(ref existing) = existing_opt else {
                return Err(AppError::BadRequest("请先填写账户权限密钥".to_string()));
            };
            if !all_origins_known(existing, &origins) {
                return Err(AppError::BadRequest(
                    "上游站点地址或备用域名已变更，请重新填写对应站点的账户权限密钥".to_string(),
                ));
            }
            normalize_account_api_key(&existing.account_api_key)?
        }
    };

    let (plain_key, token_info) = ensure_remote_model_source_token(
        &origins,
        &api_key,
        req.token_name.as_deref().unwrap_or(""),
    )
    .await?;
    // 生成后再走一次同账号强校验，确认上游站点支持 verify 契约
    let verify_res = verify_remote_llm_api_key(&origins, &api_key, &plain_key).await?;
    ensure_verified_same_account(&verify_res)?;

    Ok(Json(json!({
        "ok": true,
        "api_key": plain_key,
        "key_masked": token_info.key_masked,
        "token": verify_res.token.unwrap_or(token_info),
    })))
}

/// 管理员：单品或批量上架上游模型到本站售卖
pub(crate) async fn publish_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<PublishModelsRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    reject_if_mirror_locks_other_source(&state.db, id).await?;
    let row = load_source_by_id(&state, id).await?;
    if row.mirror_enabled == 1 {
        return Err(AppError::BadRequest(
            "当前模型源处于「源站镜像」模式，模型上架状态由源站全自动同步；如需恢复单个已屏蔽模型请点击「取消屏蔽」".to_string(),
        ));
    }
    let result = publish_source_models(&state, id, req).await?;
    Ok(Json(result))
}

/// 管理员：将上游模型快照复制为本站独立运营模型和/或独立计费规则（不建立模型源绑定）
pub(crate) async fn copy_model_to_local(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<CopyModelToLocalRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let result = copy_source_model_to_local(&state, id, req).await?;
    Ok(Json(result))
}

/// 管理员：取消售卖（摘除受管渠道路由，可选下架孤立本站模型）
pub(crate) async fn unpublish_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<UnpublishModelsRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    reject_if_mirror_locks_other_source(&state.db, id).await?;
    let row = load_source_by_id(&state, id).await?;
    if row.mirror_enabled == 1 {
        return Err(AppError::BadRequest(
            "当前模型源处于「源站镜像」模式，不支持手动移除；如需下架个别模型请使用「镜像屏蔽」功能".to_string(),
        ));
    }
    let result = unpublish_source_models(&state, id, req).await?;
    Ok(Json(result))
}

/// 管理员：软上下架已绑定模型（保留本站模型与折扣/计费规则，仅启停路由与本站售卖状态）
pub(crate) async fn set_bindings_status(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<SetBindingsStatusRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    reject_if_mirror_locks_other_source(&state.db, id).await?;
    let row = load_source_by_id(&state, id).await?;
    if row.mirror_enabled == 1 {
        return Err(AppError::BadRequest(
            "当前模型源处于「源站镜像」模式，模型上下架状态由源站全自动同步；如需隐藏个别模型请使用「镜像屏蔽」功能".to_string(),
        ));
    }
    let result = set_bindings_active_status(&state, id, req).await?;
    Ok(Json(result))
}

/// 管理员：预览开启/切换/关闭「源站镜像」的影响范围与备份快照摘要
pub(crate) async fn get_source_mirror_preview(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let preview = preview_mirror(&state, id).await?;
    Ok(Json(json!(preview)))
}

/// 管理员：查询源站镜像配置、异步任务实时进度与最近同步记录
pub(crate) async fn get_source_mirror_status(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let payload = get_mirror_status(&state, id).await?;
    Ok(Json(payload))
}

/// 管理员：开启或切换至「源站镜像」模式（立即返回异步任务 ID，后台分批清场与全量同步）
pub(crate) async fn enable_source_mirror(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    body: Option<Json<EnableMirrorRequest>>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let req = body.map(|Json(r)| r).unwrap_or_default();
    let payload = enable_mirror(&state, id, req).await?;
    Ok(Json(payload))
}

/// 管理员：关闭「源站镜像」模式（可选保留现状转普通选品，或异步一键还原开启镜像前快照）
pub(crate) async fn disable_source_mirror(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    body: Option<Json<DisableMirrorRequest>>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let req = body.map(|Json(r)| r).unwrap_or_default();
    let payload = disable_mirror(&state, id, req).await?;
    Ok(Json(payload))
}

/// 管理员：更新运行中「源站镜像」的默认定价模式、元数据同步与巡检周期
pub(crate) async fn update_source_mirror_config(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateMirrorConfigRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let payload = update_mirror_config(&state, id, req).await?;
    Ok(Json(payload))
}

/// 管理员：手动触发一次异步「源站镜像」同步（支持在触发空列表/骤降防误杀保护后显式强制覆盖）
pub(crate) async fn trigger_source_mirror_sync(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    body: Option<Json<TriggerMirrorSyncRequest>>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let req = body.map(|Json(r)| r).unwrap_or_default();
    let (job, already_running) =
        trigger_mirror_sync(&state, id, "manual", req.force_allow_empty).await?;
    Ok(Json(json!({
        "ok": true,
        "already_running": already_running,
        "job": job,
    })))
}

/// 管理员：源站镜像模式下屏蔽或取消屏蔽单个/批量模型（屏蔽后保持下架，巡检不再自动上架）
pub(crate) async fn set_source_mirror_excluded_models(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<SetMirrorExcludedRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let payload = set_mirror_excluded_models(&state, id, req).await?;
    Ok(Json(payload))
}

/// 管理员：批量设置已上架模型的「自动提底价和销售价」覆写模式（0=跟随上游源，1=单独开启，2=单独关闭）
pub(crate) async fn set_bindings_auto_raise(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<SetBindingsAutoRaiseRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let result = set_bindings_auto_raise_mode(&state, id, req).await?;
    Ok(Json(result))
}

/// 管理员：批量设置已上架模型的访问用户组范围（0=跟随上游源，1=仅允许指定用户组，2=排除指定用户组，3=全员可用）
pub(crate) async fn set_bindings_user_groups(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<SetBindingsUserGroupsRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let result = apply_bindings_user_groups(&state, id, req).await?;
    Ok(Json(result))
}

/// 管理员：快捷调整已上架模型的本站折扣、限价或绑定的本站计费规则
pub(crate) async fn update_bindings_pricing(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateBindingsPricingRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let result = super::publish::update_bindings_pricing(&state, id, req).await?;
    Ok(Json(result))
}

/// 管理员：实时同步上游插件专用调用密钥的额度、周期已用与状态（仅具备写权限时持久化快照）
pub(crate) async fn get_source_llm_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<RemoteLlmTokenDetail>> {
    require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let can_edit = require_plugin_admin_edit(&state, &claims, PLUGIN_NAME)
        .await
        .is_ok();
    let detail = get_remote_llm_token_detail(&state, id, can_edit).await?;
    Ok(Json(detail))
}

/// 管理员：编辑上游插件专用调用密钥的额度、限频、有效期、IP 白名单与启停状态
pub(crate) async fn update_source_llm_token(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateRemoteLlmTokenRequest>,
) -> AppResult<Json<RemoteLlmTokenDetail>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let detail = update_remote_llm_token(&state, id, req).await?;
    Ok(Json(detail))
}

/// 管理员：清零上游插件专用调用密钥的已用额度与调用次数
pub(crate) async fn reset_source_llm_token_usage(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    body: Option<Json<ResetRemoteLlmTokenUsageRequest>>,
) -> AppResult<Json<RemoteLlmTokenDetail>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let req = body.map(|Json(r)| r).unwrap_or_default();
    let detail = reset_remote_llm_token_usage(&state, id, req).await?;
    Ok(Json(detail))
}

/// 管理员：重置上游插件专用调用密钥（原地轮换作废旧密钥并自动同步至受管渠道）
pub(crate) async fn reset_source_llm_token_key(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
) -> AppResult<Json<RemoteLlmTokenDetail>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let detail = reset_remote_llm_token_key(&state, id).await?;
    Ok(Json(detail))
}

/// 管理员：实时拉取指定模型源（或单模型）在上游站点的调价/折扣变动历史
pub(crate) async fn get_source_price_history(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    Path(id): Path<i64>,
    Query(query): Query<SourcePriceHistoryQuery>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_view(&state, &claims, PLUGIN_NAME).await?;
    let row = load_source_by_id(&state, id).await?;
    if row.account_api_key.trim().is_empty() {
        return Err(AppError::BadRequest("该模型源尚未配置账户权限密钥".to_string()));
    }
    let origin = normalize_tkeapi_origin(&row.base_url)?;
    let backups = normalize_tkeapi_backup_origins(&origin, &row.parsed_backup_base_urls())?;
    let origins = validate_tkeapi_origins(None, &origin, &backups).await?;
    let payload = fetch_remote_price_history(&origins, &row.account_api_key, &query).await?;
    Ok(Json(payload))
}

/// 管理员：保存前/编辑时测试上游 TKEAPI 系统高级接口连接（支持多域名并发逐一探测与同账号一致性核验）
pub(crate) async fn test_connection(
    State(state): State<Arc<AppState>>,
    Extension(claims): Extension<auth::Claims>,
    headers: HeaderMap,
    Json(req): Json<TestConnectionRequest>,
) -> AppResult<Json<Value>> {
    require_plugin_admin_edit(&state, &claims, PLUGIN_NAME).await?;
    let origin = normalize_tkeapi_origin(&req.base_url)?;

    let existing_opt = if let Some(sid) = req.source_id {
        Some(load_source_by_id(&state, sid).await?)
    } else {
        None
    };

    let raw_backups = match req.backup_base_urls.as_deref() {
        Some(list) => list.to_vec(),
        None => existing_opt
            .as_ref()
            .map(TkeapiModelSourceRow::parsed_backup_base_urls)
            .unwrap_or_default(),
    };
    let backup_urls = normalize_tkeapi_backup_origins(&origin, &raw_backups)?;
    let origins = validate_tkeapi_origins(Some(&headers), &origin, &backup_urls).await?;

    let is_known_existing_origin = existing_opt
        .as_ref()
        .is_some_and(|e| all_origins_known(e, &origins));

    let api_key = match req
        .account_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => normalize_account_api_key(raw)?,
        None => {
            let Some(ref existing) = existing_opt else {
                return Err(AppError::BadRequest("请填写账户权限密钥".to_string()));
            };
            if !is_known_existing_origin {
                return Err(AppError::BadRequest(
                    "上游站点地址或备用域名已变更，请重新填写账户权限密钥".to_string(),
                ));
            }
            normalize_account_api_key(&existing.account_api_key)?
        }
    };

    let llm_key_opt: Option<String> = match req
        .llm_api_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(normalize_llm_api_key(raw)?),
        None => existing_opt
            .as_ref()
            .filter(|e| is_known_existing_origin && !e.llm_api_key.trim().is_empty())
            .map(|e| e.llm_api_key.clone()),
    };

    // 按域名逐一串行探测（主域名 + 全部备用域名），避免低余额/穿仓账户 2×N 并发撞上游 max_inflight = 1 触发 429 误报；
    // 若 /account 已明确返回鉴权失败/限流等错误（非 404/405 Unsupported），直接短路跳过 /models，避免单次测试双倍消耗上游失败锁定计数。
    let single_domain = origins.len() == 1;
    let mut probe_results = Vec::with_capacity(origins.len());
    for (idx, domain) in origins.iter().enumerate() {
        let t0 = Instant::now();
        let acct_res = fetch_remote_account_single(domain, &api_key).await;
        let models_res = match &acct_res {
            RemoteAccountFetch::Err(err) => Err(err.clone()),
            _ => fetch_remote_models_single(domain, &api_key).await,
        };
        let ms = t0.elapsed().as_millis() as i64;
        probe_results.push((idx == 0, domain.clone(), ms, acct_res, models_res));
    }

    let Some(winner_idx) = probe_results
        .iter()
        .position(|(_, _, _, _, models_res)| models_res.is_ok())
    else {
        let first_err = probe_results
            .into_iter()
            .find_map(|(_, d, _, _, m)| {
                m.err()
                    .map(|e| if single_domain { e } else { format!("{d}: {e}") })
            })
            .unwrap_or_else(|| "上游站点连接失败".to_string());
        return Err(AppError::BadRequest(first_err));
    };

    let ref_uid: Option<String> = probe_results[winner_idx]
        .3
        .as_ref_uid();

    let mut account_mismatch_domains: Vec<String> = Vec::new();
    let mut failed_domains_count = 0usize;
    let domain_results: Vec<Value> = probe_results
        .iter()
        .map(|(is_primary, domain, ms, acct_res, models_res)| {
            let domain_uid = acct_res.as_ref_uid();
            let account_match = match (&ref_uid, &domain_uid) {
                (Some(r), Some(d)) => r == d,
                _ => true,
            };
            if !account_match {
                account_mismatch_domains.push(domain.clone());
            }
            match models_res {
                Ok(models) => json!({
                    "origin": domain,
                    "is_primary": is_primary,
                    "ok": true,
                    "latency_ms": ms,
                    "model_count": models.len() as i64,
                    "account_uid": domain_uid.unwrap_or_default(),
                    "account_match": account_match,
                    "error": "",
                }),
                Err(err) => {
                    failed_domains_count += 1;
                    json!({
                        "origin": domain,
                        "is_primary": is_primary,
                        "ok": false,
                        "latency_ms": ms,
                        "model_count": 0_i64,
                        "account_uid": domain_uid.unwrap_or_default(),
                        "account_match": account_match,
                        "error": err,
                    })
                }
            }
        })
        .collect();

    let winner_origin = probe_results[winner_idx].1.clone();
    let latency_ms = probe_results[winner_idx].2;
    let model_count = probe_results[winner_idx]
        .4
        .as_ref()
        .map(|m| m.len() as i64)
        .unwrap_or(0);

    let llm_res = match llm_key_opt.as_deref() {
        Some(lk) if !lk.is_empty() => {
            Some(verify_remote_llm_api_key(&[winner_origin.clone()], &api_key, lk).await)
        }
        _ => None,
    };

    let acct_res = &probe_results[winner_idx].3;
    let detected_remote_currency = match acct_res {
        RemoteAccountFetch::Ok(info) => info.currency.clone(),
        _ => String::new(),
    };
    let currency_fx = resolve_currency_context_for_pair(
        &state,
        &detected_remote_currency,
        CURRENCY_MODE_AUTO,
        1.0,
    )
    .await;

    let (account_supported, mut account_warning, acct_json) = match acct_res {
        RemoteAccountFetch::Ok(info) => (
            true,
            String::new(),
            json!({
                "site_name": info.site_name,
                "user_id": info.user_id,
                "uid": info.uid,
                "username": info.username,
                "level_name": info.level_name,
                "level_discount": info.level_discount,
                "balance": info.balance,
                "gift_balance": info.gift_balance,
                "credit_limit": info.credit_limit,
                "available_funds": info.available_funds,
                "cash_in_arrears": info.cash_in_arrears == 1,
                "used_quota": info.used_quota,
                "currency": info.currency,
                "currency_symbol": info.currency_symbol,
                "currency_unit": info.currency_unit,
            }),
        ),
        RemoteAccountFetch::Unsupported => (
            false,
            "连接成功，但上游站点暂未升级 /api/open/v1/account 接口（可正常同步运营模型与价格）"
                .to_string(),
            Value::Null,
        ),
        RemoteAccountFetch::Err(e) => (
            false,
            format!("模型接口连接成功，但账户接口返回异常：{e}"),
            Value::Null,
        ),
    };

    if !account_mismatch_domains.is_empty() {
        let mismatch_msg = format!(
            "警告：域名 {} 返回的上游账号与当前可用域名 {} 不一致，请核对是否指向同一上游站点",
            account_mismatch_domains.join("、"),
            winner_origin
        );
        if account_warning.is_empty() {
            account_warning = mismatch_msg;
        } else {
            account_warning = format!("{account_warning}；{mismatch_msg}");
        }
    } else if failed_domains_count > 0 && origins.len() > 1 {
        let partial_msg = format!(
            "多域名探测中有 {failed_domains_count}/{} 个域名当前不可达，已自动通过可用域名 {} 完成验证",
            origins.len(),
            winner_origin
        );
        if account_warning.is_empty() {
            account_warning = partial_msg;
        } else {
            account_warning = format!("{account_warning}；{partial_msg}");
        }
    }

    let llm_verification = match llm_res {
        Some(Ok(v)) => serde_json::to_value(v).unwrap_or(Value::Null),
        Some(Err(e)) => json!({
            "supported": false,
            "exists": false,
            "same_account": false,
            "usable": false,
            "reason": e.to_string(),
            "token": Value::Null,
        }),
        None => Value::Null,
    };

    Ok(Json(json!({
        "ok": true,
        "origin": winner_origin,
        "latency_ms": latency_ms,
        "model_count": model_count,
        "account_supported": account_supported,
        "warning": account_warning,
        "account": acct_json,
        "currency_fx": currency_fx,
        "llm_verification": llm_verification,
        "domain_results": domain_results,
    })))
}
