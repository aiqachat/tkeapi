/*
 * tkeapi (tokensbyte) opensource
 * © 2026 tkeapi.com
 * @copyright      Copyright netbcloud/wstianxia
 * @license        AGPL-3.0 (https://www.tkeapi.com/)
 */

//! 上游同账号调用密钥校验、插件专用密钥自动签发/同步/额度管理与可用性判定。

use chrono::Utc;
use serde_json::{json, Value};

use super::client::{
    extract_remote_error_message, mask_source_key, normalize_tkeapi_backup_origins,
    normalize_tkeapi_origin, parse_optional_db_ts, read_capped_body,
    resolve_account_key_unauthorized_message, send_source_request_failover, source_http_client,
    validate_tkeapi_origins,
};
use super::managed::sync_managed_channel_for_source;
use super::types::{
    LlmKeyVerifyResult, RemoteLlmTokenDetail, ResetRemoteLlmTokenUsageRequest,
    TkeapiModelSourceRow, UpdateRemoteLlmTokenRequest, VerifiedLlmTokenInfo,
    MAX_ACCOUNT_BODY_BYTES, REQUEST_TIMEOUT,
};
use crate::error::{AppError, AppResult};
use crate::time_system::DbTs;
use crate::AppState;

pub fn normalize_llm_api_key(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("Bearer ")
        .or_else(|| trimmed.strip_prefix("bearer "))
        .unwrap_or(trimmed)
        .trim();
    if stripped.is_empty() {
        return Ok(String::new());
    }
    if stripped.len() > 256 || stripped.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::BadRequest(
            "大模型调用 API 密钥格式无效".to_string(),
        ));
    }
    Ok(stripped.to_string())
}

pub(crate) fn parse_allowed_models(raw: &str) -> Vec<String> {
    serde_json::from_str::<Vec<String>>(raw)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        })
        .collect()
}

pub(crate) fn allowed_models_match(allowed: &[String], remote_model_id: &str) -> bool {
    allowed.is_empty() || allowed.iter().any(|m| m == "*" || m == remote_model_id.trim())
}

/// 判断调用密钥的白名单是否允许某个上游 `model_id`（空白名单代表全部允许）。
#[cfg(test)]
pub fn llm_token_allows_model(allowed_models_json: &str, remote_model_id: &str) -> bool {
    allowed_models_match(&parse_allowed_models(allowed_models_json), remote_model_id)
}

/// 强制通过上游 `POST /api/open/v1/tokens/verify` 校验 `llm_api_key` 与 `account_api_key` 同账号（支持多域名容灾）。
pub async fn verify_remote_llm_api_key(
    origins: &[String],
    account_api_key: &str,
    llm_api_key: &str,
) -> AppResult<LlmKeyVerifyResult> {
    let (chosen_origin, resp) = send_source_request_failover(origins, true, |origin| {
        let url = format!("{origin}/api/open/v1/tokens/verify");
        source_http_client()
            .post(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {account_api_key}"),
            )
            .header("X-Account-Api-Key", account_api_key)
            .json(&json!({ "api_key": llm_api_key }))
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| AppError::BadRequest(format!("校验同账号调用密钥失败: {e}")))?;

    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND
        || status == reqwest::StatusCode::METHOD_NOT_ALLOWED
    {
        return Ok(LlmKeyVerifyResult {
            supported: false,
            exists: false,
            same_account: false,
            usable: false,
            reason: "上游站点尚未升级 /api/open/v1/tokens/verify 接口，无法完成同账号强校验，请先升级上游站点".to_string(),
            token: None,
        });
    }
    let body = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES)
        .await
        .map_err(AppError::BadRequest)?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::BadRequest(
            resolve_account_key_unauthorized_message(&chosen_origin, account_api_key, &body).await,
        ));
    }
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "上游校验同账号调用密钥返回异常：{}",
            extract_remote_error_message(status, &body)
        )));
    }
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("解析上游密钥校验响应失败: {e}")))?;

    let exists = val.get("exists").and_then(Value::as_bool).unwrap_or(false);
    let same_account = val
        .get("same_account")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let usable = val.get("usable").and_then(Value::as_bool).unwrap_or(false);
    let reason = val
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let token = val
        .get("token")
        .filter(|t| t.is_object())
        .and_then(|t| serde_json::from_value::<VerifiedLlmTokenInfo>(t.clone()).ok());

    Ok(LlmKeyVerifyResult {
        supported: true,
        exists,
        same_account,
        usable,
        reason,
        token,
    })
}

/// 严格校验结果：必须上游支持、同账号且可用，否则直接返回明确报错拒绝绑定。
pub fn ensure_verified_same_account(res: &LlmKeyVerifyResult) -> AppResult<&VerifiedLlmTokenInfo> {
    if !res.supported {
        return Err(AppError::BadRequest(res.reason.clone()));
    }
    if !res.exists {
        return Err(AppError::BadRequest(if res.reason.is_empty() {
            "未在上游站点找到该大模型调用 API 密钥".to_string()
        } else {
            res.reason.clone()
        }));
    }
    if !res.same_account {
        return Err(AppError::BadRequest(if res.reason.is_empty() {
            "校验不通过：大模型调用 API 密钥与账户权限密钥不属于同一账号".to_string()
        } else {
            res.reason.clone()
        }));
    }
    if !res.usable {
        return Err(AppError::BadRequest(if res.reason.is_empty() {
            "该同账号大模型调用 API 密钥当前不可用（已停用/过期/额度耗尽）".to_string()
        } else {
            res.reason.clone()
        }));
    }
    res.token
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("上游未返回有效密钥信息".to_string()))
}

/// 一键在上游同账号下创建插件专用大模型调用密钥（统一走上游 `POST /api/open/v1/tokens` 并携带 `token_type: "model_source"`，支持多域名容灾）。
/// 新版上游按 `token_type = "model_source"` 签发隔离的插件专用密钥，旧版上游自动忽略未知字段平滑签发常规调用密钥；
/// 完整明文 `token_key` 仅在创建响应中返回一次。
pub async fn generate_remote_llm_api_key(
    origins: &[String],
    account_api_key: &str,
    token_name: &str,
) -> AppResult<(String, VerifiedLlmTokenInfo)> {
    let clean_name = sanitize_legacy_remote_token_name(token_name);
    let (chosen_origin, resp) = send_source_request_failover(origins, false, |origin| {
        let url = format!("{origin}/api/open/v1/tokens");
        source_http_client()
            .post(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {account_api_key}"),
            )
            .header("X-Account-Api-Key", account_api_key)
            .json(&json!({
                "name": clean_name,
                "token_type": crate::api::tokens::TOKEN_TYPE_MODEL_SOURCE,
                "quota_limit": -1.0,
                "is_active": 1,
            }))
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| AppError::BadRequest(format!("请求上游创建插件调用密钥失败: {e}")))?;

    let status = resp.status();
    let body = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES)
        .await
        .map_err(AppError::BadRequest)?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::BadRequest(
            resolve_account_key_unauthorized_message(&chosen_origin, account_api_key, &body).await,
        ));
    }
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "上游创建插件调用密钥失败：{}",
            extract_remote_error_message(status, &body)
        )));
    }
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("解析上游创建密钥响应失败: {e}")))?;
    parse_created_or_reset_token_response(&val, &clean_name)
}

fn parse_allowed_models_value(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        Some(Value::String(s)) => serde_json::from_str::<Vec<String>>(s).unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn parse_opt_nonempty_str(v: Option<&Value>) -> Option<String> {
    v.and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub(crate) fn parse_remote_llm_token_detail(
    val: &Value,
    fallback_masked: &str,
    supports_manage: bool,
) -> RemoteLlmTokenDetail {
    let name = val
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let only_pg2026 = val
        .get("only_playground_2026")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let token_type = val
        .get("token_type")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    // 新版上游返回 `token_type = "model_source"` 时允许改名与删除；仅系统内置单把密钥或旧版上游未带 token_type 的同名锁定密钥保持只读名
    let is_system_locked = crate::api::tokens::is_locked_system_token(&name, only_pg2026)
        || (token_type.is_empty() && name == crate::api::tokens::MODEL_SOURCE_TOKEN_NAME);
    let key_masked = parse_opt_nonempty_str(val.get("key_masked"))
        .or_else(|| {
            parse_opt_nonempty_str(val.get("token_key"))
                .map(|k| if k.contains('*') { k } else { mask_source_key(&k) })
        })
        .unwrap_or_else(|| fallback_masked.to_string());
    let daily_used = val
        .get("current_daily_quota_used")
        .and_then(Value::as_f64)
        .or_else(|| val.get("daily_quota_used").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let weekly_used = val
        .get("current_weekly_quota_used")
        .and_then(Value::as_f64)
        .or_else(|| val.get("weekly_quota_used").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let monthly_used = val
        .get("current_monthly_quota_used")
        .and_then(Value::as_f64)
        .or_else(|| val.get("monthly_quota_used").and_then(Value::as_f64))
        .unwrap_or(0.0);

    RemoteLlmTokenDetail {
        id: val.get("id").and_then(Value::as_i64).unwrap_or(0),
        kid: parse_opt_nonempty_str(val.get("kid")),
        name,
        key_masked,
        is_active: val.get("is_active").and_then(Value::as_i64).unwrap_or(1),
        is_system_locked,
        quota_limit: val.get("quota_limit").and_then(Value::as_f64).unwrap_or(-1.0),
        quota_used: val.get("quota_used").and_then(Value::as_f64).unwrap_or(0.0),
        daily_quota_limit: val
            .get("daily_quota_limit")
            .and_then(Value::as_f64)
            .unwrap_or(-1.0),
        daily_quota_used: daily_used,
        weekly_quota_limit: val
            .get("weekly_quota_limit")
            .and_then(Value::as_f64)
            .unwrap_or(-1.0),
        weekly_quota_used: weekly_used,
        monthly_quota_limit: val
            .get("monthly_quota_limit")
            .and_then(Value::as_f64)
            .unwrap_or(-1.0),
        monthly_quota_used: monthly_used,
        usage_limit: val.get("usage_limit").and_then(Value::as_i64).unwrap_or(-1),
        usage_used: val.get("usage_used").and_then(Value::as_i64).unwrap_or(0),
        rpm_limit: val.get("rpm_limit").and_then(Value::as_i64).unwrap_or(0),
        rps_limit: val.get("rps_limit").and_then(Value::as_i64).unwrap_or(0),
        expires_at: parse_opt_nonempty_str(val.get("expires_at")),
        allowed_models: parse_allowed_models_value(val.get("allowed_models")),
        allowed_ips: val
            .get("allowed_ips")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        last_used_at: parse_opt_nonempty_str(val.get("last_used_at")),
        unavailable_reason: parse_opt_nonempty_str(val.get("unavailable_reason")),
        supports_manage,
    }
}

async fn resolve_source_remote_token_ctx(
    state: &AppState,
    source_id: i64,
) -> AppResult<(TkeapiModelSourceRow, Vec<String>, String)> {
    let row = super::sources::load_source_by_id(state, source_id).await?;
    if row.account_api_key.trim().is_empty() {
        return Err(AppError::BadRequest(
            "该模型源尚未配置账户权限密钥".to_string(),
        ));
    }
    if row.llm_api_key.trim().is_empty() {
        return Err(AppError::BadRequest(
            "该模型源尚未同步插件专用调用密钥，请先点击同步".to_string(),
        ));
    }
    let origin = normalize_tkeapi_origin(&row.base_url)?;
    let backups = normalize_tkeapi_backup_origins(&origin, &row.parsed_backup_base_urls())?;
    let origins = validate_tkeapi_origins(None, &origin, &backups).await?;

    if !row.llm_token_kid.trim().is_empty() {
        let existing_kid = row.llm_token_kid.trim().to_string();
        return Ok((row, origins, existing_kid));
    }

    // 兼容历史行尚未记录 llm_token_kid：通过 verify 接口反查 kid 并回填
    let verify =
        verify_remote_llm_api_key(&origins, &row.account_api_key, &row.llm_api_key).await?;
    let Some(tok) = verify.token else {
        return Err(AppError::BadRequest(if verify.reason.is_empty() {
            "无法在上游定位该调用密钥，请先重新同步模型源".to_string()
        } else {
            verify.reason
        }));
    };
    let resolved_kid = tok
        .kid
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let token_ident = if let Some(ref kid) = resolved_kid {
        let _ = sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_sources SET \
                llm_token_kid = ?, \
                llm_token_id = CASE WHEN ? > 0 THEN ? ELSE llm_token_id END, \
                updated_at = CURRENT_TIMESTAMP \
             WHERE id = ?",
        ))
        .bind(kid)
        .bind(tok.id)
        .bind(tok.id)
        .bind(row.id)
        .execute(&state.db.pool)
        .await;
        kid.clone()
    } else if tok.id > 0 {
        let _ = sqlx::query(&state.db.format_query(
            "UPDATE tkeapi_model_sources SET llm_token_id = ?, updated_at = CURRENT_TIMESTAMP WHERE id = ?",
        ))
        .bind(tok.id)
        .bind(row.id)
        .execute(&state.db.pool)
        .await;
        tok.id.to_string()
    } else {
        return Err(AppError::BadRequest(
            "无法在上游定位该调用密钥 kid，请先重新同步模型源".to_string(),
        ));
    };
    Ok((row, origins, token_ident))
}

/// 规范化旧版上游回退创建普通调用密钥时的名称：仅保留字母/数字/空格/`_`/`-`，且总长 ≤ 24 字符（对齐上游 `normalize_token_name`）。
pub(crate) fn sanitize_legacy_remote_token_name(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '_' || *c == '-')
        .take(24)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        format!("TKEAPI模型源-{}", Utc::now().format("%m%d%H%M"))
    } else {
        trimmed.to_string()
    }
}

/// 解析上游返回的密钥过期时间，兼容带站点时区括号后缀的格式（如 `"2026-12-31 23:59:59 (UTC+8)"` / `(UTC+05:30)` / `(UTC)`）。
pub(crate) fn parse_remote_token_expires_at(raw: Option<&str>) -> Option<DbTs> {
    let s = raw.map(str::trim).filter(|v| !v.is_empty())?;
    if let Ok(Some(ts)) = crate::models::parse_token_expires_at(Some(s)) {
        return Some(ts);
    }
    // 处理形如 "YYYY-MM-DD HH:MM:SS (UTC+8)" 或 "(UTC-05:30)" 的展示时间
    let (base, suffix) = s.rsplit_once('(')?;
    let tz_inner = suffix.trim().strip_suffix(')')?.trim();
    let base = base.trim();
    let offset_str = if tz_inner.eq_ignore_ascii_case("UTC") || tz_inner.eq_ignore_ascii_case("GMT")
    {
        "Z".to_string()
    } else if let Some(rest) = tz_inner
        .strip_prefix("UTC")
        .or_else(|| tz_inner.strip_prefix("utc"))
        .or_else(|| tz_inner.strip_prefix("GMT"))
        .or_else(|| tz_inner.strip_prefix("gmt"))
    {
        let rest = rest.trim();
        let sign = rest.chars().next()?;
        if sign != '+' && sign != '-' {
            return None;
        }
        let nums = &rest[1..];
        let (h, m): (u32, u32) = if let Some((hs, ms)) = nums.split_once(':') {
            (hs.parse().ok()?, ms.parse().ok()?)
        } else {
            (nums.parse().ok()?, 0)
        };
        if h > 23 || m > 59 {
            return None;
        }
        format!("{sign}{h:02}:{m:02}")
    } else {
        return None;
    };
    let iso_candidate = format!("{}{}", base.replace(' ', "T"), offset_str);
    chrono::DateTime::parse_from_rfc3339(&iso_candidate)
        .ok()
        .map(|dt| DbTs::from_utc(dt.with_timezone(&Utc)))
        .or_else(|| parse_optional_db_ts(Some(s)))
}

/// 统一判定上游调用密钥详情是否处于真正可用状态（涵盖启用态、不可用原因、总/周期额度、次数耗尽与过期时间）。
pub(crate) fn is_remote_token_detail_usable(
    detail: &RemoteLlmTokenDetail,
    now: chrono::DateTime<Utc>,
) -> bool {
    if detail.is_active != 1 {
        return false;
    }
    if let Some(reason) = detail
        .unavailable_reason
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if matches!(
            reason,
            "expired"
                | "disabled"
                | "quota_total"
                | "quota_exceeded"
                | "quota_daily"
                | "quota_weekly"
                | "quota_monthly"
                | "quota_count"
                | "usage_limit"
                | "inactive_30d"
        ) {
            return false;
        }
    }
    if detail.quota_limit >= 0.0 && detail.quota_used >= detail.quota_limit - 1e-9 {
        return false;
    }
    if detail.daily_quota_limit >= 0.0
        && detail.daily_quota_used >= detail.daily_quota_limit - 1e-9
    {
        return false;
    }
    if detail.weekly_quota_limit >= 0.0
        && detail.weekly_quota_used >= detail.weekly_quota_limit - 1e-9
    {
        return false;
    }
    if detail.monthly_quota_limit >= 0.0
        && detail.monthly_quota_used >= detail.monthly_quota_limit - 1e-9
    {
        return false;
    }
    if detail.usage_limit >= 0 && detail.usage_used >= detail.usage_limit {
        return false;
    }
    if let Some(exp) = parse_remote_token_expires_at(detail.expires_at.as_deref())
        .and_then(|ts| ts.to_utc())
    {
        if exp < now {
            return false;
        }
    }
    true
}

async fn persist_remote_token_snapshot(
    state: &AppState,
    source_id: i64,
    detail: &RemoteLlmTokenDetail,
) -> AppResult<()> {
    let allowed_json =
        serde_json::to_string(&detail.allowed_models).unwrap_or_else(|_| "[]".to_string());
    let expires_ts: Option<DbTs> = parse_remote_token_expires_at(detail.expires_at.as_deref());
    let verified: i64 = i64::from(is_remote_token_detail_usable(detail, Utc::now()));
    let detail_kid = detail.kid.as_deref().map(str::trim).unwrap_or("");
    sqlx::query(&state.db.format_query(
        "UPDATE tkeapi_model_sources SET \
            llm_token_id = CASE WHEN ? > 0 THEN ? ELSE llm_token_id END, \
            llm_token_kid = CASE WHEN ? <> '' THEN ? ELSE llm_token_kid END, \
            llm_key_masked = CASE WHEN ? <> '' THEN ? ELSE llm_key_masked END, \
            llm_key_verified = ?, \
            llm_token_name = ?, \
            llm_token_allowed_models = ?, \
            llm_token_expires_at = ?, \
            updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?",
    ))
    .bind(detail.id)
    .bind(detail.id)
    .bind(detail_kid)
    .bind(detail_kid)
    .bind(&detail.key_masked)
    .bind(&detail.key_masked)
    .bind(verified)
    .bind(&detail.name)
    .bind(&allowed_json)
    .bind(&expires_ts)
    .bind(source_id)
    .execute(&state.db.pool)
    .await?;
    let _ = sync_managed_channel_for_source(state, source_id).await;
    Ok(())
}

/// 实时拉取上游插件专用调用密钥的额度、周期已用、限频与启停详情（支持多域名容灾）。
/// `persist_snapshot = false` 时仅只读查询，不写库也不刷新托管渠道缓存。
pub async fn get_remote_llm_token_detail(
    state: &AppState,
    source_id: i64,
    persist_snapshot: bool,
) -> AppResult<RemoteLlmTokenDetail> {
    let (row, origins, token_kid) = resolve_source_remote_token_ctx(state, source_id).await?;
    let (_, resp) = send_source_request_failover(&origins, true, |origin| {
        let url = format!("{origin}/api/open/v1/tokens/{token_kid}");
        source_http_client()
            .get(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", row.account_api_key),
            )
            .header("X-Account-Api-Key", &row.account_api_key)
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| AppError::BadRequest(format!("同步上游调用密钥额度失败: {e}")))?;

    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND
        || status == reqwest::StatusCode::METHOD_NOT_ALLOWED
    {
        // 旧版上游不支持 GET /api/open/v1/tokens/{kid}：降级走 verify 接口读取基础额度，严格校验 usable
        let verify =
            verify_remote_llm_api_key(&origins, &row.account_api_key, &row.llm_api_key).await?;
        let Some(tok) = verify.token else {
            return Err(AppError::BadRequest(if verify.reason.is_empty() {
                "上游未找到该调用密钥".to_string()
            } else {
                verify.reason
            }));
        };
        let unavailable_reason = if verify.usable {
            None
        } else {
            Some("disabled".to_string())
        };
        let detail = RemoteLlmTokenDetail {
            id: tok.id,
            kid: tok.kid,
            is_system_locked: tok.name == crate::api::tokens::MODEL_SOURCE_TOKEN_NAME,
            name: tok.name,
            key_masked: tok.key_masked,
            is_active: if verify.usable { tok.is_active } else { 0 },
            quota_limit: tok.quota_limit,
            quota_used: tok.quota_used,
            daily_quota_limit: tok.daily_quota_limit,
            daily_quota_used: tok.daily_quota_used,
            weekly_quota_limit: tok.weekly_quota_limit,
            weekly_quota_used: tok.weekly_quota_used,
            monthly_quota_limit: tok.monthly_quota_limit,
            monthly_quota_used: tok.monthly_quota_used,
            usage_limit: tok.usage_limit,
            usage_used: tok.usage_used,
            rpm_limit: tok.rpm_limit,
            rps_limit: tok.rps_limit,
            expires_at: tok.expires_at,
            allowed_models: tok.allowed_models,
            allowed_ips: tok.allowed_ips,
            last_used_at: None,
            unavailable_reason,
            supports_manage: false,
        };
        if persist_snapshot {
            persist_remote_token_snapshot(state, source_id, &detail).await?;
        }
        return Ok(detail);
    }

    let body = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES)
        .await
        .map_err(AppError::BadRequest)?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "同步上游调用密钥额度失败：{}",
            extract_remote_error_message(status, &body)
        )));
    }
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("解析上游调用密钥详情失败: {e}")))?;
    let detail = parse_remote_llm_token_detail(&val, &row.llm_key_masked, true);
    if persist_snapshot {
        persist_remote_token_snapshot(state, source_id, &detail).await?;
    }
    Ok(detail)
}

/// 编辑上游插件专用调用密钥的额度、周期限额、调用次数上限、限频、有效期、IP 白名单与启停状态（支持多域名容灾）。
pub async fn update_remote_llm_token(
    state: &AppState,
    source_id: i64,
    req: UpdateRemoteLlmTokenRequest,
) -> AppResult<RemoteLlmTokenDetail> {
    let (row, origins, token_kid) = resolve_source_remote_token_ctx(state, source_id).await?;
    let mut payload = serde_json::Map::new();
    if let Some(name) = req.name {
        let trimmed = name.trim();
        if !trimmed.is_empty() {
            payload.insert("name".into(), json!(trimmed));
        }
    }
    if let Some(v) = req.quota_limit {
        payload.insert("quota_limit".into(), if v < 0.0 { Value::Null } else { json!(v) });
    }
    if let Some(v) = req.daily_quota_limit {
        payload.insert(
            "daily_quota_limit".into(),
            if v < 0.0 { Value::Null } else { json!(v) },
        );
    }
    if let Some(v) = req.weekly_quota_limit {
        payload.insert(
            "weekly_quota_limit".into(),
            if v < 0.0 { Value::Null } else { json!(v) },
        );
    }
    if let Some(v) = req.monthly_quota_limit {
        payload.insert(
            "monthly_quota_limit".into(),
            if v < 0.0 { Value::Null } else { json!(v) },
        );
    }
    if let Some(v) = req.usage_limit {
        payload.insert("usage_limit".into(), if v < 0 { Value::Null } else { json!(v) });
    }
    if let Some(v) = req.rpm_limit {
        payload.insert("rpm_limit".into(), if v <= 0 { Value::Null } else { json!(v) });
    }
    if let Some(v) = req.rps_limit {
        payload.insert("rps_limit".into(), if v <= 0 { Value::Null } else { json!(v) });
    }
    if let Some(active) = req.is_active {
        payload.insert("is_active".into(), json!(if active != 0 { 1 } else { 0 }));
    }
    if let Some(exp) = req.expires_at {
        let trimmed = exp.trim();
        payload.insert(
            "expires_at".into(),
            if trimmed.is_empty() {
                Value::Null
            } else {
                json!(trimmed)
            },
        );
    }
    if let Some(ips) = req.allowed_ips {
        payload.insert("allowed_ips".into(), json!(ips.trim()));
    }

    let body_val = Value::Object(payload);
    let (_, resp) = send_source_request_failover(&origins, true, |origin| {
        let url = format!("{origin}/api/open/v1/tokens/{token_kid}");
        source_http_client()
            .put(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", row.account_api_key),
            )
            .header("X-Account-Api-Key", &row.account_api_key)
            .json(&body_val)
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| AppError::BadRequest(format!("修改上游调用密钥失败: {e}")))?;

    let status = resp.status();
    let body = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES)
        .await
        .map_err(AppError::BadRequest)?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "修改上游调用密钥失败：{}",
            extract_remote_error_message(status, &body)
        )));
    }
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("解析上游调用密钥更新响应失败: {e}")))?;
    let detail = parse_remote_llm_token_detail(&val, &row.llm_key_masked, true);
    persist_remote_token_snapshot(state, source_id, &detail).await?;
    Ok(detail)
}

/// 清零上游插件专用调用密钥的已用额度/次数（支持 `all` | `total` | `daily` | `weekly` | `monthly` | `usage_count`，支持多域名容灾）。
pub async fn reset_remote_llm_token_usage(
    state: &AppState,
    source_id: i64,
    req: ResetRemoteLlmTokenUsageRequest,
) -> AppResult<RemoteLlmTokenDetail> {
    let (row, origins, token_kid) = resolve_source_remote_token_ctx(state, source_id).await?;
    let target = req
        .target
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("all");

    let (_, resp) = send_source_request_failover(&origins, true, |origin| {
        let url = format!("{origin}/api/open/v1/tokens/{token_kid}/reset-usage");
        source_http_client()
            .post(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", row.account_api_key),
            )
            .header("X-Account-Api-Key", &row.account_api_key)
            .json(&json!({ "target": target }))
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| AppError::BadRequest(format!("重置上游调用密钥已用额度失败: {e}")))?;

    let status = resp.status();
    let body = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES)
        .await
        .map_err(AppError::BadRequest)?;
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "重置上游调用密钥已用额度失败：{}",
            extract_remote_error_message(status, &body)
        )));
    }
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("解析上游密钥重置响应失败: {e}")))?;
    let detail = parse_remote_llm_token_detail(&val, &row.llm_key_masked, true);
    persist_remote_token_snapshot(state, source_id, &detail).await?;
    Ok(detail)
}

/// 自动在上游同账号下创建「TKEAPI模型源」插件专用密钥（统一调用 `POST /api/open/v1/tokens` 并指定 `token_type: "model_source"`，明文仅创建时返回一次）。
pub async fn ensure_remote_model_source_token(
    origins: &[String],
    account_api_key: &str,
    source_name: &str,
) -> AppResult<(String, VerifiedLlmTokenInfo)> {
    let token_name = if source_name.trim().is_empty() {
        String::new()
    } else {
        format!("TKEAPI模型源-{}", source_name.trim())
    };
    generate_remote_llm_api_key(origins, account_api_key, &token_name).await
}

pub(crate) fn parse_created_or_reset_token_response(
    val: &Value,
    fallback_name: &str,
) -> AppResult<(String, VerifiedLlmTokenInfo)> {
    let plain_key = val
        .get("token_key")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains('*'))
        .ok_or_else(|| AppError::BadRequest("上游响应未返回有效的明文调用密钥".to_string()))?
        .to_string();

    let id = val.get("id").and_then(Value::as_i64).unwrap_or(0);
    let default_name = if fallback_name.trim().is_empty() {
        crate::api::tokens::MODEL_SOURCE_TOKEN_NAME
    } else {
        fallback_name.trim()
    };
    let name = val
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(default_name)
        .to_string();
    let kid = parse_opt_nonempty_str(val.get("kid"));
    let is_active = val.get("is_active").and_then(Value::as_i64).unwrap_or(1);
    let unavailable_reason = parse_opt_nonempty_str(val.get("unavailable_reason"));
    let usable = val
        .get("usable")
        .and_then(Value::as_bool)
        .or_else(|| Some(is_active == 1 && unavailable_reason.is_none()));
    let expires_at = parse_opt_nonempty_str(val.get("expires_at"));
    let quota_limit = val.get("quota_limit").and_then(Value::as_f64).unwrap_or(-1.0);
    let quota_used = val.get("quota_used").and_then(Value::as_f64).unwrap_or(0.0);
    let daily_quota_limit = val
        .get("daily_quota_limit")
        .and_then(Value::as_f64)
        .unwrap_or(-1.0);
    let daily_quota_used = val
        .get("current_daily_quota_used")
        .and_then(Value::as_f64)
        .or_else(|| val.get("daily_quota_used").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let weekly_quota_limit = val
        .get("weekly_quota_limit")
        .and_then(Value::as_f64)
        .unwrap_or(-1.0);
    let weekly_quota_used = val
        .get("current_weekly_quota_used")
        .and_then(Value::as_f64)
        .or_else(|| val.get("weekly_quota_used").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let monthly_quota_limit = val
        .get("monthly_quota_limit")
        .and_then(Value::as_f64)
        .unwrap_or(-1.0);
    let monthly_quota_used = val
        .get("current_monthly_quota_used")
        .and_then(Value::as_f64)
        .or_else(|| val.get("monthly_quota_used").and_then(Value::as_f64))
        .unwrap_or(0.0);
    let usage_limit = val.get("usage_limit").and_then(Value::as_i64).unwrap_or(-1);
    let usage_used = val.get("usage_used").and_then(Value::as_i64).unwrap_or(0);
    let allowed_models = parse_allowed_models_value(val.get("allowed_models"));
    let allowed_ips = val
        .get("allowed_ips")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let rpm_limit = val.get("rpm_limit").and_then(Value::as_i64).unwrap_or(0);
    let rps_limit = val.get("rps_limit").and_then(Value::as_i64).unwrap_or(0);
    let key_masked = parse_opt_nonempty_str(val.get("key_masked"))
        .unwrap_or_else(|| mask_source_key(&plain_key));

    let info = VerifiedLlmTokenInfo {
        id,
        kid,
        name,
        is_active,
        usable,
        expires_at,
        quota_limit,
        quota_used,
        daily_quota_limit,
        daily_quota_used,
        weekly_quota_limit,
        weekly_quota_used,
        monthly_quota_limit,
        monthly_quota_used,
        usage_limit,
        usage_used,
        allowed_models,
        allowed_ips,
        rpm_limit,
        rps_limit,
        key_masked,
    };
    Ok((plain_key, info))
}

/// 统一判定刚签发/拉取的调用密钥快照是否立即可用（对齐 `is_remote_token_detail_usable` 全周期额度与次数口径）。
pub(crate) fn is_verified_token_usable(
    tok: &VerifiedLlmTokenInfo,
    now: chrono::DateTime<Utc>,
) -> bool {
    if tok.usable == Some(false) || tok.is_active != 1 {
        return false;
    }
    if tok.quota_limit >= 0.0 && tok.quota_used >= tok.quota_limit - 1e-9 {
        return false;
    }
    if tok.daily_quota_limit >= 0.0 && tok.daily_quota_used >= tok.daily_quota_limit - 1e-9 {
        return false;
    }
    if tok.weekly_quota_limit >= 0.0 && tok.weekly_quota_used >= tok.weekly_quota_limit - 1e-9 {
        return false;
    }
    if tok.monthly_quota_limit >= 0.0 && tok.monthly_quota_used >= tok.monthly_quota_limit - 1e-9 {
        return false;
    }
    if tok.usage_limit >= 0 && tok.usage_used >= tok.usage_limit {
        return false;
    }
    if let Some(exp) =
        parse_remote_token_expires_at(tok.expires_at.as_deref()).and_then(|ts| ts.to_utc())
    {
        if exp < now {
            return false;
        }
    }
    true
}

pub(crate) struct ProvisionedLlmKey {
    pub(crate) plain_key: String,
    pub(crate) key_masked: String,
    pub(crate) verified: i64,
    pub(crate) token_id: Option<i64>,
    pub(crate) token_kid: String,
    pub(crate) token_name: String,
    pub(crate) allowed_models_json: String,
    pub(crate) expires_at: Option<DbTs>,
}

fn provisioned_from_verified(plain_key: String, tok: VerifiedLlmTokenInfo) -> ProvisionedLlmKey {
    let parsed_exp = parse_remote_token_expires_at(tok.expires_at.as_deref());
    let verified = i64::from(is_verified_token_usable(&tok, chrono::Utc::now()));
    ProvisionedLlmKey {
        key_masked: if tok.key_masked.trim().is_empty() {
            mask_source_key(&plain_key)
        } else {
            tok.key_masked
        },
        plain_key,
        verified,
        token_id: (tok.id > 0).then_some(tok.id),
        token_kid: tok.kid.unwrap_or_default().trim().to_string(),
        token_name: tok.name,
        allowed_models_json: serde_json::to_string(&tok.allowed_models)
            .unwrap_or_else(|_| "[]".into()),
        expires_at: parsed_exp,
    }
}

/// 自动在上游同账号下获取或创建插件专用调用密钥（`TKEAPI模型源`），并归一化入库字段。
pub(crate) async fn provision_remote_model_source_token(
    origins: &[String],
    account_api_key: &str,
    source_name: &str,
) -> AppResult<ProvisionedLlmKey> {
    let (plain_key, tok) =
        ensure_remote_model_source_token(origins, account_api_key, source_name).await?;
    Ok(provisioned_from_verified(plain_key, tok))
}

/// 当同一本地站点内存在多个模型源绑定了同一上游站点的同一调用密钥（相同规范主域 + 相同旧 `match_kid`）时，
/// 将轮换/新签后的新密钥同步写入同源兄弟行并刷新其受管渠道，避免兄弟源因旧密钥作废出现 401。
async fn sync_sibling_sources_for_rotated_key(
    state: &AppState,
    primary_source_id: i64,
    primary_origin: &str,
    match_kid: &str,
    p: &ProvisionedLlmKey,
) {
    let kid = match_kid.trim();
    if kid.is_empty() {
        return;
    }
    let primary_key = crate::relay::domain_pool::canonical_base_url_key(primary_origin);
    let siblings: Vec<(i64, String)> = sqlx::query_as(&state.db.format_query(
        "SELECT id, base_url FROM tkeapi_model_sources WHERE id <> ? AND llm_token_kid = ?",
    ))
    .bind(primary_source_id)
    .bind(kid)
    .fetch_all(&state.db.pool)
    .await
    .unwrap_or_default();

    for (sid, sibling_url) in siblings {
        let Ok(norm) = normalize_tkeapi_origin(&sibling_url) else {
            continue;
        };
        if crate::relay::domain_pool::canonical_base_url_key(&norm) != primary_key {
            continue;
        }
        if persist_provisioned_llm_key(state, sid, p).await.is_ok() {
            let _ = sync_managed_channel_for_source(state, sid).await;
        }
    }
}

/// 重置上游插件调用密钥：
/// - 若当前源尚未绑定调用密钥，直接通过 `POST /api/open/v1/tokens`（`token_type = "model_source"`）签发新密钥；
/// - 否则调用上游通用重置接口 `POST /api/open/v1/tokens/reset`（`{ "kid": ... }`）原地轮换密钥（保留原 `kid`/额度与日志，立即作废旧密钥）；
/// - 若旧版上游无此端点且当前为非锁定普通调用密钥，则先签发新密钥并切换受管渠道（零中断）再尽力吊销旧密钥；
/// - 落库加密新密钥并立即刷新受管 `channel_configs.api_key` 及同源兄弟行缓存。
pub async fn reset_remote_llm_token_key(
    state: &AppState,
    source_id: i64,
) -> AppResult<RemoteLlmTokenDetail> {
    let row = super::sources::load_source_by_id(state, source_id).await?;
    if row.account_api_key.trim().is_empty() {
        return Err(AppError::BadRequest(
            "该模型源尚未配置账户权限密钥".to_string(),
        ));
    }
    let origin = normalize_tkeapi_origin(&row.base_url)?;
    let backups = normalize_tkeapi_backup_origins(&origin, &row.parsed_backup_base_urls())?;
    let origins = validate_tkeapi_origins(None, &origin, &backups).await?;

    // 若尚未绑定调用密钥，直接通过 POST /api/open/v1/tokens 创建一把新的 model_source 专用密钥
    if row.llm_api_key.trim().is_empty() {
        let (plain_key, tok) =
            ensure_remote_model_source_token(&origins, &row.account_api_key, &row.name).await?;
        let provisioned = provisioned_from_verified(plain_key, tok.clone());
        persist_provisioned_llm_key(state, source_id, &provisioned).await?;
        sync_managed_channel_for_source(state, source_id).await?;
        return Ok(RemoteLlmTokenDetail {
            id: tok.id,
            kid: tok.kid,
            name: tok.name,
            key_masked: provisioned.key_masked,
            is_active: tok.is_active,
            is_system_locked: false,
            quota_limit: tok.quota_limit,
            quota_used: tok.quota_used,
            daily_quota_limit: tok.daily_quota_limit,
            daily_quota_used: tok.daily_quota_used,
            weekly_quota_limit: tok.weekly_quota_limit,
            weekly_quota_used: tok.weekly_quota_used,
            monthly_quota_limit: tok.monthly_quota_limit,
            monthly_quota_used: tok.monthly_quota_used,
            usage_limit: tok.usage_limit,
            usage_used: tok.usage_used,
            rpm_limit: tok.rpm_limit,
            rps_limit: tok.rps_limit,
            expires_at: tok.expires_at,
            allowed_models: tok.allowed_models,
            allowed_ips: tok.allowed_ips,
            last_used_at: None,
            unavailable_reason: None,
            supports_manage: true,
        });
    }

    let (row, origins, token_kid) = resolve_source_remote_token_ctx(state, source_id).await?;

    let (chosen_origin, resp) = send_source_request_failover(&origins, false, |o| {
        let url = format!("{o}/api/open/v1/tokens/reset");
        source_http_client()
            .post(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("Bearer {}", row.account_api_key),
            )
            .header("X-Account-Api-Key", &row.account_api_key)
            .json(&json!({ "kid": token_kid }))
            .timeout(REQUEST_TIMEOUT)
    })
    .await
    .map_err(|e| AppError::BadRequest(format!("重置上游插件调用密钥失败: {e}")))?;

    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND
        || status == reqwest::StatusCode::METHOD_NOT_ALLOWED
    {
        // 兼容尚未升级 /api/open/v1/tokens/reset 的旧版上游站点：
        // 先通过 POST /api/open/v1/tokens 签发全新调用密钥并零中断热切受管渠道与同源兄弟行，
        // 再尝试 DELETE 销毁旧密钥（若旧版上游对历史单把「TKEAPI模型源」拦截删除，则降级 PATCH status=0 立即停用旧密钥）。
        let fallback_name = if row.name.trim().is_empty() {
            String::new()
        } else {
            format!("TKEAPI模型源-{}", row.name.trim())
        };
        let (plain_key, tok) =
            generate_remote_llm_api_key(&origins, &row.account_api_key, &fallback_name).await?;
        let provisioned = provisioned_from_verified(plain_key, tok.clone());
        persist_provisioned_llm_key(state, source_id, &provisioned).await?;
        sync_managed_channel_for_source(state, source_id).await?;
        sync_sibling_sources_for_rotated_key(state, source_id, &origin, &token_kid, &provisioned)
            .await;

        let deleted_ok = match send_source_request_failover(&origins, false, |o| {
            let url = format!("{o}/api/open/v1/tokens/{token_kid}");
            source_http_client()
                .delete(&url)
                .header(
                    reqwest::header::AUTHORIZATION,
                    format!("Bearer {}", row.account_api_key),
                )
                .header("X-Account-Api-Key", &row.account_api_key)
                .timeout(REQUEST_TIMEOUT)
        })
        .await
        {
            Ok((_, del_resp)) => del_resp.status().is_success(),
            Err(_) => false,
        };

        if !deleted_ok {
            let _ = send_source_request_failover(&origins, false, |o| {
                let url = format!("{o}/api/open/v1/tokens/{token_kid}/status");
                source_http_client()
                    .patch(&url)
                    .header(
                        reqwest::header::AUTHORIZATION,
                        format!("Bearer {}", row.account_api_key),
                    )
                    .header("X-Account-Api-Key", &row.account_api_key)
                    .json(&json!({ "is_active": 0 }))
                    .timeout(REQUEST_TIMEOUT)
            })
            .await;
        }

        return Ok(RemoteLlmTokenDetail {
            id: tok.id,
            kid: tok.kid,
            name: tok.name,
            key_masked: provisioned.key_masked,
            is_active: tok.is_active,
            is_system_locked: false,
            quota_limit: tok.quota_limit,
            quota_used: tok.quota_used,
            daily_quota_limit: tok.daily_quota_limit,
            daily_quota_used: tok.daily_quota_used,
            weekly_quota_limit: tok.weekly_quota_limit,
            weekly_quota_used: tok.weekly_quota_used,
            monthly_quota_limit: tok.monthly_quota_limit,
            monthly_quota_used: tok.monthly_quota_used,
            usage_limit: tok.usage_limit,
            usage_used: tok.usage_used,
            rpm_limit: tok.rpm_limit,
            rps_limit: tok.rps_limit,
            expires_at: tok.expires_at,
            allowed_models: tok.allowed_models,
            allowed_ips: tok.allowed_ips,
            last_used_at: None,
            unavailable_reason: None,
            supports_manage: true,
        });
    }

    let body = read_capped_body(resp, MAX_ACCOUNT_BODY_BYTES)
        .await
        .map_err(AppError::BadRequest)?;
    if status == reqwest::StatusCode::UNAUTHORIZED {
        return Err(AppError::BadRequest(
            resolve_account_key_unauthorized_message(&chosen_origin, &row.account_api_key, &body)
                .await,
        ));
    }
    if !status.is_success() {
        return Err(AppError::BadRequest(format!(
            "上游重置插件调用密钥失败：{}",
            extract_remote_error_message(status, &body)
        )));
    }
    let val: Value = serde_json::from_slice(&body)
        .map_err(|e| AppError::BadRequest(format!("解析上游密钥重置响应失败: {e}")))?;
    let (plain_key, tok) = parse_created_or_reset_token_response(&val, &row.llm_token_name)?;
    let provisioned = provisioned_from_verified(plain_key, tok);
    let mut detail = parse_remote_llm_token_detail(&val, &provisioned.key_masked, true);
    detail.key_masked = provisioned.key_masked.clone();
    persist_provisioned_llm_key(state, source_id, &provisioned).await?;
    sync_managed_channel_for_source(state, source_id).await?;
    sync_sibling_sources_for_rotated_key(state, source_id, &origin, &token_kid, &provisioned).await;
    Ok(detail)
}

pub(crate) async fn persist_provisioned_llm_key(
    state: &AppState,
    source_id: i64,
    p: &ProvisionedLlmKey,
) -> AppResult<()> {
    let enc_llm_key = crate::auth::upstream_crypto::encrypt_secret(&p.plain_key)?;
    sqlx::query(&state.db.format_query(
        "UPDATE tkeapi_model_sources SET \
            llm_api_key = ?, llm_key_masked = ?, llm_key_verified = ?, llm_token_id = ?, llm_token_kid = ?, \
            llm_token_name = ?, llm_token_allowed_models = ?, llm_token_expires_at = ?, \
            updated_at = CURRENT_TIMESTAMP \
         WHERE id = ?",
    ))
    .bind(&enc_llm_key)
    .bind(&p.key_masked)
    .bind(p.verified)
    .bind(p.token_id)
    .bind(&p.token_kid)
    .bind(&p.token_name)
    .bind(&p.allowed_models_json)
    .bind(&p.expires_at)
    .bind(source_id)
    .execute(&state.db.pool)
    .await?;
    Ok(())
}
