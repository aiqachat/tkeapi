/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! Relay: GET /v1/balance, /v1/logs, /v1/task_logs
//! 平台 API 单令牌只读自查接口，通过 API Key (`sk-xxx`) 鉴权，严格限定在当前令牌自身配额、配置与自身调用记录，禁止越权访问主账户钱包或其他令牌数据。

use crate::api::logs::{query_scoped_api_logs, ApiScopedLogQuery, ScopedApiLogOwner};
use crate::api::plugins::site_advanced_api::{format_raw_ts_for_site, load_site_time_format_ctx};
use crate::api::task_logs::{query_scoped_api_task_logs, ApiScopedTaskLogQuery};
use crate::auth::token_crypto::resolve_open_api_masked_token_key;
use crate::error::{AppError, AppResult};
use crate::models::ApiToken;
use crate::relay::quota_memory::TokenQuotaSnapshot;
use crate::AppState;
use axum::{
    extract::{Extension, Query, State},
    Json,
};
use std::sync::Arc;

#[inline]
fn calc_period_remain(limit: f64, used: f64) -> (bool, f64) {
    if limit < 0.0 {
        (true, -1.0)
    } else {
        (false, crate::money::round_money((limit - used).max(0.0)))
    }
}

fn build_token_balance_payload(
    token: &ApiToken,
    snap: TokenQuotaSnapshot,
    site_tz: chrono_tz::Tz,
    show_tz: bool,
) -> serde_json::Value {
    let (unlimited_quota, remain_balance) = calc_period_remain(token.quota_limit, snap.total_used);
    let (unlimited_daily, daily_remain) =
        calc_period_remain(token.daily_quota_limit, snap.daily_used);
    let (unlimited_weekly, weekly_remain) =
        calc_period_remain(token.weekly_quota_limit, snap.weekly_used);
    let (unlimited_monthly, monthly_remain) =
        calc_period_remain(token.monthly_quota_limit, snap.monthly_used);
    let unlimited_count = token.usage_limit < 0;
    let remain_count = if unlimited_count {
        -1
    } else {
        (token.usage_limit - snap.usage_used).max(0)
    };
    let allowed_models: Vec<String> = token.get_allowed_models();
    let expires_at = token
        .expires_at
        .as_ref()
        .map(|ts| format_raw_ts_for_site(ts.as_str(), site_tz, show_tz));
    let last_used_at = token
        .last_used_at
        .as_ref()
        .map(|ts| format_raw_ts_for_site(ts.as_str(), site_tz, show_tz));

    serde_json::json!({
        "success": true,
        "kid": token.kid.as_deref().unwrap_or(""),
        "name": token.name,
        "token_key": resolve_open_api_masked_token_key(token),
        "is_active": token.is_active,
        "high_availability": token.high_availability,
        "rps_limit": token.rps_limit,
        "rpm_limit": token.rpm_limit,
        "allowed_models": allowed_models,
        "allowed_ips": token.allowed_ips,
        "quota_limit": crate::money::round_money(token.quota_limit),
        "remain_balance": remain_balance,
        "used_balance": crate::money::round_money(snap.total_used),
        "unlimited_quota": unlimited_quota,
        "daily_quota_limit": crate::money::round_money(token.daily_quota_limit),
        "daily_used_balance": crate::money::round_money(snap.daily_used),
        "daily_remain_balance": daily_remain,
        "unlimited_daily_quota": unlimited_daily,
        "weekly_quota_limit": crate::money::round_money(token.weekly_quota_limit),
        "weekly_used_balance": crate::money::round_money(snap.weekly_used),
        "weekly_remain_balance": weekly_remain,
        "unlimited_weekly_quota": unlimited_weekly,
        "monthly_quota_limit": crate::money::round_money(token.monthly_quota_limit),
        "monthly_used_balance": crate::money::round_money(snap.monthly_used),
        "monthly_remain_balance": monthly_remain,
        "unlimited_monthly_quota": unlimited_monthly,
        "quota_billing_mode": crate::models::channel_quota::normalize_quota_billing_mode(
            token.quota_billing_mode,
        ),
        "usage_limit": token.usage_limit,
        "usage_used": snap.usage_used,
        "remain_count": remain_count,
        "unlimited_count": unlimited_count,
        "expires_at": expires_at,
        "last_used_at": last_used_at,
        "created_at": format_raw_ts_for_site(token.created_at.as_str(), site_tz, show_tz),
    })
}

/// GET /v1/balance — 查询当前令牌（API Key）自身的实时配额、周期额度、次数配额与脱敏配置详情（绝不暴露所属主账户总余额或内部主键）
pub async fn token_balance(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
) -> AppResult<Json<serde_json::Value>> {
    let ((site_tz, show_tz), timedisplay) = tokio::join!(
        load_site_time_format_ctx(&state.db),
        crate::relay::relay_settings::get_cached_user_timedisplay(&state.db, &token.user_id),
    );
    let snap = state.quota_memory.snapshot_all(&token, &timedisplay);
    Ok(Json(build_token_balance_payload(
        &token, snap, site_tz, show_tz,
    )))
}

/// GET /v1/logs — 查询当前令牌（`sk-xxx`）自身产生的大模型调用记录与汇总统计（硬锁死 `token_id = token.id`）
pub async fn token_logs(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Query(query): Query<ApiScopedLogQuery>,
) -> AppResult<Json<serde_json::Value>> {
    if token.id <= 0 {
        return Err(AppError::Forbidden("当前令牌不支持查询调用日志".into()));
    }
    let rate_key = format!("v1_token_logs:{}", token.id);
    if !state.rate_limiter.check_heavy_query(&rate_key, 30) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }
    let resp = query_scoped_api_logs(
        &state,
        ScopedApiLogOwner::SingleToken {
            user_id: &token.user_id,
            token_id: token.id,
        },
        &query,
    )
    .await?;
    Ok(Json(resp))
}

/// GET /v1/task_logs — 查询当前令牌（`sk-xxx`）自身产生的异步任务记录（硬锁死 `token_id = token.id`）
pub async fn token_task_logs(
    State(state): State<Arc<AppState>>,
    Extension(token): Extension<ApiToken>,
    Query(query): Query<ApiScopedTaskLogQuery>,
) -> AppResult<Json<serde_json::Value>> {
    if token.id <= 0 {
        return Err(AppError::Forbidden("当前令牌不支持查询任务日志".into()));
    }
    let rate_key = format!("v1_token_tasks:{}", token.id);
    if !state.rate_limiter.check_heavy_query(&rate_key, 60) {
        return Err(AppError::TooManyRequests("查询过于频繁，请稍后再试".into()));
    }
    let resp = query_scoped_api_task_logs(
        &state,
        ScopedApiLogOwner::SingleToken {
            user_id: &token.user_id,
            token_id: token.id,
        },
        &query,
    )
    .await?;
    Ok(Json(resp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time_system::DbTs;

    fn sample_token() -> ApiToken {
        ApiToken {
            id: 42,
            user_id: "u_secret".to_string(),
            team_id: 0,
            token_key: format!("{}{}", "sk-", "1234567890abcdef1234567890abcdef"),
            token_key_enc: String::new(),
            token_key_masked: "sk-123456****abcdef".to_string(),
            kid: Some("880042".to_string()),
            name: "prod-sub-key".to_string(),
            quota_limit: 100.0,
            quota_used: 12.5,
            allowed_models: r#"["gpt-4o"]"#.to_string(),
            allowed_ips: "10.0.0.1".to_string(),
            rps_limit: 5,
            rpm_limit: 60,
            expires_at: None,
            is_active: 1,
            created_at: DbTs::new("2026-11-01T00:00:00Z"),
            updated_at: DbTs::new("2026-11-01T00:00:00Z"),
            last_used_at: None,
            only_playground: 0,
            only_playground_2026: 0,
            token_type: "standard".into(),
            high_availability: 1,
            daily_quota_limit: 20.0,
            daily_quota_used: 3.5,
            weekly_quota_limit: -1.0,
            weekly_quota_used: 0.0,
            monthly_quota_limit: 50.0,
            monthly_quota_used: 10.0,
            usage_limit: 1000,
            usage_used: 25,
            last_reset_day: None,
            last_reset_week: None,
            last_reset_month: None,
            quota_billing_mode: 0,
            current_daily_quota_used: None,
            current_weekly_quota_used: None,
            current_monthly_quota_used: None,
            unavailable_reason: None,
            hosting_route_mode: 0,
            hosting_route_id: None,
        }
    }

    #[test]
    fn quota_payload_computes_token_self_limits_without_account_leak() {
        let token = sample_token();
        let snap = TokenQuotaSnapshot {
            total_used: 12.5,
            daily_used: 3.5,
            weekly_used: 8.0,
            monthly_used: 10.0,
            usage_used: 25,
        };
        let payload = build_token_balance_payload(&token, snap, chrono_tz::Asia::Shanghai, true);
        assert_eq!(payload["success"], true);
        assert_eq!(payload["kid"], "880042");
        assert_eq!(payload["name"], "prod-sub-key");
        assert_eq!(payload["token_key"], "sk-1234****cdef");
        assert_eq!(payload["is_active"], 1);
        assert_eq!(payload["high_availability"], 1);
        assert_eq!(payload["rps_limit"], 5);
        assert_eq!(payload["rpm_limit"], 60);
        assert_eq!(payload["allowed_models"], serde_json::json!(["gpt-4o"]));
        assert_eq!(payload["allowed_ips"], "10.0.0.1");
        assert_eq!(payload["remain_balance"], 87.5);
        assert_eq!(payload["used_balance"], 12.5);
        assert_eq!(payload["unlimited_quota"], false);
        assert_eq!(payload["daily_remain_balance"], 16.5);
        assert_eq!(payload["unlimited_daily_quota"], false);
        assert_eq!(payload["weekly_remain_balance"], -1.0);
        assert_eq!(payload["unlimited_weekly_quota"], true);
        assert_eq!(payload["monthly_remain_balance"], 40.0);
        assert_eq!(payload["unlimited_monthly_quota"], false);
        assert_eq!(payload["remain_count"], 975);
        assert_eq!(payload["unlimited_count"], false);
        assert_eq!(payload["created_at"], "2026-11-01 08:00:00 (UTC+8)");
        assert!(payload["expires_at"].is_null());
        assert!(payload["last_used_at"].is_null());
        assert!(payload.get("id").is_none());
        assert!(payload.get("user_id").is_none());
        assert!(payload.get("balance").is_none());
    }
}
