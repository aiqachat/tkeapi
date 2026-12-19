/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

use crate::error::AppError;
use crate::models::{
    ChannelCategory, ChannelCategoryRequest, ChannelConfig, ChannelConfigListResponse,
    ChannelConfigSafe, ChannelConfigSyncLog, ChannelConfigSyncLogDto, CreateChannelConfigRequest,
    UpdateChannelConfigRequest,
};
use crate::services::upstream_rate_sync::{
    applied_channel_rate, is_display_sync_mode, is_sync_due, newapi_pricing_url,
    newapi_user_groups_url, parse_newapi_groups, sanitize_sync_mode, UpstreamGroupRatio,
    SYSTEM_NEWAPI,
};
use crate::time_system::DbTs;
use crate::AppState;
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Utc;
use rand::Rng;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;

fn sanitize_upstream_system(raw: &str) -> Result<String, AppError> {
    let value = raw.trim();
    if !crate::services::upstream_rate_sync::is_known_upstream_system(value) {
        return Err(AppError::BadRequest("不支持的上游系统".into()));
    }
    Ok(value.to_string())
}

fn sanitize_sync_interval(minutes: i64) -> i64 {
    minutes.clamp(0, 10_080)
}

fn sanitize_rate_add(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn sanitize_upstream_group(raw: &str) -> String {
    raw.trim().to_string()
}

fn sanitize_currency(raw: &str) -> String {
    raw.trim().to_string()
}

fn sanitize_rate(value: f64) -> f64 {
    if value.is_finite() && value >= 0.0 {
        (value * 10000.0).round() / 10000.0
    } else {
        1.0
    }
}

fn sanitize_optional_rate(value: Option<f64>) -> Option<f64> {
    value
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map(|v| (v * 10000.0).round() / 10000.0)
}

fn sanitize_currency_rate(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    }
}

fn sanitize_category_ids(
    category_ids: Option<Vec<i64>>,
    category_id: Option<i64>,
) -> (Option<i64>, String) {
    let mut ids: Vec<i64> = match category_ids {
        Some(list) => list.into_iter().filter(|&id| id > 0).collect(),
        None => match category_id {
            Some(id) if id > 0 => vec![id],
            _ => Vec::new(),
        },
    };
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(*id));
    let primary_id = ids.first().copied();
    let json_str = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".to_string());
    (primary_id, json_str)
}

fn resolve_api_key(submitted: Option<&str>, stored: &str) -> String {
    match submitted {
        Some(key) if !key.trim().is_empty() && !key.contains("******") => key.trim().to_string(),
        _ => stored.to_string(),
    }
}

fn strip_bearer_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    if trimmed.len() >= 7 && trimmed[..7].eq_ignore_ascii_case("bearer ") {
        trimmed[7..].trim()
    } else {
        trimmed
    }
}

fn is_newapi_auth_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("unauthorized")
        || lower.contains("invalid access token")
        || lower.contains("access token")
        || lower.contains("未登录")
        || lower.contains("无权访问")
}

async fn fetch_newapi_groups(
    http: &reqwest::Client,
    base_url: &str,
    upstream_user_id: &str,
    upstream_access_token: &str,
) -> Result<Vec<UpstreamGroupRatio>, AppError> {
    let user_id = upstream_user_id.trim();
    let access_token = strip_bearer_prefix(upstream_access_token);
    let use_user_groups = !access_token.is_empty();
    if use_user_groups && user_id.is_empty() {
        return Err(AppError::BadRequest(
            "使用系统访问令牌拉取私有分组时，请同时填写上游用户 ID (New-Api-User)".into(),
        ));
    }
    if !user_id.is_empty() && !use_user_groups {
        return Err(AppError::BadRequest(
            "已填写上游用户 ID，请同时填写系统访问令牌以拉取账号私有分组".into(),
        ));
    }
    if use_user_groups && access_token.starts_with("sk-") {
        return Err(AppError::BadRequest(
            "系统访问令牌不能填写 sk- 模型密钥，请填写 NewAPI「个人设置 → 安全设置 → 系统访问令牌」，或清空「上游用户 ID」与「系统访问令牌」以拉取公开分组倍率".into(),
        ));
    }
    // 注意：NewAPI 的 /api/pricing 挂载了 TryUserAuth 中间件，若误传 sk- 模型转发密钥会直接报
    // "Unauthorized, invalid access token."；未配置系统访问令牌时必须匿名请求 /api/pricing。
    let url = if use_user_groups {
        newapi_user_groups_url(base_url).map_err(AppError::BadRequest)?
    } else {
        newapi_pricing_url(base_url).map_err(AppError::BadRequest)?
    };
    let mut req = http.get(&url).header("Accept", "application/json");
    if use_user_groups {
        req = req
            .header("Authorization", format!("Bearer {access_token}"))
            .header("New-Api-User", user_id);
    }
    let resp = crate::services::http_client::with_timeout(req, Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| AppError::UpstreamError(format!("拉取上游分组倍率失败: {e}")))?;
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let detail = crate::relay::proxy::sanitize_error_message(&body);
        if status.as_u16() == 401 || status.as_u16() == 403 || is_newapi_auth_error(&detail) {
            let hint = if use_user_groups {
                "上游认证失败：系统访问令牌无效或与上游用户 ID 不匹配，请核对 NewAPI「个人设置 → 安全设置 → 系统访问令牌」与用户 ID，或清空两项以拉取公开分组倍率"
            } else {
                "上游定价接口需要认证，请填写「上游用户 ID」与「系统访问令牌」后重试"
            };
            return Err(AppError::UpstreamError(hint.into()));
        }
        let api_name = if use_user_groups {
            "上游分组接口"
        } else {
            "上游定价接口"
        };
        let msg = if status.as_u16() == 404 && !use_user_groups {
            if detail.is_empty() {
                "上游公开定价接口 (/api/pricing) 返回 HTTP 404，请确认端点地址正确，或填写「上游用户 ID」与「系统访问令牌」后拉取账号专属分组".to_string()
            } else {
                format!(
                    "上游公开定价接口 (/api/pricing) 返回 HTTP 404（{detail}），请确认端点地址正确，或填写「上游用户 ID」与「系统访问令牌」后拉取账号专属分组"
                )
            }
        } else if detail.is_empty() {
            format!("{api_name} HTTP {}", status.as_u16())
        } else {
            format!("{api_name} HTTP {}: {detail}", status.as_u16())
        };
        return Err(AppError::UpstreamError(msg));
    }
    parse_newapi_groups(&body).map_err(|msg| {
        if is_newapi_auth_error(&msg) {
            let hint = if use_user_groups {
                "上游认证失败：系统访问令牌无效或与上游用户 ID 不匹配，请核对 NewAPI「个人设置 → 安全设置 → 系统访问令牌」与用户 ID，或清空两项以拉取公开分组倍率"
            } else {
                "上游定价接口需要认证，请填写「上游用户 ID」与「系统访问令牌」后重试"
            };
            AppError::UpstreamError(hint.into())
        } else {
            AppError::UpstreamError(msg)
        }
    })
}

async fn fetch_newapi_groups_failover(
    http: &reqwest::Client,
    base_url: &str,
    backup_base_urls: &[String],
    upstream_user_id: &str,
    upstream_access_token: &str,
) -> Result<Vec<UpstreamGroupRatio>, AppError> {
    if backup_base_urls.is_empty() {
        return fetch_newapi_groups(http, base_url, upstream_user_id, upstream_access_token).await;
    }
    let candidates = crate::relay::domain_pool::ordered_base_urls(base_url, backup_base_urls);
    let mut last_err: Option<AppError> = None;
    for (idx, candidate) in candidates.iter().enumerate() {
        match fetch_newapi_groups(http, candidate, upstream_user_id, upstream_access_token).await {
            Ok(groups) => {
                crate::relay::domain_pool::record_success(candidate);
                return Ok(groups);
            }
            Err(e) => {
                // 仅对上游异常切域重试；参数校验错误或 401/403 认证失败直接返回
                let msg = e.message();
                let is_retryable =
                    matches!(e, AppError::UpstreamError(_)) && !is_newapi_auth_error(&msg);
                if is_retryable {
                    let has_next = idx + 1 < candidates.len();
                    crate::relay::domain_pool::record_failure(
                        candidate,
                        base_url,
                        has_next.then_some((idx + 2, candidates.len())),
                        &msg,
                    );
                    if has_next {
                        last_err = Some(e);
                        continue;
                    }
                }
                return Err(e);
            }
        }
    }
    Err(last_err.unwrap_or_else(|| AppError::UpstreamError("拉取上游分组倍率失败".into())))
}

fn apply_selected_group(
    groups: &[UpstreamGroupRatio],
    group_name: &str,
    rate_add: f64,
    upstream_currency: &str,
    site_currency: &str,
    currency_rate: f64,
) -> Result<(f64, f64), AppError> {
    let found = groups
        .iter()
        .find(|g| g.name == group_name)
        .ok_or_else(|| AppError::BadRequest(format!("上游没有分组 {group_name}")))?;
    let applied = applied_channel_rate(
        found.ratio,
        rate_add,
        upstream_currency,
        site_currency,
        currency_rate,
    );
    Ok((found.ratio, applied))
}

pub async fn list_channel_configs(
    State(state): State<Arc<AppState>>,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
) -> Result<Json<ChannelConfigListResponse>, AppError> {
    let ctx = crate::admin_permission::load_admin_context(&state, &claims.sub).await?;
    if !crate::admin_permission::can_view(
        &ctx,
        "channels.configs|channels.groups|models.list|plugin:kling_extension_apis|plugin:upstream_asset_relay|plugin:high_availability_channel",
    ) {
        return Err(AppError::Forbidden("无权查看渠道预设列表".to_string()));
    }

    let mut configs: Vec<ChannelConfig> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM channel_configs ORDER BY sort_order DESC, id DESC"),
    )
    .fetch_all(&state.db.pool)
    .await?;
    for c in &mut configs {
        crate::auth::upstream_crypto::decrypt_channel_config_in_place(c);
    }

    let total: i64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COUNT(*) FROM channel_configs"),
    )
    .fetch_one(&state.db.pool)
    .await?;

    // 统计各上游预设绑定的模型渠道分组
    let channels: Vec<(
        i64,
        String,
        Option<String>,
        Option<i64>,
        String,
        String,
        i64,
    )> = sqlx::query_as(&state.db.format_query(
        "SELECT id, name, group_aid, preset_id, provider_type, config, status FROM channels",
    ))
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    let config_defaults: std::collections::HashMap<i64, (i64, i64)> = configs
        .iter()
        .map(|c| (c.id, (c.priority, c.weight)))
        .collect();

    let managed_maps =
        crate::api::plugins::tkeapi_model_source::resale::load_managed_resource_maps(&state.db)
            .await;

    let mut bindings_map: std::collections::HashMap<
        i64,
        Vec<crate::models::channel_config::BoundChannelSummary>,
    > = std::collections::HashMap::new();

    for (ch_id, name, group_aid, preset_id, provider_type, config_str, status) in channels {
        let is_ha = provider_type == "high_availability_group";
        let cfg_val: serde_json::Value =
            serde_json::from_str(&config_str).unwrap_or(serde_json::json!({}));
        let bound_managed_plugin = managed_maps
            .resolve_channel(ch_id, group_aid.as_deref())
            .map(|_| crate::api::plugins::tkeapi_model_source::PLUGIN_NAME.to_string());

        let channel_disable_reason = (status == 0)
            .then(|| crate::models::channel::extract_channel_disable_reason(&cfg_val))
            .flatten();

        let build_bound = |target_cid: i64, is_ha_flag: bool| {
            let (def_priority, def_weight) = config_defaults
                .get(&target_cid)
                .copied()
                .unwrap_or((0, 1));
            let ov = crate::models::channel::extract_upstream_override(&cfg_val, target_cid);
            let custom_priority = ov.as_ref().and_then(|o| o.priority);
            let custom_weight = ov.as_ref().and_then(|o| o.weight);
            let custom_status = ov.as_ref().and_then(|o| o.status);
            let custom_rpm_limit = ov.as_ref().and_then(|o| o.rpm_limit);
            let custom_disable_reason = ov.as_ref().and_then(|o| o.disable_reason.clone());
            let effective_priority = custom_priority.unwrap_or(def_priority);
            let effective_weight = custom_weight.unwrap_or(def_weight);
            let has_custom_schedule = custom_priority.is_some()
                || custom_weight.is_some()
                || custom_status == Some(0)
                || custom_rpm_limit.is_some();

            crate::models::channel_config::BoundChannelSummary {
                id: ch_id,
                name: name.clone(),
                group_aid: group_aid.clone(),
                is_ha: is_ha_flag,
                status,
                effective_priority,
                effective_weight,
                custom_priority,
                custom_weight,
                custom_status,
                custom_rpm_limit,
                custom_disable_reason,
                channel_disable_reason: channel_disable_reason.clone(),
                has_custom_schedule,
                managed_by_plugin: bound_managed_plugin.clone(),
            }
        };

        if is_ha {
            if let Some(sub_ids) = cfg_val.get("sub_channels").and_then(|v| v.as_array()) {
                let mut seen = std::collections::HashSet::new();
                for sid_val in sub_ids {
                    if let Some(sid) = sid_val.as_i64() {
                        if seen.insert(sid) {
                            bindings_map
                                .entry(sid)
                                .or_default()
                                .push(build_bound(sid, true));
                        }
                    }
                }
            }
        } else if let Some(pid) = preset_id {
            bindings_map
                .entry(pid)
                .or_default()
                .push(build_bound(pid, false));
        }
    }

    let site_currency_cfg = if !managed_maps.source_currencies.is_empty() {
        Some(crate::api::settings::get_currency_settings(&state).await)
    } else {
        None
    };
    let fx_snapshot = if let Some(ref site_cfg) = site_currency_cfg {
        let site_code = site_cfg.default_currency.trim().to_ascii_uppercase();
        let has_cross = managed_maps.source_currencies.values().any(|m| {
            let rc = m.remote_currency.trim().to_ascii_uppercase();
            !rc.is_empty() && !site_code.is_empty() && rc != site_code
        });
        if has_cross {
            crate::services::fx_rates::load_snapshot(&state).await
        } else {
            None
        }
    } else {
        None
    };
    let fx_now = Utc::now().timestamp();

    let data: Vec<ChannelConfigSafe> = configs
        .into_iter()
        .map(|c| {
            let config_id = c.id;
            let managed = managed_maps.resolve_config(config_id, &c.yid);
            // 列表响应始终脱敏上游密钥与访问令牌；明文导出须走独立 2FA 校验接口
            let mut safe = ChannelConfigSafe::from(c);
            if let Some((source_id, source_name)) = managed {
                safe.managed_by_plugin =
                    Some(crate::api::plugins::tkeapi_model_source::PLUGIN_NAME.to_string());
                safe.managed_source_id = Some(source_id);
                safe.managed_source_name = Some(source_name);
                // 托管预设实时对齐 TKEAPI 模型源的上游币种、本站币种与跨币种生效汇率（与插件「跨币种汇率换算」同一 SSOT）
                if let (Some(meta), Some(site_cfg)) = (
                    managed_maps.currency_for_source(source_id),
                    site_currency_cfg.as_ref(),
                ) {
                    let fx_ctx =
                        crate::api::plugins::tkeapi_model_source::resale::resolve_currency_context_with_loaded(
                            site_cfg,
                            fx_snapshot.as_ref(),
                            &meta.remote_currency,
                            &meta.currency_rate_mode,
                            meta.currency_rate,
                            fx_now,
                        );
                    safe.upstream_currency = fx_ctx.remote_currency;
                    safe.site_currency = fx_ctx.site_currency;
                    safe.upstream_currency_rate = fx_ctx.effective_currency_rate;
                    safe.currency_rate_mode = Some(fx_ctx.currency_rate_mode);
                    let sym = crate::api::plugins::tkeapi_model_source::resale::resolve_currency_symbol(
                        &meta.remote_currency_symbol,
                        &safe.upstream_currency,
                    );
                    if !sym.is_empty() {
                        safe.upstream_currency_symbol = Some(sym);
                    }
                }
            } else if !safe.upstream_currency.trim().is_empty() {
                let sym = crate::api::plugins::tkeapi_model_source::resale::resolve_currency_symbol(
                    "",
                    &safe.upstream_currency,
                );
                if !sym.is_empty() {
                    safe.upstream_currency_symbol = Some(sym);
                }
            }
            if let Some(bound) = bindings_map.remove(&config_id) {
                safe.bound_channel_count = bound.len() as i64;
                safe.bound_channels = bound;
            }
            safe
        })
        .collect();

    Ok(Json(ChannelConfigListResponse { data, total }))
}

async fn allocate_channel_config_yid(state: &AppState) -> Result<String, AppError> {
    // yid 仅展示；业务关联用 id。查重分配，格式 3 + 4 位（共 5 位，与 EID/PID 一致）
    for _ in 0..10 {
        let candidate = format!("3{:04}", rand::thread_rng().gen_range(0i64..10_000));
        let exists: i64 = sqlx::query_scalar(
            &state
                .db
                .format_query("SELECT COUNT(*) FROM channel_configs WHERE yid = ?"),
        )
        .bind(&candidate)
        .fetch_one(&state.db.pool)
        .await?;
        if exists == 0 {
            return Ok(candidate);
        }
    }
    Err(AppError::Internal("生成渠道配置 yid 失败，请重试".into()))
}

pub async fn create_channel_config(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CreateChannelConfigRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let yid = allocate_channel_config_yid(&state).await?;

    let quota_limit = req.quota_limit.unwrap_or(-1.0);
    let daily_quota_limit = req.daily_quota_limit.unwrap_or(-1.0);
    let weekly_quota_limit = req.weekly_quota_limit.unwrap_or(-1.0);
    let monthly_quota_limit = req.monthly_quota_limit.unwrap_or(-1.0);
    validate_quota_hierarchy(
        quota_limit,
        monthly_quota_limit,
        weekly_quota_limit,
        daily_quota_limit,
    )
    .map_err(AppError::BadRequest)?;
    let status: i64 = if req.status == 0 { 0 } else { 1 };
    let daily_reset_hour = req.daily_reset_hour.unwrap_or(0).clamp(0, 23);
    let daily_reset_minute = req.daily_reset_minute.unwrap_or(0).clamp(0, 59);
    let daily_reset_cooldown_minutes = req.daily_reset_cooldown_minutes.unwrap_or(0).max(0);
    let quota_billing_mode = crate::models::channel_quota::normalize_quota_billing_mode(
        req.quota_billing_mode.unwrap_or(0),
    );
    let upstream_system = sanitize_upstream_system(&req.upstream_system)?;
    let upstream_group = sanitize_upstream_group(&req.upstream_group);
    let upstream_sync_interval_minutes = sanitize_sync_interval(req.upstream_sync_interval_minutes);
    let upstream_sync_rate_add = sanitize_rate_add(req.upstream_sync_rate_add);
    let upstream_sync_mode = sanitize_sync_mode(&req.upstream_sync_mode);
    let upstream_synced_rate = if upstream_system == SYSTEM_NEWAPI && !upstream_group.is_empty() {
        sanitize_optional_rate(req.upstream_synced_rate)
    } else {
        None
    };
    let upstream_currency = sanitize_currency(&req.upstream_currency);
    let site_currency = sanitize_currency(&req.site_currency);
    let same_currency = upstream_currency.is_empty()
        || site_currency.is_empty()
        || upstream_currency.eq_ignore_ascii_case(&site_currency);
    let upstream_currency_rate = if same_currency {
        1.0
    } else {
        sanitize_currency_rate(req.upstream_currency_rate)
    };
    let upstream_user_id = req.upstream_user_id.trim().to_string();
    let upstream_access_token = strip_bearer_prefix(&req.upstream_access_token).to_string();
    let volc_ak = req.volc_ak.trim().to_string();
    let volc_sk = req.volc_sk.trim().to_string();
    let rate = sanitize_rate(req.rate);
    let (category_id, category_ids) = sanitize_category_ids(req.category_ids, req.category_id);
    let trimmed_base_url = req.base_url.trim().to_string();
    let backup_urls = crate::relay::domain_pool::normalize_backup_base_urls(
        &trimmed_base_url,
        req.backup_base_urls.as_deref().unwrap_or(&[]),
        false,
    )
    .map_err(AppError::BadRequest)?;
    let backup_urls_json = serde_json::to_string(&backup_urls).unwrap_or_else(|_| "[]".to_string());

    let enc_api_key = crate::auth::upstream_crypto::encrypt_secret(req.api_key.trim())?;
    let enc_access_token = crate::auth::upstream_crypto::encrypt_secret(&upstream_access_token)?;
    let enc_volc_ak = crate::auth::upstream_crypto::encrypt_secret(&volc_ak)?;
    let enc_volc_sk = crate::auth::upstream_crypto::encrypt_secret(&volc_sk)?;

    let created: Option<ChannelConfig> = sqlx::query_as(
        &state.db.format_query(
            "INSERT INTO channel_configs (name, provider_type, base_url, backup_base_urls, api_key, remark, yid, sort_order, rate, priority, weight, quota_limit, daily_quota_limit, weekly_quota_limit, monthly_quota_limit, daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes, quota_billing_mode, status, category_id, category_ids, upstream_system, upstream_group, upstream_sync_interval_minutes, upstream_sync_rate_add, upstream_sync_mode, upstream_synced_rate, upstream_currency, site_currency, upstream_currency_rate, upstream_user_id, upstream_access_token, volc_ak, volc_sk) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING *"
        )
    )
    .bind(&req.name)
    .bind(&req.provider_type)
    .bind(&trimmed_base_url)
    .bind(&backup_urls_json)
    .bind(&enc_api_key)
    .bind(&req.remark)
    .bind(&yid)
    .bind(req.sort_order)
    .bind(rate)
    .bind(req.priority)
    .bind(req.weight)
    .bind(quota_limit)
    .bind(daily_quota_limit)
    .bind(weekly_quota_limit)
    .bind(monthly_quota_limit)
    .bind(daily_reset_hour)
    .bind(daily_reset_minute)
    .bind(daily_reset_cooldown_minutes)
    .bind(quota_billing_mode)
    .bind(status)
    .bind(category_id)
    .bind(&category_ids)
    .bind(&upstream_system)
    .bind(&upstream_group)
    .bind(upstream_sync_interval_minutes)
    .bind(upstream_sync_rate_add)
    .bind(&upstream_sync_mode)
    .bind(upstream_synced_rate)
    .bind(&upstream_currency)
    .bind(&site_currency)
    .bind(upstream_currency_rate)
    .bind(&upstream_user_id)
    .bind(&enc_access_token)
    .bind(&enc_volc_ak)
    .bind(&enc_volc_sk)
    .fetch_optional(&state.db.pool)
    .await?;

    crate::relay::router::invalidate_channel_configs_cache();

    if let Some(mut cfg) = created {
        crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut cfg);
        if !cfg.volc_ak.is_empty() && !cfg.volc_sk.is_empty() {
            if let Err(e) =
                sync_volc_balance_for_config(&state, cfg.id, &cfg.volc_ak, &cfg.volc_sk).await
            {
                tracing::warn!(
                    "[VolcBalance] 新建渠道配置 {} 自动拉取火山余额失败: {e}",
                    cfg.id
                );
            }
        }
        if cfg.upstream_system == SYSTEM_NEWAPI && !cfg.upstream_group.is_empty() {
            let state_bg = state.clone();
            tokio::spawn(async move {
                let _ = sync_single_channel_config(&state_bg, &cfg, "auto", Utc::now(), None).await;
            });
        }
    }

    Ok(Json(serde_json::json!({"success": true})))
}

#[derive(Debug, Default, Deserialize)]
pub struct CopyChannelConfigRequest {
    pub name: Option<String>,
}

fn resolve_copy_config_name(req: Option<&CopyChannelConfigRequest>, src_name: &str) -> String {
    req.and_then(|r| r.name.as_deref())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(src_name)
        .to_string()
}

pub async fn copy_channel_config(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    req: Option<Json<CopyChannelConfigRequest>>,
) -> Result<Json<ChannelConfigSafe>, AppError> {

    let src: ChannelConfig = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM channel_configs WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("上游渠道配置不存在".to_string()))?;
    crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel_config(
        &state.db, src.id, &src.yid,
    )
    .await?;

    let new_name = resolve_copy_config_name(req.as_ref().map(|Json(r)| r), &src.name);
    let yid = allocate_channel_config_yid(&state).await?;
    let enc_api_key = crate::auth::upstream_crypto::reencrypt_or_preserve_secret(&src.api_key)?;
    let enc_access_token =
        crate::auth::upstream_crypto::reencrypt_or_preserve_secret(&src.upstream_access_token)?;
    let enc_volc_ak = crate::auth::upstream_crypto::reencrypt_or_preserve_secret(&src.volc_ak)?;
    let enc_volc_sk = crate::auth::upstream_crypto::reencrypt_or_preserve_secret(&src.volc_sk)?;

    let mut created: ChannelConfig = sqlx::query_as(
        &state.db.format_query(
            "INSERT INTO channel_configs (name, provider_type, base_url, backup_base_urls, api_key, remark, yid, sort_order, rate, priority, weight, quota_limit, daily_quota_limit, weekly_quota_limit, monthly_quota_limit, daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes, quota_billing_mode, status, category_id, category_ids, upstream_system, upstream_group, upstream_sync_interval_minutes, upstream_sync_rate_add, upstream_sync_mode, upstream_synced_rate, upstream_currency, site_currency, upstream_currency_rate, upstream_user_id, upstream_access_token, volc_ak, volc_sk, upstream_balance, upstream_balance_updated_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING *"
        )
    )
    .bind(&new_name)
    .bind(&src.provider_type)
    .bind(&src.base_url)
    .bind(&src.backup_base_urls)
    .bind(&enc_api_key)
    .bind(&src.remark)
    .bind(&yid)
    .bind(src.sort_order)
    .bind(src.rate)
    .bind(src.priority)
    .bind(src.weight)
    .bind(src.quota_limit)
    .bind(src.daily_quota_limit)
    .bind(src.weekly_quota_limit)
    .bind(src.monthly_quota_limit)
    .bind(src.daily_reset_hour)
    .bind(src.daily_reset_minute)
    .bind(src.daily_reset_cooldown_minutes)
    .bind(crate::models::channel_quota::normalize_quota_billing_mode(
        src.quota_billing_mode,
    ))
    .bind(src.status)
    .bind(src.category_id)
    .bind(&src.category_ids)
    .bind(&src.upstream_system)
    .bind(&src.upstream_group)
    .bind(src.upstream_sync_interval_minutes)
    .bind(src.upstream_sync_rate_add)
    .bind(sanitize_sync_mode(&src.upstream_sync_mode))
    .bind(src.upstream_synced_rate)
    .bind(&src.upstream_currency)
    .bind(&src.site_currency)
    .bind(src.upstream_currency_rate)
    .bind(&src.upstream_user_id)
    .bind(&enc_access_token)
    .bind(&enc_volc_ak)
    .bind(&enc_volc_sk)
    .bind(src.upstream_balance)
    .bind(src.upstream_balance_updated_at)
    .fetch_one(&state.db.pool)
    .await?;
    crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut created);

    crate::relay::router::invalidate_channel_configs_cache();
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    if created.upstream_system == SYSTEM_NEWAPI && !created.upstream_group.is_empty() {
        let state_bg = state.clone();
        let cfg_bg = created.clone();
        tokio::spawn(async move {
            let _ = sync_single_channel_config(&state_bg, &cfg_bg, "auto", Utc::now(), None).await;
        });
    }

    Ok(Json(ChannelConfigSafe::from(created)))
}

#[derive(Debug, Deserialize)]
pub struct ExportChannelConfigSecretsRequest {
    pub ids: Vec<i64>,
    #[serde(default)]
    pub totp_code: Option<String>,
}

/// 按需受控导出/查看上游预设明文密钥（强校验 `channels.configs` 写权限与管理员安全守卫，仅显式请求时调用）
pub async fn export_channel_config_secrets(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    axum::extract::Extension(claims): axum::extract::Extension<crate::auth::Claims>,
    axum::extract::Extension(ctx): axum::extract::Extension<crate::admin_permission::AdminContext>,
    Json(req): Json<ExportChannelConfigSecretsRequest>,
) -> Result<Response, AppError> {
    crate::admin_permission::require_edit(&ctx, "channels.configs")?;
    if req.ids.len() > 500 {
        return Err(AppError::BadRequest("单次最多导出 500 条渠道配置的密钥".into()));
    }
    crate::api::auth::check_admin_sensitive_guard(
        &state,
        &claims.sub,
        &headers,
        req.totp_code.as_deref(),
    )
    .await?;

    let mut ids = req.ids;
    ids.sort_unstable();
    ids.dedup();
    let mut secrets = serde_json::Map::new();
    if !ids.is_empty() {
        let configs: Vec<ChannelConfig> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM channel_configs WHERE id = ANY(?)"),
        )
        .bind(&ids)
        .fetch_all(&state.db.pool)
        .await?;

        let managed_maps =
            crate::api::plugins::tkeapi_model_source::resale::load_managed_resource_maps(&state.db)
                .await;

        for mut c in configs {
            if managed_maps.resolve_config(c.id, &c.yid).is_some() {
                continue;
            }
            crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut c);
            secrets.insert(
                c.id.to_string(),
                serde_json::json!({
                    "api_key": c.api_key,
                    "upstream_access_token": c.upstream_access_token,
                    "volc_ak": c.volc_ak,
                    "volc_sk": c.volc_sk,
                }),
            );
        }
    }

    Ok((
        StatusCode::OK,
        [(header::CACHE_CONTROL, "no-store"), (header::PRAGMA, "no-cache")],
        Json(serde_json::json!({ "secrets": secrets })),
    )
        .into_response())
}

pub async fn update_channel_config(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(req): Json<UpdateChannelConfigRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let mut config: ChannelConfig = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM channel_configs WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Channel Config not found".to_string()))?;
    // 先保留库内原始密文快照，防止主密钥异常导致解密变空后，编辑其它字段把原密文永久覆写成空串
    let raw_api_key = config.api_key.clone();
    let raw_access_token = config.upstream_access_token.clone();
    let raw_volc_ak = config.volc_ak.clone();
    let raw_volc_sk = config.volc_sk.clone();
    crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut config);
    crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel_config(
        &state.db,
        config.id,
        &config.yid,
    )
    .await?;

    let prev_base_url = config.base_url.clone();
    let prev_backup_urls = config.parsed_backup_base_urls();
    let prev_group = config.upstream_group.clone();
    let prev_interval = config.upstream_sync_interval_minutes;
    let prev_sync_mode = sanitize_sync_mode(&config.upstream_sync_mode);
    let prev_rate_add = config.upstream_sync_rate_add;
    let prev_up_curr = config.upstream_currency.clone();
    let prev_site_curr = config.site_currency.clone();
    let prev_curr_rate = config.upstream_currency_rate;
    let prev_user_id = config.upstream_user_id.clone();
    let prev_access_token = config.upstream_access_token.clone();
    let prev_volc_ak = config.volc_ak.clone();
    let prev_volc_sk = config.volc_sk.clone();

    if let Some(name) = req.name {
        config.name = name;
    }
    if let Some(pt) = req.provider_type {
        config.provider_type = pt;
    }
    if let Some(bu) = req.base_url {
        config.base_url = bu.trim().to_string();
    }
    if let Some(raw_backups) = req.backup_base_urls {
        let normalized = crate::relay::domain_pool::normalize_backup_base_urls(
            &config.base_url,
            &raw_backups,
            false,
        )
        .map_err(AppError::BadRequest)?;
        config.backup_base_urls =
            serde_json::to_string(&normalized).unwrap_or_else(|_| "[]".to_string());
    } else if config.base_url != prev_base_url && !prev_backup_urls.is_empty() {
        // 主地址变更时自动清理备用列表中与新主地址重复的条目
        let deduped = crate::relay::domain_pool::normalize_backup_base_urls(
            &config.base_url,
            &prev_backup_urls,
            false,
        )
        .unwrap_or_else(|_| prev_backup_urls.clone());
        config.backup_base_urls =
            serde_json::to_string(&deduped).unwrap_or_else(|_| "[]".to_string());
    }
    if let Some(rem) = req.remark {
        config.remark = Some(rem);
    }
    if let Some(so) = req.sort_order {
        config.sort_order = so;
    }
    if let Some(r) = req.rate {
        config.rate = sanitize_rate(r);
    }
    if let Some(p) = req.priority {
        config.priority = p;
    }
    if let Some(w) = req.weight {
        config.weight = w;
    }
    if let Some(q) = req.quota_limit {
        config.quota_limit = q;
    }
    if let Some(d) = req.daily_quota_limit {
        config.daily_quota_limit = d;
    }
    if let Some(w) = req.weekly_quota_limit {
        config.weekly_quota_limit = w;
    }
    if let Some(m) = req.monthly_quota_limit {
        config.monthly_quota_limit = m;
    }
    if req.quota_limit.is_some()
        || req.daily_quota_limit.is_some()
        || req.weekly_quota_limit.is_some()
        || req.monthly_quota_limit.is_some()
    {
        validate_quota_hierarchy(
            config.quota_limit,
            config.monthly_quota_limit,
            config.weekly_quota_limit,
            config.daily_quota_limit,
        )
        .map_err(AppError::BadRequest)?;
    }
    if let Some(h) = req.daily_reset_hour {
        config.daily_reset_hour = h.clamp(0, 23);
    }
    if let Some(m) = req.daily_reset_minute {
        config.daily_reset_minute = m.clamp(0, 59);
    }
    if let Some(c) = req.daily_reset_cooldown_minutes {
        config.daily_reset_cooldown_minutes = c.max(0);
    }
    if let Some(mode) = req.quota_billing_mode {
        config.quota_billing_mode =
            crate::models::channel_quota::normalize_quota_billing_mode(mode);
    }
    if let Some(s) = req.status {
        config.status = if s == 0 { 0 } else { 1 };
    }
    if let Some(category_ids_opt) = req.category_ids {
        match category_ids_opt {
            Some(ids) => {
                let (cid, cids_str) = sanitize_category_ids(Some(ids), None);
                config.category_id = cid;
                config.category_ids = cids_str;
            }
            None => {
                config.category_id = None;
                config.category_ids = "[]".to_string();
            }
        }
    } else if let Some(category_id_opt) = req.category_id {
        match category_id_opt {
            Some(cid) => {
                let (cid, cids_str) = sanitize_category_ids(None, Some(cid));
                config.category_id = cid;
                config.category_ids = cids_str;
            }
            None => {
                config.category_id = None;
                config.category_ids = "[]".to_string();
            }
        }
    }
    if let Some(system) = req.upstream_system {
        config.upstream_system = sanitize_upstream_system(&system)?;
    }
    if let Some(group) = req.upstream_group {
        config.upstream_group = sanitize_upstream_group(&group);
    }
    if let Some(interval) = req.upstream_sync_interval_minutes {
        config.upstream_sync_interval_minutes = sanitize_sync_interval(interval);
    }
    if let Some(add) = req.upstream_sync_rate_add {
        config.upstream_sync_rate_add = sanitize_rate_add(add);
    }
    if let Some(mode) = req.upstream_sync_mode {
        config.upstream_sync_mode = sanitize_sync_mode(&mode);
    } else {
        config.upstream_sync_mode = sanitize_sync_mode(&config.upstream_sync_mode);
    }
    let explicit_synced_rate = req.upstream_synced_rate.is_some();
    if let Some(synced_opt) = req.upstream_synced_rate {
        config.upstream_synced_rate = sanitize_optional_rate(synced_opt);
    }
    if let Some(uc) = req.upstream_currency {
        config.upstream_currency = sanitize_currency(&uc);
    }
    if let Some(sc) = req.site_currency {
        config.site_currency = sanitize_currency(&sc);
    }
    if let Some(ur) = req.upstream_currency_rate {
        config.upstream_currency_rate = sanitize_currency_rate(ur);
    }
    if config.upstream_currency.is_empty()
        || config.site_currency.is_empty()
        || config
            .upstream_currency
            .eq_ignore_ascii_case(&config.site_currency)
    {
        config.upstream_currency_rate = 1.0;
    }
    if config.upstream_system != SYSTEM_NEWAPI || config.upstream_group.is_empty() {
        config.upstream_synced_rate = None;
    } else if config.upstream_group != prev_group && !explicit_synced_rate {
        config.upstream_synced_rate = None;
    }
    if let Some(uid) = req.upstream_user_id {
        config.upstream_user_id = uid.trim().to_string();
    }

    let (enc_api_key, next_api_key) = crate::auth::upstream_crypto::resolve_secret_update(
        &raw_api_key,
        req.api_key.as_deref(),
        true,
    )?;
    config.api_key = next_api_key;
    let (enc_access_token, next_access_token) =
        crate::auth::upstream_crypto::resolve_secret_update(
            &raw_access_token,
            req.upstream_access_token.as_deref().map(strip_bearer_prefix),
            true,
        )?;
    config.upstream_access_token = next_access_token;
    let (enc_volc_ak, next_volc_ak) = crate::auth::upstream_crypto::resolve_secret_update(
        &raw_volc_ak,
        req.volc_ak.as_deref().map(str::trim),
        true,
    )?;
    config.volc_ak = next_volc_ak;
    let (enc_volc_sk, next_volc_sk) = crate::auth::upstream_crypto::resolve_secret_update(
        &raw_volc_sk,
        req.volc_sk.as_deref().map(str::trim),
        true,
    )?;
    config.volc_sk = next_volc_sk;

    sqlx::query(
        &state.db.format_query(
            "UPDATE channel_configs SET name = ?, provider_type = ?, base_url = ?, backup_base_urls = ?, api_key = ?, remark = ?, \
             sort_order = ?, rate = ?, priority = ?, weight = ?, quota_limit = ?, daily_quota_limit = ?, weekly_quota_limit = ?, monthly_quota_limit = ?, \
             daily_reset_hour = ?, daily_reset_minute = ?, daily_reset_cooldown_minutes = ?, quota_billing_mode = ?, status = ?, category_id = ?, category_ids = ?, \
             upstream_system = ?, upstream_group = ?, upstream_sync_interval_minutes = ?, upstream_sync_rate_add = ?, \
             upstream_sync_mode = ?, upstream_synced_rate = ?, \
             upstream_currency = ?, site_currency = ?, upstream_currency_rate = ?, upstream_user_id = ?, upstream_access_token = ?, \
             volc_ak = ?, volc_sk = ? \
             WHERE id = ?"
        )
    )
    .bind(&config.name)
    .bind(&config.provider_type)
    .bind(&config.base_url)
    .bind(&config.backup_base_urls)
    .bind(&enc_api_key)
    .bind(&config.remark)
    .bind(config.sort_order)
    .bind(config.rate)
    .bind(config.priority)
    .bind(config.weight)
    .bind(config.quota_limit)
    .bind(config.daily_quota_limit)
    .bind(config.weekly_quota_limit)
    .bind(config.monthly_quota_limit)
    .bind(config.daily_reset_hour)
    .bind(config.daily_reset_minute)
    .bind(config.daily_reset_cooldown_minutes)
    .bind(config.quota_billing_mode)
    .bind(config.status)
    .bind(config.category_id)
    .bind(&config.category_ids)
    .bind(&config.upstream_system)
    .bind(&config.upstream_group)
    .bind(config.upstream_sync_interval_minutes)
    .bind(config.upstream_sync_rate_add)
    .bind(&config.upstream_sync_mode)
    .bind(config.upstream_synced_rate)
    .bind(&config.upstream_currency)
    .bind(&config.site_currency)
    .bind(config.upstream_currency_rate)
    .bind(&config.upstream_user_id)
    .bind(&enc_access_token)
    .bind(&enc_volc_ak)
    .bind(&enc_volc_sk)
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    // 上游渠道配置变更后清除关联的 HA 子渠道熔断记录、多域名健康冷却并唤醒级联阶段二退避任务
    // HA 子渠道的熔断 key 格式为 ha_group_{group_id}_config_{config_id}
    let mut clear_urls = crate::relay::domain_pool::combine_base_urls(&prev_base_url, &prev_backup_urls);
    clear_urls.extend(crate::relay::domain_pool::combine_base_urls(
        &config.base_url,
        &config.parsed_backup_base_urls(),
    ));
    crate::relay::domain_pool::clear_health(&clear_urls);
    let config_suffix = format!("_config_{}", id);
    crate::relay::ha::retain_melted_and_wake(&state, |k| !k.ends_with(&config_suffix));

    // 如果该 config 被某个渠道作为 preset_id 引用，同步其生效的倍率/优先级/权重并清除熔断记录
    if let Ok(referring_channels) = sqlx::query_as::<_, crate::models::Channel>(
        &state
            .db
            .format_query("SELECT * FROM channels WHERE preset_id = ?"),
    )
    .bind(id)
    .fetch_all(&state.db.pool)
    .await
    {
        for referring_ch in referring_channels {
            if let Some(aid) = &referring_ch.group_aid {
                crate::relay::ha::clear_melted_and_wake(&state, aid);
            }
            if referring_ch.provider_type != "high_availability_group" {
                let resolved = referring_ch.resolve_upstream_config(&config);
                if (referring_ch.rate - resolved.rate).abs() > f64::EPSILON
                    || referring_ch.priority != resolved.priority
                    || referring_ch.weight != resolved.weight
                {
                    let _ = sqlx::query(&state.db.format_query(
                        "UPDATE channels SET rate = ?, priority = ?, weight = ? WHERE id = ?",
                    ))
                    .bind(resolved.rate)
                    .bind(resolved.priority)
                    .bind(resolved.weight)
                    .bind(referring_ch.id)
                    .execute(&state.db.pool)
                    .await;
                }
            }
        }
    }

    tracing::info!(
        "[ChannelConfig Update] 上游渠道配置 {} 已更新，已清除关联的熔断记录",
        id
    );

    crate::relay::router::invalidate_channel_configs_cache();
    crate::relay::router::invalidate_channel_cache();
    // 限额或刷新周期调整后立即同步绑定模型渠道分组状态（新耗尽则关子渠/暂禁分组，提额或取消限额则恢复）
    crate::relay::channel_quota::sync_config_quota_bindings(&state, id).await;
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    if !config.volc_ak.is_empty()
        && !config.volc_sk.is_empty()
        && (config.upstream_balance.is_none()
            || config.volc_ak != prev_volc_ak
            || config.volc_sk != prev_volc_sk)
    {
        if let Err(e) =
            sync_volc_balance_for_config(&state, config.id, &config.volc_ak, &config.volc_sk).await
        {
            tracing::warn!(
                "[VolcBalance] 更新渠道配置 {} 自动拉取火山余额失败: {e}",
                config.id
            );
        }
    }

    if config.upstream_system == SYSTEM_NEWAPI
        && !config.upstream_group.is_empty()
        && (config.upstream_synced_at.is_none()
            || (is_display_sync_mode(&config.upstream_sync_mode)
                && config.upstream_synced_rate.is_none())
            || config.upstream_group != prev_group
            || config.upstream_sync_mode != prev_sync_mode
            || config.upstream_user_id != prev_user_id
            || config.upstream_access_token != prev_access_token
            || (config.upstream_sync_rate_add - prev_rate_add).abs() > 1e-9
            || config.upstream_currency != prev_up_curr
            || config.site_currency != prev_site_curr
            || (config.upstream_currency_rate - prev_curr_rate).abs() > 1e-9
            || (prev_interval == 0 && config.upstream_sync_interval_minutes > 0))
    {
        let state_bg = state.clone();
        let cfg_bg = config.clone();
        tokio::spawn(async move {
            let _ = sync_single_channel_config(&state_bg, &cfg_bg, "auto", Utc::now(), None).await;
        });
    }

    Ok(Json(serde_json::json!({"success": true})))
}

pub async fn delete_channel_config(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, AppError> {
    let target_yid: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COALESCE(yid, '') FROM channel_configs WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(yid) = target_yid.as_deref() {
        crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel_config(
            &state.db, id, yid,
        )
        .await?;
    }

    let count: i64 = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COUNT(*) FROM channels WHERE preset_id = ?"),
    )
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;

    // 解绑引用该预设的单渠道分组，同时清空快照的 base_url / api_key 与残留的 quota_exhausted 原因，避免继续使用已删除上游的旧密钥转发
    if count > 0 {
        if let Ok(stale_rows) = sqlx::query_as::<_, (i64, String)>(&state.db.format_query(
            "SELECT id, config FROM channels WHERE preset_id = ? AND config LIKE '%quota_exhausted%'",
        ))
        .bind(id)
        .fetch_all(&state.db.pool)
        .await
        {
            for (ch_id, cfg_str) in stale_rows {
                if let Ok(mut cfg_val) = serde_json::from_str::<serde_json::Value>(&cfg_str) {
                    if let Some(obj) = cfg_val.as_object_mut() {
                        if obj
                            .get("disable_reason")
                            .and_then(|v| v.as_str())
                            .is_some_and(|r| crate::models::channel_quota::is_quota_exhausted_reason(Some(r)))
                        {
                            obj.remove("disable_reason");
                            if let Ok(new_cfg) = serde_json::to_string(&cfg_val) {
                                let _ = sqlx::query(&state.db.format_query(
                                    "UPDATE channels SET config = ? WHERE id = ?",
                                ))
                                .bind(new_cfg)
                                .bind(ch_id)
                                .execute(&state.db.pool)
                                .await;
                            }
                        }
                    }
                }
            }
        }
        sqlx::query(
            &state
                .db
                .format_query("UPDATE channels SET preset_id = NULL, base_url = '', api_key = '', updated_at = CURRENT_TIMESTAMP WHERE preset_id = ?"),
        )
        .bind(id)
        .execute(&state.db.pool)
        .await?;
    }

    // 同步清理高可用渠道组 config 中绑定的该子渠道 ID 及其独立调度/模型映射覆盖
    let mut changed_ha_ids: Vec<i64> = Vec::new();
    if let Ok(ha_rows) = sqlx::query_as::<_, (i64, String)>(
        &state
            .db
            .format_query("SELECT id, config FROM channels WHERE provider_type = 'high_availability_group'"),
    )
    .fetch_all(&state.db.pool)
    .await
    {
        let id_str = id.to_string();
        for (ch_id, cfg_str) in ha_rows {
            let Ok(mut cfg_val) = serde_json::from_str::<serde_json::Value>(&cfg_str) else {
                continue;
            };
            let mut changed = false;
            if let Some(subs) = cfg_val.get_mut("sub_channels").and_then(|v| v.as_array_mut()) {
                let before = subs.len();
                subs.retain(|v| v.as_i64() != Some(id));
                if subs.len() != before {
                    changed = true;
                }
            }
            if let Some(ovs) = cfg_val
                .get_mut("upstream_overrides")
                .and_then(|v| v.as_object_mut())
            {
                if ovs.remove(&id_str).is_some() {
                    changed = true;
                }
                if ovs.is_empty() {
                    cfg_val.as_object_mut().map(|o| o.remove("upstream_overrides"));
                }
            }
            if let Some(ha_map) = cfg_val
                .get_mut("ha_model_mapping")
                .and_then(|v| v.as_object_mut())
            {
                for sub_map in ha_map.values_mut() {
                    if let Some(obj) = sub_map.as_object_mut() {
                        if obj.remove(&id_str).is_some() {
                            changed = true;
                        }
                    }
                }
                ha_map.retain(|_, v| v.as_object().is_some_and(|o| !o.is_empty()));
                if ha_map.is_empty() {
                    cfg_val.as_object_mut().map(|o| o.remove("ha_model_mapping"));
                }
            }
            if let Some(res_map) = cfg_val
                .get_mut("res_model_mapping")
                .and_then(|v| v.as_object_mut())
            {
                for scopes in res_map.values_mut() {
                    if let Some(obj) = scopes.as_object_mut() {
                        if obj.remove(&id_str).is_some() {
                            changed = true;
                        }
                    }
                }
                res_map.retain(|_, v| v.as_object().is_some_and(|o| !o.is_empty()));
                if res_map.is_empty() {
                    cfg_val.as_object_mut().map(|o| o.remove("res_model_mapping"));
                }
            }
            if let Some(dis_map) = cfg_val
                .get_mut("ha_model_disabled_subs")
                .and_then(|v| v.as_object_mut())
            {
                for arr in dis_map.values_mut().filter_map(|v| v.as_array_mut()) {
                    let len = arr.len();
                    arr.retain(|v| v.as_i64() != Some(id));
                    changed |= arr.len() != len;
                }
                dis_map.retain(|_, v| v.as_array().is_some_and(|a| !a.is_empty()));
                if dis_map.is_empty() {
                    cfg_val
                        .as_object_mut()
                        .map(|o| o.remove("ha_model_disabled_subs"));
                }
            }
            if changed {
                if let Ok(new_cfg_str) = serde_json::to_string(&cfg_val) {
                    let _ = sqlx::query(
                        &state
                            .db
                            .format_query("UPDATE channels SET config = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?"),
                    )
                    .bind(new_cfg_str)
                    .bind(ch_id)
                    .execute(&state.db.pool)
                    .await;
                    changed_ha_ids.push(ch_id);
                }
            }
        }
    }

    let config_suffix = format!("_config_{}", id);
    state
        .failed_channels
        .retain(|k, _| !k.ends_with(&config_suffix));

    let _ = sqlx::query(
        &state
            .db
            .format_query("DELETE FROM channel_config_sync_logs WHERE config_id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await;

    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM channel_configs WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    // 删除预设后立即重评受影响的 HA 分组整组状态（删最后一个可用子渠时立即暂停，删最后一个耗尽子渠时清理残留原因）
    for ch_id in changed_ha_ids {
        crate::relay::channel_quota::reconcile_ha_group_quota_state(&state, ch_id).await;
    }

    crate::relay::channel_quota::clear_config_quota_buffer_synced(id).await;
    crate::relay::router::invalidate_channel_configs_cache();
    crate::relay::router::invalidate_channel_cache();
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(serde_json::json!({"success": true})))
}

/// 手动清零上游预设已用额度（总/日/月）
pub async fn reset_quota(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, AppError> {
    let target_yid: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT COALESCE(yid, '') FROM channel_configs WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;
    if let Some(yid) = target_yid.as_deref() {
        crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel_config(
            &state.db, id, yid,
        )
        .await?;
    }

    let rows_affected = crate::relay::channel_quota::reset_config_quota_synced(&state, id).await?;
    if rows_affected == 0 {
        return Err(AppError::NotFound("上游渠道配置不存在".into()));
    }

    tracing::info!(
        "[ChannelConfig Quota Reset] 管理员手动清零上游预设 {} 的已用额度",
        id
    );
    Ok(Json(serde_json::json!({ "success": true })))
}

#[derive(Debug, Deserialize)]
pub struct FetchUpstreamGroupsRequest {
    pub config_id: Option<i64>,
    pub base_url: Option<String>,
    #[serde(default)]
    pub backup_base_urls: Option<Vec<String>>,
    pub upstream_system: Option<String>,
    pub upstream_user_id: Option<String>,
    pub upstream_access_token: Option<String>,
}

fn upstream_url_origin(raw: &str) -> Option<(String, String, Option<u16>)> {
    let u = reqwest::Url::parse(raw.trim()).ok()?;
    let host = u.host_str()?.to_ascii_lowercase();
    Some((u.scheme().to_ascii_lowercase(), host, u.port_or_known_default()))
}

pub async fn fetch_upstream_groups(
    State(state): State<Arc<AppState>>,
    Json(req): Json<FetchUpstreamGroupsRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let system = sanitize_upstream_system(req.upstream_system.as_deref().unwrap_or(SYSTEM_NEWAPI))?;
    if system != SYSTEM_NEWAPI {
        return Err(AppError::BadRequest(
            "当前仅 newapi 支持拉取分组倍率".into(),
        ));
    }

    let mut base_url = req.base_url.unwrap_or_default();
    let mut backup_base_urls: Vec<String> = req.backup_base_urls.unwrap_or_default();
    let mut upstream_user_id = req
        .upstream_user_id
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_string();
    let mut upstream_access_token = req
        .upstream_access_token
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_string();

    if let Some(id) = req.config_id {
        let mut stored: ChannelConfig = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM channel_configs WHERE id = ?"),
        )
        .bind(id)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Channel Config not found".to_string()))?;
        crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut stored);

        let stored_backups = stored.parsed_backup_base_urls();
        let stored_origins: Vec<_> = std::iter::once(stored.base_url.as_str())
            .chain(stored_backups.iter().map(String::as_str))
            .filter_map(upstream_url_origin)
            .collect();
        let reused_stored_access_token = match req.upstream_access_token.as_deref() {
            Some(tok) => tok.contains("******") && !stored.upstream_access_token.trim().is_empty(),
            None => !stored.upstream_access_token.trim().is_empty(),
        };
        if reused_stored_access_token
            && !base_url.trim().is_empty()
            && upstream_url_origin(&base_url).is_none_or(|orig| !stored_origins.contains(&orig))
        {
            return Err(AppError::BadRequest(
                "修改上游地址后请重新输入系统访问令牌".into(),
            ));
        }

        if base_url.trim().is_empty() {
            base_url = stored.base_url.clone();
        }
        if backup_base_urls.is_empty() && !stored_backups.is_empty() {
            backup_base_urls = stored_backups;
        }
        if req.upstream_user_id.is_none() {
            upstream_user_id = stored.upstream_user_id.clone();
        }
        upstream_access_token = match req.upstream_access_token.as_deref() {
            Some(tok) if tok.contains("******") => stored.upstream_access_token.clone(),
            Some(tok) => tok.trim().to_string(),
            None => stored.upstream_access_token.clone(),
        };
    }

    if base_url.trim().is_empty() {
        return Err(AppError::BadRequest("请先填写端点基础地址".into()));
    }

    let normalized_backups = crate::relay::domain_pool::normalize_backup_base_urls(
        &base_url,
        &backup_base_urls,
        false,
    )
    .map_err(AppError::BadRequest)?;
    for candidate in crate::relay::domain_pool::combine_base_urls(&base_url, &normalized_backups) {
        if !crate::services::http_client::is_safe_outbound_url(&candidate).await {
            return Err(AppError::BadRequest("不安全的上游地址".into()));
        }
    }

    let groups = fetch_newapi_groups_failover(
        crate::services::http_client::safe_outbound_client(),
        &base_url,
        &normalized_backups,
        &upstream_user_id,
        &upstream_access_token,
    )
    .await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "data": groups.iter().map(|g| serde_json::json!({
            "name": g.name,
            "ratio": g.ratio,
            "label": g.label,
        })).collect::<Vec<_>>(),
    })))
}

async fn sync_volc_balance_for_config(
    state: &AppState,
    config_id: i64,
    ak: &str,
    sk: &str,
) -> Result<crate::providers::volcengine_billing::VolcBalanceInfo, AppError> {
    let detail = crate::providers::volcengine_billing::query_balance_detail(ak, sk)
        .await
        .map_err(|e| AppError::UpstreamError(format!("查询火山引擎账户余额失败: {e}")))?;
    let now = Utc::now();
    sqlx::query(
        &state.db.format_query(
            "UPDATE channel_configs \
             SET upstream_balance = ?, upstream_balance_updated_at = ?, \
                 upstream_currency = CASE WHEN COALESCE(TRIM(upstream_currency), '') = '' THEN 'CNY' ELSE upstream_currency END \
             WHERE id = ?",
        ),
    )
    .bind(detail.available_balance)
    .bind(DbTs::from_utc(now))
    .bind(config_id)
    .execute(&state.db.pool)
    .await?;
    crate::relay::router::invalidate_channel_configs_cache();
    Ok(detail)
}

#[derive(Debug, Deserialize)]
pub struct QueryVolcBalanceRequest {
    pub config_id: Option<i64>,
    pub volc_ak: Option<String>,
    pub volc_sk: Option<String>,
}

pub async fn query_volc_balance(
    State(state): State<Arc<AppState>>,
    Json(req): Json<QueryVolcBalanceRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let mut ak = req.volc_ak.unwrap_or_default().trim().to_string();
    let mut sk = req.volc_sk.unwrap_or_default().trim().to_string();

    if let Some(id) = req.config_id {
        let mut stored: ChannelConfig = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM channel_configs WHERE id = ?"),
        )
        .bind(id)
        .fetch_optional(&state.db.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("上游渠道配置不存在".to_string()))?;
        crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut stored);

        if ak.is_empty() || ak.contains("******") {
            ak = stored.volc_ak.trim().to_string();
        }
        if sk.is_empty() || sk.contains("******") {
            sk = stored.volc_sk.trim().to_string();
        }
        if (ak.is_empty() || sk.is_empty()) && !stored.api_key.contains("******") {
            if let Some((k1, k2)) = stored.api_key.trim().split_once(':') {
                let k1 = k1.trim();
                let k2 = k2.trim();
                if !k1.is_empty() && !k2.is_empty() {
                    if ak.is_empty() {
                        ak = k1.to_string();
                    }
                    if sk.is_empty() {
                        sk = k2.to_string();
                    }
                }
            }
        }
    }

    if ak.is_empty() || sk.is_empty() || ak.contains("******") || sk.contains("******") {
        return Err(AppError::BadRequest(
            "请先填写火山引擎 Access Key ID 与 Secret Access Key".into(),
        ));
    }

    let now = Utc::now();
    let detail = if let Some(id) = req.config_id {
        sync_volc_balance_for_config(&state, id, &ak, &sk).await?
    } else {
        crate::providers::volcengine_billing::query_balance_detail(&ak, &sk)
            .await
            .map_err(|e| AppError::UpstreamError(format!("查询火山引擎账户余额失败: {e}")))?
    };

    Ok(Json(serde_json::json!({
        "success": true,
        "balance": detail.available_balance,
        "available_balance": detail.available_balance,
        "cash_balance": detail.cash_balance,
        "freeze_amount": detail.freeze_amount,
        "arrears_balance": detail.arrears_balance,
        "credit_limit": detail.credit_limit,
        "account_id": detail.account_id,
        "updated_at": DbTs::from_utc(now).into_string(),
    })))
}

async fn record_sync_log(
    state: &AppState,
    config: &ChannelConfig,
    upstream_ratio: f64,
    applied_rate: f64,
    trigger_type: &str,
    status: i64,
    error_message: &str,
    now: chrono::DateTime<Utc>,
) {
    let _ = sqlx::query(
        &state.db.format_query(
            "INSERT INTO channel_config_sync_logs (config_id, upstream_system, upstream_group, upstream_ratio, rate_add, upstream_currency, site_currency, currency_rate, previous_rate, applied_rate, sync_interval_minutes, trigger_type, status, error_message, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        ),
    )
    .bind(config.id)
    .bind(&config.upstream_system)
    .bind(&config.upstream_group)
    .bind(upstream_ratio)
    .bind(config.upstream_sync_rate_add)
    .bind(&config.upstream_currency)
    .bind(&config.site_currency)
    .bind(config.upstream_currency_rate)
    .bind(config.rate)
    .bind(applied_rate)
    .bind(config.upstream_sync_interval_minutes)
    .bind(trigger_type)
    .bind(status)
    .bind(error_message)
    .bind(DbTs::from_utc(now))
    .execute(&state.db.pool)
    .await;

    let _ = sqlx::query(
        &state.db.format_query(
            "DELETE FROM channel_config_sync_logs WHERE config_id = ? AND id NOT IN (SELECT id FROM channel_config_sync_logs WHERE config_id = ? ORDER BY created_at DESC, id DESC LIMIT 200)",
        ),
    )
    .bind(config.id)
    .bind(config.id)
    .execute(&state.db.pool)
    .await;
}

type UpstreamGroupsCache =
    std::collections::HashMap<(String, String, String), Vec<UpstreamGroupRatio>>;

struct SyncRateResult {
    upstream_ratio: f64,
    synced_rate: f64,
    channel_rate: f64,
}

async fn sync_single_channel_config(
    state: &AppState,
    config: &ChannelConfig,
    trigger_type: &str,
    now: chrono::DateTime<Utc>,
    groups_cache: Option<&mut UpstreamGroupsCache>,
) -> Result<SyncRateResult, AppError> {
    let cache_key = groups_cache.as_ref().map(|_| {
        (
            config.base_url.trim().to_string(),
            config.upstream_user_id.trim().to_string(),
            config.upstream_access_token.trim().to_string(),
        )
    });
    let cached = groups_cache
        .as_deref()
        .zip(cache_key.as_ref())
        .and_then(|(c, k)| c.get(k).cloned());
    let groups_res = match cached {
        Some(g) => Ok(g),
        None => {
            let backups = config.parsed_backup_base_urls();
            let all_safe = crate::relay::domain_pool::combine_base_urls(&config.base_url, &backups)
                .into_iter()
                .all(|u| crate::services::http_client::is_safe_outbound_url_fast(&u));
            let fetched = if !all_safe {
                Err(AppError::BadRequest("不安全的上游地址".into()))
            } else {
                fetch_newapi_groups_failover(
                    crate::services::http_client::safe_outbound_client(),
                    &config.base_url,
                    &backups,
                    &config.upstream_user_id,
                    &config.upstream_access_token,
                )
                .await
            };
            if let (Ok(g), Some(cache), Some(key)) = (&fetched, groups_cache, cache_key) {
                cache.insert(key, g.clone());
            }
            fetched
        }
    };

    let display_only = is_display_sync_mode(&config.upstream_sync_mode);

    match groups_res.and_then(|groups| {
        apply_selected_group(
            &groups,
            &config.upstream_group,
            config.upstream_sync_rate_add,
            &config.upstream_currency,
            &config.site_currency,
            config.upstream_currency_rate,
        )
    }) {
        Ok((upstream_ratio, calculated_rate)) => {
            if display_only {
                let synced_changed = config
                    .upstream_synced_rate
                    .is_none_or(|prev| (calculated_rate - prev).abs() > 1e-6);
                sqlx::query(
                    &state.db.format_query(
                        "UPDATE channel_configs SET upstream_synced_rate = ?, upstream_synced_at = ? WHERE id = ?",
                    ),
                )
                .bind(calculated_rate)
                .bind(DbTs::from_utc(now))
                .bind(config.id)
                .execute(&state.db.pool)
                .await?;

                record_sync_log(
                    state,
                    config,
                    upstream_ratio,
                    config.rate,
                    trigger_type,
                    1,
                    "",
                    now,
                )
                .await;
                if synced_changed || trigger_type != "auto" {
                    tracing::info!(
                        "[UpstreamRateSync] 渠道 {} 分组 {} 展示模式同步上游参考倍率 {} (渠道倍率保持 {}, trigger={})",
                        config.id,
                        config.upstream_group,
                        calculated_rate,
                        config.rate,
                        trigger_type
                    );
                }
                Ok(SyncRateResult {
                    upstream_ratio,
                    synced_rate: calculated_rate,
                    channel_rate: config.rate,
                })
            } else {
                let rate_changed = (calculated_rate - config.rate).abs() > 1e-6;
                sqlx::query(
                    &state.db.format_query(
                        "UPDATE channel_configs SET rate = ?, upstream_synced_rate = ?, upstream_synced_at = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
                    ),
                )
                .bind(calculated_rate)
                .bind(calculated_rate)
                .bind(DbTs::from_utc(now))
                .bind(config.id)
                .execute(&state.db.pool)
                .await?;

                if rate_changed {
                    let _ = sqlx::query(
                        &state.db.format_query(
                            "UPDATE channels SET rate = ? WHERE preset_id = ? AND provider_type != 'high_availability_group'",
                        ),
                    )
                    .bind(calculated_rate)
                    .bind(config.id)
                    .execute(&state.db.pool)
                    .await;

                    crate::relay::router::invalidate_channel_configs_cache();
                    crate::relay::router::invalidate_channel_cache();
                }
                record_sync_log(
                    state,
                    config,
                    upstream_ratio,
                    calculated_rate,
                    trigger_type,
                    1,
                    "",
                    now,
                )
                .await;
                if rate_changed || trigger_type != "auto" {
                    tracing::info!(
                        "[UpstreamRateSync] 渠道 {} 分组 {} 倍率同步为 {} (trigger={})",
                        config.id,
                        config.upstream_group,
                        calculated_rate,
                        trigger_type
                    );
                }
                Ok(SyncRateResult {
                    upstream_ratio,
                    synced_rate: calculated_rate,
                    channel_rate: calculated_rate,
                })
            }
        }
        Err(e) => {
            let _ = sqlx::query(
                &state.db.format_query(
                    "UPDATE channel_configs SET upstream_synced_at = ? WHERE id = ?",
                ),
            )
            .bind(DbTs::from_utc(now))
            .bind(config.id)
            .execute(&state.db.pool)
            .await;
            record_sync_log(
                state,
                config,
                0.0,
                config.rate,
                trigger_type,
                0,
                &e.to_string(),
                now,
            )
            .await;
            tracing::warn!("[UpstreamRateSync] 渠道 {} 同步失败: {e}", config.id);
            Err(e)
        }
    }
}

pub async fn list_sync_logs(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, AppError> {
    let rows: Vec<ChannelConfigSyncLog> = sqlx::query_as(
        &state.db.format_query(
            "SELECT * FROM channel_config_sync_logs WHERE config_id = ? ORDER BY created_at DESC, id DESC LIMIT 100",
        ),
    )
    .bind(id)
    .fetch_all(&state.db.pool)
    .await?;

    let data: Vec<ChannelConfigSyncLogDto> = rows
        .into_iter()
        .map(ChannelConfigSyncLogDto::from)
        .collect();
    Ok(Json(serde_json::json!({
        "success": true,
        "data": data,
    })))
}

pub async fn trigger_sync_rate(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, AppError> {
    let mut config: ChannelConfig = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM channel_configs WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("上游渠道配置不存在".into()))?;
    crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut config);
    crate::api::plugins::tkeapi_model_source::resale::reject_if_managed_channel_config(
        &state.db,
        config.id,
        &config.yid,
    )
    .await?;

    if config.upstream_system != SYSTEM_NEWAPI || config.upstream_group.trim().is_empty() {
        return Err(AppError::BadRequest(
            "当前渠道未配置 newapi 分组倍率同步".into(),
        ));
    }

    let now = Utc::now();
    let res = sync_single_channel_config(&state, &config, "manual", now, None).await?;
    Ok(Json(serde_json::json!({
        "success": true,
        "upstream_ratio": res.upstream_ratio,
        "upstream_synced_rate": res.synced_rate,
        "upstream_sync_mode": sanitize_sync_mode(&config.upstream_sync_mode),
        "rate": res.channel_rate,
        "upstream_synced_at": DbTs::from_utc(now).into_string(),
    })))
}

pub async fn run_upstream_rate_sync_tick(state: Arc<AppState>) {
    let configs: Vec<ChannelConfig> = match sqlx::query_as(
        &state.db.format_query(
            "SELECT * FROM channel_configs WHERE upstream_system = ? AND upstream_group <> '' AND upstream_sync_interval_minutes > 0",
        ),
    )
    .bind(SYSTEM_NEWAPI)
    .fetch_all(&state.db.pool)
    .await
    {
        Ok(rows) => rows,
        Err(e) => {
            tracing::warn!("[UpstreamRateSync] 查询待同步渠道失败: {e}");
            return;
        }
    };

    let now = Utc::now();
    let mut groups_cache = UpstreamGroupsCache::new();
    for mut config in configs {
        let synced = config.upstream_synced_at.as_ref().map(|t| t.as_str());
        if !is_sync_due(synced, config.upstream_sync_interval_minutes, now) {
            continue;
        }
        crate::auth::upstream_crypto::decrypt_channel_config_in_place(&mut config);
        let _ =
            sync_single_channel_config(&state, &config, "auto", now, Some(&mut groups_cache)).await;
    }
}

pub async fn list_providers(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<ChannelCategory>>, AppError> {
    let providers = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM channel_providers ORDER BY sort_order DESC, id ASC"),
    )
    .fetch_all(&state.db.pool)
    .await?;
    Ok(Json(providers))
}

pub async fn create_provider(
    State(state): State<Arc<AppState>>,
    Json(mut req): Json<ChannelCategoryRequest>,
) -> Result<Json<ChannelCategory>, AppError> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(AppError::BadRequest("服务商名称不能为空".to_string()));
    }

    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM channel_providers WHERE name = ?"),
    )
    .bind(&req.name)
    .fetch_optional(&state.db.pool)
    .await?;

    if exists.is_some() {
        return Err(AppError::Conflict("服务商名称已存在".to_string()));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let provider = sqlx::query_as(
        &state.db.format_query(
            "INSERT INTO channel_providers (name, name_en, sort_order, is_active) VALUES (?, ?, ?, ?) RETURNING *",
        ),
    )
    .bind(&req.name)
    .bind(name_en)
    .bind(req.sort_order)
    .bind(req.is_active)
    .fetch_one(&state.db.pool)
    .await?;

    Ok(Json(provider))
}

pub async fn update_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
    Json(mut req): Json<ChannelCategoryRequest>,
) -> Result<Json<ChannelCategory>, AppError> {
    req.name = req.name.trim().to_string();
    if req.name.is_empty() {
        return Err(AppError::BadRequest("服务商名称不能为空".to_string()));
    }

    let old_name: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT name FROM channel_providers WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    let Some(old_name) = old_name else {
        return Err(AppError::NotFound("服务商不存在".to_string()));
    };

    let exists: Option<i64> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT id FROM channel_providers WHERE name = ? AND id != ?"),
    )
    .bind(&req.name)
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    if exists.is_some() {
        return Err(AppError::Conflict("服务商名称与其他记录重复".to_string()));
    }

    let name_en = req.name_en.unwrap_or_default().trim().to_string();
    let provider: ChannelCategory = sqlx::query_as(
        &state.db.format_query(
            "UPDATE channel_providers SET name = ?, name_en = ?, sort_order = ?, is_active = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ? RETURNING *",
        ),
    )
    .bind(&req.name)
    .bind(name_en)
    .bind(req.sort_order)
    .bind(req.is_active)
    .bind(id)
    .fetch_one(&state.db.pool)
    .await?;

    if old_name != req.name {
        sqlx::query(
            &state.db.format_query(
                "UPDATE channel_configs SET provider_type = ?, updated_at = CURRENT_TIMESTAMP WHERE provider_type = ?",
            ),
        )
        .bind(&req.name)
        .bind(&old_name)
        .execute(&state.db.pool)
        .await?;
        crate::relay::router::invalidate_channel_configs_cache();
        crate::api::plugins::notify_marketplace_data_changed(&state).await;
    }

    Ok(Json(provider))
}

pub async fn delete_provider(
    State(state): State<Arc<AppState>>,
    Path(id): Path<i64>,
) -> Result<Json<serde_json::Value>, AppError> {
    let old_name: Option<String> = sqlx::query_scalar(
        &state
            .db
            .format_query("SELECT name FROM channel_providers WHERE id = ?"),
    )
    .bind(id)
    .fetch_optional(&state.db.pool)
    .await?;

    if let Some(name) = old_name {
        sqlx::query(
            &state.db.format_query(
                "UPDATE channel_configs SET provider_type = '', updated_at = CURRENT_TIMESTAMP WHERE provider_type = ?",
            ),
        )
        .bind(&name)
        .execute(&state.db.pool)
        .await?;
    }

    sqlx::query(
        &state
            .db
            .format_query("DELETE FROM channel_providers WHERE id = ?"),
    )
    .bind(id)
    .execute(&state.db.pool)
    .await?;

    crate::relay::router::invalidate_channel_configs_cache();
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(serde_json::json!({ "success": true })))
}

const BATCH_IMPORT_MAX_ITEMS: usize = 2000;

#[derive(Debug, Deserialize)]
pub struct BatchImportChannelConfigsRequest {
    #[serde(default)]
    pub mode: Option<String>,
    pub items: Vec<BatchImportChannelConfigItem>,
}

#[derive(Debug, Deserialize)]
pub struct BatchImportChannelConfigItem {
    #[serde(default)]
    pub row_number: Option<i64>,
    #[serde(default)]
    pub yid: Option<String>,
    pub name: String,
    pub base_url: String,
    #[serde(default)]
    pub backup_base_urls: Option<Vec<String>>,
    #[serde(default)]
    pub api_key: Option<String>,
    #[serde(default)]
    pub provider_type: Option<String>,
    #[serde(default)]
    pub category_names: Option<Vec<String>>,
    #[serde(default)]
    pub upstream_system: Option<String>,
    #[serde(default)]
    pub rate: Option<f64>,
    #[serde(default)]
    pub priority: Option<i64>,
    #[serde(default)]
    pub weight: Option<i64>,
    #[serde(default)]
    pub status: Option<i64>,
    #[serde(default)]
    pub remark: Option<String>,
    #[serde(default)]
    pub sort_order: Option<i64>,
    #[serde(default)]
    pub quota_limit: Option<f64>,
    #[serde(default)]
    pub monthly_quota_limit: Option<f64>,
    #[serde(default)]
    pub weekly_quota_limit: Option<f64>,
    #[serde(default)]
    pub daily_quota_limit: Option<f64>,
    #[serde(default)]
    pub quota_billing_mode: Option<i64>,
    #[serde(default)]
    pub upstream_group: Option<String>,
    #[serde(default)]
    pub upstream_currency: Option<String>,
    #[serde(default)]
    pub site_currency: Option<String>,
    #[serde(default)]
    pub upstream_currency_rate: Option<f64>,
    #[serde(default)]
    pub upstream_sync_interval_minutes: Option<i64>,
    #[serde(default)]
    pub upstream_sync_rate_add: Option<f64>,
    #[serde(default)]
    pub upstream_sync_mode: Option<String>,
    #[serde(default)]
    pub upstream_user_id: Option<String>,
    #[serde(default)]
    pub upstream_access_token: Option<String>,
    #[serde(default)]
    pub volc_ak: Option<String>,
    #[serde(default)]
    pub volc_sk: Option<String>,
}

fn is_volcengine_base_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    !lower.is_empty()
        && (lower.contains("volces.com")
            || lower.contains("volcengineapi.com")
            || lower.contains("volcengine.com"))
}

/// 大小写不敏感匹配已知上游系统名称，返回规范名；留空返回空串
fn normalize_upstream_system(raw: &str) -> Result<String, &'static str> {
    let value = raw.trim();
    if value.is_empty() {
        return Ok(String::new());
    }
    crate::services::upstream_rate_sync::UPSTREAM_SYSTEMS
        .iter()
        .find(|&&known| known.eq_ignore_ascii_case(value))
        .map(|&known| known.to_string())
        .ok_or("不支持的上游系统（可选：兼容、官方、newapi、Tkeapi、火山引擎、阿里云）")
}

fn normalize_quota_limit(label: &str, value: f64) -> Result<f64, String> {
    if !value.is_finite() {
        return Err(format!("{label}数值无效"));
    }
    if (value + 1.0).abs() <= f64::EPSILON {
        return Ok(-1.0);
    }
    if value >= 0.0 {
        return Ok(value);
    }
    Err(format!("{label}不能小于 0（不限额请填 -1 或留空）"))
}

fn validate_quota_hierarchy(total: f64, month: f64, week: f64, day: f64) -> Result<(), String> {
    let total = normalize_quota_limit("总额度", total)?;
    let month = normalize_quota_limit("月额度", month)?;
    let week = normalize_quota_limit("周额度", week)?;
    let day = normalize_quota_limit("日额度", day)?;

    let check = |smaller: f64, larger: f64, msg: &str| -> Result<(), String> {
        if smaller >= 0.0 && larger >= 0.0 && smaller > larger {
            return Err(msg.to_string());
        }
        Ok(())
    };

    check(day, week, "日额度不能大于周额度")?;
    check(day, month, "日额度不能大于月额度")?;
    check(day, total, "日额度不能大于总额度")?;
    check(week, month, "周额度不能大于月额度")?;
    check(week, total, "周额度不能大于总额度")?;
    check(month, total, "月额度不能大于总额度")?;
    Ok(())
}

/// 在事务内存集合中分配唯一的 5 位渠道配置 YID（3xxxx），避免逐条 SELECT 查重
fn allocate_in_memory_yid(
    used: &mut std::collections::HashSet<String>,
) -> Result<String, AppError> {
    for _ in 0..32 {
        let num = rand::thread_rng().gen_range(0i64..10_000);
        let candidate = format!("3{num:04}");
        if used.insert(candidate.clone()) {
            return Ok(candidate);
        }
    }
    for num in 0i64..10_000 {
        let candidate = format!("3{num:04}");
        if used.insert(candidate.clone()) {
            return Ok(candidate);
        }
    }
    Err(AppError::BadRequest(
        "渠道配置预设 YID 号段已满，无法继续分配".into(),
    ))
}

/// 批量导入上游渠道配置预设（单事务全有或全无；不在此处同步请求外网拉取分组/余额，交由后台调度器异步执行）
pub async fn batch_import_channel_configs(
    State(state): State<Arc<AppState>>,
    Json(req): Json<BatchImportChannelConfigsRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    use std::collections::{HashMap, HashSet};

    if req.items.is_empty() {
        return Err(AppError::BadRequest("导入数据不能为空".into()));
    }
    if req.items.len() > BATCH_IMPORT_MAX_ITEMS {
        return Err(AppError::BadRequest(format!(
            "单次最多导入 {BATCH_IMPORT_MAX_ITEMS} 条上游渠道配置"
        )));
    }

    let create_only = req
        .mode
        .as_deref()
        .is_some_and(|m| m.trim().eq_ignore_ascii_case("create_only"));

    let managed_maps =
        crate::api::plugins::tkeapi_model_source::resale::load_managed_resource_maps(&state.db)
            .await;

    let mut tx = state.db.pool.begin().await?;

    // 保持库内原有敏感列为原始密文，避免未提交新密钥或主密钥异常时经解密再回写覆成空串；
    // 下方 encrypt_secret 对 enc:v1: 幂等透传，仅在导入了新明文或原列为历史明文时执行加密。
    let existing_configs: Vec<ChannelConfig> = sqlx::query_as(
        &state
            .db
            .format_query("SELECT * FROM channel_configs ORDER BY id ASC"),
    )
    .fetch_all(&mut *tx)
    .await?;

    let mut used_yids = HashSet::with_capacity(existing_configs.len() + req.items.len());
    let mut yid_map = HashMap::with_capacity(existing_configs.len());
    for cfg in existing_configs {
        let yid = cfg.yid.trim();
        if !yid.is_empty() {
            used_yids.insert(yid.to_string());
            yid_map.insert(yid.to_string(), cfg);
        }
    }

    let mut cat_map: HashMap<String, i64> = HashMap::new();
    for (cid, cname) in sqlx::query_as::<_, (i64, String)>(
        &state
            .db
            .format_query("SELECT id, name FROM channel_categories ORDER BY parent_id IS NOT NULL ASC, id ASC"),
    )
    .fetch_all(&mut *tx)
    .await?
    {
        let trimmed = cname.trim();
        if !trimmed.is_empty() {
            cat_map.entry(trimmed.to_string()).or_insert(cid);
        }
    }

    let mut provider_set: HashSet<String> = sqlx::query_as::<_, (String,)>(
        &state.db.format_query("SELECT name FROM channel_providers"),
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .filter_map(|(n,)| {
        let trimmed = n.trim();
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    })
    .collect();

    let mut seen_batch_yids = HashSet::new();
    let mut created_count: i64 = 0;
    let mut updated_count: i64 = 0;
    let mut created_categories: i64 = 0;
    let mut created_providers: i64 = 0;
    let mut updated_configs: Vec<ChannelConfig> = Vec::new();

    for (idx, item) in req.items.into_iter().enumerate() {
        let row_no = item.row_number.unwrap_or((idx as i64) + 2);
        let row_err = |msg: &str| AppError::BadRequest(format!("第 {row_no} 行：{msg}"));

        let name = item.name.trim();
        if name.is_empty() {
            return Err(row_err("配置名称不能为空"));
        }
        let base_url = item.base_url.trim();
        if base_url.is_empty() {
            return Err(row_err("端点基础地址不能为空"));
        }
        if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
            return Err(row_err("端点基础地址必须以 http:// 或 https:// 开头"));
        }
        if item
            .provider_type
            .as_deref()
            .is_some_and(|pt| pt.trim() == "high_availability_group")
        {
            return Err(row_err(
                "服务商名称不可使用系统保留字 high_availability_group",
            ));
        }
        if item.rate.is_some_and(|r| !r.is_finite() || r < 0.0) {
            return Err(row_err("渠道倍率不能小于 0"));
        }
        if item.priority.is_some_and(|p| p < 0) {
            return Err(row_err("默认优先级不能小于 0"));
        }
        if item.weight.is_some_and(|w| w < 1) {
            return Err(row_err("默认权重不能小于 1"));
        }
        if item.status.is_some_and(|s| s != 0 && s != 1) {
            return Err(row_err("状态仅支持 1(启用) 或 0(禁用)"));
        }
        if item
            .upstream_currency_rate
            .is_some_and(|cr| !cr.is_finite() || cr <= 0.0)
        {
            return Err(row_err("换算汇率必须大于 0"));
        }

        let normalized_system = item
            .upstream_system
            .as_deref()
            .map(normalize_upstream_system)
            .transpose()
            .map_err(row_err)?;

        let resolved_categories = if let Some(names) = item.category_names {
            let mut cat_ids = Vec::with_capacity(names.len());
            for raw_cat in names {
                let cname = raw_cat.trim();
                if cname.is_empty() {
                    continue;
                }
                let cid = if let Some(&existing_id) = cat_map.get(cname) {
                    existing_id
                } else {
                    let new_id: i64 = sqlx::query_scalar(
                        &state.db.format_query(
                            "INSERT INTO channel_categories (name, name_en, sort_order, is_active, is_system) \
                             VALUES (?, '', 0, 1, 0) RETURNING id",
                        ),
                    )
                    .bind(cname)
                    .fetch_one(&mut *tx)
                    .await?;
                    cat_map.insert(cname.to_string(), new_id);
                    created_categories += 1;
                    new_id
                };
                cat_ids.push(cid);
            }
            Some(sanitize_category_ids(Some(cat_ids), None))
        } else {
            None
        };

        if let Some(pt) = item
            .provider_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !provider_set.contains(pt) {
                let res = sqlx::query(&state.db.format_query(
                    "INSERT INTO channel_providers (name, name_en, sort_order, is_active) \
                     VALUES (?, '', 0, 1) ON CONFLICT (name) DO NOTHING",
                ))
                .bind(pt)
                .execute(&mut *tx)
                .await?;
                provider_set.insert(pt.to_string());
                if res.rows_affected() > 0 {
                    created_providers += 1;
                }
            }
        }

        let target_yid = (!create_only)
            .then_some(item.yid.as_deref())
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let existing_cfg = if let Some(yid) = target_yid {
            if !seen_batch_yids.insert(yid.to_string()) {
                return Err(row_err(&format!("YID「{yid}」在文件内重复")));
            }
            let Some(cfg) = yid_map.remove(yid) else {
                return Err(row_err(&format!(
                    "YID「{yid}」不存在（新增请清空 YID，或切为「全部作为新增」）"
                )));
            };
            if managed_maps.resolve_config(cfg.id, &cfg.yid).is_some() {
                return Err(row_err(
                    "该上游渠道由「TKEAPI模型源运营」插件自动托管，仅支持只读查看，不可导入覆盖",
                ));
            }
            Some(cfg)
        } else {
            None
        };

        // 统一合并导入字段与已有预设/新增默认值；含 ****** 掩码或留空的密钥自动保留原值防覆盖
        let ex = existing_cfg.as_ref();
        let backup_base_urls_json = match item.backup_base_urls.as_deref() {
            Some(raw_list) => {
                let normalized = crate::relay::domain_pool::normalize_backup_base_urls(
                    base_url, raw_list, false,
                )
                .map_err(|msg| row_err(&msg))?;
                serde_json::to_string(&normalized).unwrap_or_else(|_| "[]".to_string())
            }
            None => match ex {
                Some(c) => {
                    let existing_backups = c.parsed_backup_base_urls();
                    let deduped = crate::relay::domain_pool::normalize_backup_base_urls(
                        base_url,
                        &existing_backups,
                        false,
                    )
                    .unwrap_or(existing_backups);
                    serde_json::to_string(&deduped).unwrap_or_else(|_| "[]".to_string())
                }
                None => "[]".to_string(),
            },
        };
        let provider_type = item
            .provider_type
            .as_deref()
            .map(str::trim)
            .or_else(|| ex.map(|c| c.provider_type.as_str()))
            .unwrap_or_default()
            .to_string();
        let api_key = resolve_api_key(
            item.api_key.as_deref(),
            ex.map_or("", |c| c.api_key.as_str()),
        );
        let remark = match item.remark.as_deref() {
            Some(r) => Some(r.trim()).filter(|s| !s.is_empty()).map(str::to_string),
            None => ex.and_then(|c| c.remark.clone()),
        };
        let sort_order = item
            .sort_order
            .or_else(|| ex.map(|c| c.sort_order))
            .unwrap_or(0);
        let rate = item
            .rate
            .map(sanitize_rate)
            .or_else(|| ex.map(|c| c.rate))
            .unwrap_or(1.0);
        let priority = item
            .priority
            .or_else(|| ex.map(|c| c.priority))
            .unwrap_or(0);
        let weight = item.weight.or_else(|| ex.map(|c| c.weight)).unwrap_or(1);
        let status = match item.status {
            Some(0) => 0,
            Some(_) => 1,
            None => ex.map_or(1, |c| c.status),
        };
        let (category_id, category_ids) = resolved_categories.unwrap_or_else(|| {
            ex.map_or_else(
                || (None, "[]".to_string()),
                |c| (c.category_id, c.category_ids.clone()),
            )
        });

        let quota_limit = item
            .quota_limit
            .or_else(|| ex.map(|c| c.quota_limit))
            .unwrap_or(-1.0);
        let monthly_quota_limit = item
            .monthly_quota_limit
            .or_else(|| ex.map(|c| c.monthly_quota_limit))
            .unwrap_or(-1.0);
        let weekly_quota_limit = item
            .weekly_quota_limit
            .or_else(|| ex.map(|c| c.weekly_quota_limit))
            .unwrap_or(-1.0);
        let daily_quota_limit = item
            .daily_quota_limit
            .or_else(|| ex.map(|c| c.daily_quota_limit))
            .unwrap_or(-1.0);
        let quota_billing_mode = crate::models::channel_quota::normalize_quota_billing_mode(
            item.quota_billing_mode
                .or_else(|| ex.map(|c| c.quota_billing_mode))
                .unwrap_or(0),
        );

        validate_quota_hierarchy(
            quota_limit,
            monthly_quota_limit,
            weekly_quota_limit,
            daily_quota_limit,
        )
        .map_err(|msg| row_err(&msg))?;

        let mut upstream_system = normalized_system
            .unwrap_or_else(|| ex.map(|c| c.upstream_system.clone()).unwrap_or_default());
        if upstream_system.is_empty() && is_volcengine_base_url(base_url) {
            upstream_system = "火山引擎".to_string();
        }
        let upstream_group = item
            .upstream_group
            .as_deref()
            .map(sanitize_upstream_group)
            .or_else(|| ex.map(|c| c.upstream_group.clone()))
            .unwrap_or_default();
        let upstream_sync_interval_minutes = item
            .upstream_sync_interval_minutes
            .map(sanitize_sync_interval)
            .or_else(|| ex.map(|c| c.upstream_sync_interval_minutes))
            .unwrap_or(0);
        let upstream_sync_rate_add = item
            .upstream_sync_rate_add
            .map(sanitize_rate_add)
            .or_else(|| ex.map(|c| c.upstream_sync_rate_add))
            .unwrap_or(0.0);
        let upstream_sync_mode = item
            .upstream_sync_mode
            .as_deref()
            .map(sanitize_sync_mode)
            .or_else(|| ex.map(|c| sanitize_sync_mode(&c.upstream_sync_mode)))
            .unwrap_or_else(|| sanitize_sync_mode(""));
        let upstream_currency = item
            .upstream_currency
            .as_deref()
            .map(sanitize_currency)
            .or_else(|| ex.map(|c| c.upstream_currency.clone()))
            .unwrap_or_default();
        let site_currency = item
            .site_currency
            .as_deref()
            .map(sanitize_currency)
            .or_else(|| ex.map(|c| c.site_currency.clone()))
            .unwrap_or_default();
        let upstream_currency_rate = item
            .upstream_currency_rate
            .map(sanitize_currency_rate)
            .or_else(|| ex.map(|c| c.upstream_currency_rate))
            .unwrap_or(1.0);
        let upstream_user_id = item
            .upstream_user_id
            .as_deref()
            .map(|u| u.trim().to_string())
            .or_else(|| ex.map(|c| c.upstream_user_id.clone()))
            .unwrap_or_default();
        let upstream_access_token = resolve_api_key(
            item.upstream_access_token.as_deref(),
            ex.map_or("", |c| c.upstream_access_token.as_str()),
        );
        let volc_ak = resolve_api_key(
            item.volc_ak.as_deref(),
            ex.map_or("", |c| c.volc_ak.as_str()),
        );
        let volc_sk = resolve_api_key(
            item.volc_sk.as_deref(),
            ex.map_or("", |c| c.volc_sk.as_str()),
        );
        let enc_api_key = crate::auth::upstream_crypto::encrypt_secret(&api_key)?;
        let enc_access_token =
            crate::auth::upstream_crypto::encrypt_secret(&upstream_access_token)?;
        let enc_volc_ak = crate::auth::upstream_crypto::encrypt_secret(&volc_ak)?;
        let enc_volc_sk = crate::auth::upstream_crypto::encrypt_secret(&volc_sk)?;

        if let Some(mut cfg) = existing_cfg {
            sqlx::query(
                &state.db.format_query(
                    "UPDATE channel_configs SET name = ?, provider_type = ?, base_url = ?, backup_base_urls = ?, api_key = ?, remark = ?, \
                     sort_order = ?, rate = ?, priority = ?, weight = ?, quota_limit = ?, daily_quota_limit = ?, \
                     weekly_quota_limit = ?, monthly_quota_limit = ?, quota_billing_mode = ?, status = ?, category_id = ?, category_ids = ?, \
                     upstream_system = ?, upstream_group = ?, upstream_sync_interval_minutes = ?, upstream_sync_rate_add = ?, \
                     upstream_sync_mode = ?, \
                     upstream_currency = ?, site_currency = ?, upstream_currency_rate = ?, upstream_user_id = ?, \
                     upstream_access_token = ?, volc_ak = ?, volc_sk = ?, updated_at = CURRENT_TIMESTAMP \
                     WHERE id = ?",
                ),
            )
            .bind(name)
            .bind(&provider_type)
            .bind(base_url)
            .bind(&backup_base_urls_json)
            .bind(&enc_api_key)
            .bind(&remark)
            .bind(sort_order)
            .bind(rate)
            .bind(priority)
            .bind(weight)
            .bind(quota_limit)
            .bind(daily_quota_limit)
            .bind(weekly_quota_limit)
            .bind(monthly_quota_limit)
            .bind(quota_billing_mode)
            .bind(status)
            .bind(category_id)
            .bind(&category_ids)
            .bind(&upstream_system)
            .bind(&upstream_group)
            .bind(upstream_sync_interval_minutes)
            .bind(upstream_sync_rate_add)
            .bind(&upstream_sync_mode)
            .bind(&upstream_currency)
            .bind(&site_currency)
            .bind(upstream_currency_rate)
            .bind(&upstream_user_id)
            .bind(&enc_access_token)
            .bind(&enc_volc_ak)
            .bind(&enc_volc_sk)
            .bind(cfg.id)
            .execute(&mut *tx)
            .await?;

            cfg.rate = rate;
            cfg.priority = priority;
            cfg.weight = weight;
            updated_configs.push(cfg);
            updated_count += 1;
        } else {
            let new_yid = allocate_in_memory_yid(&mut used_yids)?;
            sqlx::query(
                &state.db.format_query(
                    "INSERT INTO channel_configs (name, provider_type, base_url, backup_base_urls, api_key, remark, yid, sort_order, \
                     rate, priority, weight, quota_limit, daily_quota_limit, weekly_quota_limit, monthly_quota_limit, \
                     daily_reset_hour, daily_reset_minute, daily_reset_cooldown_minutes, quota_billing_mode, status, category_id, category_ids, \
                     upstream_system, upstream_group, upstream_sync_interval_minutes, upstream_sync_rate_add, \
                     upstream_sync_mode, \
                     upstream_currency, site_currency, upstream_currency_rate, upstream_user_id, upstream_access_token, \
                     volc_ak, volc_sk) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0, 0, 0, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                ),
            )
            .bind(name)
            .bind(&provider_type)
            .bind(base_url)
            .bind(&backup_base_urls_json)
            .bind(&enc_api_key)
            .bind(&remark)
            .bind(&new_yid)
            .bind(sort_order)
            .bind(rate)
            .bind(priority)
            .bind(weight)
            .bind(quota_limit)
            .bind(daily_quota_limit)
            .bind(weekly_quota_limit)
            .bind(monthly_quota_limit)
            .bind(quota_billing_mode)
            .bind(status)
            .bind(category_id)
            .bind(&category_ids)
            .bind(&upstream_system)
            .bind(&upstream_group)
            .bind(upstream_sync_interval_minutes)
            .bind(upstream_sync_rate_add)
            .bind(&upstream_sync_mode)
            .bind(&upstream_currency)
            .bind(&site_currency)
            .bind(upstream_currency_rate)
            .bind(&upstream_user_id)
            .bind(&enc_access_token)
            .bind(&enc_volc_ak)
            .bind(&enc_volc_sk)
            .execute(&mut *tx)
            .await?;

            created_count += 1;
        }
    }

    // 同步绑定了已更新预设的单渠道分组（倍率/优先级/权重），并收集受影响的分组 AID 以重置熔断态
    let mut affected_group_aids: Vec<String> = Vec::new();
    if !updated_configs.is_empty() {
        let updated_by_id: HashMap<i64, &ChannelConfig> =
            updated_configs.iter().map(|c| (c.id, c)).collect();
        let updated_ids: Vec<i64> = updated_by_id.keys().copied().collect();

        let referring_channels: Vec<crate::models::Channel> = sqlx::query_as(
            &state
                .db
                .format_query("SELECT * FROM channels WHERE preset_id = ANY(?)"),
        )
        .bind(&updated_ids)
        .fetch_all(&mut *tx)
        .await?;

        for referring_ch in referring_channels {
            if let Some(aid) = &referring_ch.group_aid {
                affected_group_aids.push(aid.clone());
            }
            if referring_ch.provider_type == "high_availability_group" {
                continue;
            }
            let Some(cfg) = referring_ch
                .preset_id
                .and_then(|pid| updated_by_id.get(&pid))
            else {
                continue;
            };
            let resolved = referring_ch.resolve_upstream_config(cfg);
            if (referring_ch.rate - resolved.rate).abs() > f64::EPSILON
                || referring_ch.priority != resolved.priority
                || referring_ch.weight != resolved.weight
            {
                sqlx::query(&state.db.format_query(
                    "UPDATE channels SET rate = ?, priority = ?, weight = ? WHERE id = ?",
                ))
                .bind(resolved.rate)
                .bind(resolved.priority)
                .bind(resolved.weight)
                .bind(referring_ch.id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    tx.commit().await?;

    if !updated_configs.is_empty() {
        let suffixes: Vec<String> = updated_configs
            .iter()
            .map(|c| format!("_config_{}", c.id))
            .collect();
        crate::relay::ha::retain_melted_and_wake(&state, |k| {
            !suffixes.iter().any(|s| k.ends_with(s))
        });
        for aid in affected_group_aids {
            crate::relay::ha::clear_melted_and_wake(&state, &aid);
        }
        crate::relay::router::invalidate_channel_cache();
    }

    crate::relay::router::invalidate_channel_configs_cache();
    if updated_configs.len() == 1 {
        crate::relay::channel_quota::sync_config_quota_bindings(&state, updated_configs[0].id)
            .await;
    } else if updated_configs.len() > 1 {
        crate::relay::channel_quota::patrol_all_config_quota_bindings(state.clone()).await;
    }
    crate::api::plugins::notify_marketplace_data_changed(&state).await;

    Ok(Json(serde_json::json!({
        "success": true,
        "created": created_count,
        "updated": updated_count,
        "created_categories": created_categories,
        "created_providers": created_providers,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_upstream_system() {
        assert_eq!(normalize_upstream_system("").unwrap(), "");
        assert_eq!(normalize_upstream_system("  newapi ").unwrap(), "newapi");
        assert_eq!(normalize_upstream_system("NewAPI").unwrap(), "newapi");
        assert_eq!(normalize_upstream_system("tkeapi").unwrap(), "Tkeapi");
        assert_eq!(normalize_upstream_system("火山引擎").unwrap(), "火山引擎");
        assert!(normalize_upstream_system("unknown_sys").is_err());
    }

    #[test]
    fn test_resolve_api_key_preserves_masked_and_empty_secrets() {
        assert_eq!(
            resolve_api_key(None, "sk-origin-secret"),
            "sk-origin-secret"
        );
        assert_eq!(
            resolve_api_key(Some("   "), "sk-origin-secret"),
            "sk-origin-secret"
        );
        assert_eq!(
            resolve_api_key(Some("sk-o******cret"), "sk-origin-secret"),
            "sk-origin-secret"
        );
        assert_eq!(
            resolve_api_key(Some("******"), "sk-origin-secret"),
            "sk-origin-secret"
        );
        assert_eq!(resolve_api_key(Some("******"), ""), "");
        assert_eq!(
            resolve_api_key(Some(" sk-new-key "), "sk-origin-secret"),
            "sk-new-key"
        );
    }

    #[test]
    fn test_validate_quota_hierarchy_rules() {
        assert!(validate_quota_hierarchy(-1.0, -1.0, -1.0, -1.0).is_ok());
        assert!(validate_quota_hierarchy(1000.0, 300.0, 100.0, 20.0).is_ok());
        assert!(validate_quota_hierarchy(-1.0, 300.0, -1.0, 50.0).is_ok());
        assert_eq!(
            validate_quota_hierarchy(100.0, 200.0, -1.0, -1.0).unwrap_err(),
            "月额度不能大于总额度"
        );
        assert_eq!(
            validate_quota_hierarchy(-1.0, 100.0, -1.0, 120.0).unwrap_err(),
            "日额度不能大于月额度"
        );
        assert!(validate_quota_hierarchy(-2.0, -1.0, -1.0, -1.0).is_err());
        assert!(validate_quota_hierarchy(-0.5, -1.0, -1.0, -1.0).is_err());
    }

    #[test]
    fn test_allocate_in_memory_yid_uniqueness() {
        let mut used = std::collections::HashSet::new();
        let first = allocate_in_memory_yid(&mut used).unwrap();
        let second = allocate_in_memory_yid(&mut used).unwrap();
        assert_eq!(first.len(), 5);
        assert!(first.starts_with('3'));
        assert_ne!(first, second);
        assert!(used.contains(&first));
        assert!(used.contains(&second));
    }

    #[test]
    fn test_is_volcengine_base_url() {
        assert!(is_volcengine_base_url("https://ark.cn-beijing.volces.com"));
        assert!(is_volcengine_base_url("https://visual.volcengineapi.com"));
        assert!(!is_volcengine_base_url("https://api.openai.com"));
    }
}
